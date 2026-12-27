# Windows hardware rendering and startup

The reference is the [Phase 1 PC](PERFORMANCE.md#phase-0-scope). All measurements use decimal MB, an unmodified stripped release, one normal tab and the same 1120 × 720 client at 96 DPI unless stated otherwise. Reproduce the [hardware, fallback and session tests](../tests/README.md#windows-hardware-recovery-and-session-timing) in an exclusive checkout.

## Experiment record

Each timing block starts with a reversible F6 calibration and then launches 20 new processes. The table gives nearest ranks 10 and 19, from process launch through the first **observed focused client**. These are warm upper bounds on an application response, including capture and polling. The caches, driver and OS persist between processes. Timing a responsive HWND alone would undercount the work.

The memory trial starts another process. It samples Home, clicks through This PC and the local C drive into a fresh fixture of 10,000 regular text files, checks visible row classes and the completed count indicator, and samples that listing. All files have fixed names, payloads and timestamps. Each 30 s number is the full working set immediately before the page scan. The check also requires the post-scan reading to be within budget. Peak is cumulative from process start. Private resident memory, private commit and the sum of selected modules cannot substitute for total working set.

| Build and warm samples | Focus p50 / p95 (ms) | Home at 30 s (bytes) | [10k workload](../tests/diagnostics/windows_medium.ps1) at 30 s (bytes) | First rows / first post-idle F6 (ms) | EXE (bytes) |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Original, 48d17ad](measurements/windows-p1-quiet-interactive.json) | 399.347 / 444.728 | 171,319,296 | [168,869,888](measurements/windows-p1-before-10k.json) | 66.414 / unrecorded | 13,513,216 |
| [V2, hardware D3D11 with discard](measurements/windows-p1-dx11-v2-interactive.json) | 187.665 / 208.421 | 81,121,280 | [84,426,752](measurements/windows-p1-dx11-v2-medium.json) | 45.285 / 37.842 | 13,384,704 |
| [V3, lazy SVG fonts](measurements/windows-p1-dx11-v3-interactive.json) | 177.831 / 224.370 | 80,314,368 | [83,816,448](measurements/windows-p1-dx11-v3-medium.json) | 40.517 / 32.815 | 13,384,704 |
| [V4, detachable DirectComposition](measurements/windows-p1-dx11-v4-interactive.json) | 251.098 / 306.901 | 77,828,096 | [81,068,032](measurements/windows-p1-dx11-v4-medium.json) | 421.450 / 66.706 | 13,385,728 |
| [V5, scheduler and native icon](measurements/windows-p1-dx11-v5-interactive.json) | 204.274 / 264.088 | 76,181,504 | [80,224,256](measurements/windows-p1-dx11-v5-medium.json) | 108.512 / 79.115 | 13,412,864 |
| [V6, pooled directory names](measurements/windows-p1-dx11-v6-interactive.json) | 210.672 / 241.753 | 76,337,152 | [79,630,336](measurements/windows-p1-dx11-v6-medium.json) | 76.657 / 46.921 | 13,415,936 |
| [V7, reviewed release](measurements/windows-p1-dx11-v7-interactive.json) | 231.313 / 248.850 | 76,124,160 | [79,491,072](measurements/windows-p1-dx11-v7-medium.json) | 39.718 / 48.306 | 13,415,936 |
| V7, separate process and fresh fixture | — | 76,148,736 | [78,712,832](measurements/windows-p1-dx11-v7-repeat.json) | 38.669 / 34.096 | 13,415,936 |

The production builds share the locked Rust profile. V2–V6 are experiments identified by the full binary hashes in each report. Background compilation and host load varied. In particular V4 overlapped a diagnostic build, exceeded 300 ms at warm p95 and produced a slow folder observation. V5 also exceeded 100 ms to observed rows. These are separate trials, unsuitable for isolating small improvements or establishing a 10k enumeration or sorting guarantee. The first post-idle F6 is recorded separately from the reset and 20 further toggles. All these motion checks occur after the memory samples.

## Allocation and backend review

The [historical backend comparison](WINDOWS_ALLOCATIONS.md#observations) found a hardware GL path with a large resident cost and a lower-RSS DX12 mask that selected a CPU adapter in instrumented runs. Neither forcing a CPU device nor counting private pages alone satisfies this gate. The [V5 allocation scan](measurements/windows-p1-dx11-v5-allocations.json) on Home measured 76,075,008 bytes at 30 s. The scanned regions included 41,443,328 private allocation bytes resident, 32,452,608 image bytes and 2,146,304 mapped bytes. Live page accounting can change between calls.

The [renderer](ARCHITECTURE.md#phase-1-windows-renderer) retains hardware rendering. It stages adapter selection and shader creation on a worker, keeps the immediate context on the event loop after attachment and avoids constructing unused wgpu backends on a successful native start. Other devices and overrides retain the full wgpu route. It uses the same scene, clipping, glyph rasterizer, image assets, vertex layouts and translated WGSL. The viewport dimensions and visual features are unchanged. Temporary geometry is released after five idle seconds. No OS working-set trim, memory quota, priority override or cache flush was used.

New glyph pages grow from 256 to 512 and 1024 pixels per side while all prior coordinates remain valid. The 58 built-in SVGs need no text font database. The Windows default scheduler uses one or two workers for one active read and UI background tasks. This limit excludes driver, blocking-pool and OS threads. Packing common icon sizes as BGRA at build time avoided the sampled WindowsCodecs mapping in a diagnostic Home process. Dropping all GPU texture caches at idle failed to improve the separate debug measurement, so the release retains them for prompt redraw.

The [V6](measurements/windows-p1-dx11-v6-allocations.json) and [V7](measurements/windows-p1-dx11-v7-allocations.json) scans cover separate Home processes. V7 used 76,308,480 bytes at 30 s. Its scan found 41,705,472 resident private allocation bytes, 32,415,744 image bytes, 1,212,416 pagefile-mapped bytes and 942,080 file-mapped bytes. The [directory reader](../crates/ferric-ui/src/browse.rs) now groups 512 entries per page, shares UTF-8 storage and preserves native names that need their original encoding. It retains cancellation, bounds and entry validation.

## Release results

The final [Windows executable](screenshots/EVIDENCE_MANIFEST.md#phase-1-hardware-and-memory) has SHA-256 `1758adc65bbab1e3171d0eaef62409939141ac810565214e623b9bdc8586c08e`. Only timestamps and a debug identifier changed between V6 and V7. The default renderer modules included D3D11, DXGI, DirectComposition and the Intel D3D11 driver. Module presence alone cannot identify a submitted frame. The separate positive control below verifies native submissions in a diagnostic build.

- The first V7 client capture matched at p50/p95 198.753/223.168 ms. Focused observations ranged up to 271.997 ms in the 20 warm samples. The associated window-title p50/p95 was 145.655/163.531 ms.
- In the two V7 runs, RSS was 79,511,552 and 78,774,272 bytes at 15 s. At 30 s each before/after pair agreed, leaving margins of 508,928 and 1,287,168 bytes. The peak since launch was 80,855,040 and 80,719,872 bytes respectively. These peaks exceed 80 MB. The specified idle measurements pass on this machine with little headroom.
- After the first F6 and reset, the next 20 toggles had p50/p95 of 33.319/44.537 ms and 32.701/37.461 ms respectively. Each run then selected a synthetic file, issued eight refresh requests, exercised refresh with Back and Forward and closed during another refresh. Both processes exited normally.
- The first-launch probe was exercised within the same desktop session. V7 observed a responsive title at 116.811 ms, an initial client at 166.026 ms, F6 dispatch at 253.148 ms and the focused state at 290.336 ms. V5 and V6 single checks under different loads took 341.225 and 505.425 ms. This observer includes PowerShell and first-use costs. Its cache state is unverified. These checks are outside the warm blocks and do not establish cold p50 or p95. Duplicate focus signatures and mixed modes were rejected.

## Visual parity and recovery

Each report uses explicit GL as its first input and the same release with the default backend as its second. The first object compares GL with the older shell gallery. Seven of eight older references match. The earlier second tab contained a Desktop placeholder. Today's smoke opens a second Home tab to keep real directory contents private, accounting for all 50,421 changed pixels in that comparison. The nine-view comparison also includes the local System preference, retained only as aggregate differences.

- [V5](measurements/windows-p1-dx11-v5-rgb.json) agreed on 7,257,600 pixels. [V6](measurements/windows-p1-dx11-v6-rgb.json) differed on 32,622 pixels, of which 31,848 differed by more than two levels. The default Quick access and Recent collapse captures lacked text and some foreground details. Both had passed color-only sampling. A capture cannot determine whether those partial frames reached the display.
- The [smoke test](../tests/smoke_windows.ps1) now requires text contrast over the first Home label at reference geometry and two consecutive identical validated Home captures within the original timeout. The new check rejected both V6 partials and accepted eight positive controls. [V7](measurements/windows-p1-dx11-v7-rgb.json) agreed exactly across all nine views. No region was masked. The harness adds no delay to the product or the launch timer.
- Earlier [V2](measurements/windows-p1-dx11-v2-recovery.json) and [V4](measurements/windows-p1-dx11-v4-recovery.json) debug tests exercised seven cases each. The [final recovery run](measurements/windows-p1-native-recovery.json) used a separate, instrumented debug build, SHA-256 `f82fb65bcfeb76f120da1a8a9049c8ac50099ba5c3d8c0985c95d400ce1b2527`. The native control submitted 15 non-occluded presents. Device, target, composition state, first present, later present and resize failure injections all selected GL on an integrated GPU in the same window. An explicit GL override also worked. All eight checks passed two reversible focus cycles and closed normally. Failure injection does not cover physical GPU loss.

## Limits

The cold gate requires [20 independent sessions and presented input](PERFORMANCE.md#budget-checks-for-subsequent-gates). The new single-process probe does not pre-read the executable or calibrate by launching another copy in the measured session. It cannot certify the machine's cache state or replace presentation tracing. No reboot, cache purge, driver change, privileged system trace or physical device reset was performed.

The Windows results cover this single local PC. Linux under WSL2 uses a different graphics stack. The 20 MB hard size limit and 12 MB stretch target remain separate. No exception was requested or applied.
