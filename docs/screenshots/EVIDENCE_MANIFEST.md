# Screenshot evidence

## Phase 0 · Native welcome window

Captured on 2026-12-26 from the stripped native executables. The app displayed its own three static labels. No home folder, personal files, other windows or desktop were captured. Each PNG contains a single 640 × 400 client surface, without editing or redaction.

| ID and scope | Capture | Tests and manual inspection | Security inspection | Source commit |
| --- | --- | --- | --- | --- |
| P0-WIN · Windows 11 x64, interactive desktop | [windows-x64.png](00-hello/windows-x64.png) | [smoke_windows.ps1 -Capture](../../tests/smoke_windows.ps1), named responsive child, exact client capture and normal exit. QA and security independently reproduced the image. | [Phase 0](../SECURITY.md#phase-0-inspection), P0-03, P0-04, P0-06 and window privacy | `28be449b0c55b6a99a9d633ba849f053c8e940be` |
| P0-LNX · Linux x64, Ubuntu 26.04.1 in WSL2, isolated X11 server | [linux-x64.png](00-hello/linux-x64.png) | [smoke_linux.py](../../tests/smoke_linux.py), visible child, PID, title, capture, WM_DELETE_WINDOW and normal exit. Repeat run matched the first PNG. | [Phase 0](../SECURITY.md#phase-0-inspection), P0-03, P0-04, P0-06 and X11 isolation | `28be449b0c55b6a99a9d633ba849f053c8e940be` |

Both captures and their smoke tests are recorded in `d137d4dc94688f09d98cc40e3dcf1a6cea156b35`. The source commit identifies the exact app, lockfile, compiler configuration and release driver. The later evidence and workflow commits leave the build inputs unchanged.

[Window tests](../../crates/ferric-ui/src/lib.rs) include `startup_has_a_named_and_bounded_window` and `absent_fonts_fail_before_creating_a_blank_window`. [Application lifecycle](../../crates/ferric-app/src/main.rs) includes `native_close_events_have_an_application_handler`. In each capture a reviewer checked the full product name, greeting, close hint, centering, background, legibility and absence of clipped or unrelated content. The lifecycle tests send native close requests. The printed keyboard hint has no automated keystroke coverage.

### SHA-256

| Artifact | Digest |
| --- | --- |
| Windows x64 executable | `7d2e64c674f80b9645bd5a1cf7dde6eec04a435179812435abb8b1fdee18ea03` |
| Windows x64 PNG | `bc3aa8755f68be65120a16ebbd495c6f1bd0a87792ee40a8c5ac0de8680980df` |
| Linux x64 executable | `e21922602d34b9099b3ac17cfede1caa02134be4dab6324af8dce307d5cee4cd` |
| Linux x64 PNG | `cd00e0d6bd3ae47f702bef7284168ed2257143fba1da883dc9f86c6edf4f078a` |

Follow the [build instructions](../DEVELOPER_GUIDE.md#reproduce-a-build) and [smoke procedures](../../tests/README.md) from a private checkout. Verify the executable digest separately. Compare new images visually when fonts, DPI or graphics drivers differ. The original Windows capture used PrintWindow. The checked-in driver reproduced its bytes. The Linux capture used Xvfb with Mesa software rendering and a lossless conversion of the X11 window dump.

Only the welcome window is evidenced. The [platform matrix](../PLATFORM_MATRIX.md) lists untested configurations. No explorer feature, shell icon, light theme or macOS capture is claimed. Each future feature needs its own rows, test evidence, security record and build revision.
