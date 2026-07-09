use std::fs;
use std::path::PathBuf;

use directories::ProjectDirs;

use crate::error::{Error, Result};

#[derive(Debug, Clone)]
pub struct Paths {
    pub data_dir: PathBuf,
    pub bottles_dir: PathBuf,
    pub profiles_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub recipes_dir: PathBuf,
}

impl Paths {
    pub fn resolve() -> Result<Self> {
        let pd = ProjectDirs::from("com", "WindowsGameHelper", "wgh")
            .ok_or_else(|| Error::Invalid("could not determine application directories".into()))?;
        let data_dir = pd.data_dir().to_path_buf();
        Ok(Self {
            bottles_dir: data_dir.join("bottles"),
            profiles_dir: data_dir.join("profiles"),
            logs_dir: data_dir.join("logs"),
            recipes_dir: data_dir.join("recipes"),
            data_dir,
        })
    }

    pub fn with_root(root: PathBuf) -> Self {
        Self {
            bottles_dir: root.join("bottles"),
            profiles_dir: root.join("profiles"),
            logs_dir: root.join("logs"),
            recipes_dir: root.join("recipes"),
            data_dir: root,
        }
    }

    pub fn ensure(&self) -> Result<()> {
        fs::create_dir_all(&self.bottles_dir)?;
        fs::create_dir_all(&self.profiles_dir)?;
        fs::create_dir_all(&self.logs_dir)?;
        fs::create_dir_all(&self.recipes_dir)?;
        Ok(())
    }
}
