# Phase 1 Windows renderer experiments

**Keep automatic adapter selection and the current release profile.** On this Windows 11 PC, the only requests below 80 MB for a single empty Home tab restricted the backend to DirectX 12. A separate instrumented build consistently selected a CPU device for those requests. The default used hardware OpenGL. The private fallback prototype could recover from an unavailable DirectX adapter, but it preferred the CPU, changed pixels and took longer to respond to repeated input.

See the [host](PERFORMANCE.md#phase-0-scope), [page accounting and whole-frame comparisons](WINDOWS_ALLOCATIONS.md), [Linux experiments](LINUX_PROFILING.md) and [acceptance procedure](PERFORMANCE.md#budget-checks-for-subsequent-gates). Use decimal MB throughout. These experiments do not cover a medium folder, physical presentation timestamps or independently cold machine sessions.

## Six requests on the unmodified product

Rebuilt the application from the Phase 1 sources using Rust 1.101.0 and the locked release driver. The Windows file has 13,433,856 bytes and SHA-256 `8b8375c6eba23567c5f304454d655cf97c8143d918ac14411f4a470aecd25ed2`. The original [Phase 1 capture](screenshots/EVIDENCE_MANIFEST.md#phase-1-shell) had a different digest at the same size. Keep both identities. The new default captured all eight checked-in views exactly.

Each [warm launch](measurements/windows-p1-interactive.json) starts at process creation and ends at the first captured focused state after F6. The script first requires two client strips to match the initial state. Each request has its own untimed reversible calibration and 20 new processes. The order rotates in six-row cycles so each request follows every other request once per complete cycle within rows. Ranks 10 and 19 give p50 and p95. The third column times only the dispatch-to-focus part of those same samples. The [24 successive changes](measurements/windows-p1-transitions.json) in a settled process per request use ranks 12 and 23. That exploratory series overlapped compilation. The final column uses the separate [untouched 30 s process](measurements/windows-p1-allocations.json).

| Request | Launch to focus p50 / p95 ms | First F6 p50 / p95 ms | Repeated F6 p50 / p95 ms | RSS bytes |
| --- | ---: | ---: | ---: | ---: |
| Default | 241.025 / 271.710 | 29.50 / 34.12 | 28.007 / 33.815 | 163,053,568 |
| DX12 | 246.551 / 289.889 | 31.48 / 65.30 | 30.699 / 34.399 | 76,611,584 |
| GL | 195.958 / 218.921 | 30.27 / 33.19 | 17.938 / 31.068 | 145,444,864 |
| Vulkan | 201.327 / 226.177 | 30.29 / 47.32 | 31.205 / 32.759 | 339,783,680 |
| DX12 + GL | 220.623 / 262.868 | 28.81 / 32.84 | 17.919 / 31.110 | 152,260,608 |
| DX12 without DirectComposition | 247.200 / 281.186 | 29.07 / 65.17 | 31.328 / 48.541 | 77,729,792 |

Every process closed normally. A single full-client comparison after the calibration reset matched across the default, GL and DX12 + GL. DX12 and Vulkan differed. The [nine-state comparison](measurements/windows-p1-visual.json) exercised more than that one reset. It includes the System view, tabs and Home controls. The larger differences near recently clicked controls remain in the measurements.

Opening a fresh process does not clear the file, shader or system caches. Capturing a client image involves polling and copying, and cannot identify the display's actual presentation time. The earlier default warm p95 was 416.452 ms. The new 271.710 ms result uses the same application code under different load and cache conditions. It establishes variability. It does not establish a startup fix.

## Allocation traffic and device choice

The [counter probe](../tests/diagnostics/build.py) inserts [snapshots](../tests/diagnostics/allocations.rs) in a disposable build. The instrumented executable measured 13,892,608 bytes, SHA-256 `0f88a8c9105115cc63208303f59b9e181dbc77942acb58ed35b0930156d11519`. The [18 observations](measurements/windows-p1-stages.json) have three runs per mask. Each stage array contains microseconds since the main marker, allocations, reallocations, deallocations, requested bytes in and requested bytes out. Growth and shrinkage are included in the last two counters. Individually atomic counters can change between reads. The allocator counts requested sizes and adds overhead to every allocation.

| Request | Reported backend / device | Allocations at draw | Bytes requested by draw | Net bytes at draw | Net bytes at close callback |
| --- | --- | ---: | ---: | ---: | ---: |
| Default | GL / integrated | 23,401 | 17,833,002 | 2,935,811 | 2,189,941 |
| DX12 | DX12 / CPU | 22,738 | 17,794,421 | 3,217,783 | 2,207,006 |
| GL | GL / integrated | 23,227 | 17,777,639 | 2,933,551 | 2,189,541 |
| Vulkan | Vulkan / integrated | 23,844 | 17,643,024 | 2,901,353 | 2,171,130 |
| DX12 + GL | GL / integrated | 23,349 | 17,788,811 | 2,934,995 | 2,189,805 |
| DX12 without DirectComposition | DX12 / CPU | 22,736 | 17,793,312 | 3,217,683 | 2,206,906 |

Each value is the median of the three observations, with the net calculated separately per run. The view existed before GPU selection in all 18. The default medians were 23.270 ms to view construction, 154.325 ms to device selection and 225.258 ms to the next-draw callback. Concurrent work overlaps these milestones. The window-close marker comes after the idle interval and some renderer teardown, before process exit. Neither that marker nor the draw callback is a process memory sample. The counters exclude driver heaps outside the Rust allocator, shared mappings, stack space, retained allocator capacity and GPU memory.

The [pinned instance code](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/mod.rs#L45-L62) applies the mask at creation. The [adapter search](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/resources.rs#L282-L351) considers only enabled backends. A preferred backend can reorder candidates but cannot avoid creating the instance or restore a masked fallback. The [Intel UHD 770 precaution](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/resources.rs#L526-L539) applies to the integrated DX12 and Vulkan paths. The DX12 diagnostic chose the CPU. Do not attribute the measured CPU latency to that integrated driver.

## Matched sources with different memory hints

The [experiment builder](../tests/diagnostics/renderer.py) reads the exact MIT UI blobs plus the MIT notice from the pinned Git checkout. It rejects other sources, links and dependency graph drift. Both private copies use the same normalized manifest, lockfile, features and 618 packages. Only the device descriptor in the second copy adds `wgpu::MemoryHints::MemoryUsage`. The pinned product keeps both Git dependencies, the original lockfile and its full checks. No experimental source is used by the release build.

The [residency samples](measurements/windows-p1-pair-residency.json) use separate untouched windows and identical 3 s and 30 s probes. Each row below is one observation at 30 s. The 16 MiB bins use binary units and refer to committed private virtual allocations. Each experimental file has 13,432,320 bytes.

| Request and setting | RSS bytes | Private commit bytes | Private allocations over 16 MiB | Their committed bytes |
| --- | ---: | ---: | ---: | ---: |
| Default control | 170,397,696 | 100,184,064 | 2 | 40,501,248 |
| Default memory hint | 170,364,928 | 100,069,376 | 2 | 40,566,784 |
| DX12 control | 76,664,832 | 315,371,520 | 3 | 265,326,592 |
| DX12 memory hint | 76,804,096 | 152,317,952 | 2 | 93,360,128 |

DX12 private commit fell 163,053,568 bytes while RSS rose 139,264 bytes. The allocation hint changes the DX12 suballocator in the locked `wgpu-hal 30.0.2`. Its GLES device creation ignores the hint. The small default RSS difference of 32,768 bytes cannot establish a saving. All nine [candidate views](measurements/windows-p1-pair-visual.json) matched their respective controls exactly. The DX12 control itself differed from the eight approved images by 51,851 pixels, each channel by at most two.

[Sequential 20-launch blocks](measurements/windows-p1-pair-interactive.json) exhibited large drift. The default control p50 / p95 measured 744.632 / 1,919.158 ms, then 512.643 / 2,140.462 ms with the hint. DX12 with the hint measured 777.929 / 1,554.078 ms and the subsequent DX12 control measured 424.187 / 467.185 ms. All 80 were above 300 ms. Another release link overlapped part of the series. Do not infer a causal timing improvement from the block order. [Repeated input](measurements/windows-p1-pair-transitions.json) gave p95 32.908 and 31.871 ms on default, 83.392 and 69.283 ms on DX12, control then hint respectively.

## Delayed fallback experiment

The [private third build](../tests/diagnostics/deferred.py) adds a DX12-first search to the memory setting. It bypasses the first pass for explicit masks, rejects downranked adapters in the first pass and switches to the complete search on resource creation failure or instance reset. That first choice can prefer a CPU over higher-ranked integrated graphics. Available backends are also narrower before a reset. The product does not use this ranking.

The [live recovery trial](measurements/windows-p1-pair-deferred.json) checked the selected backend, retry marker, 24 reversible focus changes and clean close for each case.

| Startup condition | Selected device | Retry | F6 response p50 / p95 ms |
| --- | --- | --- | ---: |
| First attempt | DX12 CPU | No | 61.918 / 79.936 |
| Reject every primary candidate | GL integrated | Yes | 28.239 / 31.828 |
| Explicit GL | GL integrated | No | 29.526 / 32.276 |

The first path reached 75,640,832 resident bytes and 145,801,216 private committed bytes after 30 s. It left only 4,359,168 bytes of theoretical RSS headroom on empty Home. A separate 20-launch block measured 398.185 / 504.737 ms warm. All nine functional views passed. Across those views 58,844 pixels differed from the memory-hint default with a maximum channel change of two. Compilation overlapped part of the recovery experiment.

The failure injection filters adapters before device creation. It verifies a real fallback search, window and input. Actual device loss, presentation failures, multi-window resets, hardware changes, sustained scrolling and representative folder contents were outside this test. The original renderer resets its instance for certain [presentation errors](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/windowing/winit/event_loop/mod.rs#L1027-L1038). Recovery from all failures remains unproven. The ranking change, input cost and unchanged acceptance gaps rule out promotion.

## Interleaved Windows comparison

The [final warm series](measurements/windows-p1-matched.json) ran after the builds and serial probes finished. Six file hashes were checked against the prior build records before launch and checked again for changes. Each of eight configurations had a separate reversible F6 calibration followed by 20 new launches. The eight-row rotation balances each position and each ordered neighbor pair within complete cycles. Each occurs two or three times over all 20 rounds. The diagnostic builds use the same paths and controls documented above. The smaller [Windows release builds](WINDOWS_ALLOCATIONS.md) keep automatic selection.

All times are milliseconds. Home and focus are elapsed times from process start, using nearest ranks 10 and 19. The F6 column starts at dispatch. Within each round, subtract the unmodified release's time to focus from each other time to focus. The final columns give the median of those differences, their unscaled median absolute deviation and how often the comparison finished earlier. A negative median favors the comparison. The 300 ms count is diagnostic only.

| Configuration | Home p50 / p95 | Focus p50 / p95 | Over 300 ms | F6 p95 | Paired median | Median absolute deviation | Earlier |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Default | 344.719 / 514.877 | 376.744 / 547.476 | 20 | 32.167 | — | — | — |
| `s` | 346.872 / 645.082 | 378.393 / 679.057 | 20 | 31.746 | +4.2450 | 12.5795 | 9 |
| `z` | 360.913 / 803.435 | 392.940 / 834.727 | 20 | 44.583 | +15.1670 | 16.8635 | 5 |
| Control | 346.814 / 764.916 | 379.538 / 785.224 | 20 | 50.307 | +6.7450 | 16.9100 | 7 |
| Memory hint | 354.478 / 858.959 | 387.077 / 888.307 | 20 | 34.134 | +12.8075 | 19.0180 | 6 |
| Deferred search | 334.502 / 411.354 | 385.016 / 542.797 | 20 | 128.428 | +15.2475 | 26.3105 | 7 |
| DX12 control | 328.684 / 346.851 | 381.056 / 413.126 | 20 | 81.674 | +1.8145 | 21.1370 | 9 |
| DX12 memory hint | 328.814 / 343.885 | 384.598 / 419.648 | 20 | 79.942 | +4.5480 | 14.5770 | 10 |

**All 160 launches exceeded 300 ms even with warm caches.** Every process responded and closed normally. The default, `s`, `z`, control and memory-hint calibrations agreed across the whole reset client. The three paths that used or favored DX12 differed. Comparing each memory hint directly with its own control, the paired median changed by +1.835 ms with automatic selection and −2.785 ms with DX12. The corresponding median absolute deviations were 20.9515 and 19.1265 ms. Neither shows a dependable timing improvement.

With automatic selection, [the smallest 30 s working set among Windows compiler profiles](measurements/windows-p1-opt.json) was 161,353,728 bytes at `s`. Its executable was 10,494,464 bytes. The `z` executable was 9,425,920 bytes but took longer to reach focus in 15 of 20 rounds. On the DX12-first path, an earlier initial capture did not translate to a faster median focused state. Its p95 dispatch-to-focus interval reached 128.428 ms. The extra time includes capture and scheduling overhead. This rules out relying on early window creation as evidence of responsiveness.

Keep the existing build and adapter policy. The next useful renderer test needs a supported hardware path that avoids initializing unused backends while preserving the full stability and power ranking. Trace driver initialization and actual presentation on the target hardware. Verify normal close and device-loss recovery before adopting any change.

## Replaying the experiments

The tables above describe the original artifacts. Use revision `cbf5fde123691aaaa1456e5a6f37d2cfaa7a2309` for those exact source transformations. The current [offline diagnostic builder](../tests/diagnostics/renderer.py) starts every experiment from the verified MIT patch, including lifecycle handling and the CPU DX12 memory hint. Its memory variant extends that hint to all adapters only in an isolated copy. The deferred variant still injects its test-only rejection and recovery path. Control, memory, deferred and allocation-counter source staging were rechecked locally. The new [release comparison](PERFORMANCE.md#phase-1-local-listing) uses the production build.
