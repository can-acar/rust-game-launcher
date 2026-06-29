use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

use crate::backend::Backend;
use crate::bottle::Bottle;
use crate::error::{Error, Result};
use crate::perf::SyncMode;
use crate::runner::Runner;
use crate::sysenv;

#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    pub args: Vec<String>,
    pub extra_env: BTreeMap<String, String>,
    pub working_dir: Option<PathBuf>,
    pub metal_hud: bool,
    pub gpu_limit_mb: Option<u64>,
    pub sync: SyncMode,
    pub log_file: Option<PathBuf>,
}

fn build_env(bottle: &Bottle, backend: &Backend, opts: &RunOptions) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    env.insert("WINEPREFIX".into(), bottle.prefix().display().to_string());
    env.insert("WINEARCH".into(), bottle.meta.arch.clone());

    for (key, value) in backend.env_vars() {
        env.insert(key, value);
    }

    for (key, value) in opts.sync.env_vars() {
        env.insert(key, value);
    }

    if opts.metal_hud {
        env.insert("MTL_HUD_ENABLED".into(), "1".into());
        env.insert("DXVK_HUD".into(), "fps,frametimes".into());
    }

    for (key, value) in &opts.extra_env {
        env.insert(key.clone(), value.clone());
    }

    env
}

pub fn run_exe(
    bottle: &Bottle,
    runner: &Runner,
    backend: &Backend,
    exe: &Path,
    opts: &RunOptions,
) -> Result<ExitStatus> {
    if !exe.exists() {
        return Err(Error::ExeNotFound(exe.to_path_buf()));
    }

    let wine = runner.resolve_binary()?;

    if backend.requires_gptk() && !runner.is_gptk() {
        tracing::warn!(
            "backend '{}' needs a GPTK runner, but the active runner is '{}'",
            backend.label(),
            runner.label()
        );
    }

    if let Some(mb) = opts.gpu_limit_mb {
        if let Err(e) = sysenv::set_gpu_wired_limit(mb) {
            tracing::warn!(
                "could not set GPU memory limit to {} MB ({}); run manually: {}",
                mb,
                e,
                sysenv::gpu_limit_command(mb)
            );
        }
    }

    let env = build_env(bottle, backend, opts);

    let mut cmd = Command::new(&wine);
    cmd.arg(exe);
    cmd.args(&opts.args);
    for (key, value) in &env {
        cmd.env(key, value);
    }

    if let Some(dir) = &opts.working_dir {
        cmd.current_dir(dir);
    } else if let Some(parent) = exe.parent() {
        if !parent.as_os_str().is_empty() {
            cmd.current_dir(parent);
        }
    }

    if let Some(log) = &opts.log_file {
        let file = File::create(log)?;
        let clone = file.try_clone()?;
        cmd.stdout(Stdio::from(file));
        cmd.stderr(Stdio::from(clone));
    }

    let status = cmd.status()?;
    Ok(status)
}

pub fn steam_exe_path(bottle: &Bottle) -> PathBuf {
    bottle
        .drive_c()
        .join("Program Files (x86)")
        .join("Steam")
        .join("steam.exe")
}

pub fn import_folder(bottle: &Bottle, src: &Path) -> Result<PathBuf> {
    if !src.is_dir() {
        return Err(Error::Invalid(format!(
            "source is not a directory: {}",
            src.display()
        )));
    }
    let name = src
        .file_name()
        .ok_or_else(|| Error::Invalid("invalid source folder".into()))?;
    let dest = bottle.drive_c().join("Games").join(name);
    copy_dir_recursive(src, &dest)?;
    Ok(dest)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else if file_type.is_file() {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bottle::{Bottle, BottleMeta};
    use crate::runner::Runner;

    fn demo_bottle(backend: Backend) -> Bottle {
        Bottle {
            name: "demo".into(),
            root: PathBuf::from("/data/bottles/demo"),
            meta: BottleMeta {
                arch: "win64".into(),
                backend,
                sync: SyncMode::Auto,
                runner: Runner::wine(),
            },
        }
    }

    #[test]
    fn env_has_prefix_and_arch() {
        let bottle = demo_bottle(Backend::None);
        let env = build_env(&bottle, &Backend::None, &RunOptions::default());
        assert_eq!(env.get("WINEPREFIX").unwrap(), "/data/bottles/demo/prefix");
        assert_eq!(env.get("WINEARCH").unwrap(), "win64");
    }

    #[test]
    fn hud_sets_metal_hud_and_backend_sets_overrides() {
        let bottle = demo_bottle(Backend::Dxvk);
        let opts = RunOptions {
            metal_hud: true,
            ..Default::default()
        };
        let env = build_env(&bottle, &Backend::Dxvk, &opts);
        assert_eq!(env.get("MTL_HUD_ENABLED").unwrap(), "1");
        assert!(env.contains_key("WINEDLLOVERRIDES"));
    }

    #[test]
    fn extra_env_overrides_backend_defaults() {
        let bottle = demo_bottle(Backend::Dxvk);
        let mut extra = BTreeMap::new();
        extra.insert("WINEDLLOVERRIDES".into(), "custom".into());
        let opts = RunOptions {
            extra_env: extra,
            ..Default::default()
        };
        let env = build_env(&bottle, &Backend::Dxvk, &opts);
        assert_eq!(env.get("WINEDLLOVERRIDES").unwrap(), "custom");
    }

    #[test]
    fn msync_mode_sets_winemsync() {
        let bottle = demo_bottle(Backend::None);
        let opts = RunOptions {
            sync: SyncMode::Msync,
            ..Default::default()
        };
        let env = build_env(&bottle, &Backend::None, &opts);
        assert_eq!(env.get("WINEMSYNC").unwrap(), "1");
    }

    #[test]
    fn steam_path_is_standard() {
        let bottle = demo_bottle(Backend::Dxvk);
        let path = steam_exe_path(&bottle);
        assert!(path.ends_with("drive_c/Program Files (x86)/Steam/steam.exe"));
    }
}
