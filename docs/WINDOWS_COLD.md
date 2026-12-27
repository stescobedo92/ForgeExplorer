# Windows cold startup

**The 300 ms gate is open.** [The protocol](PERFORMANCE.md#budget-checks-for-subsequent-gates) requires 20 independent cold machine sessions on one setup. Each duration starts at process launch and ends when the display first shows the acknowledged input. The 10th and 19th ordered durations must each be at most 300 ms.

The [earlier Phase 2 build](PHASE_2.md) also rejected the current warm boot after calibration. Its [feasibility record](measurements/windows-p2-feasible.json) reached the focused client in 155.986 ms and its [complete warm block](measurements/windows-p2-warm.json) gave p50/p95 of 137.896/204.878 ms. It has **zero eligible cold observations**. Use `-ExpectedSha256 79cd5871bc4e33a6c8fe9981dbf161045fd2a4c672c61e6a015ba7451112adb1` for that specific image. The default digest identifies V7.

The local V7 check verified reversible F6 calibration, a warm launch and rejection of a same-boot observation. A single warm feasibility run reached a responsive title at 96.605 ms, matched the initial client at 141.371 ms, dispatched F6 at 167.195 ms and matched the focused client at 189.437 ms. **Zero qualifying cold samples** came from that exercise.

## Check readiness without launching

From the checkout root, use PowerShell 7.3+ and Python 3.11+ on the measurement PC. Supply the trusted release digest recorded during a build or an earlier warm session. This example selects the [automatic refresh image](PHASE_2.md#automatic-refresh-follow-up), calibrated on a boot reserved for warm checks. The last read-only check found no cold candidates or matching witnesses.

```powershell
$sha = 'bd3e62331ab57f156ab264f843d581c50b34fa3ab05e2306175af4afbf4ffaa7'
pwsh -NoProfile -File tests/diagnostics/cold_windows.ps1 -Status -ExpectedSha256 $sha
pwsh -NoProfile -File tests/diagnostics/cold_windows.ps1 -Preflight -ExpectedSha256 $sha
```

Both commands read the boot event, the selected series and matching reservations. They never open or hash the executable, load the window probe, create directories, reserve a boot or launch Ferric Files. `expected_sha256` identifies the requested series. The current executable remains unchecked.

`candidates` counts complete candidate records with matching reservations. `matched_witness_records` counts structurally consistent entries in the independent export that match those candidates. Neither count establishes a cold start. The command always reports `verified_cold` as `not-assessed` and never computes a timing verdict.

| State | Interpretation |
| --- | --- |
| `missing-calibration` | No series exists for that digest. Calibrate on a warm session. |
| `boot-blocked` | The current boot is reserved or its full-boot record is unavailable. Preserve the reservation. |
| `independent-controls-required` | The local repeat filter found no reservation. Independently establish cold conditions and arrange display observation before attempting the next trial. |
| `awaiting-witness` | All 20 candidates exist. Complete the independent export without adding launches. |
| `review-required` | All 20 candidates and corresponding witness entries are present. The final validator must still check the originals. |
| `invalid-setup-or-series` | A check failed. Counts are unknown. Preserve the files for diagnosis. |

`-Status` exits 0 for a successful query, including a blocked boot. **`-Preflight` exits 0 only when another attempt passes the local checks.** It exits 2 for a blocked boot, missing calibration or a complete series. Both commands exit 1 on errors. The local Phase 2 image above returned status 0 and preflight 2 with `boot-blocked`, `reserved-warm`, `same-boot`, zero candidates and zero matched witness records.

`-Observe` automatically repeats preflight before touching the release tree or reserving an attempt. The boot must be unreserved and distinct from calibration. The series must have 0–19 complete candidates, matching local and shared reservations, and no published witness. An orphan claim, malformed record or premature witness blocks collection. A passing preflight still requires independent cache and display controls. It grants no reservation. Keep the checkout exclusive.

These lightweight checks allow independent exports to arrive later. They do not read `cold-evidence-<sha256>` or stream large proofs. Run `--check` outside the timed boot when the originals become available.

## Collect a private series

Use an exclusive trusted checkout on local storage, PowerShell 7.3+ x64, Python 3.11+ and a private, unobscured Windows desktop. Keep the same PC, display, refresh rate, default renderer, system appearance, 1120 × 720 client at 96 DPI and initial Home dataset throughout. Use a trusted release already in `target/release/ferric-app.exe`. Close competing workloads. The default pin is V7, SHA-256 `1758adc65bbab1e3171d0eaef62409939141ac810565214e623b9bdc8586c08e`.

1. Set `$sha` to the trusted digest for this series in each shell. If calibration is missing, run `pwsh -NoProfile -File tests/diagnostics/cold_windows.ps1 -Calibrate -ExpectedSha256 $sha` once in a **warm** session. This checks the image before and after, proves a reversible F6 response on the app's own window and stores private reference hashes. Optional `-Feasibility` exercises calibration and one explicitly warm launch without saving timing evidence. Either command permanently excludes that boot from observation in this checkout.
2. On each of 20 **separate, independently controlled full boots**, arrange independent cache and display observation before the first app launch. Run `pwsh -NoProfile -File tests/diagnostics/cold_windows.ps1 -Observe -ExpectedSha256 $sha` once. Never prelaunch, inspect or hash the executable that session. The script reserves the boot, launches one process, matches the two calibrated states in memory, checks normal exit, then hashes the release. Post-exit hashing checks consistency in a trusted tree. It cannot establish pre-execution trust.
3. Keep the private records in ignored `target/phase1-diag/cold-<sha256>/` and the shared reservations in `target/phase1-diag/cold-boots/`. Preserve failed attempts. An incomplete observation or additional trial invalidates this fixed series. Never remove a reservation to retry, pool samples across runs, or upload these directories. Raw boot digests, PID, QPC ticks and calibration hashes stay local.

For a later trusted build, append `-ExpectedSha256 <sha256>` to each PowerShell command. Obtain the digest during the build or a warm session. Different builds can calibrate in the same warm session. Each build has its own series. Check the shell and dataset still match this protocol before reusing the probe.

The collector reads only the latest System log event 27 from Microsoft-Windows-Kernel-Boot, requires version 0 or 1 and a zero BootType, and compares its age to system uptime within two minutes. It hashes the event number and timestamp for an exclusive reservation shared across builds. This is a repeat filter. [Fast startup retains kernel state](https://learn.microsoft.com/troubleshoot/windows-client/setup-upgrade-and-drivers/fast-startup-causes-system-hibernation-shutdown-fail#more-information). A zero boot type alone cannot exclude subsequent sleep, prefetch, an earlier launch elsewhere or a warmed executable. Missing, inconsistent or inaccessible boot metadata stops collection. No script restarts the PC, changes caches, installs startup actions, records desktop imagery or enables global tracing.

## Independent evidence

[PrintWindow](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-printwindow) detects client paint. [DwmFlush](https://learn.microsoft.com/windows/win32/api/dwmapi/nf-dwmapi-dwmflush) waits on the caller's work. [Composition timing](https://learn.microsoft.com/windows/compatibility/queued-present-model-is-being-deprecated) on current Windows takes a null window handle. [DXGI frame statistics](https://learn.microsoft.com/windows/win32/api/dxgi/nf-dxgi-idxgiswapchain-getframestatistics) require the app's swap chain. The unmodified release does not expose it. None of those observations from this external script identifies the first displayed response. No independent display observer was available during the local check.

Use a private, independently verified observer that can tie the **first displayed focused frame** to this child, boot and F6, with timing uncertainty on the same Windows performance-counter clock (QPC). Suitable evidence can come from display telemetry proving actual display or a synchronized optical measurement of the app's focus indicator alone. A submission timestamp, title event, screenshot, generic refresh or client paint is insufficient. Keep the original independent records private and outside the series directory.

## Check independent records one session at a time

Use the [private importer](../tests/diagnostics/cold_import.py) when a separate observer has retained original evidence. On the current PC the selected series contains only its warm calibration. WPR, WPA and WPAExporter are available, but there is no qualifying first launch or independent recording to reconstruct for that boot. No trace was enabled.

Keep the observer's files beside the series in `target/phase1-diag/cold-evidence-<sha256>/`. Use a private, local Windows checkout with a stable directory tree and no concurrent writers. This directory contains only the following files.

| File | Contents |
| --- | --- |
| `setup.bin` | The same original setup record for all trials, covering machine, display, renderer and dataset. |
| `01.cold` | Original independent record covering the full boot, first process creation, prelaunch reads and cold state through launch. |
| `01.display` | Original child-specific display evidence connecting the first visible F6 response to the same QPC clock. |
| `01.json` | The observer's session export described below. Continue with `02` through `20` in trial order. |

The setup and each ASCII JSON record may occupy up to 64 KiB. Each nonempty raw proof may occupy up to 256 MiB. The importer streams proof hashes and rejects links, missing or extra files, mixed settings, repeated evidence and inconsistent times. It reads original artifacts without executing them or decoding private imagery. Keep unrelated screen content and system-wide telemetry out of the records. If a source cannot demonstrate a required fact, leave that session unqualified.

Each session JSON contains the fields in the witness table below **except** `evidence_sha256`, plus these required fields. The observer binds its record to the exact collector bytes after acquisition. Retain original measurements and uncertainty bounds. Never substitute a paint timestamp, estimate an unavailable counter or convert a warm run into a cold trial.

| Additional field | Required value |
| --- | --- |
| `format`, `trial`, `sha256` | `ferric-observer-v1`, the integer ordinal matching the filename, and the exact release digest. |
| `cold_sha256`, `display_sha256` | SHA-256 of the two original proof files. The importer also checks `setup_sha256` against `setup.bin`. |
| `prior_launches`, `prelaunch_image_reads` | Independent counts for this image since the full boot. Both must be measured as zero. An unknown count cannot qualify. |
| `cache_check_qpc`, `process_start_qpc` | Positive integer QPC ticks. Check cache state by the beginning of the collector's launch bracket and retain coverage through creation. Creation must follow the check and fall between the end of that bracket and the responsive window. |

After each complete three-file export, run the read-only check using the release digest from the [readiness command](#check-readiness-without-launching).

```powershell
python -I -B tests/diagnostics/cold_import.py --check --sha256 $sha
```

The output lists conservative display intervals in microseconds in trial order. It never certifies the cold state. A hash establishes which bytes were reviewed. Verify their origin, actual cache coverage and the synchronized first displayed frame against the originals yourself. After all 20 pairs have passed independent review, publish the private array once. Use the final command for every budget check.

```powershell
python -I -B tests/diagnostics/cold_import.py --publish-reviewed --sha256 $sha
if ($LASTEXITCODE -ne 0) { throw 'Witness publication stopped.' }
python -I -B tests/diagnostics/cold_validate.py --reviewed --sha256 $sha
```

The importer binds `evidence_sha256` to the exact session JSON that includes both proof digests. It checks all 20 pairs, rereads inputs before publication and uses a same-volume Windows rename that refuses an existing `witness.json`. A slow result stays in the series.

## Witness format and final validation

The independent observer's export `witness.json` is one JSON array in the series directory, one object per boot, in trial order. All fields are required. Hashes are lowercase SHA-256 hex. Never invent a missing value.

| Field | Meaning |
| --- | --- |
| `boot`, `child_pid`, `qpc_hz` | Matching private boot digest, observed process ID and QPC frequency in ticks per second |
| `observation_sha256` | Digest of the collector's exact `<boot>.json` bytes |
| `evidence_sha256` | Unique digest of that trial's original independent boot, cold-state and display evidence |
| `setup_sha256` | Digest of one unchanged private setup record covering machine, display, renderer and dataset |
| `source` | `display-telemetry` or `synchronized-optical`, consistent across trials |
| `full_boot`, `first_launch`, `cold_cache`, `first_f6_displayed` | JSON booleans. Each must be independently established as true |
| `present_earliest`, `present_latest` | Integer lower and upper QPC ticks for that first presentation, including synchronization and measurement uncertainty |

For an existing publication, run only `python -I -B tests/diagnostics/cold_validate.py --reviewed --sha256 $sha` after independent review. This single command reads the calibration, candidates, reservations, setup, 20 independent exports and 40 original proofs. It checks structure, correlation, uniqueness, timing and hashes, reconstructs the exact published bytes, and rereads the inputs before computing ranks. A changed or missing original, a mismatched publication or a changed input between passes stops the check without a verdict. At the file limits each full pass streams up to 10 GiB. Run this check outside a cold measurement session.

`originals_rechecked: 20` counts matching independent pairs. The flag `--reviewed` records an operator assertion. The verifier cannot authenticate external declarations or detect coordinated fabrication or replacement of the entire private checkout. Results remain conditional on independent review.

The probe brackets its stopwatch origin just before process creation. Both ends of the display interval must follow dispatch and precede the close request. The validator subtracts the latest possible start from the earliest display, and the earliest start from the latest display. It rounds the interval outward in microseconds and ranks lower and upper endpoints independently. Exit 0 means both upper ranks fit, 2 means a lower rank exceeds the budget, 3 means uncertainty overlaps the limit and 1 means missing or inconsistent evidence. The aggregate contains individual interval bounds and ranks without local identifiers.

## Reproduce the synthetic checks

Run the first suite on any development machine. Run the second locally in PowerShell 7.3+ with the checkout's existing `target` directory on NTFS.

```powershell
python -I -B tests/diagnostics/cold_tests.py -v
python -I -B tests/diagnostics/cold_ntfs.py "$PSHOME\pwsh.exe"
```

The in-memory suite covers ranks, uncertainty, replay, candidate and source integrity and changes between validation passes. The NTFS suite copies only the diagnostic scripts into a disposable tree under `target`, with a synthetic boot event and no application. It exercises preflight, rejection of an incomplete attempt and trial 21, publication without overwrite, and rejection of missing, altered or hard-linked originals. It removes the test tree on completion. Neither suite supplies performance observations.
