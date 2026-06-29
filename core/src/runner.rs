use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunnerKind {
    Wine,
    WineStaging,
    Gptk,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Runner {
    pub kind: RunnerKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
}

impl Runner {
    pub fn wine() -> Self {
        Self {
            kind: RunnerKind::Wine,
            path: None,
        }
    }

    pub fn wine_staging() -> Self {
        Self {
            kind: RunnerKind::WineStaging,
            path: None,
        }
    }

    pub fn gptk(path: PathBuf) -> Self {
        Self {
            kind: RunnerKind::Gptk,
            path: Some(path),
        }
    }

    pub fn custom(path: PathBuf) -> Self {
        Self {
            kind: RunnerKind::Custom,
            path: Some(path),
        }
    }

    pub fn label(&self) -> &'static str {
        match self.kind {
            RunnerKind::Wine => "wine",
            RunnerKind::WineStaging => "wine-staging",
            RunnerKind::Gptk => "gptk",
            RunnerKind::Custom => "custom",
        }
    }

    pub fn is_gptk(&self) -> bool {
        matches!(self.kind, RunnerKind::Gptk)
    }

    pub fn resolve_binary(&self) -> Result<PathBuf> {
        match self.kind {
            RunnerKind::Wine | RunnerKind::WineStaging => resolve_system_wine(),
            RunnerKind::Gptk | RunnerKind::Custom => {
                let base = self.path.clone().ok_or_else(|| {
                    Error::Invalid(format!("runner '{}' requires a path", self.label()))
                })?;
                let bin = if base.is_dir() {
                    base.join("bin").join("wine64")
                } else {
                    base
                };
                if bin.exists() {
                    Ok(bin)
                } else {
                    Err(Error::RunnerUnavailable {
                        runner: self.label().into(),
                        path: bin.display().to_string(),
                    })
                }
            }
        }
    }
}

const WINE_BINARY_CANDIDATES: &[&str] = &[
    "/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine64",
    "/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine",
    "/Applications/Wine Staging.app/Contents/Resources/wine/bin/wine64",
    "/Applications/Wine Staging.app/Contents/Resources/wine/bin/wine",
    "/Applications/Wine Crossover.app/Contents/Resources/wine/bin/wine64",
    "/opt/homebrew/bin/wine64",
    "/opt/homebrew/bin/wine",
    "/usr/local/bin/wine64",
    "/usr/local/bin/wine",
];

fn resolve_system_wine() -> Result<PathBuf> {
    for name in ["wine64", "wine"] {
        if let Ok(path) = which::which(name) {
            return Ok(path);
        }
    }
    for candidate in WINE_BINARY_CANDIDATES {
        let path = PathBuf::from(candidate);
        if path.exists() {
            return Ok(path);
        }
    }
    Err(Error::RunnerUnavailable {
        runner: "wine".into(),
        path: "PATH and /Applications".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runner_toml_roundtrip_unit() {
        let runner = Runner::wine();
        let text = toml::to_string_pretty(&runner).unwrap();
        let parsed: Runner = toml::from_str(&text).unwrap();
        assert_eq!(runner, parsed);
        assert!(parsed.path.is_none());
    }

    #[test]
    fn runner_toml_roundtrip_with_path() {
        let runner = Runner::gptk(PathBuf::from("/opt/gptk"));
        let text = toml::to_string_pretty(&runner).unwrap();
        let parsed: Runner = toml::from_str(&text).unwrap();
        assert_eq!(runner, parsed);
        assert!(parsed.is_gptk());
    }
}
