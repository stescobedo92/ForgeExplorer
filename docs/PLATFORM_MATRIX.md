# Platform matrix

## Local and hosted checks on 2026-12-27

[Phase 2 results](PHASE_2.md) cover Windows x64 D3D11 and Ubuntu x64 under WSL2 with local CPU-only X11. Both passed the one-tab 10k idle RSS check. The Windows cold presentation series is empty. [Metal validation](MACOS_VERIFICATION.md) is configured for Intel and Apple silicon. The [hosted matrix](CI.md) subsequently launched and closed native windows on both Intel and Apple Silicon. The [macOS reader](MACOS_VERIFICATION.md#local-navigation) supports six folder shortcuts, the startup disk and recognized local volumes. Both Apple architectures also have [AppKit navigation captures](screenshots/EVIDENCE_MANIFEST.md#macos-pointer-navigation) from isolated builds with a linked click driver. The ordinary release has a separate launch and shutdown check. The prior results below refer to earlier code.

## Phase 1 local checks on 2026-12-26

| Surface | Windows 11 x64 | Ubuntu 26.04.1 x64 under WSL2 | macOS |
| --- | --- | --- | --- |
| Workspace and stripped binary | 48 tests plus the junction fixture, 13,513,216 bytes | 52 tests, 17,505,488 bytes | Native verification pending |
| [Read-only listings](screenshots/EVIDENCE_MANIFEST.md#phase-1-read-only-navigation) | Local disk picker, drive navigation, history and reparse-point checks | Private XDG profile, disk navigation, folder and file clicks, refresh, paging with 10k and 100k files | On hold |
| [Graphics lifecycle](LINUX_SHUTDOWN.md) | Normal shell exits and 6 complete backend profiles including retests | 70 isolated and 20 integrated clean closes, 10 debugger traces without post-close initialization | On hold |
| [Shell](screenshots/EVIDENCE_MANIFEST.md) | 1120 × 720 at 96 DPI. Pointer navigation, tabs, sidebar, Details, appearance and normal exit | Xvfb and Mesa software rendering. Keyboard navigation and independent histories, sidebar, Details, appearance and normal exit | Pending |
| Scaling | Layout unit checks. One physical scale exercised | 100–300% in 25-point increments on 3840 × 2400. Compact at 200% and 300% on 1920 × 1080 | Retina pending |
| [Identity](ICONS.md) | PE resource, native window icons and a 24 px taskbar icon at a clean path | Desktop file validated, X11 class checked and 24 px icon in Rofi | Eleven ICNS representations decoded off-device. No native bundle or Dock check |
| Names and behavior | Recycle Bin placeholder, current app preference matched at launch | Trash placeholder, reversible dark/light changes on a private test portal | Trash and native window decorations intended |

No operating system preferences were changed. A Windows path reused from the greeting build retained the old taskbar icon. A new path to a byte-identical executable resolved it. The X11 desktop entry has no file parameters. It was staged only for a private launcher test. Actual file access, desktop installation, graphical Wayland sessions, moving a window between differently scaled screens, high contrast, assistive technology and ARM64 remain unverified. At this earlier checkpoint, hosted runs and native Apple verification were awaiting remote approval.

## Phase 0 baseline on 2026-12-26

| Phase 0 check | Windows 11 x64 | Ubuntu 26.04.1 x64 on WSL2 | macOS |
| --- | --- | --- | --- |
| Rust workspace and stripped build | MSVC, 23 tests passed | GNU, 23 tests passed | Dependency graph inspected only |
| Welcome window | [Interactive desktop](screenshots/00-hello/windows-x64.png), normal close | [X11 under Xvfb](screenshots/00-hello/linux-x64.png), normal close | No native run |
| Missing-font fallback | Simulated failed lookup and fallback selection | Same tests and a release launch with an empty Fontconfig catalog | Untested |
| Link at the fixture output root | NTFS junction rejected, outside sentinel intact | Symlink rejected, outside sentinel intact | Untested |
| Hosted CI and ARM64 | Pending | Pending | Pending |

The Windows test sends a native close request. The X11 test sends `WM_DELETE_WINDOW` on an isolated server with Mesa software rendering. Neither test presses the desktop shortcut. Linux Wayland, a physical Linux GPU, macOS AppKit and all installer environments still need native checks. The [evidence manifest](screenshots/EVIDENCE_MANIFEST.md) identifies the exact captured builds.

## Planned platform adaptations

These are the intended full explorer capabilities. See the Phase 1 table for the limited shell checks so far. Keep user actions consistent with the Windows reference. Preserve each host's path identity, security prompts and protected metadata. The [architecture](ARCHITECTURE.md) places native services in `ferric-platform` and the [security plan](SECURITY.md#stride-and-required-evidence) specifies tests.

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
