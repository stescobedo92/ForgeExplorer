# Ferric Files status

**2026-12-26 · Phase 0 · Local foundation verified on Windows x64 and Linux x64 under WSL2.** The independent [security inspection](SECURITY.md#scope-and-decision) passed for this scope. Cross-platform acceptance is open. The required macOS size has no native measurement. Phase 1 has not started.

The initial working directory was empty. `git status` reported no repository. A new repository was initialized on `main` in the owner's existing ForgeExplorer directory. The application is named Ferric Files. No remote has been created or configured. No package, release tag or external publication exists.

## What runs

The [Windows](screenshots/00-hello/windows-x64.png) and [Linux](screenshots/00-hello/linux-x64.png) welcome windows show fixed text and respond to the system close request. [P0-WIN and P0-LNX](screenshots/EVIDENCE_MANIFEST.md) identify the source commit, executable and image hashes, test scripts and security review. No Section 5 feature is complete.

| Phase | Section 5 scope or gate | State |
| --- | --- | --- |
| 0 | Rust 1.101.0, edition 2024, WarpUI research, eight application crates, compatibility libraries, fixture generator, native startup | Local checks passed. Native macOS evidence outstanding. |
| 1 | 5.1, 5.2 and 5.10 shell, themes, scale and icons | Pending the foundation gate. Three-OS hosted CI needs an approved remote. |
| 2 | 5.3 and 5.4 directory model, watching, virtualized views and selection | Planned |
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

## Review record

The architecture and UI reviews identified an initially misaligned greeting and a last-window shutdown problem. The layout now fills both axes. The bootstrap handles final closure. A failed font lookup exits with an actionable message before opening a blank window. The host smoke tests and independent image checks passed after those corrections.

The filesystem review covered only [synthetic fixtures](../scripts/fixtures.rs). QA exercised exclusive creation, invalid arguments and attempts to redirect output through links. The Windows 100k run initially ended early. Another attempt outside the checkout was denied before output creation. A fresh private directory beneath the build tree succeeded without an elevation request or permission changes. The final Windows 100k run and Linux 10k and 100k runs verified every generated name, text and modification time, then removed their own data. Windows also passed demo and 10k generation. Those checks measure fixture correctness. No folder enumeration or rendering speed has been demonstrated.

### Reproduction and results

Run from the repository root after the [developer setup](DEVELOPER_GUIDE.md). Use `python3` on Linux. Full procedures and coverage exclusions are in [tests](../tests/README.md). Hosted execution remains pending for every matrix job.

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

Recheck the eight desktop maintenance notices at every dependency change. Resolve the Roboto provenance discrepancy or remove that font before redistribution. Original project rights are reserved pending the owner's license choice. No security sign-off exists for browsing, mutation, untrusted file decoding, native macOS builds or distribution.

## Local revisions and next gate

| Revision | Contents |
| --- | --- |
| `28be449b0c55b6a99a9d633ba849f053c8e940be` | Workspace, pinned dependency boundary, native app, fixture tool and architecture |
| `d137d4dc94688f09d98cc40e3dcf1a6cea156b35` | Lifecycle tests, launch evidence, coverage and performance profile |
| `5cba160968b210d208d852404b0c3441322cae5e` | Native CI, dependency inspection and release preflight |

Use `git log -1 --format=%H -- docs/PROJECT_STATUS.md` for the status revision. Verify author and committer with `git log --format="%H %an <%ae> %cn <%ce> %s"`. The phase report records the global identity checks. The current [CI plan](CI.md) has no hosted results. Run the native macOS build with the Metal tools to obtain its stripped size and launch evidence. Complete the shell, rendering checks, icon exports and three-platform verification at Phase 1 after resolving the gate.

Keep all work local until the owner supplies or approves the GitHub destination. At that point verify the approved URL and remote history. For an empty destination the sync sequence is `git remote add origin <approved-url>`, `git remote -v`, `git ls-remote origin` and `git push -u origin main`. Reconcile nonempty history before pushing. Confirm workflow runs on the pushed revision.
