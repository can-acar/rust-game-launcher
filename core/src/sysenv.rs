use std::path::Path;
use std::process::Command;

use crate::error::{Error, Result};

pub fn is_apple_silicon() -> bool {
    cfg!(target_os = "macos") && std::env::consts::ARCH == "aarch64"
}

pub fn macos_version() -> Option<String> {
    let output = Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn rosetta_installed() -> bool {
    Path::new("/Library/Apple/usr/libexec/oah/libRosettaRuntime").exists()
        || Path::new("/Library/Apple/usr/libexec/oah").exists()
}

pub fn current_gpu_wired_limit_mb() -> Option<u64> {
    let output = Command::new("sysctl")
        .args(["-n", "iogpu.wired_limit_mb"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let value: u64 = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .ok()?;
    if value == 0 {
        return None;
    }
    Some(value)
}

pub fn gpu_limit_command(mb: u64) -> String {
    format!("sudo sysctl iogpu.wired_limit_mb={}", mb)
}

pub fn set_gpu_wired_limit(mb: u64) -> Result<()> {
    let status = Command::new("sudo")
        .args(["sysctl", &format!("iogpu.wired_limit_mb={}", mb)])
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::CommandFailed {
            code: status.code(),
            context: format!("sysctl iogpu.wired_limit_mb={}", mb),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_limit_command_format() {
        assert_eq!(
            gpu_limit_command(20480),
            "sudo sysctl iogpu.wired_limit_mb=20480"
        );
    }
}
