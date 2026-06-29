use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Backend {
    None,
    Dxvk,
    Dxmt,
    D3dmetal,
}

impl Backend {
    pub fn label(&self) -> &'static str {
        match self {
            Backend::None => "none",
            Backend::Dxvk => "dxvk",
            Backend::Dxmt => "dxmt",
            Backend::D3dmetal => "d3dmetal",
        }
    }

    pub fn requires_gptk(&self) -> bool {
        matches!(self, Backend::D3dmetal)
    }

    pub fn env_vars(&self) -> Vec<(String, String)> {
        match self {
            Backend::None => vec![],
            Backend::Dxvk => vec![("WINEDLLOVERRIDES".into(), "d3d11,d3d10core,dxgi=n,b".into())],
            Backend::Dxmt => vec![("WINEDLLOVERRIDES".into(), "d3d11,dxgi=n,b".into())],
            Backend::D3dmetal => vec![("WINEDLLOVERRIDES".into(), "d3d12,d3d11,dxgi=n,b".into())],
        }
    }
}
