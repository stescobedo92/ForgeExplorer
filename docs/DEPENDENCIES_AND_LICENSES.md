# Dependencies and licenses

## Baseline on 2026-12-26

`rustup update stable` selected the 2026-12-24 stable release. The exact host compiler is `rustc 1.101.0 (4fe83d837 2026-12-22)`, Cargo is `1.101.0 (6b5fa4792 2026-12-16)` and the workspace uses edition 2024, resolver 3. [rust-toolchain.toml](../rust-toolchain.toml) requests the same version, rustfmt and Clippy on all hosts. No nightly features or floating branches are enabled. Warp's own toolchain file requests 1.100.1. A Git dependency uses the compiler of the consuming workspace.

The [all-target inventory](dependencies.csv) lists 603 external packages by name, exact version, declared license expression, source and direct consumers. The [lockfile](../Cargo.lock) includes registry checksums and immutable revisions. The resolved graph also contains eight Ferric crates and seven first-party compatibility packages. A graph entry may be a build tool, target-specific package or optional platform backend. It does not prove inclusion in any particular executable.

## Local renderer and folder listing

The [reviewed MIT renderer](../vendor/README.md) replaces only `warpui` from the pinned source using Cargo’s patch table. `warpui_core` remains at the Git revision. The [inventory](dependencies.csv) counts the local renderer as an external component. Run `python -I tests/check_vendor.py` before Cargo and `python -I tests/check_warp.py` to verify the complete resolved graph. The 618 package identities, enabled features and licenses remain fixed. The listing introduces six direct edges, four between internal crates and two to the existing `rustix` 1.1.7 on Linux. Those edges provide safe descriptor-relative directory access and avoid adding a new wrapper crate. Windows bindings stay in the platform layer. Neither change adds an external package.

## Reproducing the upstream boundary

The two [UI manifests](https://github.com/warpdotdev/warp/tree/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui) are part of an unpublished workspace. The [upstream license statement](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/README.md#licensing) distinguishes the two MIT packages from the rest of the repository. The [workspace manifest](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/Cargo.toml#L24-L107) supplies the six sibling paths and the default AGPL-3.0-only license.

Reproduce the problem with metadata alone. After `cargo fetch --locked`, locate the root of the pinned Git dependency with the following Python snippet. Run on Python 3.11+ from the checkout. No upstream application code needs to be compiled or copied.

```python
import json, pathlib, subprocess, tomllib
graph = json.loads(subprocess.check_output(["cargo", "metadata", "--frozen", "--format-version", "1"]))
ui = next(p for p in graph["packages"] if p["name"] == "warpui_core")
root = pathlib.Path(ui["manifest_path"]).parents[2]
def read(path):
    return tomllib.loads(path.read_text(encoding="utf-8"))
workspace = read(root / "Cargo.toml")["workspace"]
for name in ("warpui", "warpui_core", "command", "warp_errors", "warp_util",
             "string-offset", "markdown_parser", "sum_tree"):
    manifest = read(root / "crates" / name / "Cargo.toml")
    license_id = manifest["package"]["license"]
    if license_id == {"workspace": True}:
        license_id = workspace["package"]["license"]
    tables = [manifest, *manifest.get("target", {}).values()]
    required = {key for table in tables for key, config in table.get("dependencies", {}).items()
                if isinstance(config, dict) and config.get("workspace") and not config.get("optional")
                and isinstance(workspace["dependencies"].get(key), dict)
                and "path" in workspace["dependencies"][key]}
    print(name, license_id, sorted(required))
```

The unmodified manifests require three AGPL packages from both UI crates, two more from the core crate and `command` on non-macOS targets. Disabling defaults leaves these edges active. [The root patch table](../Cargo.toml) redirects each package to an independent implementation built from the MIT callers' interface needs. Cargo downloads the upstream Git checkout into its cache. No AGPL source files are vendored or linked here. [The graph tests](../tests/check_warp.py) verify the exact two Git packages, empty UI feature sets, local paths, licenses and dependency edges after resolution.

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

Seven direct edges were added to the existing lock graph. Four are first-party. No external package, version, source or checksum changed. The [603-row inventory](dependencies.csv) records three new direct consumers. All three packages use MIT OR Apache-2.0. Times below are the corresponding library units from the same clean Linux timing report, including the existing build-tool dependency. They are neither new build time nor Windows runtime measurements.

| Package | Why it is direct | Cost and controls |
| --- | --- | --- |
| `anyhow` 1.0.105 | Implements WarpUI's bundled asset interface with its required error type. A custom error would still need this conversion. | 0.53 s. Errors never include untrusted paths. No separate reporting framework. |
| `find-msvc-tools` 0.1.18 | Locates the SDK on Windows build hosts. Avoids running a relative resource compiler, shell or a new resource framework. | 0.15 s. Build dependency only. The new PE resource section is 29,184 bytes. |
| `x11rb` 0.13.2 | Gets physical screen bounds on a local X server if the window manager supplies no active display. The toolkit fallback alone oversized a 300% window. | 2.78 s. Existing safe client, Linux only, no shell utility. The last Linux build before class and sizing changes measured 17,200,432 bytes. The final 17,468,720 includes a combined 268,288-byte increase. |

The total shell increase over Phase 0 is 2,773,504 bytes on Windows and 2,155,128 on Linux, including newly linked rendering paths and assets. See [measurements](PERFORMANCE.md). The Linux desktop file uses a fixed executable basename and no user substitutions. Packaging must install to a trusted executable path. The [icon tool](ICONS.md) and test-only launchers are outside the linked application.

## Source, asset and maintenance review

- Four other Git repositories are pinned by upstream manifests. See [notices](../THIRD_PARTY_NOTICES.md) for sources and licensing. `tauri-winrt-notification` is a transitive native notification helper. No Tauri application framework or web view is present. No Microsoft assets were copied.
- The MIT SVG cache unconditionally [includes a fallback font](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui_core/src/image_cache.rs#L33-L38) from outside the two crate directories. The file is separately licensed. Its directory notice and internal font metadata disagree. Both notices are retained. Verify provenance or remove that embedded dependency in an MIT-only adaptation before distributing binaries. The shell text itself uses a system family.
- Use the BSD-3-Clause branch of `bounded-vec-deque` 0.1.1. Its alternative deprecated GPL SPDX spelling triggers one warning. Duplicate versions are recorded for future pruning. Ten maintenance notices are listed by version and target in [the security register](SECURITY.md). No claim of active maintenance is made for every transitive dependency.
- Python, Rustup, cargo-audit, cargo-deny, LLVM coverage tools, PowerShell, Gitleaks, Actionlint and X11 capture tools are development tooling. Python Xlib, Xvfb, xwd and Netpbm are used only to capture the Linux test window. None ships in the application. See [CI](CI.md) for installation assumptions. Scheduled work and packaging remain gated.
- The owner has not specified distribution terms for the original project. [LICENSE](../LICENSE) retains rights and all packages have `publish = false`. This is a local development record. Before distribution verify per-target notices, corresponding source obligations, font provenance, the release SBOM and owner-selected terms.

### Font comparison

The [upstream Google Fonts release of Roboto 2.137](https://github.com/google/fonts/commit/724bf98e9f5cb98a1d3d5044f45a2e286b817401) lists [Apache 2.0 in its metadata](https://github.com/google/fonts/blob/724bf98e9f5cb98a1d3d5044f45a2e286b817401/apache/roboto/METADATA.pb). Its regular TTF measures 171,676 bytes with SHA-256 `79e851404657dac2106b3d22ad256d47824a9a5765458edb72c9102a45816d95`. The 181,716-byte [Warp font](../THIRD_PARTY_NOTICES.md#roboto-regular) differs, including the glyph and character mapping tables. The shared version number cannot establish provenance. See [P0-04](SECURITY.md#findings-and-fixes) before packaging.

## Phase 1 local diagnostics

The product manifest, inventory and lockfile do not include profiler code. The [request counter](../tests/diagnostics/build.py) pins [stats_alloc 0.1.10](https://docs.rs/stats_alloc/0.1.10/src/stats_alloc/lib.rs.html), MIT, to registry checksum `5c0e04424e733e69714ca1bbb9204c1a57f09f5493439520f9f68c132ad25eec` in the private copy only. It adds one dependency without transitive packages. Its existing global allocator wrapper avoids implementing an unsafe allocator in Ferric. Counts include reallocation growth and shrinkage. This older instrumentation crate is test-only and requires renewed maintenance and source review before reuse or upgrade. The complete instrumented Windows build added 458,752 bytes, including our reporting code. The published package metadata declares MIT. No instrumented binary is distributed.

The [renderer experiment](../tests/diagnostics/renderer.py) extracts only regular files from the pinned MIT `crates/warpui/src`, its build script and the repository’s MIT notice. The private control flattens the crate's resolved non-test manifest and retains the notice. Both private variants share the control's dependencies. The [release policy test](../tests/check_warp.py) still requires the original precise Git sources in the product. No vendor tree, alternate production dependency, temporary patch or AGPL component enters the repository.

The [Linux profiling setup](LINUX_PROFILING.md#private-profiler-tools) records the independently verified system analysis tools. They are external development tools, used with the accepted Linux binary. They add zero product bytes.

## Refresh and review

```sh
cargo tree --locked -p ferric-app
python -I scripts/dependency-inventory.py > docs/dependencies.csv
python -I tests/check_warp.py
cargo audit
python -I scripts/check-advisories.py
cargo deny --locked check
```

Review changes in both `Cargo.lock` and the inventory. Do not accept a change based on package names alone. Inspect build inputs and embedded assets, rerun the window and security tests, record size and compile impact, and retain attributable license text. The committed CI workflow checks inventory drift.
