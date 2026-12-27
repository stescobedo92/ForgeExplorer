# Third-party notices

Ferric Files uses the packages in the [resolved inventory](docs/dependencies.csv). The [license review](docs/DEPENDENCIES_AND_LICENSES.md) records the scope, component choices and outstanding checks before redistribution.

| Component | Upstream source and notice |
| --- | --- |
| warpui 0.0.0 and warpui_core 0.1.0 | Copyright © 2020–2026 Denver Technologies, Inc. [Source](https://github.com/warpdotdev/warp/tree/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates) · [MIT](docs/licenses/WarpUI-MIT.txt) |
| Servo Core Foundation, Core Foundation Sys, Core Graphics, Core Graphics Types and Core Text | [Source](https://github.com/servo/core-foundation-rs/tree/6f844cf1a1a18e25b70fcdf1bcdc458555bd2eff) · [MIT](docs/licenses/core-foundation-rs-MIT.txt) |
| cosmic-text 0.12.0 | [Source](https://github.com/warpdotdev/cosmic-text/tree/a7c7b71497542758e08f77390b8efce543b3181f) · [MIT](docs/licenses/cosmic-text-MIT.txt) |
| font-kit 0.12.0 | [Source](https://github.com/warpdotdev/font-kit/tree/a04b225ecb639bb850f21d05212cfdc7465000f3) · [MIT](docs/licenses/font-kit-MIT.txt) |
| winit 0.30.13 and dpi 0.1.1 | [Source](https://github.com/warpdotdev/winit/tree/14db95a686387211d57cf2afd1d908b2d82a20fe) · [Apache-2.0](docs/licenses/winit-Apache-2.0.txt) |
| dwrote 0.11.5 | Servo Project developers and contributors. [Corresponding upstream source](https://github.com/warpdotdev/dwrote-rs/tree/a71ce6c0136f7d0954a9a8b181b5b2d8ace5eb9c) · [MPL-2.0](docs/licenses/Mozilla-Public-License-2.0.txt) |
| raw-window-handle 0.6.2 | [Registry package](https://crates.io/crates/raw-window-handle/0.6.2) · MIT OR [Apache-2.0](docs/licenses/Apache-2.0.txt) OR Zlib |
| windows 0.62.2 | [Registry package](https://crates.io/crates/windows/0.62.2) · MIT OR [Apache-2.0](docs/licenses/Apache-2.0.txt) |
| naga 30.0.2 | [Registry package](https://crates.io/crates/naga/30.0.2) · MIT OR [Apache-2.0](docs/licenses/Apache-2.0.txt) |
| pathfinder_color 0.5.0 | Copyright © 2020 The Pathfinder Project Developers. [Source](https://docs.rs/crate/pathfinder_color/0.5.0/source/src/lib.rs) · [Apache-2.0](docs/licenses/Apache-2.0.txt) |
| rstar 0.14.0 | [Source](https://docs.rs/crate/rstar/0.14.0/source/) · [Apache-2.0](docs/licenses/Apache-2.0.txt) |
| tracing 0.1.45 | [Source](https://docs.rs/crate/tracing/0.1.45/source/) · [MIT](docs/licenses/tracing-MIT.txt) |
| bounded-vec-deque 0.1.1 | Copyright © 2019 Moongoodboy. [BSD-3-Clause](docs/licenses/bounded-vec-deque-BSD.txt) |

Both [patched source trees](vendor/README.md) retain Denver Technologies’ MIT notice in [warpui](vendor/warpui/LICENSE-MIT) and [warpui_core](vendor/warpui_core/LICENSE-MIT). The Windows shader bytecode is compiled from [WarpUI’s MIT WGSL sources](vendor/warpui/src/rendering/wgpu/shaders). The SDK compiler stays on the build host.

## Roboto Regular

Earlier binaries used the upstream SVG fallback. The [current Core cache](vendor/warpui_core/src/image_cache.rs) uses system fonts. The [Windows image comparison](docs/DEPENDENCIES_AND_LICENSES.md#font-comparison) found no exact copy of the earlier font in the tested release prototype.

The historical font is 181,716 bytes. SHA-256 is `747e6a2e82926f4cc92aef1cd1a4de05e43bbd61ca1c8eade85386c1d6e71bf1`. The [upstream directory](https://github.com/warpdotdev/warp/tree/1ee63fe1878495b0a28875e95e1531d5cbb349a5/app/assets/bundled/fonts/roboto) supplies [SIL OFL 1.1](docs/licenses/Roboto-OFL.txt), copyright 2011 The Roboto Project Authors. The font's internal records identify copyright 2011 Google Inc. and [Apache-2.0](docs/licenses/Apache-2.0.txt). Keep both notices and hold distribution of images containing that font pending provenance verification.

## Project artwork

The [Ferric Files mark, shortcut folders and monochrome glyphs](docs/ICONS.md) are original project artwork under the [project license](LICENSE). The exports use the same original vector artwork. OS taskbar and launcher captures document how the host displays the mark. Neither host's artwork is bundled with the application.

Distribution requires a fresh, complete notice bundle for the exact packages and assets shipped on each target.
