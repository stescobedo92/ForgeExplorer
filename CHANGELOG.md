# Changelog

The [workspace manifest](Cargo.toml) defines the application version. No release has been published.

## Unreleased

### Security

- Update the Linux and FreeBSD D-Bus client to zbus 6.9.0 for [RUSTSEC-2026-0724](docs/SECURITY.md#desktop-bus-advisory). Reject older versions in dependency checks.

### Native navigation evidence and Windows measurement controls

- Exercise 14 AppKit clicks on both Mac architectures. The [window captures](docs/screenshots/EVIDENCE_MANIFEST.md#macos-pointer-navigation) show the folder, file selection, Details, the drive picker and a read-only test volume.
- Check the Windows cold series before reserving a new boot. The final verification now rereads the independent originals and rejects changed or missing evidence.

### Local navigation on macOS and startup evidence on Windows

- Browse the six local shortcuts, startup disk and recognized mounted volumes in the existing shell. Select files, enter directories, navigate back and refresh the active folder.
- Exercise the macOS reader against private test directories and a temporary, read-only HFS+ image on both Mac runners. Reject detached disks, symlinks and disallowed mount points.
- [Check Windows observer exports](docs/WINDOWS_COLD.md#check-independent-records-one-session-at-a-time) against private boot records and original evidence before assembling a reviewed 20-session series.

### Hosted verification and active folders

- Fixed the macOS font-kit graphics types and the application lifecycle callback signatures. Installed the X11 keyboard library required by both Ubuntu build jobs.
- Refresh the active Windows or Linux directory on timestamp changes, with bounded rescans, cancellation and natural order preserved. Added real file creation, rename, deletion and navigation checks using a private X11 desktop.
- Added a read-only Windows cold-start readiness check. It reports eligible records separately from independently verified cold launches.

### Directory engine and renderer follow-up

- Added virtual icon and row views, natural sorting and multi-selection by keyboard and modifier click. The read-only engine now exposes metadata levels, filters, groups and a debounced directory watcher.
- Reduced steady-state memory on CPU-only local X11 while retaining hardware and wgpu recovery. Added fault, shutdown and large-folder tests.
- Added a Windows cold-session collector and independent display evidence checks, plus native Metal validation in the Mac workflow. [Current measurements and unresolved gates](docs/PHASE_2.md) remain local.

### Phase 1

- Added a native shell with independent tabs, Home shortcuts, section history, a command bar, navigation and Details panes, and a status bar.
- Added on-demand browsing for local drives and known folders, with read-only selection, refresh, paging and independent history. Search, automatic watching and file operations remain on hold.
- Fixed the renderer shutdown race reproduced under Linux OpenGL and the WSL Direct3D bridge. Kept hardware ranking and recovery, joined pending initialization and consolidated adapter sorting and capability queries.
- Added System, Light and Dark appearance, compact layouts and original vector artwork with ICO, ICNS and PNG exports.
- Fixed invisible glyphs, a startup key binding error, a Details crash, off-screen tab control retention and oversized windows on small X11 displays.
- Added local shell, appearance, scaling, security and performance checks. Startup and memory remain above target on the reference Windows desktop. Hosted and macOS verification is pending.

### Phase 0

- Added a native WarpUI welcome window with a close hint and fallback system fonts.
- Established the Rust workspace, pinned the compiler and WarpUI revision, and replaced six upstream workspace dependencies with local adapters.
- Added synthetic demo, 10,000-file and 100,000-file fixtures for future explorer tests.
- Added checks for dependency provenance, known advisories, executable size and private build paths.
- Prepared local CI, security and release preflight workflows. Packaging and hosted verification remain pending.

### Corrections during verification

- Centered the greeting across the full window and requested application shutdown when the last window closes.
- Made font lookup fail before opening an empty window when no supported font is available.
- Updated the spatial index through a local compatibility layer to remove the affected `heapless` version. See the [security record](docs/SECURITY.md).
