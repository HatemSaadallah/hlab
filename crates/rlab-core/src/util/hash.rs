//! SHA-256 hashes, written as lowercase hex.

use std::path::Path;

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn file_sha256(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).map_err(Error::io(path))?;
    Ok(sha256_hex(&bytes))
}

/// Every file a declared output stands for, with its hash, keyed by its path relative to
/// `root`. A plan may name a folder (`presentation/assets/`) as an output: then it is every
/// file inside it, at any depth. A symlink is hashed by its target's path, not followed, so
/// an output can never pull in files from outside the project.
pub fn output_hashes(root: &Path, relative: &str) -> Result<Vec<(String, String)>> {
    let path = root.join(relative);
    let mut hashes = Vec::new();
    collect(root, &path, &mut hashes)?;
    hashes.sort();
    Ok(hashes)
}

fn collect(root: &Path, path: &Path, hashes: &mut Vec<(String, String)>) -> Result<()> {
    let metadata = std::fs::symlink_metadata(path).map_err(Error::io(path))?;
    let key = path
        .strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned();
    if metadata.is_symlink() {
        let target = std::fs::read_link(path).map_err(Error::io(path))?;
        hashes.push((key, sha256_hex(target.to_string_lossy().as_bytes())));
    } else if metadata.is_dir() {
        for entry in std::fs::read_dir(path).map_err(Error::io(path))? {
            let entry = entry.map_err(Error::io(path))?;
            collect(root, &entry.path(), hashes)?;
        }
    } else {
        hashes.push((key, file_sha256(path)?));
    }
    Ok(())
}

/// A short revision id for content the researcher reviews (16 hex characters).
pub fn revision(bytes: &[u8]) -> String {
    sha256_hex(bytes)[..16].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_the_known_digest() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn a_folder_output_is_every_file_inside_it() {
        let dir = tempfile::tempdir().unwrap();
        let assets = dir.path().join("presentation/assets");
        std::fs::create_dir_all(assets.join("figs")).unwrap();
        std::fs::write(assets.join("schematic.svg"), b"<svg/>").unwrap();
        std::fs::write(assets.join("figs/fig6a.png"), b"png").unwrap();
        let hashes = output_hashes(dir.path(), "presentation/assets/").unwrap();
        let keys: Vec<&str> = hashes.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "presentation/assets/figs/fig6a.png",
                "presentation/assets/schematic.svg"
            ]
        );
        assert_eq!(hashes[1].1, sha256_hex(b"<svg/>"));
    }

    #[test]
    fn a_file_output_is_just_that_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("notes.md"), b"abc").unwrap();
        let hashes = output_hashes(dir.path(), "notes.md").unwrap();
        assert_eq!(hashes, [("notes.md".to_string(), sha256_hex(b"abc"))]);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_in_an_output_folder_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let assets = dir.path().join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        std::os::unix::fs::symlink("/etc/passwd", assets.join("leak")).unwrap();
        let hashes = output_hashes(dir.path(), "assets").unwrap();
        assert_eq!(
            hashes,
            [("assets/leak".to_string(), sha256_hex(b"/etc/passwd"))]
        );
    }
}
