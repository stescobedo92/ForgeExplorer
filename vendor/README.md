# Pinned WarpUI sources

The [workspace](../Cargo.toml) pins both unpublished UI crates to [warpdotdev/warp at `1ee63fe1878495b0a28875e95e1531d5cbb349a5`](https://github.com/warpdotdev/warp/tree/1ee63fe1878495b0a28875e95e1531d5cbb349a5). Cargo patches both to local MIT sources outside the workspace membership. Six required sibling interfaces resolve to [first-party adapters](../docs/WARPUI_CAPABILITY_REPORT.md#source-and-consumption). The patches include no Warp application code or bundled font.

## Source identity

The [source audit](../docs/DEPENDENCIES_AND_LICENSES.md#reproducing-the-upstream-boundary) hashes the original NUL-delimited Git tree records for each crate’s `src/`, `build.rs` and the root `LICENSE-MIT`. These fingerprints identify upstream inputs before filtering or editing. The [offline verifier](../tests/check_vendor.py) holds the current pins `TREE_SHA256` and `CORE_TREE_SHA256`, including both local manifests and every reviewed edit.

| Crate and retained notice | SHA-256 of upstream Git records | Retained inputs |
| --- | --- | --- |
| [warpui 0.0.0](warpui/LICENSE-MIT) | `02e67ea5c79d213c9f261b28c767c1bbfc992692aac421bccaf9d415f0434fe5` | All 142 regular blobs |
| [warpui_core 0.1.0](warpui_core/LICENSE-MIT) | `505fadf114e3c2ec6afbbe836597ac9850fd36a7ae87ab8dedfd6bfa9ad09033` | 148 of 260 regular blobs for the desktop GUI |

For Core, exclude `src/{async/wasm,elements/tui,runtime}/`, `src/platform/wasm.rs`, `src/test.rs`, `src/elements/gui/flex/WARP.md`, any `tui.rs` and `*_tests.rs`. Keep the virtual window delegate used by headless Ferric tests. Read retained regular blobs by object ID, preserving bytes as in [the renderer extractor](../tests/diagnostics/renderer.py). The [renderer](warpui/Cargo.toml) and [Core](warpui_core/Cargo.toml) manifests expand inherited non-development dependencies. Core omits the optional `ratatui` and `settings_value` dependencies. Both UI feature sets must stay empty.

## Reviewed changes

- [Linux and FreeBSD desktop integration](warpui/src/windowing/winit/linux/zbus) shares [zbus 6.9.0](../docs/DEPENDENCIES_AND_LICENSES.md#desktop-bus-client) with notify-rust. The desktop portal uses the new variant types. NetworkManager and logind use async signal proxies, and the clipboard keeps the existing empty-value fallback. The upstream Warp revision and Core tree stay fixed.

- [Linux discovery](warpui/src/rendering/wgpu/linux.rs) uses one short-lived copy of the current image on eligible local X11 displays. Software rendering requires both GL and Vulkan to report **only** CPU adapters. Unknown results, hardware, missing backends, explicit overrides, Wayland, timeouts and errors retain the usual wgpu path. The child is reaped before the renderer is used.
- [X11 software presentation](warpui/src/rendering/wgpu/renderer/x11.rs) consumes the same WarpUI scene and glyph cache. It checks local Unix display syntax, TrueColor, geometry, bounded allocation and upload sizes before copying a complete frame from a pixmap. The immediate glyph cache resets at four pages or 4,096 keys. Unsupported effects and presentation failures retry through wgpu. No new crate, driver or native FFI dependency was added.
- The [macOS build](warpui/build.rs) requires actual Metal shader output. [AppKit initialization](warpui/src/platform/mac/objc/app.m) registers defaults for the process without writing preferences on launch. The Rust callbacks for activation, resignation and termination each accept the one application object passed by the C bridge. The source regression checks their declarations and call sites.

- [Window](warpui/src/windowing/winit/window.rs), [event loop](warpui/src/windowing/winit/event_loop/mod.rs) and [instance](warpui/src/rendering/wgpu/mod.rs) keep the window alive through teardown, join initialization and avoid a reset on final close. See the [Linux reproducer](../docs/LINUX_SHUTDOWN.md). Windows subscribes to reachability events only for a registered callback.
- [wgpu resources](warpui/src/rendering/wgpu/resources.rs) cache adapter priorities for a stable sort and take one surface capability snapshot per adapter. Only CPU DX12 requests the memory-oriented allocation hint.
- [Direct3D 11](warpui/src/rendering/wgpu/renderer/dx11.rs) uses WarpUI’s scene, glyph rasterizer, instance data and [WGSL](warpui/src/rendering/wgpu/shaders). Windows builds of WarpUI add one direct dependency on [ferric-platform](../crates/ferric-platform/src/windows/d3d11.rs). See [eligibility and fallback](../docs/WARPUI_CAPABILITY_REPORT.md#windows-rendering-path). Core reports [GraphicsBackend::Dx11](warpui_core/src/platform/mod.rs) and [GPUBackend::Dx11](warpui_core/src/rendering/gpu_info.rs).
- The [glyph atlas](warpui/src/rendering/atlas/manager.rs) starts at 256 pixels per side. New pages grow to at most 1024 without moving existing glyphs. Rendering tests cover growth, full pages and invalid sizes. The winit delegate now includes its cursor field during unit tests, matching the existing test-only assignment. Seven Linux cursor theme tests now create real private directories under the test target instead of relying on the external Warp workspace fixture.
- [Core startup](warpui_core/src/core/app.rs) leaves SVG font discovery to the [image cache](warpui_core/src/image_cache.rs). SVG elements named `text`, `image` or `feImage` trigger lazy system font discovery. The former Roboto asset stays outside both trees.
- The [Windows background executor](warpui_core/src/async/native/executor.rs) uses at most two Tokio scheduler workers. The shell has one directory read in flight per window and needs a worker available for other tasks. Tests retain their single-worker setting. Driver and blocking threads have independent lifetimes.

## Verification

Run `python -I tests/check_vendor.py` before Cargo. For each tree, sort by relative POSIX path, then hash the concatenated ASCII records `sha256hex  relative/path` with two spaces and LF endings. Then run `python -I tests/check_warp.py` for the manifest pins and resolved graph, and `python -I scripts/dependency-inventory.py` for both source digests and licenses. On updates compare a separate pristine extraction against the patches and review every difference before changing any pin.
