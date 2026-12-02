//! `latest.json`, the update manifest the release workflow publishes (Tauri's static
//! updater format): the version, its notes and date, and one download with its
//! signature per platform key (`linux-x86_64-appimage`, `linux-x86_64-deb`, …).

use std::collections::BTreeMap;

use serde::Deserialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub pub_date: Option<String>,
    pub platforms: BTreeMap<String, Download>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Download {
    pub url: String,
    /// Base64 of the minisign signature file (`tauri signer sign` writes it so).
    pub signature: String,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let manifest: Manifest = serde_json::from_str(text)
            .map_err(|err| format!("The update information could not be read: {err}."))?;
        super::version::parse(&manifest.version)?;
        Ok(manifest)
    }

    /// The download for one platform key, if this release has one.
    pub fn download(&self, key: &str) -> Option<&Download> {
        self.platforms.get(key)
    }

    /// When the release was published, as Unix seconds.
    pub fn published_at(&self) -> Option<f64> {
        let date = OffsetDateTime::parse(self.pub_date.as_deref()?, &Rfc3339).ok()?;
        Some(date.unix_timestamp() as f64)
    }

    /// The release notes, without blank space around them; `None` when there are none.
    pub fn notes(&self) -> Option<String> {
        let notes = self.notes.as_deref()?.trim();
        (!notes.is_empty()).then(|| notes.to_string())
    }
}

impl Download {
    /// The file name at the end of the download address.
    pub fn file_name(&self) -> Result<String, String> {
        let without_query = self.url.split(['?', '#']).next().unwrap_or_default();
        let name = without_query.rsplit('/').next().unwrap_or_default();
        let safe = !name.is_empty() && name != "." && name != ".." && !name.contains('\\');
        if safe {
            Ok(name.to_string())
        } else {
            Err(format!(
                "The update's download address has no file name: {}",
                self.url
            ))
        }
    }
}

#[cfg(test)]
pub mod fixture {
    /// A manifest like the release workflow writes, for `version`.
    pub fn manifest_json(version: &str) -> String {
        let base = format!("https://example.test/releases/download/v{version}");
        serde_json::json!({
            "version": version,
            "notes": "## What's changed\n\n- Faster board\n",
            "pub_date": "2026-11-28T10:00:00Z",
            "platforms": {
                "linux-x86_64-appimage": { "url": format!("{base}/hlab-{version}-linux-x86_64.AppImage"), "signature": "c2ln" },
                "linux-x86_64-tarball": { "url": format!("{base}/hlab-{version}-linux-x86_64.tar.gz"), "signature": "c2ln" },
                "linux-x86_64-deb": { "url": format!("{base}/hlab_{version}_amd64.deb"), "signature": "c2ln" },
                "linux-x86_64-arch": { "url": format!("{base}/hlab-{version}-1-x86_64.pkg.tar.zst"), "signature": "c2ln" },
                "darwin-aarch64-app": { "url": format!("{base}/hlab-{version}-macos-aarch64.app.tar.gz"), "signature": "c2ln" },
                "darwin-x86_64-app": { "url": format!("{base}/hlab-{version}-macos-x86_64.app.tar.gz"), "signature": "c2ln" },
                "windows-x86_64-nsis": { "url": format!("{base}/hlab-{version}-windows-x86_64-setup.exe"), "signature": "c2ln" }
            }
        })
        .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_manifest_gives_its_version_notes_date_and_downloads() {
        let manifest = Manifest::parse(&fixture::manifest_json("0.4.0")).unwrap();
        assert_eq!(manifest.version, "0.4.0");
        assert_eq!(
            manifest.notes().unwrap(),
            "## What's changed\n\n- Faster board"
        );
        assert_eq!(manifest.published_at(), Some(1_795_860_000.0));
        let deb = manifest.download("linux-x86_64-deb").unwrap();
        assert_eq!(deb.file_name().unwrap(), "hlab_0.4.0_amd64.deb");
        assert!(manifest.download("linux-x86_64-rpm").is_none());
    }

    #[test]
    fn a_manifest_without_notes_or_date_still_reads() {
        let text = r#"{"version":"v0.4.0","platforms":{}}"#;
        let manifest = Manifest::parse(text).unwrap();
        assert_eq!(manifest.notes(), None);
        assert_eq!(manifest.published_at(), None);
    }

    #[test]
    fn a_broken_manifest_or_version_is_an_error() {
        assert!(Manifest::parse("<html>Not Found</html>").is_err());
        let error = Manifest::parse(r#"{"version":"soon","platforms":{}}"#).unwrap_err();
        assert!(error.contains("“soon”"), "{error}");
    }

    #[test]
    fn a_download_address_must_end_in_a_file_name() {
        let named = Download {
            url: "https://x.test/a/hlab.tar.gz?raw=1".into(),
            signature: String::new(),
        };
        assert_eq!(named.file_name().unwrap(), "hlab.tar.gz");
        for url in [
            "https://x.test/a/",
            "https://x.test/..",
            "https://x.test/a\\b",
        ] {
            let download = Download {
                url: url.into(),
                signature: String::new(),
            };
            assert!(download.file_name().is_err(), "{url}");
        }
    }
}
