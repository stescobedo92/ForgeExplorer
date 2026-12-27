# Phase 0 verification

Run these commands at the root of a trusted checkout. Python 3.11+ and PowerShell 7.3+ are build and test tools. The application's release build does not ship either interpreter.

```sh
cargo test --locked --workspace
python -I tests/check_warp.py
python -I scripts/check-advisories.py --test
python -I scripts/check-advisories.py
cargo audit
cargo deny --locked check
```

The graph check runs Cargo metadata without a platform filter. It verifies actual dependency edges, exact Warp revision, MIT declarations, disabled UI features, local adapter paths, license scope and the security floor for heapless. Eight tests cover the real graph and in-memory mutations. The check cannot establish the provenance of embedded assets or prove how a running process handles data. See [security](../docs/SECURITY.md) and [license review](../docs/DEPENDENCIES_AND_LICENSES.md).

## Windows release smoke test

Use an interactive desktop with the default Cargo target directory.

```powershell
python -I scripts/build-release.py
pwsh -NoProfile -File tests/smoke_windows.ps1
```

The test launches its own copy, waits up to 30 seconds for the named window, verifies that it responds after one second, requests a normal close and requires exit code 0 within ten seconds. A hung child causes failure and cleanup. This checks lifecycle only. Inspect the [actual screenshot](../docs/screenshots/EVIDENCE_MANIFEST.md) for rendered content. These timeouts do not measure interactive startup latency.

To reproduce the Windows x64 evidence, run `pwsh -NoProfile -File tests/smoke_windows.ps1 -Capture` on the same release. The test verifies the child window's title and process ID, captures just its client area and saves a lossless PNG to a fresh `target/smoke-<id>/windows-x64.png` after a clean exit. Capture has a ten-second timeout. Compare the result with the checked-in image visually. Font and DPI differences can change the file hash on another machine.

## Linux release smoke test

Use the X11 packages in [CI](../.github/workflows/ci.yml). Run the test in a fresh virtual display. A window's reported process ID is a test selector and cannot authenticate another client on a shared X server.

```sh
python3 -I scripts/build-release.py
timeout 70s xvfb-run -a -s '-screen 0 1280x800x24 -nolisten tcp' \
  dbus-run-session -- /usr/bin/python3 -I tests/smoke_linux.py
```

The test waits for the named child window, captures that window via X11, sends the window manager close protocol and requires exit code 0. Inspect the PNG under `target/smoke-*/` for text and alignment. Xvfb with software rendering does not exercise Wayland or native GPU performance.

## Adapter and fixture coverage

```powershell
rustup component add llvm-tools-preview
pwsh -NoProfile -File tests/coverage_windows.ps1
```

On Windows x86-64 with Rust 1.101.0, 20 tests passed with no failures or skips. The script uses a dedicated Cargo target and separate raw profiles for each run. It records the LLVM summary and Cargo output under `target/qa/`.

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
| **Combined** | **754 / 774** | **97.42%** |

The counts include test code. The compiler emitted no branch counts. This run excludes UI, startup, scripts in other languages and empty domain crates. It cannot establish coverage for later file operations. Uncovered lines include Linux-only WSL checks, defensive tree invariants, the fixture CLI entry point and bulk generation, a non-directory error path and the privileged symlink branch. The Windows link test exercised a real NTFS junction on this account. The fixture tool assumes a private build tree with no concurrent writers.
