# Native macOS release verification

The [first matrix](https://github.com/stescobedo92/ForgeExplorer/actions/runs/52089854268) failed in font-kit on both Apple architectures. The [shared graphics bindings](DEPENDENCIES_AND_LICENSES.md) fixed that type mismatch. On revision `e0b3a7f` the [Apple Silicon job](https://github.com/stescobedo92/ForgeExplorer/actions/runs/52090574852/job/161068167507) passed the size check at 4,579,184 bytes, loaded five Metal functions, observed the native window and verified normal shutdown. The stripped SHA-256 was `385b4fd88e5bf5b66ad7fb841d17c031600b08028aa1a1966bcc030e0f9c36d5`.

The [Intel job on the same revision](https://github.com/stescobedo92/ForgeExplorer/actions/runs/52090574852/job/161068167462) also passed the native Metal, window and shutdown check.

A separate [source regression](../tests/check_vendor.py) checks the arity of three Rust callbacks against their C declarations and direct Objective-C callers. These callbacks receive the app object only. This check accompanies the later vendor correction and complements the native launch test.

The [CI workflow](../.github/workflows/ci.yml) runs the macOS check on both matrix entries after the existing locked build, tests, release path scan, invalid-option checks and size gate.

| Runner | Expected Rust host |
| --- | --- |
| `macos-15-intel` | `x86_64-apple-darwin` |
| `macos-15` | `aarch64-apple-darwin` |

Each job needs Xcode with the Metal tools and libclang, a usable Metal device and a logged-in graphical session. A missing compiler, GPU or WindowServer fails the check. If hosted hardware cannot run it, use the same check on an approved native Mac and record that result separately. Retain the reported binary digest, toolchain and actual runner architecture with the run.

## Reproduce

Start in a fresh, trusted, local checkout on a private Mac desktop. Use the pinned Rust toolchain, Python 3.11+ and PowerShell 7.3+. Keep Cargo's default target directory and avoid concurrent builds. The full matrix commands are in [CI.md](CI.md). To isolate the release check, run the following from the repository root.

```sh
export MACOSX_DEPLOYMENT_TARGET=13.0
xcrun --sdk macosx --find metal
xcrun --sdk macosx --find metallib
python3 -I scripts/build-release.py
python3 -I tests/security_cli.py
pwsh -NoProfile -File scripts/ci/size.ps1
python3 -I -B tests/smoke_macos.py --test
python3 -I -B tests/smoke_macos.py
```

## What a pass establishes

1. [The Python driver](../tests/smoke_macos.py) checks the stripped executable against the size report and release SHA-256. It requires a single regular `target/release/build/warpui/<hash>/out/shaders.metallib`, the `MTLB` header, five shader names and the complete compiled library bytes embedded in the release. It rechecks the inputs after the probe. The synthetic suite exercises rejection of missing, stale, ambiguous and malformed artifacts.
2. [The native observer](../tests/smoke_macos.m) uses [Metal's compiled library API](https://developer.apple.com/documentation/metal/mtldevice/makelibrary(url:)) on the system default device. It resolves the rectangle and glyph vertex functions and the rectangle, image and glyph fragment functions and checks each stage. Only then does it launch the measured executable with no arguments.
3. AppKit must report a finished launch for the live child with the expected executable path and PID. Two consecutive [WindowServer metadata queries](https://developer.apple.com/documentation/coregraphics/cgwindowlistcopywindowinfo(_:_:)) must identify the same on-screen, nontransparent, normal-layer child window with unchanged bounds of at least 360 × 240 points. The [native quit request](https://developer.apple.com/documentation/appkit/nsrunningapplication/terminate()) must complete with normal exit status zero. Timeouts and forced cleanup fail the test.

The helper and release use an isolated working directory, a minimal environment with private home and temporary paths, and no credentials. WindowServer supplies session metadata. The observer filters on PID first, never reads window titles and retains no unrelated window data. It takes no screenshots, sends no keystrokes and requests no Accessibility or Screen Recording permission. A child-only watchdog supplements normal cleanup.

This checks window registration and orderly shutdown. Pixel correctness, input handling, presentation timing, signing, notarization, package installation and compatibility on older macOS versions require separate evidence. The deployment target alone gives no runtime proof on macOS 13.
