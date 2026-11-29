//! Checking a download against Assay's release key before anything is installed. The key
//! and the signatures are minisign files, base64-encoded the way Tauri writes them
//! (`tauri signer generate`, `tauri signer sign`).

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use minisign_verify::{PublicKey, Signature};

const NOT_SIGNED: &str =
    "The download is not signed with Assay's release key, so it was not installed.";

/// Whether `data` carries a valid signature for release `version`.
///
/// The signature must also name that version in its signed comment: the manifest itself is
/// not signed, so without this an old, validly signed release could be offered as new.
pub fn verify(
    data: &[u8],
    signature_b64: &str,
    pubkey_b64: &str,
    version: &str,
) -> Result<(), String> {
    let pubkey_text = decode(pubkey_b64)
        .map_err(|_| "Assay's release key in this build is damaged.".to_string())?;
    let public_key = PublicKey::decode(&pubkey_text)
        .map_err(|_| "Assay's release key in this build is damaged.".to_string())?;
    let signature_text = decode(signature_b64).map_err(|_| NOT_SIGNED.to_string())?;
    let signature = Signature::decode(&signature_text).map_err(|_| NOT_SIGNED.to_string())?;
    public_key
        .verify(data, &signature, false)
        .map_err(|_| NOT_SIGNED.to_string())?;
    // Only trusted now: verifying covered the comment as well as the file.
    match signed_version(signature.trusted_comment()) {
        Some(signed) if same_version(signed, version) => Ok(()),
        Some(signed) => Err(format!(
            "The download is signed as Assay {signed}, not {version}, so it was not installed."
        )),
        None => Err(
            "The download's signature does not say which version it is, so it was not installed."
                .into(),
        ),
    }
}

fn decode(text: &str) -> Result<String, ()> {
    let bytes = STANDARD.decode(text.trim()).map_err(|_| ())?;
    String::from_utf8(bytes).map_err(|_| ())
}

/// `timestamp:…\tfile:…\tversion:0.4.0`, as the Tauri CLI writes the signed comment.
fn signed_version(trusted_comment: &str) -> Option<&str> {
    trusted_comment
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"))
}

fn same_version(signed: &str, announced: &str) -> bool {
    match (
        super::version::parse(signed),
        super::version::parse(announced),
    ) {
        (Ok(signed), Ok(announced)) => signed == announced,
        _ => signed == announced,
    }
}

#[cfg(test)]
pub mod testing {
    use std::io::Cursor;

    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;

    /// A throwaway key pair made for one test: never Assay's real release key.
    pub struct TestKey {
        pair: minisign::KeyPair,
    }

    impl TestKey {
        pub fn new() -> TestKey {
            TestKey {
                pair: minisign::KeyPair::generate_unencrypted_keypair().unwrap(),
            }
        }

        /// The public key as `tauri.conf.json` holds it.
        pub fn public_b64(&self) -> String {
            let text = self.pair.pk.to_box().unwrap().to_string();
            STANDARD.encode(text)
        }

        /// A `.sig` file's contents, as `tauri signer sign --app-version` writes them.
        pub fn sign(&self, data: &[u8], version: &str) -> String {
            let comment = format!("timestamp:1795860000\tfile:rlab.tar.gz\tversion:{version}");
            self.sign_with_comment(data, &comment)
        }

        pub fn sign_with_comment(&self, data: &[u8], comment: &str) -> String {
            let signature = minisign::sign(
                None,
                &self.pair.sk,
                Cursor::new(data),
                Some(comment),
                Some("signature from tauri secret key"),
            )
            .unwrap();
            STANDARD.encode(signature.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::TestKey;
    use super::*;

    #[test]
    fn a_download_signed_for_its_version_passes() {
        let key = TestKey::new();
        let signature = key.sign(b"new rlab", "0.4.0");
        verify(b"new rlab", &signature, &key.public_b64(), "0.4.0").unwrap();
        verify(b"new rlab", &signature, &key.public_b64(), "v0.4.0").unwrap();
    }

    #[test]
    fn a_changed_download_fails() {
        let key = TestKey::new();
        let signature = key.sign(b"new rlab", "0.4.0");
        let error = verify(b"new Assay!", &signature, &key.public_b64(), "0.4.0").unwrap_err();
        assert_eq!(error, NOT_SIGNED);
    }

    #[test]
    fn a_download_signed_by_another_key_fails() {
        let ours = TestKey::new();
        let theirs = TestKey::new();
        let signature = theirs.sign(b"new rlab", "0.4.0");
        let error = verify(b"new rlab", &signature, &ours.public_b64(), "0.4.0").unwrap_err();
        assert_eq!(error, NOT_SIGNED);
    }

    #[test]
    fn an_old_release_offered_as_a_new_version_fails() {
        let key = TestKey::new();
        let signature = key.sign(b"old rlab", "0.3.0");
        let error = verify(b"old rlab", &signature, &key.public_b64(), "0.4.0").unwrap_err();
        assert!(
            error.contains("signed as Assay 0.3.0, not 0.4.0"),
            "{error}"
        );
    }

    #[test]
    fn a_signature_without_a_version_fails() {
        let key = TestKey::new();
        let signature =
            key.sign_with_comment(b"new rlab", "timestamp:1795860000\tfile:rlab.tar.gz");
        let error = verify(b"new rlab", &signature, &key.public_b64(), "0.4.0").unwrap_err();
        assert!(error.contains("does not say which version"), "{error}");
    }

    #[test]
    fn garbage_signatures_and_keys_fail_in_plain_words() {
        let key = TestKey::new();
        assert_eq!(
            verify(b"x", "not base64!", &key.public_b64(), "0.4.0").unwrap_err(),
            NOT_SIGNED
        );
        let unrelated = STANDARD.encode("hello");
        assert_eq!(
            verify(b"x", &unrelated, &key.public_b64(), "0.4.0").unwrap_err(),
            NOT_SIGNED
        );
        let error = verify(b"x", &key.sign(b"x", "0.4.0"), "bm9wZQ==", "0.4.0").unwrap_err();
        assert!(
            error.contains("release key in this build is damaged"),
            "{error}"
        );
    }
}
