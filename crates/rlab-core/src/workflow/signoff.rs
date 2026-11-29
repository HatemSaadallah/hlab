//! The researcher's sign-off on claims.
//!
//! Automated reviewers rate research agents' work far above what people do, so a claim
//! reaches the write-up as final only once the researcher has looked at it and signed it
//! off. A sign-off is bound to the claim's value and run: if either changes, it no longer
//! counts. Kept in `research/signoffs.json` with a keyed hash from the researcher's
//! personal key, so a sign-off written by hand (or by an agent) does not count. Like run
//! fingerprints, this makes tampering visible; it is not a lock.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::claims_export::ExportedClaim;
use crate::error::{Error, Result};
use crate::runs::fingerprint;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignOff {
    pub card: String,
    pub claim: String,
    pub value: f64,
    pub run: Option<String>,
    pub signed_ms: u64,
    #[serde(default)]
    pub note: Option<String>,
    pub mac: String,
}

pub fn path(root: &Path) -> PathBuf {
    root.join("research/signoffs.json")
}

pub fn load(root: &Path) -> Result<Vec<SignOff>> {
    let path = path(root);
    let Some(text) = crate::util::fs::read_optional(&path)? else {
        return Ok(Vec::new());
    };
    serde_json::from_str(&text).map_err(|source| Error::Trace { line: 0, source })
}

fn message(card: &str, claim: &str, value: f64, run: Option<&str>) -> String {
    format!("{card}\0{claim}\0{value:e}\0{}", run.unwrap_or_default())
}

fn mac(key: &[u8], claim: &ExportedClaim) -> String {
    let text = message(&claim.card, &claim.claim, claim.value, claim.run.as_deref());
    fingerprint::hmac(key, text.as_bytes())
}

/// Whether the claim, as it stands now, carries a valid sign-off.
pub fn is_signed(signoffs: &[SignOff], claim: &ExportedClaim, key: &[u8]) -> bool {
    let expected = mac(key, claim);
    signoffs.iter().any(|signoff| {
        signoff.card == claim.card && signoff.claim == claim.claim && signoff.mac == expected
    })
}

/// Sign the claim off with `key`, replacing an earlier sign-off of the same claim.
pub fn sign_with(root: &Path, claim: &ExportedClaim, note: Option<&str>, key: &[u8]) -> Result<()> {
    if !claim.holds {
        return Err(Error::Config(format!(
            "{}/{} does not hold ({}), so it cannot be signed off",
            claim.card,
            claim.claim,
            claim.problem.as_deref().unwrap_or("unknown reason")
        )));
    }
    let _lock = crate::util::lock::ProjectLock::acquire(root)?;
    let mut signoffs = load(root)?;
    signoffs.retain(|signoff| !(signoff.card == claim.card && signoff.claim == claim.claim));
    signoffs.push(SignOff {
        card: claim.card.clone(),
        claim: claim.claim.clone(),
        value: claim.value,
        run: claim.run.clone(),
        signed_ms: crate::runs::record::now_ms(),
        note: note
            .map(str::to_string)
            .filter(|note| !note.trim().is_empty()),
        mac: mac(key, claim),
    });
    write(root, &signoffs)?;
    let what = format!("Signed off claim {} ({})", claim.claim, claim.metric);
    crate::project::decisions::event(root, Some(&claim.card), &what)
}

pub fn sign(root: &Path, claim: &ExportedClaim, note: Option<&str>) -> Result<()> {
    sign_with(root, claim, note, &fingerprint::personal_key()?)
}

/// Take back a sign-off.
pub fn withdraw(root: &Path, card: &str, claim: &str) -> Result<()> {
    let _lock = crate::util::lock::ProjectLock::acquire(root)?;
    let mut signoffs = load(root)?;
    let before = signoffs.len();
    signoffs.retain(|signoff| !(signoff.card == card && signoff.claim == claim));
    if signoffs.len() == before {
        return Ok(());
    }
    write(root, &signoffs)?;
    crate::project::decisions::event(
        root,
        Some(card),
        &format!("Withdrew the sign-off of claim {claim}"),
    )
}

fn write(root: &Path, signoffs: &[SignOff]) -> Result<()> {
    let text = serde_json::to_string_pretty(signoffs)
        .map_err(|source| Error::Trace { line: 0, source })?;
    crate::util::fs::write_atomic(&path(root), text + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &[u8] = b"test key";

    fn claim(value: f64) -> ExportedClaim {
        ExportedClaim {
            card: "r0012-lpl".to_string(),
            card_title: "LPL".to_string(),
            claim: "acc".to_string(),
            metric: "probe_acc".to_string(),
            agg: "last".to_string(),
            value,
            tol: 0.01,
            run: Some("r4".to_string()),
            tests: None,
            holds: true,
            problem: None,
            tried: Default::default(),
            signed: false,
        }
    }

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("research")).unwrap();
        dir
    }

    #[test]
    fn a_signed_claim_counts_until_its_value_changes() {
        let dir = project();
        sign_with(dir.path(), &claim(0.61), Some("checked the curves"), KEY).unwrap();
        let signoffs = load(dir.path()).unwrap();
        assert!(is_signed(&signoffs, &claim(0.61), KEY));
        assert!(!is_signed(&signoffs, &claim(0.62), KEY));
    }

    #[test]
    fn a_sign_off_written_without_the_key_does_not_count() {
        let dir = project();
        sign_with(dir.path(), &claim(0.61), None, b"another key").unwrap();
        assert!(!is_signed(&load(dir.path()).unwrap(), &claim(0.61), KEY));
    }

    #[test]
    fn a_claim_that_does_not_hold_cannot_be_signed() {
        let dir = project();
        let mut broken = claim(0.61);
        broken.holds = false;
        broken.problem = Some("metrics changed".to_string());
        let error = sign_with(dir.path(), &broken, None, KEY).unwrap_err();
        assert!(error.to_string().contains("metrics changed"));
    }

    #[test]
    fn signing_again_replaces_and_withdrawing_removes() {
        let dir = project();
        sign_with(dir.path(), &claim(0.61), None, KEY).unwrap();
        sign_with(dir.path(), &claim(0.61), Some("again"), KEY).unwrap();
        assert_eq!(load(dir.path()).unwrap().len(), 1);
        withdraw(dir.path(), "r0012-lpl", "acc").unwrap();
        assert!(load(dir.path()).unwrap().is_empty());
    }
}
