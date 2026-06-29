use crate::runner::Runner;
use crate::sysenv;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub label: String,
    pub status: CheckStatus,
    pub detail: String,
}

impl Diagnostic {
    fn new(label: &str, status: CheckStatus, detail: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            status,
            detail: detail.into(),
        }
    }
}

pub fn run_doctor() -> Vec<Diagnostic> {
    let mut checks = Vec::new();

    if sysenv::is_apple_silicon() {
        checks.push(Diagnostic::new(
            "Apple Silicon",
            CheckStatus::Ok,
            format!("arch = {}", std::env::consts::ARCH),
        ));
    } else {
        checks.push(Diagnostic::new(
            "Apple Silicon",
            CheckStatus::Fail,
            "this tool targets macOS Apple Silicon",
        ));
    }

    match sysenv::macos_version() {
        Some(version) => checks.push(Diagnostic::new("macOS", CheckStatus::Ok, version)),
        None => checks.push(Diagnostic::new(
            "macOS",
            CheckStatus::Warn,
            "could not read sw_vers",
        )),
    }

    if sysenv::rosetta_installed() {
        checks.push(Diagnostic::new("Rosetta 2", CheckStatus::Ok, "installed"));
    } else {
        checks.push(Diagnostic::new(
            "Rosetta 2",
            CheckStatus::Warn,
            "missing — install: softwareupdate --install-rosetta --agree-to-license",
        ));
    }

    match Runner::wine().resolve_binary() {
        Ok(path) => checks.push(Diagnostic::new(
            "Wine runner",
            CheckStatus::Ok,
            path.display().to_string(),
        )),
        Err(_) => checks.push(Diagnostic::new(
            "Wine runner",
            CheckStatus::Warn,
            "not found on PATH — install via Homebrew or a Gcenx build",
        )),
    }

    match sysenv::current_gpu_wired_limit_mb() {
        Some(mb) => checks.push(Diagnostic::new(
            "GPU memory limit",
            CheckStatus::Ok,
            format!("{} MB", mb),
        )),
        None => checks.push(Diagnostic::new(
            "GPU memory limit",
            CheckStatus::Warn,
            "system default (~75% of unified memory)",
        )),
    }

    checks
}
