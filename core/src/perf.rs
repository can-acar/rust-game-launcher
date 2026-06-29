use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SyncMode {
    #[default]
    Auto,
    Msync,
    Server,
}

impl SyncMode {
    pub fn label(&self) -> &'static str {
        match self {
            SyncMode::Auto => "auto",
            SyncMode::Msync => "msync",
            SyncMode::Server => "server",
        }
    }

    pub fn env_vars(&self) -> Vec<(String, String)> {
        match self {
            SyncMode::Auto => vec![],
            SyncMode::Msync => vec![("WINEMSYNC".into(), "1".into())],
            SyncMode::Server => vec![("WINEMSYNC".into(), "0".into())],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn msync_sets_env() {
        assert_eq!(
            SyncMode::Msync.env_vars(),
            vec![("WINEMSYNC".to_string(), "1".to_string())]
        );
    }

    #[test]
    fn auto_sets_nothing() {
        assert!(SyncMode::Auto.env_vars().is_empty());
    }
}
