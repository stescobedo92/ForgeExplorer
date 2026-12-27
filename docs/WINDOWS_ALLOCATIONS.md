# Windows Phase 1 allocation profile

This historical comparison predates the native Windows renderer and real directory listing. See the [current hardware and workload results](WINDOWS_HARDWARE.md).

**The unrestricted Home shell used 163.05 MB at 30 seconds.** Executable images and pagefile mappings alone accounted for 93.57 MB. Even eliminating every resident private allocation in that snapshot would leave the process above the 80 MB target.

The `dx12` request brought the working set to 76.61 MB, but raised private commit by 215.81 MB. Keep the current selection policy until the presentation, fallback and commit costs are understood. This is an idle shell comparison. The [acceptance workload](PERFORMANCE.md#budget-checks-for-subsequent-gates) still needs a populated directory.

A separate [instrumented build](measurements/windows-p1-stages.json) reported a CPU adapter in all three trials for each DirectX-only request. Its default selected integrated graphics through GL in all three trials. The production executable did not report its device, so the 76.61 MB observation cannot establish hardware-accelerated DirectX performance.

## Observations

[Raw measurements](measurements/windows-p1-allocations.json) cover a single serial pass on Windows 11 x64 with Intel UHD Graphics 770. Each request used a separate process. The shell opened Home with default settings and received no user input. All six processes responded, remained open through both samples and closed normally with exit code 0.

The rebuilt 13,433,856-byte executable had SHA-256 `8b8375c6eba23567c5f304454d655cf97c8143d918ac14411f4a470aecd25ed2`. The local run on December 26, 2026 lasted from 19:39:20 to 19:42:24. Other work, including WSL2 tests and a diagnostic build, could affect system load. One trial per request cannot establish repeatability, startup speed or presentation latency.

MB means 1,000,000 bytes. The first table uses the Windows process counters immediately before each scan. Peak is the process peak reported at the later sample.

| Backend request | Working set at 3 s | Working set at 30 s | Private resident at 30 s | Private commit at 30 s | Peak working set |
| --- | ---: | ---: | ---: | ---: | ---: |
| Default | 170.57 | 163.05 | 72.32 | 100.25 | 170.57 |
| `dx12` | 76.66 | 76.61 | 27.96 | 316.06 | 76.66 |
| `gl` | 152.02 | 145.44 | 67.47 | 86.25 | 152.02 |
| `vulkan` | 362.67 | 339.78 | 268.20 | 298.69 | 363.16 |
| `dx12,gl` | 160.50 | 152.26 | 66.11 | 93.62 | 160.50 |
| `dx12-dxgi` | 77.78 | 77.73 | 29.27 | 316.97 | 77.78 |

The second table groups resident pages by allocation source at 30 seconds. The last two columns describe a **subset** of private allocations whose committed size exceeds 16 MiB (16,777,216 bytes) each. Their count was two for default, `gl` and `dx12,gl`, and three for the other requests.

| Backend request | Private allocation | Image | Pagefile mapping | Data file mapping | Large private commit | Large private resident |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Default | 68.51 | 56.47 | 37.10 | 0.94 | 40.44 | 40.31 |
| `dx12` | 25.23 | 45.91 | 4.50 | 0.94 | 265.33 | 6.48 |
| `gl` | 65.11 | 42.27 | 37.09 | 0.94 | 41.16 | 41.03 |
| `vulkan` | 264.93 | 40.34 | 33.55 | 0.94 | 222.30 | 222.30 |
| `dx12,gl` | 63.30 | 50.90 | 37.09 | 0.94 | 39.98 | 39.85 |
| `dx12-dxgi` | 26.54 | 45.72 | 4.49 | 0.94 | 265.33 | 6.48 |

Each scan took 11–42 ms. The Windows counters remained identical before and after each scan. The source totals reconciled exactly to the scanned pages, and the size bins reconciled to the private allocation totals. The scans counted 28,672–32,768 fewer resident bytes than the OS working set. Summed allocation charges fell short of OS private commit by 1.18–1.74 MB. These residuals remain unattributed.

## Windows visual comparison

The [visual measurements](measurements/windows-p1-visual.json) use the same release in separate [shell smoke tests](../tests/smoke_windows.ps1) with `-Shell -Capture -HomeLayout`. All six requests passed the interaction checks and produced nine 1120×720 client frames each. The default matched all eight [checked-in views](screenshots/01-shell/) exactly. System appearance has no checked-in Windows reference, so comparisons against the fresh default include that ninth frame.

| Request | Pixels changed vs default out of 7,257,600 | Maximum absolute R/G/B difference |
| --- | ---: | ---: |
| `dx12` | 58,844 | 2 / 2 / 2 |
| `gl` | 5,342 | 29 / 67 / 43 |
| `vulkan` | 250 | 1 / 1 / 1 |
| `dx12,gl` | 0 | 0 / 0 / 0 |
| `dx12-dxgi` | 64,592 | 28 / 67 / 43 |

The [offline comparator](../tests/diagnostics/windows_visual.ps1) counts every changed RGB pixel. The report also gives inclusive bounds for differences greater than two channel levels. Those differences were confined to the clicked Details, View and Quick access controls, plus the navigation toggle under `dx12-dxgi`. The Details images show hover and active tints. Capture timing can affect these states. This single pass cannot isolate a renderer defect or establish frame pacing.

## Windows release size experiment

The [three release measurements](measurements/windows-p1-opt.json) compare the unmodified Windows rebuild with two size-optimized builds of the same sources on Rust 1.101.0. Only Cargo’s release `opt-level` changed. All builds kept fat LTO, one codegen unit, symbol stripping, panic unwinding and the same locked dependencies. Each passed the source path scan and all 14 invalid CLI cases.

| Optimization level | Executable bytes | Working set at 3 s / 30 s (MB) | Private resident / commit at 30 s (MB) | Warm focused client p50 / p95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| `3` | 13,433,856 | 170.42 / 162.97 | 72.21 / 100.16 | 413.260 / 1,040.701 |
| `s` | 10,494,464 | 169.59 / 161.35 | 71.33 / 99.20 | 441.058 / 912.447 |
| `z` | 9,425,920 | 169.04 / 161.72 | 72.02 / 99.88 | 428.721 / 968.594 |

The `z` build saved 4,007,936 bytes on disk (29.83%) and `s` saved 2,939,392 bytes (21.88%). Their 30-second working sets were only 1.25 MB and 1.61 MB lower, respectively. All three used over twice the 80 MB budget on an idle Home view.

The [driver](../tests/diagnostics/opt.py) runs each mode in serial blocks of `3`, `s` and `z`, with automatic graphics selection. Each timing block uses a calibration launch followed by 20 warm launches. The clock starts before process creation and stops when a client capture shows the expected response to F6. The table uses nearest ranks 10 and 19. The run began shortly after both builds finished on December 26, 2026. Times include polling and capture overhead. Changes in system load across blocks prevent attributing timing differences to compiler settings. Each memory pair comes from one separate idle Home process, sampled after responsiveness.

The shell smoke tests passed for all builds. The default matched all eight checked-in Windows views. Each candidate matched all nine fresh default views, including System appearance, at 1120×720 and 96 DPI. No RGB pixel differed. These captures cover the tested states on one machine.

To reproduce, keep the verified default executable in `target/release`. From a trusted checkout run `python -I scripts/build-release.py` in two fresh child environments. Set `CARGO_NET_OFFLINE=true` and `CARGO_BUILD_JOBS=6` in each. Pair `CARGO_PROFILE_RELEASE_OPT_LEVEL=s` with `CARGO_TARGET_DIR=target/opt-s`, and `z` with `target/opt-z`. After both finish, use `python -I tests/diagnostics/opt.py` on an idle Windows desktop with PowerShell 7.3 or newer. The driver verifies three pinned hashes, stages private executable copies and writes `target/opt-probe-*/report.json`. Review any new build digest against the trusted input before changing a pin.

## What to investigate

1. **Start with graphics resources and large allocations.** Compared with default, the `dx12` request showed 43.28 MB less private allocation residency, 32.60 MB less pagefile mapping residency and 10.56 MB less image residency. Run matched client-size and DPI sweeps while recording renderer-selected device, Rust allocation counters and graphics resource dimensions. Check whether mapped bytes scale with pixel area or remain constant. The page metadata cannot identify the owner of a buffer or prove GPU memory usage.
2. **Retain a safe fallback.** The pinned [WarpUI adapter checks](https://github.com/warpdotdev/warp/blob/1ee63fe1878495b0a28875e95e1531d5cbb349a5/crates/warpui/src/rendering/wgpu/resources.rs#L526-L539) flag DirectX 12 and Vulkan presentation on this GPU. The two DirectX-only requests each committed over 316 MB. Test presentation under scrolling, resizing and device recovery on multiple drivers before considering a mask change. Disabling composition did not lower either working set or commit in this pass.
3. **Prioritize attribution over small-object tuning.** All default private allocations up to 1 MiB combined accounted for 3.87 MB resident. Guarded allocations accounted for 0.95 MB and overlap other bins. The [subsequent diagnostic build](RENDERER_EXPERIMENTS.md#allocation-traffic-and-device-choice) measured requests by startup stage. Call-site attribution still requires a separate trace. These data cannot identify stack frames or distinguish a Rust heap from graphics driver allocations.

## Reproduce

Run on an interactive, native x64 Windows desktop with PowerShell 7. The profiler uses [PROCESS_MEMORY_COUNTERS_EX2](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex2), which requires Windows 10 or 11 22H2 with the September 2023 cumulative update or newer. The harness rejects missing private working set data.

```powershell
python -I scripts/build-release.py
pwsh -NoProfile -File tests/profile_windows.ps1 -SelfTest
pwsh -NoProfile -File tests/profile_windows.ps1 > target/allocations.json
```

The self-test covers native structure sizes, page flags, source classes, bin boundaries and the guarded subset without opening an application. The [driver](../tests/profile_windows.ps1) runs all six requests serially. To repeat one case, pass `-Backend` with the label in the table. The driver clears both graphics overrides in each child's environment. The default uses neither override. The other cases set `WGPU_BACKEND` to the requested mask. The `dx12-dxgi` case requests `dx12` and additionally sets `WARP_USE_DIRECT_COMPOSITION=0`. These requests alone cannot establish which adapter or presentation path rendered a frame.

The driver checks a fixed release path and SHA-256, waits for a responsive Ferric Files window, then leaves the shell idle. It starts each sample 3 or 30 seconds after responsiveness. It verifies ownership around each query, requires normal close and exit code zero, and fails on collection errors. The report retains only aggregate measurements, timing offsets, request labels, the binary hash and exit status. The probe does not collect pixel data, process memory contents, memory addresses, paths or stack traces. It changes no registry settings and starts no system tracing session.

## How to read the report

- [VirtualQueryEx](https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-virtualqueryex) partitions the child's address space. The [C# helper](../tests/WindowsAllocationProfile.cs) joins committed runs by allocation base, even across protection changes and gaps. It excludes free and reserved-only space. The bins use committed bytes per virtual allocation. They cannot identify individual heap objects.
- [QueryVirtualMemoryInformation](https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/ns-memoryapi-win32_memory_region_information) distinguishes mapped data files and pagefile-backed sections. The `charge_bytes` field represents committed private pages for private allocations and potential or actual copy-on-write charges for views. The 80 MB budget applies to the total process working set, including shared resident pages. The private commit counter helps explain memory pressure. Summing all committed regions would include shared images and mapped data.
- [QueryWorkingSetEx](https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-queryworkingsetex) inspects up to 4,096 page entries per call. Only [valid pages](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-psapi_working_set_ex_block) count as resident. A clear Shared bit on a valid page counts toward private residency. A set bit means the page can be shared. Image and mapped allocations keep their source category when copy-on-write makes pages private.
- `executable_resident_bytes` counts resident pages with execute protection. `writable_nonexec_resident_bytes` counts non-executable read/write and write-copy protections. The two figures exclude other protections. `private_with_guard` is an overlapping subset of private allocations containing a guard page. A guard page cannot establish that the allocation is a thread stack.
- Windows counters bracket the scan. A process can allocate, free or fault pages between calls, so the snapshots are non-atomic. The helper limits each walk to 100,000 regions, 8 GiB of committed pages and an eight-second time check. A partial scan fails the run.
