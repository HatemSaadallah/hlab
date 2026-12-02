# RPM package for Fedora and other RPM-based distributions, built by
# scripts/package-rpm.sh from the release binaries: nothing is compiled here.
# rpmbuild finds the shared libraries the binaries need and requires them itself.

%global debug_package %{nil}
%global _build_id_links none
# Builds take their timestamp from the release, not from a changelog.
%global source_date_epoch_from_changelog 0

Name:           hlab
Version:        %{hlab_version}
Release:        1%{?dist}
Summary:        Run coding agents on AI research: plan, run, check and present
License:        MIT
URL:            https://github.com/HatemSaadallah/hlab
ExclusiveArch:  x86_64
# The desktop app uses WebKitGTK (discovered automatically by rpmbuild from ELF deps)
# and loads the system tray library dynamically when available.
Recommends:     libayatana-appindicator-gtk3
# hlab drives these at run time; it works without them, minus git, SSH and syncing.
Recommends:     git
Recommends:     openssh-clients
Recommends:     rsync

%description
hlab is a desktop studio for running coding agents (Claude Code, Codex or AGY) on AI
research. A prompt becomes a planned workflow of substeps; agents carry out each one,
an independent checker reviews it, and every decision, run and file is traced.

%install
cp -a %{hlab_stage}/. %{buildroot}/

%files
%license /usr/share/licenses/hlab/LICENSE
/usr/bin/hlab
/usr/bin/hlab-desktop
/usr/share/applications/hlab.desktop
/usr/share/icons/hicolor/*/apps/hlab.*
