# Build and release checks

The approved [GitHub repository](https://github.com/stescobedo92/ForgeExplorer) tracks `main`. The [first native matrix](https://github.com/stescobedo92/ForgeExplorer/actions/runs/52089854268) exposed incompatible Core Graphics types in both Apple builds and a missing X11 runtime library on Ubuntu x64. The [first inspection](https://github.com/stescobedo92/ForgeExplorer/actions/runs/52089854287) passed both dependency and secret checks. The [next matrix](https://github.com/stescobedo92/ForgeExplorer/actions/runs/52090574852) tests the [Servo pin](DEPENDENCIES_AND_LICENSES.md) and predates the X11 package correction. Current results belong to the exact revision linked in [Actions](https://github.com/stescobedo92/ForgeExplorer/actions). No package, release or signing evidence exists.

## Verification scope

The matrix now exercises the Linux WarpUI rendering tests, Windows junction checks and the [native Metal and window observer](MACOS_VERIFICATION.md). The two hosted Mac jobs also test [private folder and disk navigation](MACOS_VERIFICATION.md#local-navigation), including a fresh read-only volume and removal. A separate [AppKit click test](MACOS_VERIFICATION.md#pointer-and-window-verification) uploads nine window-only PNGs and a manifest per Mac architecture. Windows runs synthetic validation of the [cold protocol](WINDOWS_COLD.md). A hosted VM cannot certify cold startup on the reference PC. Ubuntu x64 runs [the 10k view test](../tests/phase2_linux.py) on a private 96 DPI Xvfb server. The artifact allowlist includes only the reviewed synthetic icons, ascending order and range states from this test.

## Workflow triggers

| Workflow | Trigger | Work and evidence |
| --- | --- | --- |
| [ci.yml](../.github/workflows/ci.yml) | Branch pushes, pull requests, other tags and calls from the version-tag workflow | Native build matrix, Clippy with warnings denied, formatting, tests, documentation, stripped release size and SHA-256, Windows launch, benchmark harness checks, Windows and Linux x64 window captures and Linux x64 LCOV |
| [security.yml](../.github/workflows/security.yml) | Branch pushes, pull requests and Mondays at 04:17 UTC | Calls the shared inspection. A failed scheduled run can open one triage issue containing a run link. This requires Issues enabled. |
| [inspection.yml](../.github/workflows/inspection.yml) | Called from security and release at the caller's commit | Read-only Warp graph guard, RustSec audit, advisory regression tests, cargo-deny, license inventory and full-history Gitleaks scan with redaction |
| [release.yml](../.github/workflows/release.yml) | Version tags matching the `v*.*.*` glob | Verifies the tag against `workspace.package.version` and calls CI and inspection. The final job explicitly fails pending Phase 11 packaging and verification. |

Every external action uses an immutable commit. The reusable workflows
use repository-relative paths, so the caller and callee have the same SHA.
Checkout credentials are removed before builds. Only the scheduled issue
job can write issues. It never checks out code or downloads artifacts. CI
caches registry archives by host, lockfile and toolchain hash. No Cargo
credentials, compiled executables or Rustup overrides enter the cache.
Reports expire after 14 days. Preserve gate evidence separately.

### Runner assumptions

The [GitHub runner catalog](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax#jobsjob_idruns-on)
lists these native labels. Confirm availability and quotas for the
owner's repository plan before requiring checks. Jobs verify the actual
Rust host triple to avoid mistaking emulated x64 for ARM64.

| OS | x64 | ARM64 | Prerequisites |
| --- | --- | --- | --- |
| Windows | `windows-2025` | `windows-11-arm` | MSVC and Windows SDK. The launch test needs a desktop session and a compatible graphics backend. |
| Linux | `ubuntu-24.04` | `ubuntu-24.04-arm` | pkg-config, Fontconfig, FreeType and Wayland/X11 development packages. On Ubuntu, install `libxkbcommon-x11-0` as well. winit loads `libxkbcommon-x11.so.0` on demand. CI checks that exact library before the first build on each Linux architecture. The x64 GUI suite uses an isolated Xvfb display. |
| macOS | `macos-15-intel` | `macos-15` | Xcode, libclang, Metal and metallib. CI selects `MACOSX_DEPLOYMENT_TARGET=13.0` for consistent host and shader compilation. This is a provisional build setting. |

The [WarpUI build script](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/build.rs#L68-L143)
requires the Metal toolchain and deployment target. Missing tools fail the
job. No substitute shader or empty Metal library is permitted. Use the same
deployment target for local macOS builds.

## Local reproduction

From the repository root with the pinned Rustup toolchain, Python 3.11+
and PowerShell 7.3+, run the following checks. Use `python3` on Linux and
macOS in place of `python`. Cargo uses the checked-in lockfile.
The CI runner sets its Rustup host only in the disposable build environment.

```text
actionlint
python -I tests/check_warp.py
python -I scripts/icons.py --test
python -I scripts/icons.py
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked --workspace
cargo test --locked --workspace
cargo doc --locked --workspace --no-deps
pwsh -NoProfile -File scripts/ci/test-size.ps1
python -I scripts/build-release.py --test
python -I scripts/build-release.py
python -I tests/security_cli.py
pwsh -NoProfile -File scripts/ci/size.ps1
cargo bench --locked --workspace -- --test
cargo audit
python -I scripts/check-advisories.py --test
python -I scripts/check-advisories.py
cargo deny --locked check
cargo deny --locked list --format json --layout crate
gitleaks git --no-banner --redact=100 .
```

The [release wrapper](../scripts/build-release.py) remaps private source
paths before compilation and scans the resulting binary for local path
literals in UTF-8 and UTF-16LE. A failed scan stops CI.
Use `pwsh -NoProfile -File tests/smoke_windows.ps1 -Shell -Capture` on an interactive
Windows desktop after the release build. The size script reads the binary
and writes `target/release/size.json` before failing for a budget miss.
The gate uses decimal MB, with 20,000,000 bytes allowed and 12,000,000
bytes as a stretch target. Cargo's regular hard links are accepted.
Missing or empty binaries, directories and reparse points such as symlinks
are rejected. The regression script requires permission to create links
in its temporary directory.
For Linux coverage, add `llvm-tools-preview` to the pinned toolchain and run
`cargo llvm-cov --locked --workspace --lcov --output-path lcov.info`
in a disposable checkout.

### Phase 1 additions

The workflow verifies all platform exports before compilation. It runs the malformed-option suite on each native release. Both Windows targets run the shell interaction test. The x64 jobs upload the five named client PNG variants and two additional System appearance images from the private Linux portal. The taskbar and Rofi tests are local exercises. The Linux job keeps its default launch, runs nine scales at 3840 × 2400 and checks compact 200% and 300% clients at 1920 × 1080. See the [QA protocol](../tests/README.md).

Local Actionlint checks passed. Six artwork regressions, 14 CLI cases per tested OS and the benchmark harnesses (29 Windows and 30 Linux tests across 15 targets each) passed. No Criterion measurement is implied. The checks below describe the earlier tool and workflow baseline.

### Tool provenance and local evidence

* On 2026-12-26 the full workflow SHAs matched `git ls-remote --tags`
  for [checkout v7.0.1](https://github.com/actions/checkout/releases/tag/v7.0.1),
  [cache v6.1.0](https://github.com/actions/cache/releases/tag/v6.1.0) and
  [upload-artifact v7.0.2](https://github.com/actions/upload-artifact/releases/tag/v7.0.2).
* [Gitleaks 8.30.1](https://github.com/gitleaks/gitleaks/releases/tag/v8.30.1)
  uses a SHA-256 pin for the Linux x64 archive. The digest matched both
  GitHub's asset metadata and the release checksum file. A separately
  verified Windows x64 build reported no leaks under `.github` or
  `scripts/ci`. The full-history job requires a Git commit.
* CI installs cargo-audit 0.22.2 and cargo-deny 0.20.2 to reproduce the
  [independent inspection](SECURITY.md). Cargo-llvm-cov 0.9.4 is confined
  to Linux x64. These build tools contribute no executable code to Ferric
  Files. Tool installation time on hosted runners remains unmeasured.
* Actionlint 1.7.12 with ShellCheck returned 0 on the complete workflow
  set. Four local size tests rejected 0 and 20,000,001 bytes and accepted
  11,999,999 and 20,000,000 bytes. Each nonempty report matched an
  independent length and SHA-256 check. The original size check rejected
  Cargo's hardlinked Windows executable. After switching to a reparse-point
  check, both new link tests and all four boundaries passed. The corrected
  check also read the actual release binary. All three path-remap tests
  passed. The benchmark command exercised one passing harness test on
  `warp_util` on Windows. On Linux x64 under WSL2,
  `cargo bench --frozen --workspace -- --test` passed 17 tests across
  15 targets with no failures or skips. There are no timing assertions yet.

## Remaining gates

CI still needs real native runs, per-crate coverage enforcement, Criterion
targets with measured regression thresholds, and scheduled parser fuzzing
once the parsers exist. Running a test harness does not measure a budget.
Version tags cannot produce a release at this phase. Keep distribution
blocked until there are platform packages and icons, a license-complete
SBOM, checksum and provenance records, signature handling with explicit
unsigned warnings, installed-package smoke results, screenshots and human
review of a draft. No release job currently has contents-write permission.
