//! A run's fingerprint: when Assay first sees a run finished, it records a keyed hash of
//! the files the run wrote (metrics, log, exit code) beside them. Claims and gates then
//! refuse a run whose files changed afterwards, so numbers an agent edited or wrote by
//! hand cannot back a result.
//!
//! The key lives in the personal config folder. Agents run as the same user, so the
//! fingerprint shows tampering rather than preventing a determined forger.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::record::RunRecord;
use crate::error::{Error, Result};

/// The file in a run folder holding its fingerprint.
pub const FINGERPRINT: &str = "fingerprint.json";
/// The outputs a fingerprint covers, when the run wrote them.
const SEALED: [&str; 3] = ["metrics.jsonl", "log.txt", "exit_code"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fingerprint {
    /// SHA-256 of each sealed file.
    pub files: BTreeMap<String, String>,
    /// HMAC-SHA256 over the run's id and those hashes.
    pub mac: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Intact,
    /// Not sealed yet (Assay has not seen the run finish).
    Missing,
    /// Files that differ from what was sealed, or a fingerprint that is not Assay's.
    Changed(Vec<String>),
}

pub(crate) fn hmac(key: &[u8], message: &[u8]) -> String {
    const BLOCK: usize = 64;
    let mut block = [0u8; BLOCK];
    if key.len() > BLOCK {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let pad = |byte: u8| block.map(|value| value ^ byte);
    let mut inner = Sha256::new();
    inner.update(pad(0x36));
    inner.update(message);
    let mut outer = Sha256::new();
    outer.update(pad(0x5c));
    outer.update(inner.finalize());
    outer
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn message(run: &RunRecord, files: &BTreeMap<String, String>) -> Vec<u8> {
    let mut text = format!("{}/{}", run.card, run.run);
    for (name, hash) in files {
        text.push_str(&format!("\n{name} {hash}"));
    }
    text.into_bytes()
}

fn hashes(dir: &Path) -> Result<BTreeMap<String, String>> {
    let mut files = BTreeMap::new();
    for name in SEALED {
        let path = dir.join(name);
        if path.is_file() {
            files.insert(name.to_string(), crate::util::hash::file_sha256(&path)?);
        }
    }
    Ok(files)
}

/// The fingerprint key in `dir`, made on first use (32 random bytes, readable only by
/// the researcher).
pub fn key_in(dir: &Path) -> Result<Vec<u8>> {
    let path = dir.join("fingerprint.key");
    if let Some(text) = crate::util::fs::read_optional(&path)? {
        return Ok(text.trim().as_bytes().to_vec());
    }
    std::fs::create_dir_all(dir).map_err(Error::io(dir))?;
    let mut bytes = [0u8; 32];
    getrandom(&mut bytes)?;
    let key: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    crate::util::fs::write_atomic(&path, &key)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            .map_err(Error::io(&path))?;
    }
    Ok(key.into_bytes())
}

fn getrandom(bytes: &mut [u8]) -> Result<()> {
    use std::io::Read;
    let path = PathBuf::from("/dev/urandom");
    let mut file = std::fs::File::open(&path).map_err(Error::io(&path))?;
    file.read_exact(bytes).map_err(Error::io(&path))
}

fn config_dir() -> Result<PathBuf> {
    crate::project::rules::global_dir()
        .and_then(|rules| rules.parent().map(Path::to_path_buf))
        .ok_or_else(|| Error::Config("HOME is not set".to_string()))
}

/// Seal a finished run's outputs, unless already sealed.
pub fn seal_with(root: &Path, run: &RunRecord, key: &[u8]) -> Result<()> {
    let dir = run.dir(root);
    let path = dir.join(FINGERPRINT);
    if path.exists() {
        return Ok(());
    }
    let files = hashes(&dir)?;
    let mac = hmac(key, &message(run, &files));
    let text = serde_json::to_string_pretty(&Fingerprint { files, mac }).map_err(|source| {
        Error::Json {
            path: path.clone(),
            source,
        }
    })?;
    crate::util::fs::write_atomic(&path, text)
}

pub fn seal(root: &Path, run: &RunRecord) -> Result<()> {
    seal_with(root, run, &key_in(&config_dir()?)?)
}

pub fn verify_with(root: &Path, run: &RunRecord, key: &[u8]) -> Result<Verdict> {
    let dir = run.dir(root);
    let Some(text) = crate::util::fs::read_optional(&dir.join(FINGERPRINT))? else {
        return Ok(Verdict::Missing);
    };
    let Ok(sealed) = serde_json::from_str::<Fingerprint>(&text) else {
        return Ok(Verdict::Changed(vec![FINGERPRINT.to_string()]));
    };
    if hmac(key, &message(run, &sealed.files)) != sealed.mac {
        return Ok(Verdict::Changed(vec![FINGERPRINT.to_string()]));
    }
    let now = hashes(&dir)?;
    let mut changed: Vec<String> = sealed
        .files
        .iter()
        .filter(|(name, hash)| now.get(*name) != Some(*hash))
        .map(|(name, _)| name.clone())
        .collect();
    changed.extend(
        now.keys()
            .filter(|name| !sealed.files.contains_key(*name))
            .cloned(),
    );
    Ok(if changed.is_empty() {
        Verdict::Intact
    } else {
        Verdict::Changed(changed)
    })
}

/// Fingerprint a run's current files again, after the researcher accepted a change to
/// them (for example metrics recovered from a running job's output).
pub fn reseal(root: &Path, run: &RunRecord) -> Result<()> {
    let path = run.dir(root).join(FINGERPRINT);
    if path.exists() {
        std::fs::remove_file(&path).map_err(Error::io(&path))?;
    }
    seal(root, run)
}

/// The researcher accepts a run's files that changed after it ended: they are sealed
/// again and the decision log says why. Returns the files that had changed.
pub fn accept(root: &Path, card_id: &str, run: &str, reason: &str) -> Result<String> {
    accept_with(root, card_id, run, reason, &personal_key()?)
}

/// [`accept`] with `key`.
pub fn accept_with(
    root: &Path,
    card_id: &str,
    run: &str,
    reason: &str,
    key: &[u8],
) -> Result<String> {
    if reason.trim().is_empty() {
        return Err(Error::Config(
            "say why these files can be trusted".to_string(),
        ));
    }
    let record = crate::runs::record::list(root, card_id)?
        .into_iter()
        .find(|record| record.run == run)
        .ok_or_else(|| Error::Config(format!("{card_id} has no run {run}")))?;
    let changed = match verify_with(root, &record, key)? {
        Verdict::Changed(files) => files.join(", "),
        Verdict::Intact => return Err(Error::Config(format!("{run}'s files have not changed"))),
        Verdict::Missing => {
            return Err(Error::Config(format!(
                "{run} is not sealed yet, so there is nothing to accept"
            )));
        }
    };
    let path = record.dir(root).join(FINGERPRINT);
    std::fs::remove_file(&path).map_err(Error::io(&path))?;
    seal_with(root, &record, key)?;
    crate::project::decisions::by_researcher(
        root,
        Some(card_id),
        &format!(
            "Accepted run {run}'s changed files ({changed}): {}",
            reason.trim()
        ),
    )?;
    Ok(changed)
}

pub fn verify(root: &Path, run: &RunRecord) -> Result<Verdict> {
    verify_with(root, run, &personal_key()?)
}

/// The researcher's key, kept in their personal config outside every project.
pub fn personal_key() -> Result<Vec<u8>> {
    key_in(&config_dir()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finished(root: &Path) -> RunRecord {
        let run = RunRecord {
            run: "r1".to_string(),
            card: "e0001".to_string(),
            kind: crate::types::RunKind::Full,
            target: "local".to_string(),
            started_ms: 0,
            job_id: None,
            remote_dir: None,
            environment: serde_json::Value::Null,
            config_hash: None,
            workflow_revision: 1,
        };
        run.save(root).unwrap();
        std::fs::write(
            run.dir(root).join("metrics.jsonl"),
            "{\"step\":1,\"acc\":0.5}\n",
        )
        .unwrap();
        std::fs::write(run.dir(root).join("exit_code"), "0\n").unwrap();
        run
    }

    #[test]
    fn a_sealed_run_left_alone_is_intact() {
        let dir = tempfile::tempdir().unwrap();
        let run = finished(dir.path());
        seal_with(dir.path(), &run, b"key").unwrap();
        assert_eq!(
            verify_with(dir.path(), &run, b"key").unwrap(),
            Verdict::Intact
        );
    }

    #[test]
    fn metrics_edited_after_the_run_ended_are_caught() {
        let dir = tempfile::tempdir().unwrap();
        let run = finished(dir.path());
        seal_with(dir.path(), &run, b"key").unwrap();
        std::fs::write(
            run.dir(dir.path()).join("metrics.jsonl"),
            "{\"step\":1,\"acc\":0.9}\n",
        )
        .unwrap();
        assert_eq!(
            verify_with(dir.path(), &run, b"key").unwrap(),
            Verdict::Changed(vec!["metrics.jsonl".to_string()])
        );
    }

    #[test]
    fn a_fingerprint_rewritten_without_the_key_is_caught() {
        let dir = tempfile::tempdir().unwrap();
        let run = finished(dir.path());
        seal_with(dir.path(), &run, b"key").unwrap();
        std::fs::write(run.dir(dir.path()).join("metrics.jsonl"), "{\"acc\":1.0}\n").unwrap();
        std::fs::remove_file(run.dir(dir.path()).join(FINGERPRINT)).unwrap();
        seal_with(dir.path(), &run, b"someone else's key").unwrap();
        assert_eq!(
            verify_with(dir.path(), &run, b"key").unwrap(),
            Verdict::Changed(vec![FINGERPRINT.to_string()])
        );
    }

    #[test]
    fn a_run_assay_never_saw_finish_has_no_fingerprint() {
        let dir = tempfile::tempdir().unwrap();
        let run = finished(dir.path());
        assert_eq!(
            verify_with(dir.path(), &run, b"key").unwrap(),
            Verdict::Missing
        );
    }

    #[test]
    fn the_key_is_made_once_and_kept_private() {
        let dir = tempfile::tempdir().unwrap();
        let first = key_in(dir.path()).unwrap();
        assert_eq!(first.len(), 64);
        assert_eq!(key_in(dir.path()).unwrap(), first);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.path().join("fingerprint.key"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o077, 0);
        }
    }

    #[test]
    fn hmac_matches_the_published_test_vector() {
        // RFC 4231, test case 2.
        assert_eq!(
            hmac(b"Jefe", b"what do ya want for nothing?"),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn accepting_changed_files_seals_them_again_and_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let run = finished(root);
        std::fs::create_dir_all(root.join("research")).unwrap();
        let key = b"test key";
        seal_with(root, &run, key).unwrap();
        std::fs::write(run.dir(root).join("metrics.jsonl"), "{\"loss\": 0.1}\n").unwrap();
        let changed =
            accept_with(root, &run.card, &run.run, "recovered from the job", key).unwrap();
        assert_eq!(changed, "metrics.jsonl");
        assert_eq!(verify_with(root, &run, key).unwrap(), Verdict::Intact);
        let log = std::fs::read_to_string(root.join("research/decision-log.md")).unwrap();
        assert!(log.contains("recovered from the job"), "{log}");
        let again = accept_with(root, &run.card, &run.run, "again", key).unwrap_err();
        assert!(again.to_string().contains("have not changed"));
    }
}
