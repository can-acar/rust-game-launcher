use std::path::Path;

use crate::error::Result;

pub(crate) fn write_string_atomic(path: &Path, contents: &str) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_roundtrips_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join("wgh_fsutil_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let path = dir.join("data.toml");
        write_string_atomic(&path, "hello = 1").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello = 1");

        let mut tmp = path.clone().into_os_string();
        tmp.push(".tmp");
        assert!(!Path::new(&tmp).exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
