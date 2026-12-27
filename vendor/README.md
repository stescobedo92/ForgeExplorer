# WarpUI renderer patch

Cargo keeps both original Warp dependencies pinned to [1ee63fe1878495b0a28875e95e1531d5cbb349a5](https://github.com/warpdotdev/warp/tree/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui). A patch redirects only `warpui` to [this MIT source tree](warpui/LICENSE-MIT). The event loop and adapter selection live inside the crate. Its public callbacks cannot suppress a graphics reset after the last window closes. The [reproducer and debugger results](../docs/LINUX_SHUTDOWN.md) show why changing only a Ferric callback was insufficient.

## Source identity

- Copied the exact Git blobs under `crates/warpui/src`, its build script and the top-level MIT notice using [the restricted extractor](../tests/diagnostics/renderer.py). The original blob-set fingerprint is `02e67ea5c79d213c9f261b28c767c1bbfc992692aac421bccaf9d415f0434fe5`.
- Flattened the upstream workspace manifest from the pin's Cargo metadata. The generated [Cargo.toml](warpui/Cargo.toml) has SHA-256 `ea289aef78e19408d79379c64d204531333a938f40bf106348266043102a934c`. Its non-development dependency edges and conditional features are checked in the complete [graph test](../tests/check_warp.py). No other part of Warp's application is included.
- [The offline verifier](../tests/check_vendor.py) binds each relative filename and unmodified file bytes including the four patch files as reviewed. Its 143-file pre-change digest was `043a99951fe00d7b3d2b326c01b992eb4f2953797df4207174cf7e23ea6d681e`. The isolated lifecycle build used `60b441b326fb03263f83c3d0f477d08e4f04de42db639d3568512d42dbfe304a` and the integrated build uses `484177d6e0d26f585daf414f9d9a3e10143a8a469afb82d251811ac849a18fcb`. Preserving unedited upstream blobs includes existing trailing whitespace in four files.

## Four source changes

1. [Winit event loop](warpui/src/windowing/winit/event_loop/mod.rs) releases resources on final close and drains outstanding initialization at exit. Multiwindow recovery stays available.
2. [Window](warpui/src/windowing/winit/window.rs) separates releasing the surface from requesting a replacement instance. The native window is alive during resource release.
3. [Instance](warpui/src/rendering/wgpu/mod.rs) retains the initialization worker and joins it on first use, reset or termination. It uses the explicit display handle without writing process-wide display variables.
4. [Resources](warpui/src/rendering/wgpu/resources.rs) uses one stable cached-key sort and one native surface capability query per adapter. The key order is stability, power, feature support and backend, with original enumeration order for ties. The device request asks for memory-oriented allocation only on CPU DX12. Explicit backend choices, downranking, validation, surface formats, presentation policy, retries and CPU fallback remain in place.

Run `python -I tests/check_vendor.py` before invoking Cargo. In a trusted checkout, use `python -I tests/check_warp.py` for the graph and `python -I scripts/dependency-inventory.py` for licenses. On update, regenerate a separate pristine tree from the newly reviewed revision, compare each diff and review both digests independently. Never derive an expected pin from the working tree during a build.
