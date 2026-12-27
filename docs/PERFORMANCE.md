# Performance and size

## Current directory and X11 measurements

**2026-12-27** · [Release identities, raw timings, fixture details and limitations](PHASE_2.md). In a single 10,000-file tab the 30-second RSS was 79,474,688 bytes on Windows and 26,955,776 bytes on WSL2 X11. Both fit 80,000,000 bytes. The Windows peak and Linux discovery child exceed this idle budget transiently. The measured Windows focused-client p50/p95 was 137.896/204.878 ms across 20 warm launches. The [300 ms cold gate](WINDOWS_COLD.md) has zero eligible observations. Earlier results below remain specific to their versions.

## Phase 1 Windows hardware follow-up

**2026-12-26 · Windows memory passed locally. Cold startup remains open.** The [experiment log](WINDOWS_HARDWARE.md) records build hashes, diagnostic controls, fixture and observer limitations. The [reference PC](#phase-0-scope) retained its system configuration. The release used its default hardware path and a 1120 × 720 client at 96 DPI. The baseline and candidate were measured in separate blocks. No change to the [budgets and protocols](#budget-checks-for-subsequent-gates) was made.

| Release | Warm F6 response from process launch p50 / p95 ms | One tab, 10,000 files, 30 s RSS in bytes | Stripped bytes |
| --- | ---: | ---: | ---: |
| [Windows before](measurements/windows-p1-quiet-interactive.json) | 399.347 / 444.728 | [168,869,888](measurements/windows-p1-before-10k.json) | 13,513,216 |
| [Windows V7](measurements/windows-p1-dx11-v7-interactive.json) | 231.313 / 248.850 | [79,491,072](measurements/windows-p1-dx11-v7-medium.json) and [78,712,832](measurements/windows-p1-dx11-v7-repeat.json) | 13,415,936 |
| [Linux under WSL2, Xvfb](measurements/linux-p1-gpu-warm.json) | 292.365 / 344.094 | [152,530,944](measurements/linux-p1-gpu-paired10k.json) | 17,325,776 |
| [Linux repeat](measurements/linux-p1-gpu-repeatwarm.json) | 96.943 / 107.059 | [152,289,280](measurements/linux-p1-gpu-repeat10k.json) | 17,325,776 |

Windows used a fresh directory of fixed regular text files each time. Total working set at 15 s and 30 s was below the 80,000,000-byte idle limit on both V7 runs. Peaks of 80,855,040 and 80,719,872 bytes occurred before settling. First rows were observed after 39.718 and 38.669 ms. Each warm timing block contains 20 fresh processes after calibration. Interactive cold presentation within 300 ms needs separate evidence. The 20 MB binary limit passed on both systems. Both missed the 12 MB stretch target.

### Local Linux regression

Ubuntu 26.04 x64 on WSL2 used Xvfb and Mesa software rendering. Memory exceeds the budget in this configuration. The first 10k trial spent 30 seconds at Home and the repeat spent one second there. Observed first rows took 141.925 and 17.698 ms respectively. The difference in preconditions and changing host load preclude treating the second observation as a fix. Sorting and presentation timing are unverified.

The candidate passed [read-only browsing](measurements/linux-p1-gpu-browse.json) and [navigation to index 512](measurements/linux-p1-gpu-native513.json) through native names containing invalid UTF-8. In [eight reference views](measurements/linux-p1-gpu-baseline-rgb.json), 524 pixels changed by at most two RGB levels per channel. [Earlier 300% checks](measurements/linux-p1-gpu-early-300.json) found intermittent Ctrl+W timeouts on both a reference and an intermediate candidate. Extra key spacing in a diagnostic run cannot certify unmodified 300% behavior. The final comparison covers 96 DPI.

Shutdown checks produced 20 clean exits across [12 burst cases](measurements/linux-p1-gpu-shutdown-burst.json), [three single-CPU GL cases](measurements/linux-p1-gpu-shutdown-burst-single.json), [four traces](measurements/linux-p1-gpu-shutdown-trace.json) and [one single-CPU GL trace](measurements/linux-p1-gpu-shutdown-trace-single.json). All traces showed zero new workers between the close marker and exit. The [earlier crash analysis](LINUX_SHUTDOWN.md) explains the remaining attribution gap.

The sections below preserve earlier baselines and experiments in chronological order.

## Phase 0 scope

Phase 0 opened a single WarpUI welcome window. That release had no folder model, file operations or benchmark targets. Binary size was the only product budget measurable with that surface. A responsive native window alone does not establish that the first frame has been painted or that input has been handled.

The reference machine runs Windows 11 Pro 10.0.26300 on a Core i9-12900K with 16 cores, 24 logical processors, 31.75 GiB visible RAM and a Samsung 980 PRO 1 TB NVMe drive. The display uses Intel UHD Graphics 770, driver 31.0.101.3959, at 1920 × 1080 and 60 Hz. Linux observations use Ubuntu 26.04.1 under WSL2 on the same computer, kernel 6.18.58.1-microsoft-standard-WSL2, 24 logical processors and 15.49 GiB visible RAM. WSL results describe this virtualized system only. MB is decimal throughout the budget.

## Release process

Rust 1.101.0 builds the locked workspace with `opt-level = 3`, fat link-time optimization, one codegen unit, stripped symbols and unwinding. This is the required initial profile. Phase 0 did not compare `s` or `z`. See the [Phase 1 experiments](#phase-1-renderer-and-allocation-review). No test has justified `panic = "abort"`. Keep unwinding until cancellation, cleanup and error-path tests establish whether abort is safe.

Run from a trusted local workspace with Python 3.11+ and PowerShell 7.

```sh
python -I scripts/build-release.py --test
python -I scripts/build-release.py
pwsh -NoProfile -File scripts/ci/size.ps1
```

[The release driver](../scripts/build-release.py) uses Cargo's [encoded compiler flags](https://doc.rust-lang.org/cargo/reference/environment-variables.html) for this build process, overriding ambient Rust flags. It applies [source path remapping](https://doc.rust-lang.org/rustc/remap-source-paths.html) to the home directory, external Cargo and rustup homes and the workspace. It checks the executable Cargo reports. Use `--check-only` to recheck a native artifact in the default target directory or `CARGO_TARGET_DIR`. CI should run the same driver, then the size check. Each trial must retain its binary hash and toolchain version.

The initial Windows executable measured 10,657,792 bytes with zero COFF symbols, yet contained 504 UTF-8 references to the local Cargo tree and one to the checkout. The driver rejected that build. Its scan covers literal UTF-8 and UTF-16LE prefixes, including slash variants and common case variants. It cannot prove the absence of encoded strings, unlisted paths, alternate spellings or private information in debugging files. Keep PDBs and Cargo reports out of release packages. No claim of byte-for-byte reproducibility has been tested.

## Phase 0 measurements

### Executable sizes

| Platform | Stripped bytes | 20 MB target | 12 MB stretch |
| --- | ---: | --- | --- |
| Windows 11 x86-64, MSVC | 10,660,352 | 9,339,648 below | 1,339,648 below |
| Ubuntu 26.04.1 x86-64, WSL2 | 15,313,592 | 4,686,408 below | 3,313,592 above |
| macOS and all ARM64 targets | Unmeasured | Pending native build | Pending native build |

Windows SHA-256 is `7d2e64c674f80b9645bd5a1cf7dde6eec04a435179812435abb8b1fdee18ea03`. LLVM reported zero COFF symbols and a basename-only CodeView reference to `ferric_app.pdb`. The raw file consists of 1,024 header bytes, 8,080,896 bytes of `.text`, 2,294,272 of `.rdata`, 4,608 of `.data`, 244,736 of `.pdata` and 34,816 of `.reloc`. The private path scan passed. A second count found zero local profile or workspace references, 503 remapped home prefixes and one remapped checkout prefix.

Linux SHA-256 is `e21922602d34b9099b3ac17cfede1caa02134be4dab6324af8dce307d5cee4cd`. The executable is a stripped, dynamically linked x86-64 ELF PIE. Its largest sections include 11,604,133 bytes of `.text`, 1,344,076 bytes of `.rodata`, 898,120 bytes of `.eh_frame` and 511,200 bytes of `.rela.dyn`. The private path scan passed.

For the Linux stretch gap, use a symbolized diagnostic companion build to attribute the code and read-only data before testing feature reductions. Investigate redundant graphics backends and unused asset decoders against the supported hardware matrix. Compare every change with the same release profile, startup, graphics and safety tests. No reduction is claimed. Preserve fallbacks, unwinding and input checks unless evidence establishes a safe alternative.

The first Windows prototype before lifecycle and privacy fixes was 10,657,792 bytes. The initial Linux prototype was 15,315,896 bytes. These historical measurements establish a baseline only. The revisions also change window behavior, so a difference between them and a later build cannot be attributed solely to remapping.

Use the following commands to inspect a Windows build with the pinned toolchain's `llvm-tools-preview` component.

```powershell
$llvm = Join-Path (rustc --print sysroot) 'lib/rustlib/x86_64-pc-windows-msvc/bin'
& "$llvm/llvm-readobj.exe" --file-headers --sections target/release/ferric-app.exe
Get-FileHash -Algorithm SHA256 -LiteralPath target/release/ferric-app.exe
```

For Linux use `file`, `stat -c %s`, `sha256sum` and `size -A` on `target/release/ferric-app` under the selected target directory. ELF section sizes can include zero-initialized storage without an on-disk payload. Compare actual file lengths to the cap.

### Dependency graph

The locked graph below counts distinct package IDs reported by `cargo tree`, including the executable itself. It is platform-specific dependency evidence. The macOS row comes from Cargo resolution on Windows and supplies no macOS binary measurement.

| x86-64 target | Normal edges | Normal and build edges |
| --- | ---: | ---: |
| Windows MSVC | 322 | 343 |
| Linux GNU | 375 | 393 |
| macOS | 244 | 265 |

Repeat for each triple with `cargo tree --locked -p ferric-app --target x86_64-pc-windows-msvc --edges normal --prefix none --format '{p}'`. Remove trailing ` (*)` markers and count unique lines. Repeat with `--edges normal,build`. Compiler plug-ins may appear along normal edges. These counts do not measure runtime library loads.

### Compile cost

The first Linux x86-64 build ran on 2026-12-26 at 23:38:48 UTC, with concurrent Windows build activity. `cargo build --release --locked --timings -p ferric-app` used six jobs, 534 build units and zero fresh units. Cargo reported 330.2 s wall time. This records the first welcome-window build before the final lifecycle changes. To repeat, use a fresh private target directory, this profile and the same remaps. Inspect the local Cargo timing report under `cargo-timings/`. Its source paths must remain private.

| Selected Linux build units | Cargo wall duration |
| --- | ---: |
| ferric-app, including final link | 142.52 s |
| warpui 0.0.0 | 44.76 s |
| warpui_core 0.1.0 | 34.76 s |
| naga 30.0.2 | 32.10 s |
| wgpu-core 30.0.2 | 30.12 s |
| winit 0.30.13 | 15.50 s |
| image 0.25.10 | 14.84 s |
| wgpu 30.0.2 | 7.73 s |
| cosmic-text 0.12.0 | 6.01 s |
| font-kit 0.12.0 | 1.23 s |
| rstar 0.14.0 | 0.42 s |
| ferric-ui | 0.39 s |
| tracing 0.1.45 | 0.25 s |
| Each of the seven local compatibility packages | 0.07–0.10 s |
| pathfinder_color 0.5.0 | 0.06 s |

Build units overlap. Their durations cannot be added to predict a speedup. Fat LTO combines and discards code across crate boundaries. A compiled library archive contains metadata and intermediate code, so its file length cannot establish marginal executable bytes. Inspect `cargo tree --locked -p ferric-app -e features` and the linked sections before requesting any new dependency. Compare two otherwise identical real builds to establish the effect of a feature change.

### Windows baseline

The [20 raw observations](measurements/windows-hello-baseline.json) are from the initial path-remapped Windows executable `7d2e64c6…ea03`, using PowerShell 7.7.0. The priming run and every measured child exited normally. The digest matched before and after sampling.

| Welcome window observation | Minimum | p50 | p95 | Maximum |
| --- | ---: | ---: | ---: | ---: |
| Warm start to responsive titled window, ms | 87.220 | 241.186 | 320.361 | 322.069 |
| Working set one second later, bytes | 150,003,712 | 150,716,416 | 152,883,200 | 152,965,120 |

Two warm launches exceeded 300 ms. All 20 working sets exceeded 80 MB, even before adding a folder model. Treat startup and memory as open performance risks. The actual cold interactive and one-tab medium-folder tests are still pending. Profile initialization and allocations separately, including font discovery and graphics resource creation. Distinguish private allocations from mapped and shared pages while keeping total RSS as the acceptance metric. Re-run the same probe and record the true workload before claiming a fix.

`pwsh -NoProfile -File scripts/measure-windows.ps1` opens a priming window followed by 20 measured launches on an interactive Windows desktop. It starts a monotonic timer before process creation and polls every 5 ms for a responsive main window titled **Ferric Files**. It samples the process working set one second later, requests closure and requires exit code zero. It fails on a timeout, failed launch, abnormal exit or changed executable. The JSON output includes all samples and SHA-256. The nearest ranks for p50 and p95 are the 10th and 19th ordered values. These are warm-cache observations subject to polling and scheduler delays. The working set includes shared resident pages.

### Residency and graphics profile

With `-Residency`, the [same script](../scripts/measure-windows.ps1) samples one untouched child after 1, 5, 15 and 30 seconds. It requests [Windows process counters](https://learn.microsoft.com/en-us/windows/win32/wmisdk/accessing-wmi-preinstalled-performance-classes) only for that process ID. Nonprivate bytes are total working set minus private working set. This includes shareable pages regardless of how many processes actually reference them. Private committed bytes can include memory outside the working set.

At 30 seconds, the [baseline sample](measurements/windows-residency-baseline.json) measured 136,556,544 resident bytes, with 58,339,328 private and 78,217,216 nonprivate. The peak working set was 152,850,432 bytes. Private commit measured 86,253,568 bytes.

The [backend profile](measurements/windows-backends.json) records five successive launches of that same baseline executable, one per configuration. Run the script with `-BackendProfile` to repeat. Only the launched process receives the requested `WGPU_BACKEND` override. The default comparison clears both backend and presentation overrides for that child. The final variant also sets `WARP_USE_DIRECT_COMPOSITION=0`. Three seconds after responsiveness the script samples memory and captures a restricted list of graphics module names and mapped image sizes. The latter are virtual sizes and must not be counted as resident memory.

| Backend request | RSS bytes | Private resident bytes | Private committed bytes | Loaded modules |
| --- | ---: | ---: | ---: | ---: |
| Default | 150,069,248 | 73,994,240 | 104,386,560 | 65 |
| DirectX 12 | 65,331,200 | 20,791,296 | 304,766,976 | 63 |
| Vulkan | 347,734,016 | 288,395,264 | 320,897,024 | 55 |
| OpenGL | 131,379,200 | 68,067,328 | 89,264,128 | 53 |
| DirectX 12 with composition disabled | 64,831,488 | 20,459,520 | 304,226,304 | 63 |

The unrestricted process mapped the Vulkan loader and Intel Vulkan driver alongside D3D12 and OpenGL modules. Neither Vulkan module appeared in the DirectX 12 samples. The DirectX 12 sample had 84,738,048 fewer resident bytes and 200,380,416 more private committed bytes than the unrestricted sample. The observations describe one driver and one workload. Loaded images alone cannot identify the presenting adapter or attribute all memory to it.

WarpUI selects [enabled backends during instance construction](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/mod.rs#L33-L61). Its [backend mask](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/mod.rs#L149-L152) uses the [wgpu environment parser](https://docs.rs/wgpu-types/30.0.2/wgpu_types/struct.Backends.html#method.from_env). A preferred backend affects ordering [after enumeration](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/resources.rs#L282-L321). Restricting the mask changes which adapters can be tried at all. Keep a recovery path for unsupported hardware.

WarpUI flags [this Intel UHD 770 with DirectX 12 or Vulkan](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/resources.rs#L526-L539) for a known presentation risk and [lowers their priority](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/resources.rs#L786-L789). A legible frame and lower RSS leave frame pacing, fallback behavior and commit pressure to be checked before making a performance claim.

**Decision.** Retain WarpUI's default adapter selection. The memory result alone does not justify disabling the other backends. No production backend change or budget exception was made.

### Loaded image residency

The [second graphics profile](measurements/windows-hello-images.json) used the same Phase 0 executable for all six permutations of three backend masks. Each mask ran six times, twice in each position. The following medians average the third and fourth ordered observations. Run `pwsh -NoProfile -File scripts/measure-windows.ps1 -ImageProfile` with the original binary to repeat.

| Child backend mask | Working set, bytes | Private resident, bytes | All loaded images, resident bytes | Graphics images, resident bytes | Executable, resident bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Default | 150,575,104 | 74,170,368 | 54,575,104 | 31,162,368 | 5,148,672 |
| DirectX 12 and OpenGL | 140,781,568 | 69,320,704 | 48,990,208 | 25,735,168 | 5,038,080 |
| OpenGL only | 131,739,648 | 68,427,776 | 40,423,424 | 19,423,232 | 4,849,664 |

The script starts the process counter query about three seconds after the window responds. The first query completed at 7,333 ms and the remaining 17 at 3,189–3,245 ms. Keep this timing variation in mind when comparing the independent medians. Immediately after the query, a [test helper](../tests/WindowsImageResidency.cs) uses [QueryWorkingSetEx](https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-queryworkingsetex) to count valid pages within each loaded module of the same child. It reads no page contents. Only selected graphics module names and aggregate counts are recorded. The graphics and executable columns are subsets of all loaded images. Image pages may also be private. These measurements overlap and differ in timing, so adding them or deriving a precise heap size by subtraction would be misleading.

Excluding Vulkan reduced the median working set by 9,793,536 bytes on this machine. The Vulkan loader and Intel Vulkan module together occupied 5,427,200 resident bytes in each default trial. They were absent from both restricted configurations. Even the OpenGL-only median exceeded 80 MB by 51,739,648 bytes before opening any folder. Dropping fallback options leaves a substantial gap.

### What the pinned renderer can change

- [Public rendering options](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui_core/src/rendering/mod.rs#L45-L78) control text strokes, GPU power preference and backend preference. WarpUI adds [1024 × 1024 glyph textures on demand](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/glyph_cache.rs#L13-L132). A [single RGBA8 level](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/texture_with_bind_group.rs#L25-L38) contains 4 MiB of texels. This describes resource capacity, without predicting host residency. The [rectangle renderer](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/renderer/rect.rs#L93-L96) reserves space from the current layer's rectangle count.
- The [device request](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/resources.rs#L662-L671) inherits wgpu's [performance-oriented memory hint](https://docs.rs/crate/wgpu-types/30.0.2/source/src/device.rs#57). For DirectX 12 and Vulkan, [minimum device and host blocks](https://docs.rs/crate/wgpu-hal/30.0.2/source/src/lib.rs#445) are 128 MiB and 64 MiB. The memory-oriented hint would reduce the minima to 8 MiB and 4 MiB. [OpenGL ignores the hint](https://docs.rs/crate/wgpu-hal/30.0.2/source/src/gles/adapter.rs#1083). A block minimum does not establish how many physical pages a process will touch.
- [AppContext creates its own default executor](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui_core/src/core/app.rs#L823). Its [native worker count](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui_core/src/async/native/executor.rs#L144-L168) follows logical CPU count. Avoid a duplicate pool and bound submitted work.
- The app requests one UI font family. Separately, WarpUI [prepares an SVG database at startup](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui_core/src/core/app.rs#L870-L875) even for the welcome screen. This task [discovers system fonts and loads the bundled fallback](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui_core/src/image_cache.rs#L26-L41). Profile this path independently of the app's icon count before proposing an upstream option to skip font discovery for text-free SVG assets.

The pin exposes no supported application setting for these allocation sizes. Keep the default adapter selection and measure private allocations by stack before adding caches. For an upstream experiment, compare lazy adapter enumeration that preserves fallback with eager initialization. Test presentation intervals, acknowledged input, committed memory and recovery when the first backend fails on this GPU and a second GPU. No production fix or exception follows from these profiles.

## Phase 1 shell measurements

The shell opens one Home tab with built-in destinations. Both accepted executables came from revision `6fb3e8ef4a941100e00056b69044d7961ebbd485`. They have no medium-folder dataset. The reference launches used a 1120 × 720 client at 96 DPI, normal system appearance and the default adapter selection. Neither the true cold gate nor the folder memory gate has been demonstrated.

### Release size

| Platform | Stripped bytes | Growth since Phase 0 | Margin below 20 MB | Excess over 12 MB |
| --- | ---: | ---: | ---: | ---: |
| Windows x86-64, MSVC | 13,433,856 | 2,773,504 | 6,566,144 | 1,433,856 |
| Ubuntu x86-64, WSL2 | 17,468,720 | 2,155,128 | 2,531,280 | 5,468,720 |
| macOS and ARM64 | Pending | Pending | Pending | Pending |

Windows SHA-256 is `11c7527e449fbc06ca4f0cf21354c29524d195e766bb5747c3b542d0b691d633`. The executable has zero COFF symbols. Raw sections consist of 10,434,048 bytes of `.text`, 2,637,312 of `.rdata`, 4,608 of `.data`, 287,744 of `.pdata`, 29,184 of `.rsrc` and 39,936 of `.reloc`, plus 1,024 header bytes. The increase in `.text` accounts for 84.8% of the file growth. The new Windows resource section is only 29,184 bytes.

On the matching private Windows PDB, `llvm-pdbutil-21 dump --modules --section-contribs target/release/ferric_app.pdb` attributed 10,351,332 of 10,355,166 reported `.text` contribution bytes to the merged LTO object. This excludes section padding. It cannot separate the costs of individual Rust crates. Verify the PDB identifier against the executable with `llvm-pdbutil-21 dump --summary` and `llvm-readobj --coff-debug-directory`. Keep the raw module report private.

Linux SHA-256 is `10cdd2bef7f1d4805ac6900c3278b2409314111f33de0663487e733cbb28021e`. The stripped ELF contains 13,411,606 bytes of `.text`, 1,430,036 of `.rodata`, 1,006,176 of `.eh_frame` and 563,256 of `.rela.dyn`. Code accounts for 83.9% of the growth. Both platforms meet the hard cap and exceed the stretch target. Prioritize code attribution from a symbolized companion build and controlled release-profile comparisons. The numbers give little reason to sacrifice artwork quality.

### Warm startup and memory

| Observed event after process creation | Windows p50, ms | Windows p95, ms | Linux p50, ms | Linux p95, ms |
| --- | ---: | ---: | ---: | ---: |
| Responsive title on Windows, viewable X11 window on Linux | 256.441 | 283.931 | 27.707 | 33.559 |
| Initial Home row matched | 345.652 | 384.938 | 87.618 | 100.520 |
| Focused Home row matched after F6 | 379.485 | 416.452 | 101.172 | 110.054 |

Each platform completed 20 measured launches with clean exits. In the [Windows observations](measurements/windows-shell-interactive.json), every title was responsive within 300 ms. Every initial and focused capture came later. The interval from F6 dispatch to the focused capture had p50/p95 of 29.609/31.656 ms. In the [Linux observations](measurements/linux-shell.json), the corresponding interval was 12.635/14.159 ms. The required cold test remains open. Both runs used warm caches and the display environments differ.

| Untouched Home tab | Windows working set, bytes | Linux RSS, bytes |
| --- | ---: | ---: |
| Target 1 s | 170,053,632 | 158,154,752 |
| Target 5 s | 170,053,632 | 158,154,752 |
| Target 15 s | 161,816,576 | 158,154,752 |
| Target 30 s | 161,792,000 | 158,154,752 |

The first [Windows memory query](measurements/windows-shell-residency.json) spanned 1,015–5,048 ms. Its result has poor time resolution. Peak working set reached 170,053,632 bytes. At 30 seconds, 71,057,408 bytes were private resident and 90,734,592 nonprivate. Linux reported 102,998,016 private resident bytes and 128,736,256 proportional resident bytes at 30 seconds. The four Linux samples cannot establish a lifetime peak. The empty shell already exceeds 80 MB by 81,792,000 bytes on Windows and 78,154,752 bytes on this Linux configuration. Private memory alone cannot satisfy the RSS target.

The [visible-tab retention test](../crates/ferric-ui/src/paint.rs) covers 10,000 successive tab openings. The shell now releases hover state for tabs outside the visible range. This bounds retained interaction state as the strip scrolls. There is no measured claim of single-tab RSS savings from this change.

### Windows protocol

Run `pwsh -NoProfile -File scripts/measure-windows.ps1 -Interactive` from the trusted checkout on a steady interactive desktop. Keep the display, window size, theme, pointer position and system load fixed. Do not interact with the window. The [focus probe](../tests/measure_windows_focus.ps1) uses [client-only capture and targeted F6 messages](../tests/WindowsCapture.cs) exclusively on its launched child. It checks the title, process and window handle, then verifies the owner before each native operation. No global input, desktop capture or screenshot files are used.

An untimed launch calibrates the initial Home row and its focused appearance, then requires a second F6 to restore the same pixels. The probe samples two vertical strips at logical x coordinates 18 and 42 from y 96 through 224, scaled with the window's DPI. It rejects a hidden navigation pane, a changed scale or client size, an unresponsive window, a missing transition, a timeout or an abnormal exit.

Each of 20 measured launches starts its stopwatch immediately before process creation. It records the responsive title, the first matching initial client capture, dispatch of F6 and the first matching focused capture. Timings include scheduling, polling and [PrintWindow](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-printwindow) overhead. The final capture bounds the time to an observed client response. It cannot establish the physical screen presentation time. Hashing the executable and calibrating before the trials warm caches. The cold gate still requires 20 independent cold sessions and presentation evidence.

The original Phase 0 release served as a negative control. Its responsive welcome window had no F6 behavior and the interactive probe rejected it during calibration.

### Rejected Windows startup experiment

WarpUI [parses bundled assets synchronously](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui_core/src/assets/asset_cache.rs#L423-L429). The [first SVG](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui_core/src/image_cache.rs#L273-L284) may wait for the shared font database. We tested starting its existing one-time scan earlier to overlap window and graphics setup. The experimental executable measured 13,438,464 bytes, 4,608 above baseline, with SHA-256 `b5e5d3967810af7324ee2efd1de0b09b365024bae0ce56ff61cb22152c041c03`.

To reproduce, build two private working copies of the accepted revision with the same locked toolchain and `python -I scripts/build-release.py`. Apply only this change to the second copy before building.

```diff
--- a/crates/ferric-app/src/main.rs
+++ b/crates/ferric-app/src/main.rs
@@ -25,6 +25,12 @@ fn main() -> TerminationResult {
         let _ = writeln!(std::io::stderr(), "{}", ferric_ui::USAGE);
         std::process::exit(2);
     };
+    // Overlap WarpUI's single, shared SVG font scan with graphics initialization.
+    // On failure the toolkit still schedules its normal background prewarm.
+    #[cfg(windows)]
+    let _ = std::thread::Builder::new()
+        .name("svg-fonts".into())
+        .spawn(warpui::image_cache::prewarm_svg_font_db);
     let builder = AppBuilder::new(callbacks(), Box::new(ferric_ui::Art), None);
     #[cfg(target_os = "linux")]
     let builder = {
```

Use this revision of the measurement harness. Keep the original executable at `target/release/ferric-app.exe` and stage the alternate at `target/prewarm/release/ferric-app.exe`. Run `pwsh -NoProfile -File scripts/measure-windows.ps1 -PrewarmComparison`. This verifies distinct executable hashes, calibrates each build, requires matching client geometry and pixels and alternates which build launches first across 20 pairs. The first attempt timed out in the first pair. It produced no usable measurements. We added separate diagnostics for geometry changes and state timeouts. We then restarted from both calibrations with identical acceptance criteria. All 40 measured launches completed in the [full retest](measurements/windows-shell-prewarm.json).

| Warm event | Baseline p50 / p95, ms | Earlier scan p50 / p95, ms | Paired median change, ms | Median absolute deviation, ms | Earlier scan faster |
| --- | ---: | ---: | ---: | ---: | ---: |
| Responsive window | 105.823 / 179.996 | 99.059 / 173.896 | −1.1790 | 5.6525 | 12 of 20 |
| Initial Home row | 247.297 / 302.889 | 245.817 / 311.348 | +4.3635 | 15.7385 | 7 of 20 |
| Focus after F6 | 280.902 / 337.288 | 275.841 / 345.918 | +2.7245 | 18.5765 | 8 of 20 |

Each difference is alternate minus baseline within the same pair. For the paired median and unscaled median absolute deviation, use the midpoint of the two central observations. The per-build percentiles use nearest ranks. This distinction explains why the two p50 values alone can suggest a gain even when most matched trials are slower.

The same baseline showed a focused p50 of 379.485 ms in the independent warm series and 280.902 ms in these pairs. This variation makes an unpaired speedup claim unreliable. Within pairs the typical change was smaller than the variation, the focused p95 increased by 8.630 ms and both focused p95 values exceeded 300 ms. We rejected the extra thread, retained the original implementation and kept the cold target unchanged.

### Windows memory change since Phase 0

The [shell profile](measurements/windows-shell-images.json) repeats the [welcome-window experiment](measurements/windows-hello-images.json) with the accepted release and the same `-ImageProfile` protocol. An initial attempt stopped because a child exited before sampling. No partial measurements were kept. We added exit-status diagnostics and ran all 18 launches again. The full series completed with normal exits. All queries ended between 3,211 and 3,319 ms after the window responded. The early exit and the separate comparison timeout were not reproduced. Their causes remain unknown.

| Child backend mask | Median working set, bytes | Change from welcome, bytes | Median private resident, bytes | Median loaded images, resident bytes | Median graphics images, resident bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Default | 170,747,904 | +20,172,800 | 79,968,256 | 56,238,080 | 31,158,272 |
| DirectX 12 and OpenGL | 160,841,728 | +20,060,160 | 74,647,552 | 50,667,520 | 25,731,072 |
| OpenGL only | 151,885,824 | +20,146,176 | 73,732,096 | 42,078,208 | 19,415,040 |

All three configurations grew by about 20 MB. The selected graphics images changed by at most 8 KiB. On the default mask, median residency of all loaded images grew by 1,662,976 bytes, including 925,696 bytes in the executable. The larger change is outside the loaded image measurements. Comparing private and nonprivate medians separately, private residency grew by 5,797,888 bytes and nonprivate residency by 14,698,496 bytes. Independently computed medians need not sum to the median total.

The 1120 × 720 shell and 640 × 400 welcome window also differ in client size. At four bytes per pixel, a single full-size image would require 2,201,600 more bytes before padding. The actual number, formats and residence of graphics allocations were not measured. Hold client dimensions constant and profile heap and graphics allocation stacks before attributing the increase to particular resources. Preserve the adapter fallback and the 80 MB RSS target.

### Linux protocol

The [Linux driver](../tests/measure_linux.py) reuses the [X11 smoke helpers](../tests/smoke_linux.py). It requires Python 3.11+, Python Xlib, Xvfb and xauth. The reference VM uses Python 3.14.4, Python Xlib 0.33, Xvfb 21.1.22 and Mesa Vulkan drivers 26.2.4. The local run supplies Python Xlib through a trusted, private `deps/usr/lib/python3/dist-packages` path in `PYTHONPATH`. A system installation of `python3-xlib` needs no override. Run on an isolated software-rendered display with the same `CARGO_TARGET_DIR` as the build.

```sh
VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json \
  xvfb-run -a -s "-screen 0 1280x1024x24 -nolisten tcp -dpi 96" \
  python3 -B tests/measure_linux.py
```

The driver verifies a private X authority file and an empty display. It launches only the selected build and uses X11 for this child. Without a window manager it must explicitly grant focus to the new application window. The probe checks the PID, title, viewability and focus before sending F6 directly to that window. It compares a 25 × 129 pixel region of the Home row in memory. One calibration tests both directions. The 20 warm trials time process creation through the first viewable window, initial matching client capture and focused capture. This includes test overhead. The synthetic X server and software renderer cannot establish native display or GPU performance.

A separate child receives no synthetic input. At 1, 5, 15 and 30 seconds after viewability, the driver reads its [Linux memory totals](https://docs.kernel.org/filesystems/proc.html) from `smaps_rollup`. RSS includes all resident pages. Private residency sums clean and dirty private pages. PSS apportions shared pages among mappings. The kernel reports these in KiB, converted to bytes here. The script requires successful child exit and the same executable hash throughout. Append `--check-debug` to exercise calibration, one input trial and one memory sample on a debug build without emitting benchmark data.

### Linux resident mappings

A separate [30-second profile](measurements/linux-shell-mappings.json) on the same Xvfb display measured **158,420,992 bytes RSS**. The [probe](../tests/profile_linux.py) reads only its own verified release child's [per-mapping counters](https://github.com/torvalds/linux/blob/master/Documentation/filesystems/proc.rst) and emits fixed category totals. No mapping names leave the probe.

| Mapping group | Resident bytes |
| --- | ---: |
| Graphics and LLVM libraries | 82,378,752 |
| Unnamed and special regions, including heap and stacks | 38,182,912 |
| Application image | 14,000,128 |
| Other mapped objects | 12,603,392 |
| Other shared libraries | 10,616,832 |
| Mapped font files | 638,976 |

These groups classify mappings by name. They cannot assign every allocation to its owner. Resident font file pages exclude parsed font structures, for example. The graphics and LLVM libraries alone exceeded the entire 80 MB allowance on this Mesa software renderer. Repeat on hardware and separate GPU library pages from application allocations before changing the renderer. Keep counting shared pages for acceptance. The result does not establish memory use on a physical Linux desktop.

```sh
(cd tests && python3 -B -m unittest profile_linux)
timeout 60s xvfb-run -a -s '-screen 0 1280x1024x24 -nolisten tcp -dpi 96' \
  dbus-run-session -- python3 -B tests/profile_linux.py
```

### Tab retention under repeated overflow

Using the same X11 conditions, append `--tabs` to the `tests/profile_linux.py` command. It focuses a Desktop tab, then sends 256 new-tab shortcuts and 256 close shortcuts per cycle for three cycles. It checks the selected row and active tab after each batch and the return to a single Desktop tab. The retest also requires identical overflow frames across all three cycles. The [captured status bar](screenshots/01-shell/linux-overflow.png) reads 257 / 257.

| RSS in bytes | First Desktop | After first close batch | After second | After third |
| --- | ---: | ---: | ---: | ---: |
| [Initial run](measurements/linux-shell-tabs.json) | 158,744,576 | 163,143,680 | 163,155,968 | 163,155,968 |
| [Repeat with frame check](measurements/linux-shell-tabs-retest.json) | 158,543,872 | 162,963,456 | 162,963,456 | 162,963,456 |

RSS remained about 4.4 MB above the initial one-tab sample after the first cycle. The next two cycles added 12,288 bytes in the initial run and zero in the repeat. This bounds the observed change over these cycles only. The application retains up to 32 closed tabs by design. No allocation ownership or general leak-free claim follows from RSS alone.

## Phase 1 renderer and allocation review

**Both performance bugs remain open.** In the six-mask [Windows comparison](RENDERER_EXPERIMENTS.md), a default warm sample reached the focused state at p50 241.025 ms and p95 271.710 ms. The [final interleaved comparison](RENDERER_EXPERIMENTS.md#interleaved-windows-comparison) reached 376.744 / 547.476 ms on the default, with all 160 warm launches over 300 ms across eight configurations. The [Windows size builds](WINDOWS_ALLOCATIONS.md#windows-release-size-experiment) both beat the stretch size target. They still used over 161 MB of resident memory.

The [Windows page scan](WINDOWS_ALLOCATIONS.md) found 163,053,568 bytes resident on the unmodified default. Of the six backend requests, only the two limited to DirectX 12 used less than 80 MB. A diagnostic build identified a CPU device for that mask. Reducing DX12 allocation sizes cut private commit by 163,053,568 bytes with little effect on RSS. An experimental first pass with a full retry used 75,640,832 bytes resident on empty Home. It changed adapter ranking, showed different RGB values and responded more slowly to repeated F6. Keep the automatic fallback policy in production.

On [Linux under WSL2](LINUX_PROFILING.md), the default used 158,601,216 bytes resident. The two software graphics drivers accounted for 95.1% of the instrumented live heap. The best single backend still consumed 134,041,600 bytes resident. The [smaller Linux release profiles](LINUX_PROFILING.md#linux-release-size-experiment) saved up to 4,840,568 bytes on disk and 2,723,840 bytes of RSS within their own comparison. No tested Linux profile approached the idle budget. A shutdown crash and a separate bridge failure remain under investigation.

The [reproduction guide](../tests/README.md#local-phase-1-performance-tests) distinguishes the original binaries, intrusive diagnostics and alternative builds. The acceptance protocol below still requires independent cold sessions and a real, fixed medium directory. Recheck on native hardware with the complete adapter set, tracing presentation and device recovery. The current shell has no directory model. Keep the medium-folder test pending until Phase 2 is authorized and implemented.

## Budget checks for subsequent gates

| Release metric | Required result | Measurement protocol |
| --- | --- | --- |
| Cold start to interactive window | ≤ 300 ms, p50 and p95 over 20 runs | Start one fresh process per cold machine session. Use the same display and dataset. Time process creation to the first presented frame with an acknowledged synthetic input. Record individual samples and nearest ranks. |
| Idle memory | ≤ 80 MB RSS on each OS | Open one tab on a fixed medium fixture. Record the dataset count and file types. Wait for background work to settle. Sample working set on Windows or resident memory on Linux and macOS. Report the steady interval and peak separately. |
| Open 10,000 entries | First paint ≤ 100 ms and sortable ≤ 500 ms | Time navigation intent to first presented populated frame and to the complete sortable model. Generate fixtures outside the timed region. |
| Open 100,000 entries | First paint ≤ 150 ms, no stall over 50 ms, scrolling at display refresh | Stream batches. Record frame presentation and event-loop heartbeat under continuous scrolling, including the longest input stall and dropped frames. Count laid-out rows and bound them by viewport size. |
| Sort 100,000 entries | ≤ 200 ms on a worker | Time the same shuffled snapshot and comparator from dispatch to published index. Verify order and sample foreground latency. |
| Recursive search of 100,000 files | First match ≤ 200 ms and cancellation ≤ 100 ms | Use a deterministic tree and known match locations. Time request to first presented result and cancellation request to worker acknowledgement. Verify stale batches are discarded. |
| Copy throughput | ≥ 90% of host file manager | Alternate paired trials on the same volumes, files, cache state and verification policy. Divide completed bytes by elapsed time, verify the result, and report the throughput ratio. |
| Stripped executable | ≤ 20,000,000 bytes, stretch ≤ 12,000,000 | Measure the exact on-disk executable on each OS. Inspect section sizes and feature graph. Document every excess MB, the proposed change and before/after evidence. |
| Installer and portable packages | Report each platform and format | Weigh the actual archives and installers separately. Compare their contents with the approved manifest. Exclude bundled runtimes. |

The [fixture generator](../scripts/fixtures.rs) supplies flat 10k and 100k presets. Recursive and medium-folder fixtures are still required. Criterion targets are planned for enumeration, sorting, filtering, search, icon lookup, thumbnail processing and operation planning. CI needs agreed regression thresholds and stored baselines before it can enforce those measurements. The current benchmark smoke command alone supplies no benchmark evidence.

Measure visible-only list and grid rendering, bounded queues, cancellation, cache hit rates, memory limits and lazy metadata access. Check for blocking I/O on the foreground thread. Profile a representative release workload with Windows Performance Analyzer, Linux perf or Instruments before optimizing. Retest the same workload and all affected security checks afterward.

## Phase 1 local listing

**Gate open on 2026-12-26.** The [read-only candidate](screenshots/EVIDENCE_MANIFEST.md#phase-1-read-only-navigation) uses automatic adapter selection, an owned initialization worker, one stable adapter sort and one surface capability query per candidate. Final close releases graphics without starting another worker. The [Linux regression](LINUX_SHUTDOWN.md) has 70 clean isolated closes and 20 clean integrated closes. A further 12-run repetition of the integrated burst reproduced its JSON exactly. The historical SIGSEGV faulting instruction remains unknown.

### Launch and footprint

The interactive probe verifies a reversible F6 change, then launches 20 processes per completed block. It times client pixels at 1120 × 720 and 96 DPI. The p50 and p95 use ranks 10 and 19. These are warm observations. The original ≤300 ms gate requires controlled cold sessions and actual first interactive presentation. No cache flush, reboot or OS presentation trace was performed.

| Host and series | Warm first client p50 / p95 ms | Warm focused client p50 / p95 ms | Stripped bytes |
| --- | ---: | ---: | ---: |
| [Windows x64](measurements/windows-p1-local-interactive.json) | 413.762 / 574.349 | 447.297 / 618.981 | 13,513,216 |
| [Windows, separate serial block](measurements/windows-p1-quiet-interactive.json) | 363.079 / 413.105 | 399.347 / 444.728 | 13,513,216 |
| [Ubuntu x64, WSL2 / Xvfb](measurements/linux-p1-local-home.json) | 108.163 / 130.664 | 123.593 / 151.532 | 17,505,488 |

The first Windows attempt timed out on launch 15 with ten focused-state pixels different. The probe discarded that incomplete block. Both later blocks passed the unchanged comparison. The first completed Windows block overlapped the tail of Linux profiling. The serial block ran with no other test process scheduled by the lead. Both Windows results exceed 300 ms. Variation across these runs and earlier builds precludes attributing a launch speedup to the renderer changes. Both binaries fit the decimal 20 MB cap and exceed the 12 MB stretch target. macOS remains unmeasured.

### Real directory workloads

The measurements below use the unchanged release, a single tab, an isolated temporary Linux home and the deterministic Documents fixture. A client poll checks the active shortcut and first document icon after the click. Each row represents one observation. Directory order comes from the filesystem. The views do not yet support sorting.

| Workload | First observed rows | Total RSS after 30 s | Excess over 80,000,000 bytes |
| --- | ---: | ---: | ---: |
| [10,000 files](measurements/linux-p1-local-10k.json) | 20.316 ms | 189,980,672 | 109,980,672 |
| [100,000 files](measurements/linux-p1-local-100k.json) | 21.799 ms | 197,361,664 | 117,361,664 |
| [10,000 files after 30 s at Home](measurements/linux-p1-paired-10k.json) | 15.062 ms | 192,581,632 | 112,581,632 |

The first two launches overlapped a Windows build. In the third run, Home in the same process already occupied 188,383,232 bytes. The increase of 4,198,400 bytes includes view changes and graphics work along with directory data. Fresh profiles and the regular Home baseline have different cache state. The [ordinary Windows Home sample](measurements/windows-p1-local-residency.json) occupied 163,573,760 bytes at 30 s. The first Windows query finished after 6.207 s, delaying the nominal 5 s sample to 6.222 s. The 30 s observation was on schedule. The Windows medium-folder RSS test still needs a controlled local profile. No personal directory was used as a fixture. Even the ordinary Home samples exceed budget.

### Backend and allocation measurements

Each mask is a diagnostic setting on a child. All product builds retain the full backend search, ranking and fallback. Values below are the pre-query working sets or Linux RSS from separate untouched Home processes after 30 s.

| Backend request | Windows bytes | Linux bytes |
| --- | ---: | ---: |
| Automatic | 161,976,320 | 158,240,768 |
| OpenGL | 143,663,104 | 146,554,880 |
| Vulkan | 344,735,744 | 134,135,808 |
| DX12 | 77,529,088 | — |
| DX12 + OpenGL | 152,371,200 | — |
| DX12 without DirectComposition | 76,611,584 | — |

The [first Windows profile](measurements/windows-p1-local-allocations-first.json) completed Vulkan and DX12 + OpenGL. Four rows failed during wait or responsive-window verification despite exit code zero. Their original stage marker covered both operations. After separating those markers, [all four repeats](measurements/windows-p1-local-allocations-recheck.json) completed both samples. The table uses only complete rows. The Windows CPU DX12 fallback now requests memory-oriented allocations. The earlier [device experiment](RENDERER_EXPERIMENTS.md) identified a CPU device for restricted DX12 on this host. Forcing that choice would compromise hardware acceleration and gives no medium-folder result.

[Linux RSS](measurements/linux-p1-local-backends.json) and [Heaptrack](measurements/linux-p1-local-heap.json) use separate processes. At about 29 seconds the default probe had 79,239,382 live allocated bytes, including 45,648,313 in lavapipe, 29,714,194 in Gallium and 2,133,589 attributed to the application. OpenGL alone retained 53,144,021 allocated bytes and Vulkan alone 49,274,104. Driver allocations dominate this software-rendered environment. RSS additionally includes code, shared libraries, mapped pages and other resident memory.

Keep the gate open. Next isolate native hardware initialization and shader creation with presentation timestamps, collect the same folder workload on a private Windows profile and examine resource allocation after adapter selection. Any change to probing must preserve explicit masks, stability and power preference, recovery after failure and output equivalence.
