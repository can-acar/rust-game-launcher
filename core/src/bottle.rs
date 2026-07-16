use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::backend::Backend;
use crate::error::{Error, Result};
use crate::paths::Paths;
use crate::perf::SyncMode;
use crate::runner::Runner;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BottleMeta {
    pub arch: String,
    pub backend: Backend,
    #[serde(default)]
    pub sync: SyncMode,
    pub runner: Runner,
}

#[derive(Debug, Clone)]
pub struct Bottle {
    pub name: String,
    pub root: PathBuf,
    pub meta: BottleMeta,
}

impl Bottle {
    pub fn prefix(&self) -> PathBuf {
        self.root.join("prefix")
    }

    pub fn drive_c(&self) -> PathBuf {
        self.prefix().join("drive_c")
    }

    fn meta_path(root: &Path) -> PathBuf {
        root.join("bottle.toml")
    }

    fn save_meta(&self) -> Result<()> {
        let text = toml::to_string_pretty(&self.meta)?;
        crate::fsutil::write_string_atomic(&Self::meta_path(&self.root), &text)?;
        Ok(())
    }
}

pub fn validate_name(name: &str) -> Result<()> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err(Error::Invalid(format!("invalid name: '{}'", name)));
    }
    Ok(())
}

pub fn create(
    paths: &Paths,
    name: &str,
    runner: Runner,
    backend: Backend,
    sync: SyncMode,
) -> Result<Bottle> {
    validate_name(name)?;
    let root = paths.bottles_dir.join(name);
    if root.exists() {
        return Err(Error::BottleExists(name.into()));
    }
    fs::create_dir_all(root.join("prefix"))?;
    let bottle = Bottle {
        name: name.into(),
        root,
        meta: BottleMeta {
            arch: "win64".into(),
            backend,
            sync,
            runner,
        },
    };
    bottle.save_meta()?;
    Ok(bottle)
}

pub fn load(paths: &Paths, name: &str) -> Result<Bottle> {
    validate_name(name)?;
    let root = paths.bottles_dir.join(name);
    let meta_path = Bottle::meta_path(&root);
    if !meta_path.exists() {
        return Err(Error::BottleNotFound(name.into()));
    }
    let text = fs::read_to_string(&meta_path)?;
    let meta: BottleMeta = toml::from_str(&text)?;
    Ok(Bottle {
        name: name.into(),
        root,
        meta,
    })
}

pub fn list(paths: &Paths) -> Result<Vec<Bottle>> {
    let mut out = Vec::new();
    if !paths.bottles_dir.exists() {
        return Ok(out);
    }
    for entry in fs::read_dir(&paths.bottles_dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if let Ok(bottle) = load(paths, &name) {
            out.push(bottle);
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

pub fn remove(paths: &Paths, name: &str) -> Result<()> {
    validate_name(name)?;
    let root = paths.bottles_dir.join(name);
    if !root.exists() {
        return Err(Error::BottleNotFound(name.into()));
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_layout_is_stable() {
        let bottle = Bottle {
            name: "demo".into(),
            root: PathBuf::from("/data/bottles/demo"),
            meta: BottleMeta {
                arch: "win64".into(),
                runner: Runner::wine(),
                backend: Backend::Dxvk,
                sync: SyncMode::Auto,
            },
        };
        assert_eq!(bottle.prefix(), PathBuf::from("/data/bottles/demo/prefix"));
        assert_eq!(
            bottle.drive_c(),
            PathBuf::from("/data/bottles/demo/prefix/drive_c")
        );
    }

    #[test]
    fn rejects_unsafe_names() {
        assert!(validate_name("").is_err());
        assert!(validate_name("../escape").is_err());
        assert!(validate_name("a/b").is_err());
        assert!(validate_name("ok-name_1").is_ok());
    }
}
