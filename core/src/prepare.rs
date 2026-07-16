use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

use crate::bottle::Bottle;
use crate::error::{Error, Result};
use crate::runner::Runner;

pub const DXVK_DLLS: &[&str] = &["d3d11.dll", "dxgi.dll", "d3d10core.dll", "d3d9.dll"];
pub const DXMT_DLLS: &[&str] = &["d3d11.dll", "dxgi.dll"];

pub fn system32_dir(bottle: &Bottle) -> PathBuf {
    bottle.drive_c().join("windows").join("system32")
}

pub fn init_prefix(bottle: &Bottle, runner: &Runner) -> Result<ExitStatus> {
    let wine = runner.resolve_binary()?;
    let status = Command::new(&wine)
        .args(["wineboot", "--init"])
        .env("WINEPREFIX", bottle.prefix())
        .env("WINEARCH", &bottle.meta.arch)
        .env("WINEDLLOVERRIDES", "mscoree,mshtml=")
        .status()?;
    if !status.success() {
        return Err(Error::CommandFailed {
            code: status.code(),
            context: "wineboot --init".to_string(),
        });
    }
    Ok(status)
}

pub fn install_dlls_from(bottle: &Bottle, src_dir: &Path, dlls: &[&str]) -> Result<Vec<String>> {
    if !src_dir.is_dir() {
        return Err(Error::Invalid(format!(
            "source is not a directory: {}",
            src_dir.display()
        )));
    }
    let dest = system32_dir(bottle);
    fs::create_dir_all(&dest)?;

    let mut copied = Vec::new();
    for dll in dlls {
        let from = src_dir.join(dll);
        if from.exists() {
            fs::copy(&from, dest.join(dll))?;
            copied.push((*dll).to_string());
        }
    }

    if copied.is_empty() {
        return Err(Error::Invalid(format!(
            "no expected DLLs found in {}",
            src_dir.display()
        )));
    }
    Ok(copied)
}

pub fn install_dxvk_from(bottle: &Bottle, src_dir: &Path) -> Result<Vec<String>> {
    install_dlls_from(bottle, src_dir, DXVK_DLLS)
}

pub fn install_dxmt_from(bottle: &Bottle, src_dir: &Path) -> Result<Vec<String>> {
    install_dlls_from(bottle, src_dir, DXMT_DLLS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Backend;
    use crate::bottle::BottleMeta;

    fn demo(root: PathBuf) -> Bottle {
        Bottle {
            name: "t".into(),
            root,
            meta: BottleMeta {
                arch: "win64".into(),
                backend: Backend::Dxvk,
                sync: crate::perf::SyncMode::Auto,
                runner: Runner::wine(),
            },
        }
    }

    #[test]
    fn system32_path_is_standard() {
        let bottle = demo(PathBuf::from("/data/bottles/t"));
        assert!(system32_dir(&bottle).ends_with("drive_c/windows/system32"));
    }

    #[test]
    fn install_dlls_copies_present_only() {
        let base = std::env::temp_dir().join("wgh_prepare_test");
        let _ = fs::remove_dir_all(&base);
        let src = base.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("dxgi.dll"), b"stub").unwrap();

        let bottle = demo(base.join("bottle"));
        let copied = install_dlls_from(&bottle, &src, &["dxgi.dll", "d3d11.dll"]).unwrap();

        assert_eq!(copied, vec!["dxgi.dll".to_string()]);
        assert!(system32_dir(&bottle).join("dxgi.dll").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn install_dlls_errors_when_none_found() {
        let base = std::env::temp_dir().join("wgh_prepare_empty");
        let _ = fs::remove_dir_all(&base);
        let src = base.join("src");
        fs::create_dir_all(&src).unwrap();

        let bottle = demo(base.join("bottle"));
        let result = install_dlls_from(&bottle, &src, &["dxgi.dll"]);

        assert!(result.is_err());
        let _ = fs::remove_dir_all(&base);
    }
}
