//! Comparing the running version with the one a release offers.

use semver::Version;

/// A version as releases write it: `0.4.0`, `v0.4.0` or `0.5.0-beta.1`.
pub fn parse(text: &str) -> Result<Version, String> {
    let trimmed = text.trim();
    let bare = trimmed.strip_prefix('v').unwrap_or(trimmed);
    Version::parse(bare)
        .map_err(|_| format!("“{trimmed}” is not a version number Assay understands."))
}

/// Whether `offered` is newer than `current`. A pre-release counts as older than its
/// release (`0.5.0-beta.1` < `0.5.0`), as semantic versioning orders them.
pub fn is_newer(current: &str, offered: &str) -> Result<bool, String> {
    let current = parse(current)?;
    let offered = parse(offered)?;
    Ok(offered > current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_higher_version_is_newer_and_numbers_compare_as_numbers() {
        assert!(is_newer("0.3.0", "0.3.1").unwrap());
        assert!(is_newer("0.3.0", "0.4.0").unwrap());
        assert!(is_newer("0.9.0", "0.10.0").unwrap());
        assert!(is_newer("0.3.0", "v1.0.0").unwrap());
    }

    #[test]
    fn the_same_or_an_older_version_is_not_an_update() {
        assert!(!is_newer("0.3.0", "0.3.0").unwrap());
        assert!(!is_newer("0.3.0", "v0.3.0").unwrap());
        assert!(!is_newer("0.4.0", "0.3.9").unwrap());
    }

    #[test]
    fn pre_releases_sort_before_their_release() {
        assert!(is_newer("0.5.0-beta.1", "0.5.0").unwrap());
        assert!(!is_newer("0.5.0", "0.5.0-beta.2").unwrap());
        assert!(is_newer("0.4.0", "0.5.0-beta.1").unwrap());
    }

    #[test]
    fn a_damaged_version_is_an_error_in_plain_words() {
        let error = is_newer("0.3.0", "latest").unwrap_err();
        assert!(error.contains("“latest”"), "{error}");
        assert!(is_newer("0.3", "0.4.0").is_err());
    }
}
