use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;

use super::*;
use crate::commands::updates::signature::testing::TestKey;

const FOLDER: &str = "rlab-0.4.0-linux-x86_64";

/// The repository's real install.sh, which every release tarball carries.
fn install_script() -> Vec<u8> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packaging/linux/install.sh"
    );
    std::fs::read(path).unwrap()
}

/// A release tarball like scripts/package-linux.sh builds, with `files` as (path, mode, bytes).
fn tarball(files: &[(&str, u32, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    for (path, mode, bytes) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(*mode);
        header.set_cksum();
        builder.append_data(&mut header, path, *bytes).unwrap();
    }
    builder.into_inner().unwrap().finish().unwrap()
}

fn release_tarball(desktop: &[u8]) -> Vec<u8> {
    let script = install_script();
    tarball(&[
        (&format!("{FOLDER}/install.sh"), 0o755, &script),
        (
            &format!("{FOLDER}/bin/rlab"),
            0o755,
            b"#!/bin/sh\necho Assay 0.4.0\n",
        ),
        (&format!("{FOLDER}/bin/rlab-desktop"), 0o755, desktop),
        (
            &format!("{FOLDER}/share/applications/rlab.desktop"),
            0o644,
            b"[Desktop Entry]\nName=rlab\n",
        ),
        (
            &format!("{FOLDER}/share/icons/hicolor/32x32/apps/rlab.png"),
            0o644,
            b"png",
        ),
    ])
}

struct Home {
    dir: tempfile::TempDir,
}

impl Home {
    /// A home folder with Assay 0.3.0 already installed in ~/.local/bin.
    fn with_old_install() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("rlab-desktop"), b"old desktop").unwrap();
        std::fs::write(bin.join("rlab"), b"old cli").unwrap();
        std::fs::create_dir_all(dir.path().join("cache")).unwrap();
        Home { dir }
    }

    fn bin(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.dir.path().join("bin").join(name)).unwrap()
    }

    fn staging(&self) -> PathBuf {
        self.dir.path().join("cache")
    }

    fn download(&self, bytes: &[u8]) -> PathBuf {
        let path = self.staging().join("rlab-0.4.0-linux-x86_64.tar.gz");
        let mut file = File::create(&path).unwrap();
        file.write_all(bytes).unwrap();
        path
    }

    fn install(&self, release: &Path) -> Result<(), String> {
        let mut command = install_command(release);
        command
            .env("HOME", self.dir.path())
            .env("XDG_BIN_HOME", self.dir.path().join("bin"))
            .env("XDG_DATA_HOME", self.dir.path().join("share"));
        run_install(command)
    }
}

#[cfg(unix)]
#[test]
fn a_signed_tarball_replaces_the_installed_binaries() {
    let home = Home::with_old_install();
    let key = TestKey::new();
    let bytes = release_tarball(b"new desktop");
    let archive = home.download(&bytes);
    let signature = key.sign(&bytes, "0.4.0");

    let release = prepare(
        &archive,
        &signature,
        &key.public_b64(),
        "0.4.0",
        &home.staging(),
    )
    .unwrap();
    assert_eq!(release, home.staging().join(FOLDER));
    home.install(&release).unwrap();

    assert_eq!(home.bin("rlab-desktop"), b"new desktop");
    assert_eq!(home.bin("rlab"), b"#!/bin/sh\necho Assay 0.4.0\n");
    let entry = home.dir.path().join("share/applications/rlab.desktop");
    assert!(entry.is_file());
    let leftovers: Vec<_> = std::fs::read_dir(home.dir.path().join("bin"))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name())
        .filter(|name| name != "rlab" && name != "rlab-desktop")
        .collect();
    assert!(leftovers.is_empty(), "install.sh left {leftovers:?}");
}

#[test]
fn a_badly_signed_tarball_is_never_unpacked() {
    let home = Home::with_old_install();
    let key = TestKey::new();
    let bytes = release_tarball(b"evil desktop");
    let archive = home.download(&bytes);
    let signature = key.sign(b"something else", "0.4.0");

    let error = prepare(
        &archive,
        &signature,
        &key.public_b64(),
        "0.4.0",
        &home.staging(),
    )
    .unwrap_err();
    assert!(
        error.contains("not signed with Assay's release key"),
        "{error}"
    );
    assert!(!home.staging().join(FOLDER).exists());
    assert!(!home.staging().join(".unpacking").exists());
    assert_eq!(home.bin("rlab-desktop"), b"old desktop");
}

#[test]
fn a_damaged_tarball_leaves_no_half_unpacked_folder() {
    let home = Home::with_old_install();
    let key = TestKey::new();
    let whole = release_tarball(b"new desktop");
    let truncated = &whole[..whole.len() / 2];
    let archive = home.download(truncated);
    let signature = key.sign(truncated, "0.4.0");

    let error = prepare(
        &archive,
        &signature,
        &key.public_b64(),
        "0.4.0",
        &home.staging(),
    )
    .unwrap_err();
    assert!(
        error.contains("damaged") || error.contains("missing"),
        "{error}"
    );
    assert!(!home.staging().join(FOLDER).exists());
    assert!(!home.staging().join(".unpacking").exists());
    assert_eq!(home.bin("rlab-desktop"), b"old desktop");
}

#[test]
fn a_tarball_without_the_installer_is_refused() {
    let home = Home::with_old_install();
    let bytes = tarball(&[(&format!("{FOLDER}/bin/rlab-desktop"), 0o755, b"x")]);
    let archive = home.download(&bytes);
    let error = unpack(&archive, &home.staging()).unwrap_err();
    assert!(
        error.contains("install.sh") && error.contains("bin/rlab"),
        "{error}"
    );
    assert!(!home.staging().join(FOLDER).exists());
}

#[test]
fn unpacking_again_replaces_an_earlier_unpacked_copy() {
    let home = Home::with_old_install();
    let stale = home.staging().join(FOLDER);
    std::fs::create_dir_all(stale.join("bin")).unwrap();
    std::fs::write(stale.join("stale"), b"x").unwrap();
    let archive = home.download(&release_tarball(b"new desktop"));
    let release = unpack(&archive, &home.staging()).unwrap();
    assert!(!release.join("stale").exists());
    assert_eq!(
        std::fs::read(release.join("bin/rlab-desktop")).unwrap(),
        b"new desktop"
    );
}

#[cfg(unix)]
#[test]
fn a_failing_install_script_reports_what_it_said() {
    let home = Home::with_old_install();
    let release = home.staging().join("broken");
    std::fs::create_dir_all(&release).unwrap();
    std::fs::write(release.join("install.sh"), "echo 'disk full' >&2\nexit 3\n").unwrap();
    let error = home.install(&release).unwrap_err();
    assert!(error.ends_with("disk full"), "{error}");
}
