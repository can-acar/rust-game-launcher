use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::process::{Command, ExitStatus};
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use wgh_core::bottle::Bottle;
use wgh_core::error::{Error, Result};
use wgh_core::prepare;

#[derive(Deserialize)]
struct GhRelease {
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

pub fn brew_available() -> bool {
    which::which("brew").is_ok()
}

pub fn install_wine_brew(cask: &str) -> Result<ExitStatus> {
    if !brew_available() {
        return Err(Error::Invalid(
            "Homebrew not found; install it from https://brew.sh".into(),
        ));
    }
    let status = Command::new("brew")
        .args(["install", "--cask", cask])
        .status()?;
    Ok(status)
}

pub fn install_dxvk(bottle: &Bottle) -> Result<Vec<String>> {
    install_dxvk_opts(bottle, None, None)
}

pub fn install_dxvk_opts(
    bottle: &Bottle,
    tag: Option<&str>,
    sha256: Option<&str>,
) -> Result<Vec<String>> {
    install_dll_pack(
        bottle,
        "Gcenx/DXVK-macOS",
        prepare::DXVK_DLLS,
        tag,
        sha256,
        |name| name.ends_with(".tar.gz") && !name.to_ascii_lowercase().contains("builtin"),
    )
}

pub fn install_dxmt(bottle: &Bottle) -> Result<Vec<String>> {
    install_dxmt_opts(bottle, None, None)
}

pub fn install_dxmt_opts(
    bottle: &Bottle,
    tag: Option<&str>,
    sha256: Option<&str>,
) -> Result<Vec<String>> {
    install_dll_pack(
        bottle,
        "3Shain/DXMT",
        prepare::DXMT_DLLS,
        tag,
        sha256,
        |name| name.ends_with(".tar.gz"),
    )
}

fn install_dll_pack(
    bottle: &Bottle,
    repo: &str,
    wanted: &[&str],
    tag: Option<&str>,
    sha256: Option<&str>,
    predicate: impl Fn(&str) -> bool,
) -> Result<Vec<String>> {
    let (name, url) = resolve_asset(repo, tag, predicate)?;
    let tmp = std::env::temp_dir().join(&name);
    download(&url, &tmp, sha256)?;
    let dest = prepare::system32_dir(bottle);
    let result = extract_dlls_from_tar_gz(&tmp, &dest, wanted);
    let _ = fs::remove_file(&tmp);
    result
}

fn http_client() -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .user_agent("wgh-setup")
        .https_only(true)
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(300))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|e| Error::Network(e.to_string()))
}

fn resolve_asset(
    repo: &str,
    tag: Option<&str>,
    predicate: impl Fn(&str) -> bool,
) -> Result<(String, String)> {
    let url = match tag {
        Some(tag) => format!(
            "https://api.github.com/repos/{}/releases/tags/{}",
            repo, tag
        ),
        None => format!("https://api.github.com/repos/{}/releases/latest", repo),
    };
    let client = http_client()?;
    let text = client
        .get(&url)
        .send()
        .and_then(|response| response.error_for_status())
        .and_then(|response| response.text())
        .map_err(|e| Error::Network(e.to_string()))?;
    let release: GhRelease =
        serde_json::from_str(&text).map_err(|e| Error::Invalid(format!("github json: {}", e)))?;
    release
        .assets
        .into_iter()
        .find(|asset| predicate(&asset.name))
        .map(|asset| (asset.name, asset.browser_download_url))
        .ok_or_else(|| Error::Invalid(format!("no matching .tar.gz asset in release of {}", repo)))
}

fn download(url: &str, dest: &Path, expected_sha256: Option<&str>) -> Result<()> {
    let client = http_client()?;
    let bytes = client
        .get(url)
        .send()
        .and_then(|response| response.error_for_status())
        .and_then(|response| response.bytes())
        .map_err(|e| Error::Network(e.to_string()))?;
    verify_sha256(&bytes, expected_sha256)?;
    if expected_sha256.is_none() {
        tracing::warn!(
            "downloaded {} without checksum verification; pass a sha256 to verify integrity",
            url
        );
    }
    let mut file = File::create(dest)?;
    file.write_all(&bytes)?;
    Ok(())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest.iter() {
        let _ = write!(out, "{:02x}", byte);
    }
    out
}

fn verify_sha256(bytes: &[u8], expected: Option<&str>) -> Result<()> {
    if let Some(expected) = expected {
        let actual = sha256_hex(bytes);
        if !actual.eq_ignore_ascii_case(expected.trim()) {
            return Err(Error::ChecksumMismatch {
                expected: expected.trim().to_string(),
                actual,
            });
        }
    }
    Ok(())
}

fn extract_dlls_from_tar_gz(
    archive: &Path,
    dest_dir: &Path,
    wanted: &[&str],
) -> Result<Vec<String>> {
    let file = File::open(archive)?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut tar = tar::Archive::new(decoder);

    let mut best: BTreeMap<String, (bool, Vec<u8>)> = BTreeMap::new();
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let file_name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        if !wanted.iter().any(|w| w.eq_ignore_ascii_case(&file_name)) {
            continue;
        }
        let is_x64 = path.components().any(|component| {
            component
                .as_os_str()
                .to_str()
                .is_some_and(|s| s.eq_ignore_ascii_case("x64"))
        });
        let key = file_name.to_ascii_lowercase();
        let replace = match best.get(&key) {
            None => true,
            Some((existing_is_x64, _)) => is_x64 && !existing_is_x64,
        };
        if replace {
            let mut buf = Vec::new();
            std::io::copy(&mut entry, &mut buf)?;
            best.insert(key, (is_x64, buf));
        }
    }

    if best.is_empty() {
        return Err(Error::Invalid(format!(
            "no expected DLLs found in archive {}",
            archive.display()
        )));
    }

    fs::create_dir_all(dest_dir)?;
    let mut copied = Vec::new();
    for (name, (_, bytes)) in &best {
        fs::write(dest_dir.join(name), bytes)?;
        copied.push(name.clone());
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn append<W: Write>(builder: &mut tar::Builder<W>, path: &str, data: &[u8]) {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, path, data).unwrap();
    }

    #[test]
    fn extract_prefers_x64_dll() {
        let base = std::env::temp_dir().join("wgh_setup_test");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        let archive = base.join("pack.tar.gz");
        {
            let file = File::create(&archive).unwrap();
            let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
            let mut builder = tar::Builder::new(encoder);
            append(&mut builder, "x32/d3d11.dll", b"32bit");
            append(&mut builder, "x64/d3d11.dll", b"64bit");
            let encoder = builder.into_inner().unwrap();
            encoder.finish().unwrap();
        }

        let dest = base.join("system32");
        let copied = extract_dlls_from_tar_gz(&archive, &dest, &["d3d11.dll"]).unwrap();

        assert_eq!(copied, vec!["d3d11.dll".to_string()]);
        let content = fs::read(dest.join("d3d11.dll")).unwrap();
        assert_eq!(content, b"64bit");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn extract_errors_when_archive_has_no_match() {
        let base = std::env::temp_dir().join("wgh_setup_nomatch");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        let archive = base.join("pack.tar.gz");
        {
            let file = File::create(&archive).unwrap();
            let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
            let mut builder = tar::Builder::new(encoder);
            append(&mut builder, "x64/readme.txt", b"hello");
            let encoder = builder.into_inner().unwrap();
            encoder.finish().unwrap();
        }

        let dest = base.join("system32");
        let result = extract_dlls_from_tar_gz(&archive, &dest, &["d3d11.dll"]);
        assert!(result.is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn verify_sha256_accepts_case_insensitive_match() {
        let expected = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
        assert!(verify_sha256(b"abc", Some(expected)).is_ok());
    }

    #[test]
    fn verify_sha256_rejects_mismatch() {
        let err = verify_sha256(b"abc", Some("deadbeef")).unwrap_err();
        assert!(matches!(err, Error::ChecksumMismatch { .. }));
    }

    #[test]
    fn verify_sha256_skips_when_absent() {
        assert!(verify_sha256(b"abc", None).is_ok());
    }
}
