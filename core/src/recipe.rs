use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::backend::Backend;
use crate::bottle::Bottle;
use crate::error::{Error, Result};
use crate::paths::Paths;
use crate::run::{self, RunOptions};
use crate::runner::Runner;

const DLL_OVERRIDES_KEY: &str = r"HKCU\Software\Wine\DllOverrides";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipe {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Step {
    RunInstaller {
        exe: PathBuf,
        #[serde(default)]
        args: Vec<String>,
    },
    RegAdd {
        key: String,
        name: String,
        #[serde(default = "reg_sz")]
        value_type: String,
        #[serde(default)]
        data: String,
    },
    DllOverride {
        dll: String,
        #[serde(default)]
        mode: String,
    },
    Winetricks {
        verbs: Vec<String>,
    },
    Env {
        key: String,
        value: String,
    },
}

fn reg_sz() -> String {
    "REG_SZ".to_string()
}

pub fn builtin_names() -> Vec<&'static str> {
    vec!["cs16"]
}

pub fn load_builtin(name: &str) -> Option<Recipe> {
    match name {
        "cs16" => Some(Recipe {
            name: "cs16".to_string(),
            description: "Disable the InnoSetup ISSkin plugin so installers that use it (Counter-Strike 1.6 and similar) do not fail with an ISSkinU.dll import error".to_string(),
            steps: vec![
                Step::DllOverride {
                    dll: "ISSkinU".to_string(),
                    mode: String::new(),
                },
                Step::DllOverride {
                    dll: "ISSkin".to_string(),
                    mode: String::new(),
                },
            ],
        }),
        _ => None,
    }
}

fn recipe_path(paths: &Paths, name: &str) -> PathBuf {
    paths.recipes_dir.join(format!("{}.toml", name))
}

pub fn load(paths: &Paths, name: &str) -> Result<Recipe> {
    crate::bottle::validate_name(name)?;
    let path = recipe_path(paths, name);
    if path.exists() {
        let text = fs::read_to_string(&path)?;
        let recipe: Recipe = toml::from_str(&text)?;
        return Ok(recipe);
    }
    load_builtin(name).ok_or_else(|| Error::RecipeNotFound(name.to_string()))
}

pub fn list(paths: &Paths) -> Result<Vec<String>> {
    let mut names: BTreeSet<String> = builtin_names().iter().map(|s| s.to_string()).collect();
    if paths.recipes_dir.exists() {
        for entry in fs::read_dir(&paths.recipes_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                names.insert(stem.to_string());
            }
        }
    }
    Ok(names.into_iter().collect())
}

pub fn to_toml(recipe: &Recipe) -> Result<String> {
    Ok(toml::to_string_pretty(recipe)?)
}

pub fn apply(bottle: &Bottle, runner: &Runner, recipe: &Recipe) -> Result<Vec<String>> {
    let mut env: BTreeMap<String, String> = BTreeMap::new();
    let mut applied = Vec::new();
    for step in &recipe.steps {
        match step {
            Step::Env { key, value } => {
                env.insert(key.clone(), value.clone());
                applied.push(format!("env {}={}", key, value));
            }
            Step::DllOverride { dll, mode } => {
                let args = reg_add_args(DLL_OVERRIDES_KEY, dll, "REG_SZ", mode);
                run_wine_tool(bottle, runner, &args, &env)?;
                applied.push(format!("dll-override {}={}", dll, mode));
            }
            Step::RegAdd {
                key,
                name,
                value_type,
                data,
            } => {
                let args = reg_add_args(key, name, value_type, data);
                run_wine_tool(bottle, runner, &args, &env)?;
                applied.push(format!("reg-add {}\\{}", key, name));
            }
            Step::Winetricks { verbs } => {
                run_winetricks(bottle, runner, verbs)?;
                applied.push(format!("winetricks {}", verbs.join(" ")));
            }
            Step::RunInstaller { exe, args } => {
                let opts = RunOptions {
                    args: args.clone(),
                    extra_env: env.clone(),
                    ..Default::default()
                };
                let status = run::run_exe(bottle, runner, &Backend::None, exe, &opts)?;
                if !status.success() {
                    return Err(Error::CommandFailed {
                        code: status.code(),
                        context: format!("installer {}", exe.display()),
                    });
                }
                applied.push(format!("run-installer {}", exe.display()));
            }
        }
    }
    Ok(applied)
}

fn reg_add_args(key: &str, name: &str, value_type: &str, data: &str) -> Vec<String> {
    vec![
        "reg".to_string(),
        "add".to_string(),
        key.to_string(),
        "/v".to_string(),
        name.to_string(),
        "/t".to_string(),
        value_type.to_string(),
        "/d".to_string(),
        data.to_string(),
        "/f".to_string(),
    ]
}

fn run_wine_tool(
    bottle: &Bottle,
    runner: &Runner,
    args: &[String],
    extra_env: &BTreeMap<String, String>,
) -> Result<()> {
    let wine = runner.resolve_binary()?;
    let mut cmd = Command::new(&wine);
    cmd.args(args);
    cmd.env("WINEPREFIX", bottle.prefix());
    cmd.env("WINEARCH", &bottle.meta.arch);
    for (key, value) in extra_env {
        cmd.env(key, value);
    }
    let status = cmd.status()?;
    if !status.success() {
        return Err(Error::CommandFailed {
            code: status.code(),
            context: format!("wine {}", args.join(" ")),
        });
    }
    Ok(())
}

fn run_winetricks(bottle: &Bottle, runner: &Runner, verbs: &[String]) -> Result<()> {
    let winetricks = which::which("winetricks").map_err(|_| {
        Error::Invalid(
            "winetricks not found on PATH; install it (brew install winetricks) and retry"
                .to_string(),
        )
    })?;
    let wine = runner.resolve_binary()?;
    let mut cmd = Command::new(&winetricks);
    cmd.arg("-q");
    cmd.args(verbs);
    cmd.env("WINEPREFIX", bottle.prefix());
    cmd.env("WINEARCH", &bottle.meta.arch);
    cmd.env("WINE", &wine);
    let status = cmd.status()?;
    if !status.success() {
        return Err(Error::CommandFailed {
            code: status.code(),
            context: format!("winetricks {}", verbs.join(" ")),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cs16_builtin_exists() {
        let recipe = load_builtin("cs16").unwrap();
        assert_eq!(recipe.name, "cs16");
        assert_eq!(recipe.steps.len(), 2);
    }

    #[test]
    fn unknown_builtin_is_none() {
        assert!(load_builtin("does-not-exist").is_none());
    }

    #[test]
    fn recipe_toml_roundtrip() {
        let recipe = Recipe {
            name: "demo".into(),
            description: "d".into(),
            steps: vec![
                Step::DllOverride {
                    dll: "ISSkin".into(),
                    mode: String::new(),
                },
                Step::RegAdd {
                    key: r"HKCU\Software\Wine".into(),
                    name: "Version".into(),
                    value_type: "REG_SZ".into(),
                    data: "win10".into(),
                },
                Step::Winetricks {
                    verbs: vec!["corefonts".into()],
                },
                Step::Env {
                    key: "K".into(),
                    value: "V".into(),
                },
            ],
        };
        let text = to_toml(&recipe).unwrap();
        let parsed: Recipe = toml::from_str(&text).unwrap();
        assert_eq!(recipe, parsed);
    }

    #[test]
    fn reg_add_args_are_well_formed() {
        let args = reg_add_args(DLL_OVERRIDES_KEY, "ISSkinU", "REG_SZ", "");
        assert_eq!(args[0], "reg");
        assert_eq!(args[1], "add");
        assert_eq!(args[2], DLL_OVERRIDES_KEY);
        assert!(args.contains(&"/v".to_string()));
        assert!(args.contains(&"ISSkinU".to_string()));
        assert_eq!(args.last().unwrap(), "/f");
    }
}
