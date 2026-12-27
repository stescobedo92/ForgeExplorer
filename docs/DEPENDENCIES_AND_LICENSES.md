# Dependencies and licenses

## Baseline on 2026-12-26

`rustup update stable` selected the 2026-12-24 stable release. The exact host compiler is `rustc 1.101.0 (4fe83d837 2026-12-22)`, Cargo is `1.101.0 (6b5fa4792 2026-12-16)` and the workspace uses edition 2024, resolver 3. [rust-toolchain.toml](../rust-toolchain.toml) requests the same version, rustfmt and Clippy on all hosts. No nightly features or floating branches are enabled. Warp's own toolchain file requests 1.100.1. A Git dependency uses the compiler of the consuming workspace.

The [all-target inventory](dependencies.csv) lists 590 external packages by name, exact version, declared license expression, source and direct consumers. The [lockfile](../Cargo.lock) includes registry checksums and immutable revisions. The resolved graph also contains eight Ferric crates and seven first-party compatibility packages. A graph entry may be a build tool, target-specific package or optional platform backend. It does not prove inclusion in any particular executable.

## Local renderer and folder listing

The [root patch table](../Cargo.toml) selects the [two reviewed MIT trees](../vendor/README.md). Both count as external in the inventory. Their Cargo metadata has a null `source` because they resolve by path. The full Git revision stays in the declarations. The [graph test](../tests/check_warp.py) checks both local manifest paths, MIT licenses, empty feature sets and all resolved edges, including target and dependency kind. Its `GRAPH_SHA256` normalizes the two verified paths to their upstream identity. The 605-package graph contains no resolved package from `warpdotdev/warp.git`.

The local listing added four internal connections and two direct Linux uses of `rustix` 1.1.7 for descriptor-relative access. The Windows renderer adds four more edges and the build-time icon packer adds one, all to existing packages. See [Windows graphics dependencies](#windows-graphics-dependencies).

## Desktop bus client

On 2026-12-27 the [Linux and FreeBSD dependency](../vendor/warpui/Cargo.toml) moved from zbus 5 to the already locked MIT [zbus 6.9.0](https://docs.rs/crate/zbus/6.9.0). The application and notify-rust now share one client stack. The direct edge requests `default-rt` and `proxy` with defaults off. No service or object manager is enabled. The [v6 migration guide](https://github.com/z-galaxy/zbus/blob/main/book/src/upgrading-to-6.md) covers the merged wire types and removal of blocking proxy generation.

The change removed 13 packages, including the older zbus and macro pair, zbus_names, zvariant, zvariant_derive and zvariant_utils. All retained registry checksums and Git sources stayed fixed. The [graph digest](../tests/check_warp.py) is `95c45ecc25f92041972101662b0cfc5faee25f1c99c4de2fa71df8d1146820cf`. See the [advisory and regression checks](SECURITY.md#desktop-bus-advisory).

## Reproducing the upstream boundary

The [Warp licensing statement](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/README.md#licensing) identifies the MIT exceptions to the [workspace default](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/Cargo.toml#L24-L107). Set `WARP_GIT` to an independent Git repository containing the pinned commit, outside Ferric. Run this with Python 3.11+ from Ferric’s root. It reads manifest blobs and Git tree records without checking out the application.

```python
import hashlib, os, subprocess, tomllib
from pathlib import Path
rev = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))["workspace"]["dependencies"]["warpui"]["rev"]
def git(*args):
    return subprocess.check_output(["git", "--no-replace-objects", "-C", os.environ["WARP_GIT"], *args])
def read(path):
    return tomllib.loads(git("show", f"{rev}:{path}").decode())
workspace = read("Cargo.toml")["workspace"]
for name in ("warpui", "warpui_core", "command", "warp_errors", "warp_util",
             "string-offset", "markdown_parser", "sum_tree"):
    base = f"crates/{name}"
    manifest = read(f"{base}/Cargo.toml")
    license_id = manifest["package"]["license"]
    if license_id == {"workspace": True}:
        license_id = workspace["package"]["license"]
    tables = [manifest, *manifest.get("target", {}).values()]
    required = {key for table in tables for key, config in table.get("dependencies", {}).items()
                if isinstance(config, dict) and config.get("workspace") and not config.get("optional")
                and isinstance(workspace["dependencies"].get(key), dict)
                and "path" in workspace["dependencies"][key]}
    print(name, license_id, sorted(required))
    if name in ("warpui", "warpui_core"):
        tree = git("ls-tree", "-rz", rev, "--", "LICENSE-MIT", f"{base}/src", f"{base}/build.rs")
        print(hashlib.sha256(tree).hexdigest())
```

Compare the hashes with [source identity](../vendor/README.md#source-identity). Both unmodified UI manifests require three AGPL packages, Core requires two more and the non-macOS platform path requires `command`. Disabling defaults leaves these edges active. The [six adapters](WARPUI_CAPABILITY_REPORT.md#source-and-consumption) implement the MIT callers’ contracts independently. No AGPL source files are vendored or linked.

## Direct choices

Times are observed compilation units from a clean Linux x86-64 Cargo timing report, six jobs under WSL2. They overlap. The [performance record](PERFORMANCE.md) gives the whole executable's cost. Fat LTO inlines and discards code across crate boundaries. These measurements cannot assign independent linked byte costs to the individual packages.

| Package and license | Reason for selection and alternative | Cost and maintenance |
| --- | --- | --- |
| `warpui` 0.0.0 and `warpui_core` 0.1.0, MIT, [revision 1ee63fe1](https://github.com/warpdotdev/warp/tree/1ee63fe1878495b0a28875e95e1531d5cbb349a5) | Required native event loop, elements, fonts, window and GPU renderer. A registry release was unavailable. Only the native GUI is used. | 44.76 s and 34.76 s. Source revision dated 2026-12-25, no independent stable release contract. Graphics and text bring substantial transitive cost. Review each upstream change. |
| `pathfinder_color` 0.5.0, MIT or Apache-2.0 | Required by WarpUI's RGBA signatures. A separate color abstraction would still need this type. | 0.06 s. Already in WarpUI's resolution. Legacy API, watch upstream compatibility. |
| `tracing` 0.1.45, MIT | Static module and line diagnostics. Formatting raw errors could disclose names. No subscriber, exporter or crash service is installed. | 0.25 s. WarpUI already resolves this package. Local request disables defaults and selects std. |
| `rstar` 0.14.0, MIT or Apache-2.0 | Spatial lookup for hit testing. A linear hit scan would scale with every rectangle. Version 0.12.2 pulled in the affected `heapless` 0.8 line. | 0.42 s. Uses maintained 0.9.4 dependency floor checked by regression test. No duplicate external rstar version. |
| Local adapters, [first-party terms](../LICENSE) | Meet the minimal MIT call contracts and keep the upstream AGPL packages out. The separate rstar bridge accepts WarpUI's existing coordinates. | Each 0.07–0.10 s in this run. No independent upstream maintenance. Recheck all adapters and screenshots on every Warp revision. |

The [capability report](WARPUI_CAPABILITY_REPORT.md) links each adapter to its call sites. The error adapter does not register remote reporters. The command adapter deliberately rejects process creation, including optional Linux compositor probes. It cannot mediate unrelated launch APIs in WarpUI. File opening must go through Ferric's platform layer. The text adapter accepts inert layout values and exposes no Markdown decoder. The sum tree uses persistent balanced subtrees so visible-range replacements can share unaffected rows.

### Phase 1 shell dependencies

The initial shell added seven direct edges to the lock graph, including four first-party connections. The three newly direct external packages use MIT OR Apache-2.0. Costs below are historical compilation units from the same Linux run.

| Package | Why it is direct | Cost and controls |
| --- | --- | --- |
| `anyhow` 1.0.105 | Implements WarpUI's bundled asset interface with its required error type. A custom error would still need this conversion. | 0.53 s. Errors never include untrusted paths. No separate reporting framework. |
| `find-msvc-tools` 0.1.18 | Locates the SDK on Windows build hosts. Avoids running a relative resource compiler, shell or a new resource framework. | 0.15 s. Build dependency only. The initial PE resource section was 29,184 bytes. |
| `x11rb` 0.13.2 | Gets physical screen bounds on a local X server if the window manager supplies no active display. The toolkit fallback alone oversized a 300% window. | 2.78 s. Existing safe client, Linux only, no shell utility. The last Linux build before class and sizing changes measured 17,200,432 bytes. The final 17,468,720 includes a combined 268,288-byte increase. |

The initial shell increase over Phase 0 was 2,773,504 bytes on Windows and 2,155,128 on Linux, including newly linked rendering paths and assets. See [measurements](PERFORMANCE.md). The Linux desktop file uses a fixed executable basename and no user substitutions. Packaging must install to a trusted executable path. The [icon tool](ICONS.md) and test-only launchers are outside the linked application.

### Windows graphics dependencies

Only `cfg(target_os = "windows")` connects [warpui](../vendor/warpui/Cargo.toml) to [ferric-platform](../crates/ferric-platform/Cargo.toml). The platform layer confines the native API calls and takes three direct dependencies already locked for other consumers. No package version or registry checksum changed.

| Package and license | Purpose, cost and update checks |
| --- | --- |
| `raw-window-handle` 0.6.2, MIT OR Apache-2.0 OR Zlib | Lets the platform layer borrow a native handle and retain its owner without depending directly on winit. Recheck ownership and trait compatibility with winit upgrades. |
| `windows` 0.62.2, MIT OR Apache-2.0 | Typed COM bindings for D3D11, DirectComposition, DXGI and session checks avoid hand-written vtables. Additional Windows API features affect compilation and linked code. Recheck hardware and recovery paths when updating. |
| `png` 0.18.1, MIT OR Apache-2.0 | The Windows host build [packs the icon](../crates/ferric-app/build/icon.rs) in a 55,519-byte ICO. This adds PNG and decompression work to the build and 27,239 bytes to the input resource. The executable avoids decoding the small PNGs at startup. Check all seven RGBA representations against the originals. |
| `naga` 30.0.2, MIT OR Apache-2.0 | The platform build uses `wgsl-in` and `hlsl-out` to translate WarpUI’s own WGSL, avoiding a second set of hand-maintained shaders. This adds a host compilation unit. Review the version-specific sampler conversion on every upgrade. |

The [shader builder](../crates/ferric-platform/build/shaders.rs) requires a native Windows build host with `fxc.exe` and `d3dcompiler_47.dll` under `C:\Program Files (x86)\Windows Kits\10\bin\<version>\<host-arch>`. It selects the newest eligible SDK, validates entry points and registers, then checks the emitted DXBC containers. The x64 SDK 10.0.26100.0 produced six `.cso` files totaling 13,916 bytes. All six matched byte-for-byte in [the later Windows image](#font-comparison). Per-crate build time and linked size remain unmeasured. See [whole-build measurements](PERFORMANCE.md).

## Source, asset and maintenance review

- The macOS builds on Apple Silicon and Intel exposed incompatible native types in font-kit. Core Text 21.0 used Core Graphics 0.24 while font-kit and WarpUI passed 0.25 values. The [Servo revision](https://github.com/servo/core-foundation-rs/tree/6f844cf1a1a18e25b70fcdf1bcdc458555bd2eff) used by the pinned Warp workspace supplies Core Text 21.1 and the compatible 0.25 bindings. We adopt the four upstream patches and explicitly share core-graphics-types 0.2.0 from the same revision. The five libraries use the MIT option. No new package or build script enters the graph. Tests bind the source, revision, versions and shared Cargo identities. The complete graph digest at that revision was `de487b03903867c7948910ab211710728fcd1dc86d7b61907d6621f12108fcd8`.
- The [macOS reader](MACOS_VERIFICATION.md#local-navigation) uses the locked `rustix` 1.1.7 filesystem wrappers. The platform provider adds direct edges to the existing `libc` 0.2.192 Darwin mount records and `objc2-foundation` 0.3.2 string comparison APIs (MIT option). `extra_traits` provides typed filesystem ID comparison. No package, source, version, build script or license changed. These bindings keep the mount snapshot in process and avoid an external command parser or a separate Unicode dependency. The graph digest at that stage was `4281b7be35278f2e7e073f67d98c19cbb3881537bfd3854eb639daa0410a54ce`.
- Four other Git repositories are pinned by upstream manifests. See [notices](../THIRD_PARTY_NOTICES.md) for sources and licensing. `tauri-winrt-notification` is a transitive native notification helper. No Tauri application framework or web view is present. No Microsoft assets were copied.
- [Upstream Core](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui_core/src/image_cache.rs#L33-L38) embeds an external font. [Local Core](../vendor/warpui_core/src/image_cache.rs) uses installed fonts on demand. Both historical notices remain for earlier executables containing the asset.
- Use the BSD-3-Clause branch of `bounded-vec-deque` 0.1.1. Its alternative deprecated GPL SPDX spelling triggers one warning. Duplicate versions are recorded for future pruning. Seven maintenance notices are listed by version and target in [the security register](SECURITY.md). No claim of active maintenance is made for every transitive dependency.
- Python, Rustup, cargo-audit, cargo-deny, LLVM coverage tools, PowerShell, Gitleaks, Actionlint and X11 capture tools are development tooling. Python Xlib, Xvfb, xwd and Netpbm are used only to capture the Linux test window. None ships in the application. See [CI](CI.md) for installation assumptions. Scheduled work and packaging remain gated.
- The owner has not specified distribution terms for the original project. [LICENSE](../LICENSE) retains rights and all packages have `publish = false`. This is a local development record. Before distribution verify per-target notices, corresponding source obligations, any embedded fonts, the release SBOM and owner-selected terms.

### Font comparison

The [upstream Google Fonts release of Roboto 2.137](https://github.com/google/fonts/commit/724bf98e9f5cb98a1d3d5044f45a2e286b817401) lists [Apache 2.0 in its metadata](https://github.com/google/fonts/blob/724bf98e9f5cb98a1d3d5044f45a2e286b817401/apache/roboto/METADATA.pb). Its regular TTF measures 171,676 bytes with SHA-256 `79e851404657dac2106b3d22ad256d47824a9a5765458edb72c9102a45816d95`. The 181,716-byte [Warp font](../THIRD_PARTY_NOTICES.md#roboto-regular) differs, including the glyph and character mapping tables. The shared version number cannot establish provenance. Keep earlier images containing those bytes on hold under [P0-04](SECURITY.md#findings-and-fixes).

The full font byte sequence occurred at offset 11,421,736 in Windows baseline `4e6e7952450dd925c2ff7d23a02fac68539aa6634dcbe8162c7758c2e905bafa`. It was absent from Windows release prototype `0b3d3b2d95831397facb0592098c0b317cdd92b0c7505dfeef6ab322ddd46085` and the later build `234fafce942de6bdc827fc39d378150b466bcdaa3b116ce947a106197f013248`. To repeat per image, run the following after the source audit with `image` set to the executable path. The check covers only an exact, contiguous copy.

```python
font = git("show", f"{rev}:app/assets/bundled/fonts/roboto/Roboto-Regular.ttf")
assert hashlib.sha256(font).hexdigest() == "747e6a2e82926f4cc92aef1cd1a4de05e43bbd61ca1c8eade85386c1d6e71bf1"
data = Path(image).read_bytes()
print(hashlib.sha256(data).hexdigest(), data.find(font))  # -1 means absent
```

## Phase 1 local diagnostics

The product manifest, inventory and lockfile do not include profiler code. The [request counter](../tests/diagnostics/build.py) pins [stats_alloc 0.1.10](https://docs.rs/stats_alloc/0.1.10/src/stats_alloc/lib.rs.html), MIT, to registry checksum `5c0e04424e733e69714ca1bbb9204c1a57f09f5493439520f9f68c132ad25eec` in the private copy only. It adds one dependency without transitive packages. Its existing global allocator wrapper avoids implementing an unsafe allocator in Ferric. Counts include reallocation growth and shrinkage. This older instrumentation crate is test-only and requires renewed maintenance and source review before reuse or upgrade. The complete instrumented Windows build added 458,752 bytes, including our reporting code. The published package metadata declares MIT. No instrumented binary is distributed.

The [renderer experiment](../tests/diagnostics/renderer.py) verifies and stages both tracked MIT trees in disposable copies and checks graph equivalence after instrumentation. The [Windows recovery probe](../tests/diagnostics/native_recovery.py) injects device, target, resize and presentation failures only in a private copy.

The [Linux profiling tools](LINUX_PROFILING.md#private-profiler-tools) run separately from the application.

## Refresh and review

```sh
python -I tests/check_vendor.py
python -I tests/check_warp.py
cargo tree --locked -p ferric-app
python -I scripts/dependency-inventory.py > docs/dependencies.csv
cargo audit
python -I scripts/check-advisories.py
cargo deny --locked check
```

Review changes in both `Cargo.lock` and the inventory. Do not accept a change based on package names alone. Inspect build inputs and embedded assets, rerun the window and security tests, record size and compile impact, and retain attributable license text. The committed CI workflow checks inventory drift.
