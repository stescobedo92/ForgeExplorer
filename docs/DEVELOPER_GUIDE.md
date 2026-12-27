# Developing Ferric Files

## Prerequisites

Run commands from the root of a trusted local checkout. The project uses Git, Rustup and Python 3.11+ for the release wrapper and checks. Use `python3` in place of `python` on Linux and macOS. PowerShell 7.3+ is needed for the PowerShell checks. The executable does not bundle either interpreter.

| Target | Native requirements |
| --- | --- |
| Windows | MSVC C++ build tools, Windows SDK and a graphical desktop for the smoke test. |
| Linux | C/C++ toolchain, pkg-config, Fontconfig, FreeType and X11/Wayland development packages. Install `libxkbcommon-x11-0` for X11 on Ubuntu. See the [Ubuntu package list](../.github/workflows/ci.yml). Run under a graphical session with a supported renderer. |
| macOS | Xcode with Metal tools and libclang. The [CI configuration](CI.md) uses `MACOSX_DEPLOYMENT_TARGET=13.0` provisionally. See [Metal verification](MACOS_VERIFICATION.md) and the [local navigation tests](MACOS_VERIFICATION.md#local-navigation). |

Use a system font the [shell](../crates/ferric-ui/src/lib.rs) recognizes. It tries Segoe UI on Windows, DejaVu Sans on Linux or Helvetica Neue on macOS first. Noto Sans is a common fallback.

## Reproduce a build

Rustup selects the toolchain in [rust-toolchain.toml](../rust-toolchain.toml). Verify Rust 1.101.0, then populate the dependency cache.

```sh
rustup show active-toolchain
rustc --version --verbose
cargo fetch --locked
cargo build --frozen --workspace
```

`--locked` requires the checked-in lockfile to match the manifests. `--frozen` additionally disables Cargo network access. Install the toolchain and fetch dependencies before going offline. The advisory database and CI tooling have separate setup requirements.

For an interactive debug run, use `cargo run --frozen -p ferric-app`. Build the stripped release executable with the same path checks used by CI.

```sh
python -I scripts/build-release.py --test
python -I scripts/build-release.py
python -I scripts/build-release.py --check-only
```

Stop on any failure. The wrapper remaps private source prefixes, then scans for their UTF-8 and UTF-16LE representations. Symbol stripping alone can leave source paths in the executable. The size and Windows launch checks below expect Cargo's default output directory.

```powershell
pwsh -NoProfile -File scripts/ci/size.ps1
pwsh -NoProfile -File tests/smoke_windows.ps1 -Shell -Capture
```

The Windows smoke test checks the embedded icons, controls, appearance and clean shutdown. It captures only this child window. The [test guide](../tests/README.md) covers Linux X11, the optional private Windows taskbar check, Rofi and DPI variants. Read the [measurement protocol](PERFORMANCE.md) before profiling. Use [the artwork verifier](ICONS.md) after editing an SVG. Windows builds require the SDK resource compiler on a Windows host.

## Check changes

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo doc --locked --workspace --no-deps
python -I tests/check_warp.py
python -I scripts/icons.py --test
python -I scripts/icons.py
python -I tests/security_cli.py
python -I scripts/check-advisories.py --test
cargo audit
python -I scripts/check-advisories.py
cargo deny --locked check
```

The [CI guide](CI.md) lists tool versions and additional checks. Review the [test scope](../tests/README.md), including coverage exclusions, before interpreting a green run. Hosted workflows remain unverified.

## Generate synthetic data

The [fixture example](../scripts/fixtures.rs) is separate from the native shell. Run as an unprivileged user in a private checkout with no concurrent writers. Choose one preset per invocation.

| Command | Output in the working directory |
| --- | --- |
| `cargo run --locked -p ferric-fs --example fixtures -- demo` | `Ferric Demo` with nine documents, Unicode names and three folders, including an empty folder |
| `cargo run --locked -p ferric-fs --example fixtures -- 10k` | `Ferric 10k` with 10,000 numbered text files |
| `cargo run --locked -p ferric-fs --example fixtures -- 100k` | `Ferric 100k` with 100,000 numbered text files |

The generator fixes file names, contents and modification times. Creation times and directory times depend on the host. Each output directory must be new. The tool refuses to merge or overwrite data and leaves partial results available for inspection. Move any existing output out of the way after verifying it. These directories are ignored by Git at the repository root.

## Preserve the dependency boundary

Read the [architecture](ARCHITECTURE.md) and [WarpUI capability report](WARPUI_CAPABILITY_REPORT.md) before changing crate boundaries. The application owns the event loop. The view renders static strings. File operations and platform services are future work.

When changing the WarpUI revision, inspect the upstream licenses and the local adapters against the new MIT interfaces. Review `cargo tree --locked -p ferric-app`, the lockfile diff, the dependency tests and any new embedded assets. Record dependency costs and alternatives in the [license review](DEPENDENCIES_AND_LICENSES.md) and update the [security inspection](SECURITY.md).

Keep screenshots under `docs/screenshots/` and register each with its tests, security review and commit in the [evidence manifest](screenshots/EVIDENCE_MANIFEST.md). Use only synthetic data in the running application. Keep the repository local until the owner approves a GitHub destination.
