use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::backend::Backend;
use crate::error::{Error, Result};
use crate::paths::Paths;
use crate::perf::SyncMode;
use crate::runner::Runner;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameProfile {
    pub name: String,
    pub bottle: String,
    pub exe: PathBuf,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<Backend>,

    #[serde(default)]
    pub metal_hud: bool,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu_limit_mb: Option<u64>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync: Option<SyncMode>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_dir: Option<PathBuf>,

    #[serde(default)]
    pub args: Vec<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<Runner>,

    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
}

impl GameProfile {
    pub fn new(name: impl Into<String>, bottle: impl Into<String>, exe: PathBuf) -> Self {
        Self {
            name: name.into(),
            bottle: bottle.into(),
            exe,
            args: Vec::new(),
            working_dir: None,
            runner: None,
            backend: None,
            env: BTreeMap::new(),
            metal_hud: false,
            gpu_limit_mb: None,
            sync: None,
        }
    }
}

fn profile_path(paths: &Paths, name: &str) -> PathBuf {
    paths.profiles_dir.join(format!("{}.toml", name))
}

pub fn save(paths: &Paths, profile: &GameProfile) -> Result<()> {
    let text = toml::to_string_pretty(profile)?;
    fs::write(profile_path(paths, &profile.name), text)?;
    Ok(())
}

pub fn load(paths: &Paths, name: &str) -> Result<GameProfile> {
    let path = profile_path(paths, name);
    if !path.exists() {
        return Err(Error::ProfileNotFound(name.into()));
    }
    let text = fs::read_to_string(&path)?;
    let profile: GameProfile = toml::from_str(&text)?;
    Ok(profile)
}

pub fn list(paths: &Paths) -> Result<Vec<GameProfile>> {
    let mut out = Vec::new();
    if !paths.profiles_dir.exists() {
        return Ok(out);
    }
    for entry in fs::read_dir(&paths.profiles_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            if let Ok(profile) = load(paths, stem) {
                out.push(profile);
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

pub fn remove(paths: &Paths, name: &str) -> Result<()> {
    let path = profile_path(paths, name);
    if !path.exists() {
        return Err(Error::ProfileNotFound(name.into()));
    }
    fs::remove_file(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_toml_roundtrip() {
        let mut profile = GameProfile::new("witcher3", "rpg", PathBuf::from("/games/witcher3.exe"));
        profile.args = vec!["-skipStartScreen".into()];
        profile.runner = Some(Runner::gptk(PathBuf::from("/opt/gptk")));
        profile.backend = Some(Backend::D3dmetal);
        profile.env.insert("DXVK_HUD".into(), "fps".into());
        profile.metal_hud = true;
        profile.gpu_limit_mb = Some(20480);
        profile.sync = Some(SyncMode::Msync);

        let text = toml::to_string_pretty(&profile).unwrap();
        let parsed: GameProfile = toml::from_str(&text).unwrap();
        assert_eq!(profile, parsed);
    }

    #[test]
    fn minimal_profile_roundtrip() {
        let profile = GameProfile::new("portable", "misc", PathBuf::from("/games/game.exe"));
        let text = toml::to_string_pretty(&profile).unwrap();
        let parsed: GameProfile = toml::from_str(&text).unwrap();
        assert_eq!(profile, parsed);
        assert!(parsed.runner.is_none());
        assert!(parsed.backend.is_none());
    }
}
