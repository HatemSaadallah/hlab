//! Where an update stands: checked, found, downloading, downloaded, installed. The
//! background task (`service.rs`) moves it along; the screens read it as a
//! [`super::view::UpdateView`].

use std::path::PathBuf;

use super::manifest::{Download, Manifest};

#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// Not checked since Assay started.
    Idle,
    Checking,
    UpToDate,
    /// A newer version exists and is not downloaded.
    Available,
    Downloading {
        received: u64,
        total: Option<u64>,
    },
    /// Downloaded and its signature checked.
    Ready {
        file: PathBuf,
    },
    Installing,
    /// Installed; the new version runs after a restart.
    Installed,
    /// Assay could not run the package install; the researcher runs `command` instead.
    Manual {
        file: PathBuf,
        command: String,
        reason: String,
    },
    /// The last check, download or install failed.
    Failed {
        message: String,
    },
}

/// The newer release a check found.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: Option<String>,
    pub published_at: Option<f64>,
    /// The manifest as served, for Tauri's updater to download from.
    pub manifest_json: String,
    /// This install's download; `None` when there is none for it.
    pub download: Option<Download>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub phase: Phase,
    pub release: Option<Release>,
    pub checked_at: Option<f64>,
    /// The version Assay was updated to since it last ran, until the researcher dismisses it.
    pub just_updated: Option<String>,
}

impl State {
    pub fn new(just_updated: Option<String>) -> State {
        State {
            phase: Phase::Idle,
            release: None,
            checked_at: None,
            just_updated,
        }
    }

    /// Whether a check may start now. Not while one runs or an update is on its way, and
    /// not once an update is downloaded or installed: the next check comes after restart.
    pub fn can_check(&self) -> bool {
        matches!(
            self.phase,
            Phase::Idle | Phase::UpToDate | Phase::Available | Phase::Failed { .. }
        )
    }

    /// Start a check if one may start; returns whether it did.
    pub fn begin_check(&mut self) -> bool {
        let starts = self.can_check();
        if starts {
            self.phase = Phase::Checking;
        }
        starts
    }

    /// The answer of a check: the manifest text, or why it could not be fetched.
    pub fn checked(
        &mut self,
        fetched: Result<String, String>,
        current: &str,
        key: Option<&str>,
        now: f64,
    ) {
        self.checked_at = Some(now);
        let found = fetched.and_then(|text| newer_release(&text, current, key));
        match found {
            Ok(None) => {
                self.release = None;
                self.phase = Phase::UpToDate;
            }
            Ok(Some(release)) => {
                self.release = Some(release);
                self.phase = Phase::Available;
            }
            Err(message) => self.phase = Phase::Failed { message },
        }
    }

    pub fn downloading(&mut self, received: u64, total: Option<u64>) {
        self.phase = Phase::Downloading { received, total };
    }

    pub fn downloaded(&mut self, file: PathBuf) {
        self.phase = Phase::Ready { file };
    }

    pub fn failed(&mut self, message: String) {
        self.phase = Phase::Failed { message };
    }

    /// The downloaded file, once the update is ready to install.
    pub fn ready_file(&self) -> Option<PathBuf> {
        match &self.phase {
            Phase::Ready { file } | Phase::Manual { file, .. } => Some(file.clone()),
            _ => None,
        }
    }

    /// Whether the update still has to be downloaded before it can install.
    pub fn needs_download(&self) -> bool {
        let release_known = self
            .release
            .as_ref()
            .is_some_and(|release| release.download.is_some());
        release_known && matches!(self.phase, Phase::Available | Phase::Failed { .. })
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.phase,
            Phase::Checking | Phase::Downloading { .. } | Phase::Installing
        )
    }
}

/// The release in `text` when it is newer than `current`, with this install's download.
fn newer_release(text: &str, current: &str, key: Option<&str>) -> Result<Option<Release>, String> {
    let manifest = Manifest::parse(text)?;
    if !super::version::is_newer(current, &manifest.version)? {
        return Ok(None);
    }
    let download = key.and_then(|key| manifest.download(key)).cloned();
    if key.is_some() && download.is_none() {
        return Err(format!(
            "Assay {} is out, but it has no download for this kind of install yet.",
            manifest.version
        ));
    }
    Ok(Some(Release {
        version: manifest.version.trim_start_matches('v').to_string(),
        notes: manifest.notes(),
        published_at: manifest.published_at(),
        manifest_json: text.to_string(),
        download,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::updates::manifest::fixture::manifest_json;

    const DEB: Option<&str> = Some("linux-x86_64-deb");

    #[test]
    fn a_newer_release_is_available_with_this_installs_download() {
        let mut state = State::new(None);
        assert!(state.begin_check());
        state.checked(Ok(manifest_json("0.4.0")), "0.3.0", DEB, 100.0);
        assert_eq!(state.phase, Phase::Available);
        let release = state.release.clone().unwrap();
        assert_eq!(release.version, "0.4.0");
        assert!(
            release
                .download
                .unwrap()
                .url
                .ends_with("rlab_0.4.0_amd64.deb")
        );
        assert_eq!(state.checked_at, Some(100.0));
        assert!(state.needs_download());
    }

    #[test]
    fn the_same_version_is_up_to_date() {
        let mut state = State::new(None);
        state.begin_check();
        state.checked(Ok(manifest_json("0.3.0")), "0.3.0", DEB, 1.0);
        assert_eq!(state.phase, Phase::UpToDate);
        assert_eq!(state.release, None);
    }

    #[test]
    fn a_release_without_a_download_for_this_install_is_reported() {
        let mut state = State::new(None);
        state.begin_check();
        state.checked(
            Ok(manifest_json("0.4.0")),
            "0.3.0",
            Some("linux-x86_64-rpm"),
            1.0,
        );
        let Phase::Failed { message } = &state.phase else {
            panic!("expected a failure, got {:?}", state.phase);
        };
        assert!(
            message.contains("no download for this kind of install"),
            "{message}"
        );
    }

    #[test]
    fn a_download_page_install_needs_no_download() {
        let mut state = State::new(None);
        state.begin_check();
        state.checked(Ok(manifest_json("0.4.0")), "0.3.0", None, 1.0);
        assert_eq!(state.phase, Phase::Available);
        assert!(!state.needs_download());
    }

    #[test]
    fn a_failed_check_says_why_and_can_be_retried() {
        let mut state = State::new(None);
        state.begin_check();
        state.checked(Err("offline".into()), "0.3.0", DEB, 1.0);
        assert_eq!(
            state.phase,
            Phase::Failed {
                message: "offline".into()
            }
        );
        assert!(state.begin_check());
    }

    #[test]
    fn no_check_starts_while_busy_or_once_an_update_is_downloaded() {
        let mut state = State::new(None);
        state.begin_check();
        assert!(!state.begin_check(), "a second check while one runs");
        state.checked(Ok(manifest_json("0.4.0")), "0.3.0", DEB, 1.0);
        state.downloading(10, Some(100));
        assert!(state.is_busy());
        assert!(!state.begin_check());
        state.downloaded(PathBuf::from("/c/rlab.deb"));
        assert!(!state.begin_check());
        assert_eq!(state.ready_file(), Some(PathBuf::from("/c/rlab.deb")));
        state.phase = Phase::Installed;
        assert!(!state.begin_check());
    }

    #[test]
    fn a_failed_download_keeps_the_release_so_it_can_be_retried() {
        let mut state = State::new(None);
        state.begin_check();
        state.checked(Ok(manifest_json("0.4.0")), "0.3.0", DEB, 1.0);
        state.failed("connection reset".into());
        assert!(state.release.is_some());
        assert!(state.needs_download());
    }
}
