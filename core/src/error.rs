use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),

    #[error("toml serialize error: {0}")]
    TomlSer(#[from] toml::ser::Error),

    #[error("toml parse error: {0}")]
    TomlDe(#[from] toml::de::Error),

    #[error("bottle not found: {0}")]
    BottleNotFound(String),

    #[error("bottle already exists: {0}")]
    BottleExists(String),

    #[error("profile not found: {0}")]
    ProfileNotFound(String),

    #[error("executable not found: {0:?}")]
    ExeNotFound(PathBuf),

    #[error("runner '{runner}' is not available (looked at: {path})")]
    RunnerUnavailable { runner: String, path: String },

    #[error("unsupported platform: this tool targets macOS Apple Silicon")]
    UnsupportedPlatform,

    #[error("command failed (code {code:?}): {context}")]
    CommandFailed { code: Option<i32>, context: String },

    #[error("network error: {0}")]
    Network(String),

    #[error("checksum mismatch: expected {expected}, got {actual}")]
    ChecksumMismatch { expected: String, actual: String },

    #[error("recipe not found: {0}")]
    RecipeNotFound(String),

    #[error("invalid value: {0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;
