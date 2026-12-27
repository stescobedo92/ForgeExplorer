# Verification

Run these commands at the root of a trusted checkout. Python 3.11+ and PowerShell 7.3+ are build and test tools. The application's release build does not ship either interpreter.

```sh
python -I tests/check_vendor.py
cargo test --locked --workspace --all-targets
python -I tests/check_warp.py
python -I scripts/check-advisories.py --test
python -I scripts/check-advisories.py
cargo audit
cargo deny --locked check
```

The graph check runs Cargo metadata without a platform filter. It verifies actual dependency edges, exact Warp revision, MIT declarations, disabled UI features, local adapter paths, license scope and the security floor for heapless. Eight tests cover the real graph and in-memory mutations. The check cannot establish the provenance of embedded assets or prove how a running process handles data. See [security](../docs/SECURITY.md) and [license review](../docs/DEPENDENCIES_AND_LICENSES.md).

## Phase 1 shell checks

After building the release, run `python -I tests/security_cli.py` to check 14 invalid invocations. The test supplies a private temporary profile to each child. It checks for exit code 2, a fixed diagnostic and no files left in that profile.

The shell tests exercise Windows mouse messages and isolated Linux X11 keyboard events. Both check a second tab, navigation, Details and theme transitions. Windows checks This PC without visiting personal known folders. Linux resolves Desktop inside a temporary profile. [Seven color samples](shell_frames.json) check the active tab, selection, panes and theme. Both drivers verify the Details pane appears and disappears.

The tests save lossless PNGs in a new `target/smoke-<id>` folder after clean exits. Check the light, dark, tabs, hidden navigation and Details images for clipping, text, glyphs and alignment. Pixel samples alone cannot establish visual quality or accessibility. Use `-DebugBuild` on Windows or `--debug-build` on Linux for local diagnosis. Keep release evidence separate. The original lifecycle commands below also work without shell checks.

### Reference Home layout on Windows

Run `pwsh -NoProfile -File tests/smoke_windows.ps1 -Shell -HomeLayout -Capture` on a desktop with room for the full 1120 × 720 client at 96 DPI. It checks the Home list, grid, Quick access and Recent sections, restores each layout and compares the System palette with the current Windows application preference. It reads only `AppsUseLightTheme` and makes no registry changes. Keep the personal System capture local. The [System examples](../docs/screenshots/EVIDENCE_MANIFEST.md) come from a private Linux test portal.

The first list probe overlapped the hover color on the Recent heading. A second run counted 47 blue pixels when Recent was collapsed. The sampling area now ends above the header. Its size and color thresholds are unchanged. The complete retest and independent repetition passed.

## Windows release smoke test

Use an interactive desktop with the default Cargo target directory.

```powershell
python -I scripts/build-release.py
pwsh -NoProfile -File tests/smoke_windows.ps1 -Shell -Capture
pwsh -NoProfile -File tests/smoke_windows.ps1
```

The test launches its own copy, waits up to 30 seconds for the named window, verifies that it responds after one second, requests a normal close and requires exit code 0 within ten seconds. A hung child causes failure and cleanup. Without `-Shell` this checks lifecycle only. Inspect the [actual screenshot](../docs/screenshots/EVIDENCE_MANIFEST.md) for rendered content. These timeouts do not measure interactive startup latency.

`-Shell` checks the DPI of a stable client at least 760×360 logical pixels in size. It compares both native window icons returned by `WM_GETICON` with the checked-in ICO. All clicks target the verified child's client handle. Omitting `-Capture` keeps the checks in memory.

For the optional taskbar image, use `pwsh -NoProfile -File tests/smoke_windows.ps1 -Shell -Capture -Taskbar` only on a clean, private English Windows 11 desktop at 100% primary scale. Close other copies first. Explorer retained the older generic icon at a reused build path during testing. The opt-in test launches a byte-identical copy from a fresh path, verifies SHA-256 before and after and removes the verified copy on exit. This exercises a clean launch and leaves the system cache untouched. It does not prove an existing cached icon refreshed.

The test requires a new, unique Explorer button with the exact executable path and single-window label. It checks the child, button and hit targets before and after reading the central 32×32 screen pixels, then compares them with the icon artwork. Transparent overlays can escape hit testing. Keep the desktop clear and inspect the result locally before sharing. This option is disabled in CI.

To capture the default appearance, run `pwsh -NoProfile -File tests/smoke_windows.ps1 -Capture`. Use the matching Phase 0 executable when reproducing the original welcome screen. The test verifies the child window's title and process ID, captures just its client area and saves a lossless PNG to a fresh `target/smoke-<id>/windows-x64.png` after a clean exit. Capture has a ten-second timeout. Compare the result with the checked-in image visually. Font and DPI differences can change the file hash on another machine.

## Linux release smoke test

Use the X11 packages in [CI](../.github/workflows/ci.yml). Run the test in a fresh virtual display. A window's reported process ID is a test selector and cannot authenticate another client on a shared X server.

```sh
python3 -I scripts/build-release.py
timeout 70s xvfb-run -a -s '-screen 0 1280x800x24 -nolisten tcp' \
  dbus-run-session -- /usr/bin/python3 -I tests/smoke_linux.py --shell
timeout 70s xvfb-run -a -s '-screen 0 1280x800x24 -nolisten tcp' \
  dbus-run-session -- /usr/bin/python3 -I tests/smoke_linux.py
```

The test waits for the named child window, captures that window via X11, sends the window manager close protocol and requires exit code 0. Inspect the PNG under `target/smoke-*/` for text and alignment. Xvfb with software rendering does not exercise Wayland or native GPU performance.

The driver checks the private `xvfb-run` authority file and requires an empty display before each launch. `--shell` focuses the child and sends key events directly to its verified X11 window. It reopens the closed tab and checks Back, Forward and Up in the restored history. The default scale is 100%. Run the scale matrix below to verify that the 1120×720 logical client and its controls scale correctly. Only the child receives `WINIT_X11_SCALE_FACTOR`.

```sh
for scale in 100 125 150 175 200 225 250 275 300
do
  timeout 70s xvfb-run -a -s '-screen 0 3840x2400x24 -nolisten tcp' \
    dbus-run-session -- /usr/bin/python3 -I tests/smoke_linux.py --shell --scale "$scale" || exit 1
done
```

To reproduce the smaller-screen regression, repeat the loop with `for scale in 200 300` and `-screen 0 1920x1080x24`. At 200% the client must fit in 1840×920 physical pixels. At 300% it must fit in 1800×840. Both runs also exercise the compact navigation rail.

### Live System appearance on Linux

Use the X11 test packages above, `dbus-daemon`, `python3-gi` and `gir1.2-glib-2.0`. From a trusted checkout run

```sh
timeout 45s xvfb-run -a -s '-screen 0 1280x800x24 -nolisten tcp' \
  /usr/bin/python3 -B tests/theme_linux.py
```

The driver starts a fresh private bus with a temporary Unix socket and no service activation. It verifies the daemon PID before registering the test portal. Each Settings read must come from the release child. The fixture changes only its own color preference and emits the [Settings portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Settings.html) signal. It never writes desktop settings or registers on the host bus.

One `--theme=system` window must repaint dark, then light, then dark again. The driver checks seven client colors at each step, requires byte-identical restored dark pixels and a normal exit. Inspect `linux-system-dark.png` and `linux-system-light.png` in the printed folder for the System label. The local release passed twice with identical image hashes, including a run with unusable inherited bus addresses. This verifies the application's response to a controlled portal, without testing a desktop environment's own portal implementation.

### Linux launcher

Use Rofi 2.0.0, `python3-xlib`, Netpbm, `desktop-file-utils`, `hicolor-icon-theme`, `xwd` from `x11-apps`, Xvfb, `xauth` and `dbus-run-session`. Run from the project root.

```sh
timeout 35s xvfb-run -a -s '-screen 0 1280x800x24 -nolisten tcp' \
  dbus-run-session -- python3 tests/smoke_launcher_linux.py
```

The driver stages only this project's desktop entry and hicolor icons under a temporary profile, then captures Rofi's desktop-entry browser. Check `target/smoke-<id>/linux-launcher.png` for one Ferric Files result and a clear 24-pixel icon. The local capture showed both. The test never activates the entry. Application startup is checked separately.

## Phase 1 local release results

Windows 11 x64 passed the lifecycle, shell and taskbar runs at 96 DPI with a 1120×720 client. Both native icon sizes matched the ICO. Visual review confirmed a 24-pixel Ferric icon inside the 32×32 taskbar capture. The executable was 13,433,856 bytes with SHA-256 `11c7527e449fbc06ca4f0cf21354c29524d195e766bb5747c3b542d0b691d633`.

Linux x64 ran under Ubuntu 26.04 in WSL2, using a fresh Xvfb and software rendering. The executable was 17,468,720 bytes with SHA-256 `10cdd2bef7f1d4805ac6900c3278b2409314111f33de0663487e733cbb28021e`. The default launch closed normally. Each row below passed the keyboard sequence, both themes, on-screen placement and clean exit. The dimensions are physical client pixels.

| Scale | 3840×2400 screen | 1920×1080 screen | 1280×800 screen |
| ---: | ---: | ---: | ---: |
| 100% | 1120×720 | — | 1120×720 |
| 125% | 1400×900 | — | — |
| 150% | 1680×1080 | — | — |
| 175% | 1960×1260 | — | — |
| 200% | 2240×1440 | 1840×920 | — |
| 225% | 2520×1620 | — | — |
| 250% | 2800×1800 | — | — |
| 275% | 3080×1980 | — | — |
| 300% | 3360×2160 | 1800×840 | — |

A dash means the combination was not run. Each shell run reports a fresh folder under the Cargo target directory. The platform prefix is `windows-` or `linux-`, followed by `x64.png` for light, `dark.png`, `tabs.png`, `hidden-nav.png` and `details.png`. The optional Windows image is `windows-taskbar.png`. See the [evidence manifest](../docs/screenshots/EVIDENCE_MANIFEST.md) for retained images. These results do not establish hosted CI, native macOS, Wayland or physical multi-monitor coverage.

## Local Phase 1 performance tests

Run the [Windows allocation profile](../docs/WINDOWS_ALLOCATIONS.md#reproduce) and the [Linux experiments](../docs/LINUX_PROFILING.md) on the stated platforms. The [Windows renderer lab](../docs/RENDERER_EXPERIMENTS.md) needs a trusted, private checkout, Cargo's populated dependency cache, Git, Rust 1.101.0, Python 3.11+ and PowerShell 7.3+ on a native x64 desktop. Use 96 DPI and enough room for 1120 × 720. Keep the desktop idle and use only the releases you built. No process attachment, global environment changes, cold-cache simulation or working-set trimming is required.

Run the Windows experiments serially after compilation. The scripts create exclusive directories under `target`. Start with fresh destinations. Use a separate clean workspace to repeat a build without disturbing evidence. The counter build alone can fetch its [pinned test dependency](../docs/DEPENDENCIES_AND_LICENSES.md#phase-1-local-diagnostics). The renderer builds use frozen input. Do not package these files.

```powershell
python -I scripts/build-release.py
python -I -B tests/diagnostics/test_probes.py
python -I -B tests/diagnostics/build.py
python -I -B tests/diagnostics/renderer.py control
python -I -B tests/diagnostics/renderer.py memory
python -I -B tests/diagnostics/renderer.py deferred

pwsh -NoProfile -File tests/diagnostics/windows.ps1 -Mode allocations
pwsh -NoProfile -File tests/diagnostics/windows.ps1 -Mode interactive
pwsh -NoProfile -File tests/diagnostics/windows.ps1 -Mode transitions
python -I -B tests/diagnostics/pair.py residency
python -I -B tests/diagnostics/pair.py visual
python -I -B tests/diagnostics/pair.py transitions
python -I -B tests/diagnostics/pair.py interactive
python -I -B tests/diagnostics/recovery.py
```

The PowerShell commands emit JSON. The paired tests stage trusted release and test files in private subdirectories, reject 14 malformed CLI inputs per build, then write `target/pair-<mode>/report.json`. The recovery test writes `target/pair-deferred/report.json`. The nine-view shell checks save local captures in ignored output directories. Keep the System preference capture private. The [offline RGB comparison](diagnostics/windows_visual.ps1) accepts capture directory leaf names under `target`. Its optional `-RequireIdentical` fails on any changed RGB channel. All differences count, including hover transitions.

After the [Windows size builds](../docs/WINDOWS_ALLOCATIONS.md#windows-release-size-experiment), verify the six expected executable hashes against the trusted build records. Run `pwsh -NoProfile -File tests/diagnostics/windows.ps1 -Mode matched` with no builds or other tests running. This measures 20 rotated blocks of eight treatments and rechecks image identity for drift. Do not substitute any warm sample, draw callback or empty Home measurement for the cold or medium-folder acceptance tests.

## Adapter, fixture and shell state coverage

```powershell
rustup component add llvm-tools-preview
pwsh -NoProfile -File tests/coverage_windows.ps1
```

On Windows x86-64 with Rust 1.101.0, the Phase 1 run passed 25 tests with no failures or skips. The script uses a dedicated Cargo target and separate raw profiles for each run. It records the LLVM summary and Cargo output under `target/qa/`. Regenerating the report from the merged profile and 12 test executables reproduced every row.

| Measured source | Lines executed | Coverage |
| --- | ---: | ---: |
| command, including integration tests | 74 / 75 | 98.67% |
| markdown_parser | 132 / 132 | 100% |
| rstar-compat | 35 / 35 | 100% |
| string-offset | 61 / 61 | 100% |
| sum_tree, including unit tests | 264 / 267 | 98.88% |
| warp_errors | 11 / 11 | 100% |
| warp_util | 19 / 19 | 100% |
| ferric-fs fixture example | 158 / 174 | 90.80% |
| **Phase 0 scope, 20 tests** | **754 / 774** | **97.42%** |
| ferric-core | 140 / 142 | 98.59% |
| ferric-settings | 50 / 52 | 96.15% |
| **Phase 1 combined, 25 tests** | **944 / 968** | **97.52%** |

The counts include test code. The compiler emitted no branch counts. This run excludes the renderer, startup, scripts in other languages and empty domain crates. It cannot establish coverage for later file operations. Gaps include parts of selecting and closing tabs, Linux-only WSL checks, defensive tree invariants, the fixture CLI entry point and bulk generation, a non-directory error path and the privileged symlink branch. The Windows link test exercised a real NTFS junction on this account. The fixture tool assumes a private build tree with no concurrent writers.

## Read-only listings

Use a trusted checkout and a private interactive desktop. Build with `python -I scripts/build-release.py`. The application has no fixture flags.

On Windows, run the explicitly named junction test in addition to the ordinary Rust tests. The harness creates a real, disposable NTFS junction without elevation. It fails if the selected test does not run. The optional local drive image contains only generic drive labels and letters. The smoke driver verifies the picker before capture and stops saving images before opening the disk.

```powershell
pwsh -NoProfile -File tests/fixtures_windows.ps1
pwsh -NoProfile -File tests/smoke_windows.ps1 -Shell -HomeLayout -Capture -DriveOverview
pwsh -NoProfile -File scripts/measure-windows.ps1 -Interactive
pwsh -NoProfile -File scripts/measure-windows.ps1 -Residency
pwsh -NoProfile -File tests/profile_windows.ps1
```

On Linux use the [Xvfb prerequisites](../docs/LINUX_PROFILING.md#reproduction), a private Xauthority file and an empty display. The XTEST extension supplies pointer events only to the isolated server after child and pointer verification. The fixtures need a local filesystem such as ext4. The XDG home is created afresh. The tool saves fixture-only captures inside the Cargo target directory after a successful exit. Run the generator build first, then create a fresh display for each command.

```sh
cargo build --frozen -p ferric-fs --example fixtures
run_listing_check() {
  timeout 175s xvfb-run -a -s '-screen 0 1280x1024x24 -nolisten tcp' \
    dbus-run-session -- python3 -B tests/browse_linux.py "$@"
}
run_listing_check
run_listing_check --fixture 10k
run_listing_check --fixture 100k
run_listing_check --fixture 10k --paired
```

The first scenario clicks Desktop, a file, a folder and a drive, then checks history and refresh. Each large test checks fixture count, first visible document, resident memory, paging in both directions and Back during refresh. The paired option also measures 30 seconds at Home before loading the directory. For driver coverage use [shutdown and trace checks](../docs/LINUX_SHUTDOWN.md#reproduction). The integrated Linux backend and heap probes require the exact current build digest. The preserved baseline is checked separately for the shutdown comparison and the historical optimization-level comparison.
