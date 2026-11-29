//! Where Assay looks for new versions. The release workflow publishes `latest.json` with
//! every tagged release; GitHub serves the newest one at `…/releases/latest/download/`.
//! The repository is private for now, so a check fails until releases are public or move
//! (docs/decision-log.md, "Automatic updates"): change the one address below.

macro_rules! releases {
    () => {
        "https://github.com/HatemSaadallah/rlab/releases"
    };
}

/// The update manifest (Tauri's static updater format).
pub const MANIFEST_URL: &str = concat!(releases!(), "/latest/download/latest.json");

/// The page with every download, for installs Assay cannot update itself.
pub const RELEASE_PAGE_URL: &str = concat!(releases!(), "/latest");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifest_and_the_download_page_share_one_address() {
        let base = MANIFEST_URL.trim_end_matches("/latest/download/latest.json");
        assert_eq!(RELEASE_PAGE_URL, format!("{base}/latest"));
        assert!(MANIFEST_URL.starts_with("https://"));
    }
}
