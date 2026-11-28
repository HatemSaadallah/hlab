# RPM package for Fedora and other RPM-based distributions, built by
# scripts/package-rpm.sh from the release binaries: nothing is compiled here.
# rpmbuild finds the shared libraries the binaries need and requires them itself.

%global debug_package %{nil}
%global _build_id_links none
# Builds take their timestamp from the release, not from a changelog.
%global source_date_epoch_from_changelog 0

Name:           rlab
Version:        %{rlab_version}
Release:        1%{?dist}
Summary:        Run coding agents on AI research: plan, run, check and present
License:        MIT
URL:            https://github.com/HatemSaadallah/rlab
ExclusiveArch:  x86_64
# The studio draws with Vulkan and talks to Wayland through libraries it loads at run
# time, which rpmbuild cannot see in the binary, so they are named here.
Requires:       libvulkan.so.1()(64bit)
Recommends:     libwayland-client.so.0()(64bit)
Recommends:     libwayland-egl.so.1()(64bit)
Recommends:     mesa-vulkan-drivers
# rlab drives these at run time; it works without them, minus git, SSH and syncing.
Recommends:     git
Recommends:     openssh-clients
Recommends:     rsync

%description
rlab is a desktop studio for running coding agents (Claude Code, Codex or AGY) on AI
research. A prompt becomes a planned workflow of substeps; agents carry out each one,
an independent checker reviews it, and every decision, run and file is traced.

%install
cp -a %{rlab_stage}/. %{buildroot}/

%files
%license /usr/share/licenses/rlab/LICENSE
/usr/bin/rlab
/usr/bin/rlab-studio
/usr/share/applications/rlab.desktop
/usr/share/icons/hicolor/*/apps/rlab.*
