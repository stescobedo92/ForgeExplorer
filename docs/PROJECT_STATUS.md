# Ferric Files status

**2026-12-27 · Phase 1 and Phase 2 remain open.** The [first hosted matrix](CI.md) exposed a font binding mismatch on macOS and a missing runtime package on Ubuntu. Both corrections are in the repository. See the [Actions runs](https://github.com/stescobedo92/ForgeExplorer/actions) for outcomes by revision. [Local measurements](PHASE_2.md) distinguish the initial builds and subsequent directory refresh checks. [Windows cold presentation](WINDOWS_COLD.md) has 0 of 20 eligible boots. The [security review](SECURITY.md#native-pointer-tests-and-cold-measurement-controls) covers only the inspected changes.

The initial working directory was empty. `git status` reported no repository. A new repository was initialized on `main` in the owner's existing ForgeExplorer directory. The application is named Ferric Files. The owner approved [the private origin](https://github.com/stescobedo92/ForgeExplorer). Local `main` tracks `origin/main`. No package or release tag exists.

The [desktop D-Bus update](SECURITY.md#desktop-bus-advisory) addresses a new RustSec advisory. The graph now contains 605 packages with seven reviewed maintenance notices, five on desktop targets. Counts in the earlier gate records refer to those revisions.

## What runs

The native shell supports Home, six local folder shortcuts, [drive navigation](screenshots/01-gpu/windows-drives.png), Back, Forward, Up, Refresh and independent tab histories. [Large directories](screenshots/EVIDENCE_MANIFEST.md#x11-software-and-phase-2-views) have virtual rows, icons, natural name sorting, keyboard and modifier selection. The worker API supports optional metadata, filtering, grouping and debounced polling. Windows, Linux and macOS monitor the visible local folder and refresh on detected timestamp changes. The [Mac click sequence](MACOS_VERIFICATION.md#pointer-and-window-verification) uses a private home and a temporary read-only disk. [Window evidence](screenshots/EVIDENCE_MANIFEST.md#macos-pointer-navigation) covers Apple Silicon and Intel. Additional columns, filter and group controls, file operations, search, networking and persistence are outstanding.

| Phase | Section 5 scope or gate | State |
| --- | --- | --- |
| 0 | Rust 1.101.0, edition 2024, WarpUI research, eight application crates, compatibility libraries, fixture generator, native startup | Local checks passed. See [native macOS evidence](MACOS_VERIFICATION.md). |
| 1 | 5.1, 5.2, 5.10 and limited 5.11 local read-only browsing | [Local gate record](#phase-1-local-gate). Cold timing and physical platform verification pending. See the [X11 and Windows retest](PHASE_2.md). |
| 2 | 5.3 and 5.4 directory model, watching, virtualized views and selection | [Local implementation in progress](PHASE_2.md). Physical frame pacing and platform acceptance outstanding. |
| 3 | 5.1, 5.2 and 5.11 tabs, navigation and session state | Planned |
| 4 | 5.3, 5.4 and 5.8 view modes, columns, previews and details | Planned |
| 5 | 5.5 operations, conflict handling, progress and undo | Planned |
| 6 | 5.4 and 5.6 shell actions, clipboard, drag and drop, properties | Planned |
| 7 | 5.7, 5.9 and 5.11 ZIP, search, drives, network and trash | Planned |
| 8 | 5.10 settings, accessibility and localization | Planned |
| 9 | All performance and size budgets | Baselines only |
| 10 | Full ASVS review, negative tests and fuzzing | Initial threat model only |
| 11 | Installers, checksums, SBOM, signing, draft release and final guides | Publication blocked in preflight |

[Architecture](ARCHITECTURE.md) defines state transitions, cancellation, background work and trust boundaries. The [WarpUI report](WARPUI_CAPABILITY_REPORT.md) covers widgets, text, rendering, native gaps and six mandatory upstream dependencies replaced locally. [Dependency review](DEPENDENCIES_AND_LICENSES.md) records the exact Git pin, the inventory and remaining license work. The [platform matrix](PLATFORM_MATRIX.md) distinguishes runtime evidence from design decisions.

## Phase 1 local gate

### Current local follow-up

- [Performance and size](PHASE_2.md) and [test procedures](../tests/README.md#local-directory-and-renderer-checks) cover the separate X11 renderer, integrated application and two real fixture sizes. The [manifest](screenshots/EVIDENCE_MANIFEST.md#x11-software-and-phase-2-views) records the inspected windows.
- Runtime commits are `85520bb`, `aa8247a` and `d5a8613`. The last two add the directory engine and the interactive views. The controlled Windows collector is in `dda1a62` and the native Mac observer in `ad1ab3b`.
- No phase gate has closed on these measurements alone. The entries below are historical results tied to their respective earlier binaries.

### Previous hardware follow-up

- [Renderer and startup](WINDOWS_HARDWARE.md) · The eligible local Intel UHD 770 uses the WarpUI D3D11 transport. The original wgpu path handles overrides, unavailable devices and failures. Eight injected and control cases passed. GL and the default release matched across nine stable Home states. The [manifest](screenshots/EVIDENCE_MANIFEST.md#phase-1-hardware-and-memory) records ten reviewed screenshots including the taskbar icon, a drive overview and the synthetic Linux listing.
- [Local performance](PERFORMANCE.md#phase-1-windows-hardware-follow-up) · Windows V7 warm focused-client p50/p95 was 231.313/248.850 ms over 20 launches. The two 10k workloads stayed below 80,000,000 bytes at 15 and 30 s. Both peaks exceeded the idle target. Linux software rendering used 152,530,944 and 152,289,280 bytes at 30 s. The 20 controlled cold presentations, native Linux GPU evidence and high-DPI timing follow-up remain open. Both binaries met the 20 MB size limit and missed the 12 MB stretch target.
- [Test guide](../tests/README.md#windows-hardware-recovery-and-session-timing) · Windows passed 53 workspace tests and one separate junction case. Linux passed 55 workspace tests. Both passed frozen Clippy with warnings denied, 14 rejected CLI cases each and four standalone rendering tests each. Cargo reported 12 upstream warnings during release builds and four while linting the patched Core dependency. Seven Linux cursor-theme tests passed after replacing an unavailable upstream test fixture. Linux passed 20 more shutdown checks. [Independent security review](SECURITY.md#phase-1-windows-hardware-review) passed locally. Two historical Low findings remain. Earlier binaries containing the unverified font remain on hold.
- Runtime changes are in `ee90d89`, `5ef5dfd` and `7baf121`. The [local test tools](../tests/diagnostics) are in `ee9f22f`. Local workflow lint passed. No remote, hosted run or distribution was authorized.

### Earlier read-only browsing record

- The owner requested real files and drives in Phase 1. Click **This PC** to choose a disk, or a shortcut to list local entries. This limited reader does not start the full Phase 2 engine.
- [Renderer changes](../vendor/README.md) preserve hardware preference, backend order, explicit masks and fallback. [Two Linux shutdown reproductions](LINUX_SHUTDOWN.md) led to 90 clean closes on repaired builds. The original intermittent SIGSEGV has no faulting stack.
- [Current measurements](PERFORMANCE.md#phase-1-local-listing) include two completed Windows blocks and one Linux block of 20 warm launches each. Serial Windows focused-client p95 was 444.728 ms and Linux p95 was 151.532 ms. Cold presentation remains unverified. RSS rose from 188,383,232 bytes at Home to 192,581,632 with 10,000 files in a paired Linux process. The hard cap remains 80,000,000 bytes. Stripped Windows and Linux binaries are below 20,000,000 bytes and above the 12,000,000-byte stretch goal.
- Windows passed 48 standard Rust tests and a separate real junction test. Linux passed 52 Rust tests. Both passed frozen Clippy with warnings denied, documentation builds, vendor and graph checks, 14 invalid CLI cases each and release path scans. Windows pointer checks and private Linux X11 mouse and keyboard checks passed. Linux shell checks also passed at 150% and 300%.
- [The independent inspection](SECURITY.md#phase-1-shutdown-and-read-only-navigation) closed three Medium findings. Two Low issues and one Informational question remain across phases. Local workflow lint passed. The requested remote and platform holds remain in effect.

The local series includes renderer patch `ccbc422d0d5d7120a31ea30cd4e1b86772971abd`, application and UI tests `6b6912b7d92c0489dc6b1eb0c68df9310861a9e0`, and measurement artifacts `b733ea4d5045fcff1e8b7dbd904561980777b272`. The independent verifier checked the 11 new performance reports, all 60 completed warm launch samples, the 15 shutdown records and five [unaltered PNGs](screenshots/EVIDENCE_MANIFEST.md#phase-1-read-only-navigation).

### Earlier shell record

The [evidence manifest](screenshots/EVIDENCE_MANIFEST.md#phase-1-shell) links nine groups to 20 original screenshots, tests, build hashes and [OWASP inspection 1](SECURITY.md#phase-1-inspection). Both releases came from `6fb3e8ef4a941100e00056b69044d7961ebbd485`. The [user guide](USER_GUIDE.md) describes the controls and the [test guide](../tests/README.md) lists setup and exact invocations.

| Gate | Local result |
| --- | --- |
| Workspace | Windows x64 35 tests, Linux x64 36. No failures or ignored tests. Formatting, all-target Clippy with warnings denied, debug builds and Rustdoc passed. |
| Coverage | Windows LLVM reported 944/968 lines across 25 tests in the measured subset. Core 98.59%, settings 96.15%. This excludes the GUI, native display adapter and unimplemented domains. |
| Release and dependencies | Both path scans passed. Eight graph tests, three advisory-policy tests, three path regressions and six size cases passed. Seven new direct edges, no new external package. The 603-row inventory matched. |
| Local CI checks | Four workflow files passed Actionlint. Benchmark harnesses passed 29 Windows and 30 Linux tests. No Criterion timing result yet. Hosted CI and security runs have no result. |
| Inputs and artwork | All 14 malformed invocations per OS exited 2 with fixed diagnostics and no profile output. Six artwork tests per OS and deterministic export comparison passed. Seven ICO, eleven ICNS and nine PNG frames verified. |
| Windows shell | Native icons, taskbar at a clean path, tabs, location changes, panes, Home list and collapsible groups, theme cycling and current OS appearance passed. Explorer retained the Phase 0 icon at the reused path. No cache clearing. |
| Linux shell | WSL2, X11, Xvfb and Mesa. Nine 100–300% scales plus compact 200% and 300% passed. A private portal drove dark → light → identical dark in a single System window. Rofi showed the staged 24 px mark. |
| Security | Local PASS for the two hashes only. No open Critical, High or Medium. Low P1-01 Details crash fixed and retested. Low P0-02 maintenance notices and Informational P0-04 Roboto provenance remain. Audit covered 618 packages and 1,691 advisories with zero known vulnerabilities. Deny had zero errors and 51 warnings. |

### Review and corrections

Review found a shifted-key startup panic, invisible monochrome icons, a nonfinite Details spacer, off-screen tab handles retained across overflow, and a 3360 × 2160 window on a 1920 × 1080 X11 display. The binding parser regression, white-mask check, pane open/close tests, 10,000-step tab retention test and compact 1800 × 840 client test all passed after correction. In three live stress cycles, 256 new tabs overflowed the strip and closed back to the original Desktop tab. The verifier repeated this on the same build. See [tab memory](PERFORMANCE.md#tab-retention-under-repeated-overflow).

### Size and performance bugs

| Release | Bytes stripped | Warm F6 response p50 / p95 over 20 runs | Idle RSS at 30 s, one Home tab |
| --- | ---: | ---: | ---: |
| Windows 11 x64 | 13,433,856 | 379.485 / 416.452 ms | 161,792,000 bytes |
| Ubuntu x64 in WSL2 | 17,468,720 | 101.172 / 110.054 ms | 158,154,752 bytes |
| macOS and ARM64 | Pending | Pending | Pending |

Both builds meet the 20 MB cap and miss the 12 MB stretch goal. The [performance record](PERFORMANCE.md#phase-1-shell-measurements) includes raw observations and the protocols. The 300 ms cold interactive and 80 MB one-tab medium-folder requirements remain unchanged. There is no exception.

- **Startup remains open.** Windows p95 exceeded 300 ms even with warm caches. A second series alternating the original and earlier font initialization in 20 pairs gave p95 337.288 and 345.918 ms respectively. Only eight pairs improved. The added thread was rejected. Next, trace startup to presentation on physical hardware and repeat across 20 controlled cold sessions.
- **Memory remains open.** Total RSS exceeds 80 MB on an empty shell on both systems. Windows image sampling found most of the increase outside loaded modules. Linux software graphics and LLVM mappings accounted for 82.38 MB in one profile. Compare identical window sizes, allocation stacks and hardware renderers before changing graphics selection. Preserve fallback paths. Repeat with a defined medium folder once directory browsing exists.
- **Platform acceptance remains open.** Validate physical multi-monitor behavior, high contrast, Wayland, macOS, ARM64 and accessibility on their actual environments. Hosted checks and native macOS work are deferred at the owner's request. Phase 2 had not started at this checkpoint.

### Local performance follow-up

The [allocation and rendering review](PERFORMANCE.md#phase-1-renderer-and-allocation-review) compares six Windows backend requests, three Linux requests and alternate builds. Total resident memory on the unrestricted shell remained above 80 MB on each host. DX12-only and the experimental DX12-first policy each measured below 80 MB on an empty Home tab on Windows. Neither has a medium-folder measurement. The latter selected software rendering, changed pixels, slowed repeated input and passed only the tested fallback cases. It remains a private experiment. The [Linux investigation](LINUX_PROFILING.md) also records two unresolved shutdown failures. No code from these experiments was promoted to the product.

In the [last interleaved Windows test](RENDERER_EXPERIMENTS.md#interleaved-windows-comparison), every warm launch missed 300 ms. On the unmodified release the p50 / p95 was 376.744 / 547.476 ms. Keep the 300 ms and 80 MB limits unchanged. The cold-session test still requires controlled starts, and the real medium-folder test depends on the directory model. Phase 2, native macOS and hosted verification were on hold at this checkpoint. See the [diagnostic security review](SECURITY.md#phase-1-profiling-review).

## Phase 0 review record

The architecture and UI reviews identified an initially misaligned greeting and a last-window shutdown problem. The layout now fills both axes. The bootstrap handles final closure. A failed font lookup exits with an actionable message before opening a blank window. The host smoke tests and independent image checks passed after those corrections.

The filesystem review covered only [synthetic fixtures](../scripts/fixtures.rs). QA exercised exclusive creation, invalid arguments and attempts to redirect output through links. The Windows 100k run initially ended early. Another attempt outside the checkout was denied before output creation. A fresh private directory beneath the build tree succeeded without an elevation request or permission changes. The final Windows 100k run and Linux 10k and 100k runs verified every generated name, text and modification time, then removed their own data. Windows also passed demo and 10k generation. Those checks measure fixture correctness. No folder enumeration or rendering speed has been demonstrated.

### Reproduction and results

Run from the repository root after the [developer setup](DEVELOPER_GUIDE.md). Use `python3` on Linux. Full procedures and coverage exclusions are in [tests](../tests/README.md). Check the [matrix runs](CI.md) separately from these local records.

| Commands or checks | Result |
| --- | --- |
| `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --frozen -- -D warnings`, `cargo doc --workspace --frozen --no-deps` | Passed on Windows and Linux. Rustdoc warnings denied. |
| `cargo test --workspace --frozen` | 23 passed, 0 failed, 0 ignored on each system, including 4 fixture tests. |
| `pwsh -NoProfile -File tests/coverage_windows.ps1` | 20 tests, 754/774 lines for adapters and fixture code including tests. Branch coverage unavailable. Empty domain crates have no coverage claim. |
| `python -I tests/check_warp.py` and `python -I scripts/dependency-inventory.py` | 8 tests passed. The 603-row external inventory matched on both hosts. |
| `python -I scripts/check-advisories.py --test` and `python -I scripts/build-release.py --test` | 3 advisory and 3 path regression tests passed. |
| `python -I scripts/build-release.py`, then `--check-only` | Both native executables passed the path scan. |
| `pwsh -NoProfile -File scripts/ci/test-size.ps1` | 6 cases passed including hard links and symlinks. |
| `pwsh -NoProfile -File tests/smoke_windows.ps1 -Capture` and [Linux X11 launch](../tests/README.md#linux-release-smoke-test) | One visible window per run, exit code 0. Repeated captures matched both PNGs. A separate Linux run without fonts exited 1 with the expected Noto Sans instruction. |
| `cargo bench --workspace --frozen -- --test` on Linux | 17 passed, 0 failed. No Criterion timing targets exist yet. |
| `actionlint`, workflow permission regression and Gitleaks | Four workflows linted. Two intentionally invalid permission cases rejected. Staged scans clean. |

### Size and performance

| Stripped release | Measured bytes | 20,000,000 cap | 12,000,000 stretch |
| --- | ---: | --- | --- |
| Windows x64 | 10,660,352 | Pass | Pass |
| Linux x64, WSL2 | 15,313,592 | Pass | Miss by 3,313,592 |
| macOS and all ARM64 builds | Unmeasured | Open | Open |

[Performance data](PERFORMANCE.md) includes the reference hardware and raw observations. Twenty warm Windows launches to a responsive title gave p50 241.186 ms and p95 320.361 ms. Two exceeded 300 ms. Median working set after one second was 150,716,416 bytes. An independent 30-second run still used 136,556,544 bytes. **Startup and memory remain open risks.** No claim is made for the 300 ms cold interactive or 80 MB one-tab medium-folder budgets. No exception was granted. Keep the default renderer while testing frame pacing, allocations and adapter fallback. A single DX12-only sample reduced RSS but raised private commit by 200,380,416 bytes on a GPU flagged for presentation issues by WarpUI.

### Security and distribution

The independent [OWASP inspection](SECURITY.md#findings-and-fixes) logged zero Critical or High, two resolved Medium, one resolved and one open Low, and two Informational findings. The affected heapless version was removed. Compiler remapping eliminated the observed developer path leak. Release inspection has read-only permissions. Audit scanned 618 packages against 1,691 advisories with zero known vulnerabilities or unsoundness notices. Ten maintenance notices remain tracked. Cargo-deny returned zero errors, 50 duplicate-version warnings and one deprecated license-expression warning. Eight Windows endpoint snapshots found no TCP or UDP endpoints. Sampling has limited temporal coverage.

Recheck the [maintenance register](SECURITY.md#maintenance-notice-register) at every dependency change. Resolve the Roboto provenance discrepancy or remove that font before redistribution. Original project rights are reserved pending the owner's license choice. No security sign-off exists for browsing, mutation, untrusted file decoding, native macOS builds or distribution.

## Local revisions and next gate

| Revision | Contents |
| --- | --- |
| `28be449b0c55b6a99a9d633ba849f053c8e940be` | Workspace, pinned dependency boundary, native app, fixture tool and architecture |
| `d137d4dc94688f09d98cc40e3dcf1a6cea156b35` | Lifecycle tests, launch evidence, coverage and performance profile |
| `5cba160968b210d208d852404b0c3441322cae5e` | Native CI, dependency inspection and release preflight |

The Phase 0 report is `df59a1e3164a8dff803dbae1132eda6251958d8d`.

| Phase 1 revision | Contents |
| --- | --- |
| `2735b31c2dad46cb7aee82d2e0a32e0fb78a154a` | Artwork, exports and native icon evidence |
| `6fb3e8ef4a941100e00056b69044d7961ebbd485` | Shell, tab state, display adapter and release inputs |
| `6e55bcd0744a103329c11ec2bfe5f3184ae5f594` | UI, icon and invalid-input tests and client screenshots |
| `bfb97dbd72ad1fcfb8dcbd4491cce3d440120eae` | Performance probes, paired experiment and raw data |
| `bbf560e6885ea6edf3f1125a7fc9fc459803682b` | Local workflow definitions and instructions |

Use `git log -1 --format=%H -- docs/PROJECT_STATUS.md` for the status revision. Verify author and committer with `git log --format="%H %an <%ae> %cn <%ce> %s"`. The phase report records the global identity checks. Use [CI](CI.md) and the exact GitHub revision for hosted results. Physical Dock icon evidence is still outstanding. Resolve the remaining gate issues before accepting Phase 1 or Phase 2.

The initial push established upstream tracking after checking the empty destination and its private visibility. The remote URL is `https://github.com/stescobedo92/ForgeExplorer.git` for fetch and push. The owner-approved scope covers branch pushes and CI. Release publishing remains separate.
