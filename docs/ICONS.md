# Icon design and export

![Ferric Files at 16 pixels](../assets/icons/png/16.png) ![Ferric Files at 32 pixels](../assets/icons/png/32.png) ![Ferric Files at 64 pixels](../assets/icons/png/64.png)

The [application mark](../assets/icons/app-icon.svg) combines a slanted F, a white paper edge and a teal folder tab. Its petrol tile gives the mint letter a consistent background across light and dark surfaces. The conservative contrast between the darkest letter and the lightest tile colors is 5.39:1. Transparent corners keep the silhouette visible over a host background. The two-tone mark uses one source across themes.

The mark, shortcut folders and glyphs are original project artwork under the [project terms](../LICENSE). No third-party artwork, fonts or OS glyphs were traced or bundled. The [third-party record](../THIRD_PARTY_NOTICES.md) covers libraries and assets governed by other terms.

## Asset catalog

The [pinned wgpu icon shader](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/shaders/image_shader.wgsl#L76-L86) reads the red channel as coverage. White strokes supply full coverage. An early run with black strokes produced invisible window controls despite valid SVG geometry. The validator rejects that regression. Inspect glyphs on the actual tinted surface.

| Use | File and dimensions | Encoded bytes |
| --- | --- | ---: |
| Editable and scalable source | [app-icon.svg](../assets/icons/app-icon.svg), 128-unit square | 844 |
| Windows | [app-icon.ico](../assets/icons/app-icon.ico), 16, 24, 32, 48, 64, 128 and 256 px | 28,280 |
| macOS | [app-icon.icns](../assets/icons/app-icon.icns), 16, 32, 128, 256 and 512 pt at 1× and 2×, plus 64 pt at 1× | 213,111 |
| Linux and shared export inputs | [PNG files](../assets/icons/png/), 16, 24, 32, 48, 64, 128, 256, 512 and 1024 px | 159,871 |
| Recolorable UI and fallback shapes | [51 SVG masks](../assets/icons/glyphs/), 24 × 24 | 14,700 |
| Quick access | [Six SVG illustrations](../assets/icons/shortcuts/), 56 × 48 | 5,623 |

These are file sizes. The [performance report](PERFORMANCE.md) measures the total linked executable separately. The 1024 px frame supplies the 512 pt Retina image. A Linux package should install the 16–512 px sizes and the scalable SVG under the same desktop entry name. Packaging is pending.

The file-type fallback names are `folder`, `file`, `image`, `audio`, `video`, `archive`, `document`, `code`, `executable`, `drive`, `network` and `trash`. Prefer native icons when the file service is available. The monochrome shapes have rounded 1.8-unit strokes and transparent backgrounds. Apply the active foreground color through the mask. Use the corresponding masks and text labels in forced colors. Host high-contrast behavior requires native verification.

### Shortcut contrast

| Shortcut | Symbol | Minimum contrast |
| --- | --- | ---: |
| Desktop | Monitor | 4.39:1 |
| Downloads | Down arrow and tray | 4.91:1 |
| Documents | Folded sheet | 4.67:1 |
| Pictures | Mountains and sun | 4.55:1 |
| Music | Joined notes | 4.51:1 |
| Videos | Clapperboard and play symbol | 5.20:1 |

The [verification script](../scripts/icons.py) compares each foreground stroke with the minimum of each background gradient channel. Values are rounded down to two decimals. The formula uses [WCAG relative luminance](https://www.w3.org/TR/WCAG22/#dfn-relative-luminance) with a [3:1 non-text contrast threshold](https://www.w3.org/TR/WCAG22/#non-text-contrast). It checks the source colors. Antialiasing, OS selection colors, display scaling and active UI states still need screenshot review.

## Verify the checked-in assets

Run in a trusted, private checkout from the repository root. Use Python 3.11+ with `python3` on Linux or macOS.

```sh
python -I scripts/icons.py
python -I scripts/icons.py --test
```

These commands use the standard library and run offline. The first checks the vector vocabulary, exact catalog, bounded PNG structure and decompression, Windows and macOS container bytes, and [export hashes](../assets/icons/app-icon.sha256). The second runs six regression tests covering invisible masks, active or externally linked SVG, oversized dimensions, insufficient contrast, damaged or mismatched PNGs, Windows directory offsets and macOS chunk boundaries.

The six tests passed on Windows and Linux under WSL2. A second export from the vector sources alone in an isolated Windows checkout matched all 12 checksums. Replacing its PNG directory with an NTFS junction caused rejection before any write to the outside sentinel directory. Linux also passed `sha256sum -c app-icon.sha256` from the icon directory.

An independent read of the generated files using Pillow 12.1.1 decoded seven Windows and eleven macOS representations and matched every RGBA frame to its PNG. Pillow is optional and has no role in producing the assets. The [Windows taskbar](screenshots/01-icon/windows-taskbar.png) and [Linux Rofi launcher](screenshots/01-icon/linux-launcher.png) show the 24 px mark. The Windows check uses the same executable bytes at a new path to avoid a stale Explorer cache. Rofi reads the staged desktop entry and hicolor theme on a private display. The macOS Dock remains unverified. The [evidence manifest](screenshots/EVIDENCE_MANIFEST.md) records captures of the running application.

## Rebuild from the vector source

The standalone [resvg CLI 0.47.0](https://github.com/linebender/resvg/tree/v0.47.0) uses the same renderer version already selected in the application lockfile. This tool is licensed MIT or Apache-2.0. Its first installation needs Cargo's dependency cache or network access. It adds no Cargo dependency or runtime tool to the application. The reduced CLI feature set omits raster decoders. The renderer uses no system fonts. No external resource references are allowed.

```powershell
cargo install --locked --version '=0.47.0' --no-default-features --features text,system-fonts,memmap-fonts --root target/icon-tool resvg
python -I scripts/icons.py --resvg target/icon-tool/bin/resvg.exe
```

The second command renders all SVGs and compares all generated frames to the tracked files without writing. On Linux and macOS omit `.exe`. To regenerate after an intentional artwork change, run the following and review the complete asset diff.

```powershell
python -I scripts/icons.py --resvg target/icon-tool/bin/resvg.exe --write
python -I scripts/icons.py --test
git diff --stat -- assets/icons
```

Provide an explicitly trusted executable and exclude concurrent writers. The script refuses linked asset directories and replaces only the fixed export files, one atomic replacement at a time. An interrupted multi-file update may need another export. Verification catches mixed versions. The command handles only the project's controlled assets. It must never be exposed to user-selected SVGs, scripts or executables.

The portable containers carry the original PNG bytes. The [Windows build](../crates/ferric-app/build/icon.rs) also writes a 55,519-byte resource ICO in Cargo's private build directory. It packs 16–64 px frames as bottom-up BGRA bitmaps with one-bit AND masks. The 128 px and 256 px frames remain PNG. The compiled resource and the portable ICO use the same pixels. The seven decoded RGBA frames matched the original PNG files byte for byte on the reference PC. Tests compare both native window handles against the independently packaged portable icon. See Microsoft's [ICO directory format](https://devblogs.microsoft.com/oldnewthing/20101018-00/?p=12513) and [PNG support](https://devblogs.microsoft.com/oldnewthing/20101022-00/?p=12473), Apple's [icon size and scale guidance](https://developer.apple.com/library/archive/documentation/GraphicsAnimation/Conceptual/HighResolutionOSX/Optimizing/Optimizing.html) and the [ICNS chunk type map](https://docs.rs/icns/latest/src/icns/icontype.rs.html).
