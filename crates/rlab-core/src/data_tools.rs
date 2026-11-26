//! Data checks: file hashes for data cards, and exact-duplicate overlap between splits.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

fn line_hashes(path: &Path) -> Result<HashSet<[u8; 32]>> {
    let text = std::fs::read_to_string(path).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| Sha256::digest(line.as_bytes()).into())
        .collect())
}

/// Number of distinct non-empty lines (rows) in each file.
pub fn row_counts(paths: &[PathBuf]) -> Result<Vec<(PathBuf, usize)>> {
    paths
        .iter()
        .map(|path| Ok((path.clone(), line_hashes(path)?.len())))
        .collect()
}

/// Rows shared between every pair of splits. A CSV header is one shared row, so it is
/// reported too; anything beyond it is leakage.
pub fn split_overlap(paths: &[PathBuf]) -> Result<Vec<(PathBuf, PathBuf, usize)>> {
    let hashes: HashMap<&PathBuf, HashSet<[u8; 32]>> = paths
        .iter()
        .map(|path| Ok((path, line_hashes(path)?)))
        .collect::<Result<_>>()?;
    let mut overlaps = Vec::new();
    for (index, first) in paths.iter().enumerate() {
        for second in &paths[index + 1..] {
            let shared = hashes[first].intersection(&hashes[second]).count();
            overlaps.push((first.clone(), second.clone(), shared));
        }
    }
    Ok(overlaps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_rows_between_splits_are_counted() {
        let dir = tempfile::tempdir().unwrap();
        let train = dir.path().join("train.csv");
        let test = dir.path().join("test.csv");
        std::fs::write(&train, "x,y\n1,a\n2,b\n3,c\n").unwrap();
        std::fs::write(&test, "x,y\n3,c\n4,d\n").unwrap();
        let overlaps = split_overlap(&[train, test]).unwrap();
        assert_eq!(overlaps[0].2, 2);
    }
}
