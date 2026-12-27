# Platform matrix

## Verified on 2026-12-26

| Phase 0 check | Windows 11 x64 | Ubuntu 26.04.1 x64 on WSL2 | macOS |
| --- | --- | --- | --- |
| Rust workspace and stripped build | MSVC, 23 tests passed | GNU, 23 tests passed | Dependency graph inspected only |
| Welcome window | [Interactive desktop](screenshots/00-hello/windows-x64.png), normal close | [X11 under Xvfb](screenshots/00-hello/linux-x64.png), normal close | No native run |
| Missing-font fallback | Simulated failed lookup and fallback selection | Same tests and a release launch with an empty Fontconfig catalog | Untested |
| Link at the fixture output root | NTFS junction rejected, outside sentinel intact | Symlink rejected, outside sentinel intact | Untested |
| Hosted CI and ARM64 | Pending | Pending | Pending |

The Windows test sends a native close request. The X11 test sends `WM_DELETE_WINDOW` on an isolated server with Mesa software rendering. Neither test presses the desktop shortcut. Linux Wayland, a physical Linux GPU, macOS AppKit and all installer environments still need native checks. The [evidence manifest](screenshots/EVIDENCE_MANIFEST.md) identifies the exact captured builds.

## Planned platform adaptations

No service in this table is available in the welcome window. Keep user actions consistent with the Windows reference. Preserve each host's path identity, security prompts and protected metadata. The [architecture](ARCHITECTURE.md) places native services in `ferric-platform` and the [security plan](SECURITY.md#stride-and-required-evidence) specifies tests.

| Area | Windows | Linux | macOS |
| --- | --- | --- | --- |
| Locations and identity | Known folders, native UTF-16, long paths and UNC | XDG user folders, byte-preserving names, mounted locations | Finder locations, volume identity and volume-specific name comparison |
| Volume and network actions | Shell volume properties and safe ejection | Mount table, removable volumes and desktop eject service | Workspace volume notifications and ejection |
| Deletion and restore | Shell Recycle Bin, with explicit eligibility checks | Per-volume freedesktop Trash with restore metadata | Native Trash with restore evidence, document unavailable Finder actions |
| Associations and icons | Shell association picker and native icon lookup | Desktop application database and freedesktop icon theme | NSWorkspace associations and icons |
| Transfer and drag | Native file data objects, cut effects and OLE | X11 and Wayland clipboard and drag protocols | Pasteboard file URLs and native drag sessions |
| Protection and privileges | Preserve Mark of the Web. Require OS approval for elevation. | Respect mode bits, ACLs, mount restrictions and portal consent. | Preserve quarantine. Review sandbox scope and entitlements. |
| Access and presentation | UI Automation, per-monitor DPI and high contrast | AT-SPI, desktop theme and fractional scale | AppKit accessibility, VoiceOver and Retina |
| Distribution | Signed when configured, portable ZIP and installer | Desktop entry, portable tarball, deb and RPM | App bundle with Info.plist, DMG and configured signing and notarization |

For each implemented action, record the native platform, permission model, successful scenario, denial or interruption, security review, test name and screenshot. Missing native support needs a documented reason and a safe alternative. A Trash failure must never silently switch to permanent deletion.
