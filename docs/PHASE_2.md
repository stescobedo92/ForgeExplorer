# Directory engine and renderer verification

**2026-12-27 · Partial local evidence.** The owner authorized work on Phase 2 alongside the outstanding Phase 1 checks. [Windows cold startup](WINDOWS_COLD.md) still needs 20 independent full boots with a cold-state and first-display witness. This machine supplied zero eligible sessions. [Native macOS](MACOS_VERIFICATION.md) and hosted CI are pending. The [security decision](SECURITY.md#x11-and-directory-inspection) covers the two inspected local executables.

## Builds and scope

Rust 1.101.0, locked dependencies, decimal bytes, stripped release configuration. The isolated Phase 1 build used the production inputs of `85520bb1934809549c728489962bfd4ee68c5beb` in a separate source directory. The integrated binaries use `d5a861344f9d8492b3d1a374cd66ee9cb577311f`. Later changes are tests, workflow wiring and records. No new dependencies. All three images passed the private path scan and 20,000,000-byte limit. All exceed the 12,000,000-byte stretch goal.

| Image | Stripped bytes | SHA-256 |
| --- | ---: | --- |
| Linux x64, Phase 1 X11 | 17,504,480 | `7296a8c0ce783b3804e2f0ff8afd70ffb4fede450644b76aec0eaf5b1168e36c` |
| Windows 11 x64, integrated | 13,466,624 | `79cd5871bc4e33a6c8fe9981dbf161045fd2a4c672c61e6a015ba7451112adb1` |
| Ubuntu 26.04 x64, WSL2, integrated | 17,545,312 | `281a1fb0efc93aee0fcd313d887eed73f13e762fda8a48672e0696a7c8d0280e` |

The app implements read-only navigation, selection, three folder layouts and off-thread natural name ordering. [The architecture](ARCHITECTURE.md#directory-snapshots-and-visible-views) describes the Basic and Details scans, filters, grouping and polling API. Filter and group controls, metadata columns and automatic shell refresh remain pending. [Reviewed images](screenshots/EVIDENCE_MANIFEST.md#x11-software-and-phase-2-views) include the synthetic listing, icons, range selection and two themes.

## Startup and memory

The 1120 × 720 client was measured at 96 DPI. The complete timing blocks each use 20 new processes after calibration. The probes wait for a reversible F6 response in the client. A titled window and a readback of the focused client cannot establish the first physical presentation on a cold machine.

| Environment | Warm F6 client p50 / p95 ms | One tab with 10k files, RSS at 1 / 5 / 15 / 30 s in bytes | 30 s vs 80,000,000 |
| --- | ---: | --- | --- |
| [Windows hardware](measurements/windows-p2-warm.json) | 137.896 / 204.878 | [80,994,304 / 80,826,368 / 79,536,128 / 79,474,688](measurements/windows-p2-medium.json) | Pass by 525,312 |
| Linux isolated Phase 1 | — | [27,140,096 at all four observations](measurements/linux-p1-x11-medium.json) | Pass by 52,859,904 |
| [Linux integrated](measurements/linux-p2-warm.json) | 85.491 / 86.984 | [26,955,776 at all four observations](measurements/linux-p2-medium.json) | Pass by 53,044,224 |

The [Windows medium run](measurements/windows-p2-medium.json) loaded Intel D3D11, DXGI and DirectComposition with no WARP module observed. The default backend was unmodified. Home reached 76,238,848 bytes at 30 s. The listing's before and after readings agreed. The working set peaked at 80,994,304 bytes. After the idle measurements, the first observed F6 took 42.147 ms. Selection, repeated refresh, Back during refresh, Forward and exit passed. The margin is small and depends on the device and workload.

One Windows warm calibration failed. A first warm block timed out at run 17 with ten mismatched focused pixels. An initial medium probe stopped in the Home stage. No partial series contributed to the table. A full calibration, a [separate warm feasibility observation](measurements/windows-p2-feasible.json), a complete unchanged 20-run block and a new full medium run succeeded. The original mismatch was not isolated. A same-boot cold submission failed before launching the client. The p50 and p95 for cold launches are unknown.

On the [previous Linux build](PERFORMANCE.md#phase-1-windows-hardware-follow-up) the comparable 30 s RSS was 152,530,944 bytes. In a separate allocation probe, enumerating Mesa software adapters alone retained about 121,000 KiB even after dropping the instance. The new design releases the driver mappings when the discovery child exits. It only uses WarpUI's CPU scene renderer when both GL and Vulkan identify exclusively CPU devices on local X11. [Probe and override checks](measurements/linux-p2-fallback.json) sampled a transient 144,199,680-byte high-water mark in that child. No child remained at interactive paint. This is a reduction in **idle** memory. Driver discovery still has a substantial temporary cost. The RSS measurement includes all resident pages of the UI process, with no working-set reset or subtraction of shared pages. Xvfb and the observer are separate test infrastructure.

The Linux lab used a private Xvfb display, a temporary HOME and Mesa software Vulkan and GL. The results do not characterize hardware Linux, Wayland, every display resolution or every fallback driver's RSS. Both explicit backend requests and forced probe termination and suspension reached an interactive wgpu client and closed normally. A malformed parent request was rejected. The shutdown suite covered default, GL, Vulkan, GL with the WSL D3D12 bridge and GL under single-CPU affinity. All [48](measurements/linux-p2-burst.json) and [12](measurements/linux-p2-burst-gl.json) repeated exits passed. [Four traces](measurements/linux-p2-trace.json) and [one restricted trace](measurements/linux-p2-trace-gl.json) found no new teardown threads or residual workers.

## Real directories

Five release runs per size on local NTFS or WSL ext4. Median milliseconds exclude creation of synthetic files. The first 512 entries are included in the complete Details scan. The last column covers filtering, sorting by size and grouping together. The worker benchmark checks order, count and grouping on real files with hostile and non-Unicode names.

| Worker and count | First page | Details scan | Natural sort | Filter, sort, group |
| --- | ---: | ---: | ---: | ---: |
| [Windows 10k](measurements/windows-p2-worker.json) | 0.974 | 6.257 | 3.881 | 1.152 |
| Windows 100k | 9.667 | 72.941 | 49.507 | 14.024 |
| [Linux 10k](measurements/linux-p2-worker.json) | 0.911 | 12.779 | 2.157 | 0.536 |
| Linux 100k | 0.921 | 132.926 | 30.921 | 8.035 |

Every 100k worker sort completed under 200 ms. Every 10k worker scan plus sort completed under 500 ms. The interactive probes are separate from these worker timings.

- [Windows 10k](measurements/windows-p2-medium.json) showed rows in 45.276 ms. [Linux 10k](measurements/linux-p2-medium.json) showed rows in 29.776 ms. Both meet the 100 ms client observation threshold. [Linux 100k](measurements/linux-p2-large.json) showed rows in 41.388 ms against 150 ms and used 29,642,752 bytes at 30 s.
- The [10k](measurements/linux-p2-views.json) and [100k](measurements/linux-p2-views-large.json) GUI runs each passed 26 checks. Two identical reads with the completed count appeared within 117.601 and 288.757 ms of selection. Two matching frames with ascending names appeared within 116.916 and 120.594 ms of clicking Sort. These observations include polling and readback. [Navigation](measurements/linux-p2-nav.json) and [isolated Phase 1 navigation](measurements/linux-p1-x11-nav.json) both verified files, nested folders, drives and refresh.
- Window responsiveness within 50 ms throughout a 100k scan, display-rate scrolling, Windows 100k GUI measurements and physical GPU behavior on Linux still need observations. A worker median cannot certify any of them.

## Reproduction

[Commands and fixtures](../tests/README.md#local-directory-and-renderer-checks) distinguish isolated observations, synthetic protocol tests and UI tests. The offline [evidence checks](../tests/check_phase2.py) verify the recorded samples against fixed thresholds. The Windows command for the interactive medium test is `pwsh -NoProfile -File tests/diagnostics/windows_medium.ps1 -CandidateSha256 79cd5871bc4e33a6c8fe9981dbf161045fd2a4c672c61e6a015ba7451112adb1 -ExerciseRefresh`. Reference timings use `pwsh -NoProfile -File scripts/measure-windows.ps1 -Interactive`. Keep binary hashes fixed within a series.

## Verification scope

- `cargo test --frozen --workspace --all-targets` passed 75 tests on Windows and 77 on Linux. Windows ran the junction fixture and the release benchmark separately. Linux ran the benchmark separately. Every designated separate case passed. Formatting, workspace Clippy with warnings denied, documentation with warnings denied, and 14 malformed launch attempts per OS passed. The external Core dependency still emits four compiler warnings in the Clippy build. Release logs include twelve upstream warnings.
- Linux passed nine renderer tests, seven cursor-theme tests and five recorded-evidence checks. The Windows test host also passed the five evidence checks, six vendor checks, five synthetic cold tests, three synthetic macOS tests, the native Windows shell and drive smoke test and the four size boundaries. Workflow lint passed locally. Synthetic protocol tests provide no native macOS result.
- [LLVM line counts per crate](measurements/windows-p2-coverage.json) include test code and the two special fixtures. Core reached 890/920 (96.74%), filesystem 590/649 (90.91%), settings 50/52 (96.15%) and platform 205/705 (29.08%). Total for the instrumented subset was 2,489/3,100 (80.29%). The instrumented test processes never enumerate real user folders and do not initialize the interactive Direct3D transport. That leaves native folder lookup, device creation, driver failure paths, drawing and presentation partly or wholly outside this coverage measurement. The separate uninstrumented UI and failure-injection checks do not contribute lines to these counts. The target of 90% for security-critical native paths remains outstanding. There is no new Linux coverage claim.
