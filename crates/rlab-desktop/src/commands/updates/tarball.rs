//! Updating a Linux install in ~/.local from the signed release tarball: check the
//! signature, unpack the tarball next to the download, then run its own install.sh as the
//! researcher (no sudo). Nothing is unpacked before the signature passes, and the
//! unpacked folder only appears once it is complete, so a failed update leaves the
//! installed Assay as it was.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::signature;

/// What the release tarball must hold for its install.sh to work.
const REQUIRED: [&str; 3] = ["install.sh", "bin/rlab-desktop", "bin/rlab"];

/// The signed tarball at `archive`, checked and unpacked into `staging`; returns the
/// unpacked release folder.
pub fn prepare(
    archive: &Path,
    signature_b64: &str,
    pubkey_b64: &str,
    version: &str,
    staging: &Path,
) -> Result<PathBuf, String> {
    let bytes = std::fs::read(archive).map_err(|err| {
        format!(
            "Cannot read the downloaded update {}: {err}",
            archive.display()
        )
    })?;
    signature::verify(&bytes, signature_b64, pubkey_b64, version)?;
    unpack(archive, staging)
}

/// Unpack into a hidden folder in `staging`, check it, and only then rename the release
/// folder into place.
pub fn unpack(archive: &Path, staging: &Path) -> Result<PathBuf, String> {
    let partial = staging.join(".unpacking");
    remove_if_present(&partial)?;
    std::fs::create_dir_all(&partial).map_err(|err| cannot("create", &partial, err))?;
    let unpacked = extract(archive, &partial).and_then(|()| release_folder(&partial));
    let release = match unpacked {
        Ok(release) => release,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&partial);
            return Err(error);
        }
    };
    let destination = staging.join(release.file_name().unwrap_or_default());
    remove_if_present(&destination)?;
    std::fs::rename(&release, &destination).map_err(|err| cannot("move", &release, err))?;
    let _ = std::fs::remove_dir_all(&partial);
    Ok(destination)
}

fn extract(archive: &Path, into: &Path) -> Result<(), String> {
    let file = File::open(archive).map_err(|err| cannot("open", archive, err))?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
    let damaged = |err: std::io::Error| format!("The downloaded update is damaged: {err}");
    for entry in tar.entries().map_err(damaged)? {
        let mut entry = entry.map_err(damaged)?;
        // `unpack_in` refuses entries that would land outside `into`.
        let inside = entry.unpack_in(into).map_err(damaged)?;
        if !inside {
            return Err("The downloaded update tries to write outside its folder.".into());
        }
    }
    Ok(())
}

/// The one folder the tarball unpacks to, holding what install.sh needs.
fn release_folder(partial: &Path) -> Result<PathBuf, String> {
    let entries: Vec<PathBuf> = std::fs::read_dir(partial)
        .map_err(|err| cannot("read", partial, err))?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    let [folder] = entries.as_slice() else {
        return Err("The downloaded update is not an Assay release folder.".into());
    };
    let missing: Vec<&str> = REQUIRED
        .into_iter()
        .filter(|file| !folder.join(file).is_file())
        .collect();
    if !folder.is_dir() || !missing.is_empty() {
        return Err(format!(
            "The downloaded update is missing {}.",
            missing.join(", ")
        ));
    }
    Ok(folder.clone())
}

/// The release's own install.sh, run with bash as the researcher.
pub fn install_command(release: &Path) -> Command {
    let mut command = Command::new("bash");
    command.arg(release.join("install.sh")).current_dir(release);
    command
}

pub fn run_install(mut command: Command) -> Result<(), String> {
    let output = command
        .output()
        .map_err(|err| format!("Cannot run the update's install.sh: {err}"))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(format!("The update's install.sh failed: {}", said.trim()))
}

fn remove_if_present(path: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(path) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(cannot("remove", path, err)),
        _ => Ok(()),
    }
}

fn cannot(action: &str, path: &Path, err: std::io::Error) -> String {
    format!("Cannot {action} {}: {err}", path.display())
}

#[cfg(test)]
#[path = "tarball_tests.rs"]
mod tests;
