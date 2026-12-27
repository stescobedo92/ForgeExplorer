# Ferric Files architecture

Phase 2 runs one native WarpUI window with on-demand local listings and active-folder refresh. Browsing remains read-only. Mutations and persistence are future work. See [project status](PROJECT_STATUS.md).

## Read-only browsing in Phase 1

The app injects `ferric_fs::list` through the pure `ferric_core::Reader` type. Tabs hold a shortcut or an enumerated drive, plus relative components. Only a single native name accepted as a normal component can extend the path. Paths stay out of debug messages. Display text replaces control and bidi formatting characters, preserves suffixes where space permits and never feeds navigation. Bundled icons use fixed keys.

`ferric-ui` requests batches of up to 512 entries with WarpUI’s background executor. Each view has one active reader and the latest navigation intent. A change cancels the active token, invalidates row actions and discards late results. Enumeration resumes from the owned cursor. Each completed batch becomes a [page](../crates/ferric-ui/src/browse.rs). Its UTF-8 names share one string with byte ranges recorded at insertion. Names containing invalid UTF-8 on Unix or unpaired UTF-16 surrogates on Windows keep their original native strings. Page number and offset select a borrowed name in O(1). Publication moves one page and never copies prior names. The entire pass is O(entries + name bytes). A worker retires large lists. The view renders O(visible rows) and limits retained names to 16 MiB and entries to 131,072. A partial list is labeled. Cancellation is cooperative between system calls.

`ferric-platform` resolves known folders and filters drives on demand. Windows uses known-folder GUIDs without verification, checks local DOS mappings, rejects device spellings and reparse points, and pins each ancestor against writes and renames during enumeration. Linux reads bounded XDG and mount data, opens a local root descriptor and resolves the remainder with no link following or mount crossing. The [macOS provider](../crates/ferric-platform/src/macos/mod.rs) resolves six conventional directories under an absolute `HOME`. Its [bounded snapshot](../crates/ferric-platform/src/macos/mounts.rs) uses `getfsstat(MNT_NOWAIT)`. The hidden APFS Data volume can back a path under the system root. Nested physical mount paths also constrain their logical aliases. Before opening each child, the worker checks directory type and dataless flags without following links. After opening, it compares device and inode, then checks the volume identity against the snapshot. The [reader](../crates/ferric-fs/src/macos.rs) lists the pinned directory and skips metadata lookups across child mount points. These controls reduce unwanted traversal. They do not isolate the process from an administrator changing its mount namespace. Each visit to a drive checks current membership. Files and links are inert.

## Phase 1 Windows renderer

WarpUI still owns the elements, scene, glyph rasterizer and event loop. The [native Windows transport](../vendor/warpui/src/rendering/wgpu/renderer/dx11.rs) reuses the wgpu pipeline layouts and the six stages of the existing shaders. The [platform wrapper](../crates/ferric-platform/src/windows/d3d11.rs) owns COM state and borrows a retained window on its event thread. Only the device probe starts on a worker. The HWND stays available for wgpu recovery because the [flip-model chain](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model) belongs to a detachable composition visual.

The first ordinary Windows window can consume the probe once. Only one eligible local Intel UHD 770 can take that path. A request for an explicit backend, a composition override or a failed probe preserves ordinary wgpu selection. The renderer checks [composition device state](https://learn.microsoft.com/en-us/windows/win32/api/dcomp/nf-dcomp-idcompositiondevice-checkdevicestate) on redraw. On failure it releases the visual and retries the pending scene with wgpu. After five seconds without drawing, the event loop releases temporary geometry and requests [driver scratch reclamation](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_3/nf-dxgi1_3-idxgidevice3-trim). The device, shaders, image cache and glyph pages stay live.

## Ownership and dependencies

`ferric-app` is the composition root. It constructs services and owns their lifetimes. A service returns values or events and never calls a view. Domain types and pure transitions live in `ferric-core`. Only `ferric-app` and `ferric-ui` import WarpUI. The parent directory retains the owner's project name, ForgeExplorer. The product and first-party crate names follow the Ferric Files specification.

| Crate | Accepts | Returns and owns |
| --- | --- | --- |
| `ferric-core` | Previous state and a typed intent or result | New state, derived command availability and effect descriptions. No I/O, platform handles, executors or UI types. |
| `ferric-ui` | Read-only view state, input, theme and scale | Intents tagged by window and tab. Owns focus, capture, scroll position, transient geometry and WarpUI elements. |
| `ferric-app` | Intents, worker events and lifecycle callbacks | Dispatches effects, applies transitions and publishes view state. Owns worker limits, cancellation and outstanding requests. |
| `ferric-fs` | A location ticket, query, metadata level and cancellation token | Bounded batches of entries, watcher changes and a terminal outcome. Owns iterators, watch registrations and scan handles. |
| `ferric-ops` | Operation plan, source identities, destination capability and explicit conflict decisions | Progress, conflict requests, committed changes, undo records and cleanup outcomes. Owns staging files. |
| `ferric-platform` | Requests for native resources, shell actions and validated path operations | Safe opaque handles, native IDs, capabilities, typed failures and OS events. Owns native callbacks and resource release. |
| `ferric-preview` | A read-only input handle, byte and pixel limits, deadline and request ID | Bounded display data or a fallback reason. Owns decoder isolation and cache eviction. |
| `ferric-settings` | Validated preferences and a versioned session snapshot | Validated state or defaults plus recovery notices. Owns private storage and a single ordered writer. |

Six packages in `support/` satisfy interfaces that WarpUI requires from its original workspace. A separate `rstar-compat` package adapts its rectangle queries to rstar 0.14. Explorer code must go through the service contracts above for file operations and shell actions. See [WarpUI capabilities](WARPUI_CAPABILITY_REPORT.md) and [dependency provenance](DEPENDENCIES_AND_LICENSES.md).

## Running shell

The [bootstrap](../crates/ferric-app/src/main.rs) validates a single optional [appearance switch](../crates/ferric-settings/src/lib.rs) before creating the application. It registers platform events for resize, display or appearance changes and final window closure. Appearance is cached per window and used only when the preference is System. No settings files are read or written.

A [root view](../crates/ferric-ui/src/lib.rs) translates pointer and key bindings to the same typed actions. [Tab state](../crates/ferric-core/src/lib.rs) owns the selected index, a nonempty vector of tabs and the last 32 closed tabs. Each tab has independent back and forward history for sections, drives and native relative paths. A new destination clears just that tab's forward history. Closing the last tab requests a native close. Active tab and history counts grow with explicit navigation. The [renderer](../crates/ferric-ui/src/paint.rs) builds elements for the visible tab range and discards obsolete click handlers. Width and height are logical pixels. Resize and scale events invalidate the view.

Only static [artwork](ICONS.md) is resolved by the asset provider. The UI also requests initial display dimensions. On X11 with a missing monitor, a worker queries local screen geometry once. The callback verifies size, scale and normal window state before correcting an oversized client. The read-only cursor is supplied by the app. Preview, external launch and network services remain disconnected. Navigation names convey no access rights.

## Window and tab lifecycle

1. Start the native WarpUI application on the main thread. A root `View` per window owns child view handles. Observe a window model through WarpUI's model handles. Keep WarpUI handles on the foreground thread. Worker messages contain owned data, never a view or a callback borrowing one.
2. A navigation intent identifies a tab and requests a location. Increment its generation, cancel the old request and publish the loading state. Resolve the location and open the directory on a worker. Only a successful open commits the new history entry. A failed request preserves the previous location and offers recovery.
3. Tag each batch with window ID, tab ID, generation and sequence. Discard stale or closed-tab results. Publish immutable chunks, coalesce notifications and cap work per frame. The first batch can paint before sorting finishes. Keep focus and selection by entry ID when the order changes.
4. A changed sort, filter or query has its own revision. A worker produces an ordered index over an immutable snapshot. Swap it only if both the snapshot and revision still match. A watcher overflow schedules one coalesced rescan. Closing a tab releases its watch and cancels speculative work.
5. File operations belong to the window and outlive navigation. Closing the final window while a mutation runs requires an explicit decision. Drain completion and cleanup events before stopping the worker pool. An undo record describes a verified change and carries the identity needed to detect a later replacement.

Selection and enabled commands derive from one state snapshot. Menus, shortcuts and toolbar buttons submit the same intent. Recheck permissions, identities and destructive-operation confirmation at execution time because the directory may have changed since rendering.

## Work limits and data layout

Use separate bounded queues for interactive loads, mutations and speculative work. Reserve capacity for cancellation, conflicts and terminal outcomes. A full result queue may slow a producer, which must remain cancellable while waiting. The UI never waits for a send, worker join, file read or metadata query. Coalesce progress by operation ID, drop obsolete thumbnail work first and surface queue exhaustion. A stalled network call must never occupy the last local worker. Check cancellation between batches and chunks and use OS cancellation where available. Measure the latency of slow or uninterruptible calls separately.

| Path | Design cost and trade-off |
| --- | --- |
| Enumeration | O(entries + name bytes) per pass. Store compact IDs and basic attributes in chunks. Load extended metadata on demand. |
| Lookup | Expected O(1) by stable ID or hashed native key after hashing. Keep collisions distinct even when display labels match. |
| Sort and filter | Precompute collation and numeric keys off-thread. Sort an index in O(n log n) comparisons with an identity tie-breaker. Filtering scans key bytes once for a bounded query with a linear matcher. |
| Scrolling | Fixed-height rows and grid bands give O(1) visible bounds and O(visible cells) layout plus bounded overscan. Precompute group offsets when grouping changes. Avoid intrinsic full-column measurement during scroll. |
| Icons and thumbnails | Expected O(1) keyed lookup with a byte budget and eviction. Include identity, content revision, requested size, scale and theme as appropriate. Late results must match the current key. |

These are design targets. [Performance](PERFORMANCE.md) holds the measurements. Use deterministic 10k and 100k directories, count actual row render calls and exercise scrolling during enumeration. Test rapid navigation, full queues, watcher overflow, paused transfers and cancellation during shutdown independently.

## Trust boundaries and recovery

- Keep names lossless at the OS boundary. Carry opaque entry and location IDs through the domain. Escaped display labels, locale sort keys and lossy text never become operation targets.
- A user may deliberately navigate to a new root. Relative child names, archive entries and resumed operations stay beneath an already authorized directory. Use no-follow, handle-relative primitives where available. Recheck identity before mutation and refuse unsafe substitutions. A normalized path alone cannot prevent a link swap.
- Only `ferric-platform` may introduce first-party OS-specific unsafe FFI. Each wrapper requires a local safety rationale and tests of ownership, error paths and thread affinity. Keep unsafe code forbidden until that narrowly scoped exception is reviewed. WarpUI's native internals remain a third-party audit surface.
- Treat previews, clipboard, drops, restored locations and archives as hostile. Bound sizes before allocation. Isolate risky decoders, prohibit implicit execution and require explicit user action for network access. No credentials, executable command strings or preview contents enter history.
- Return typed errors with an operation ID, category and permitted recovery actions. Present sanitized, localized context in the window. Structured diagnostic events use approved fields only. Exclude file contents, raw names, command lines and credentials.
- Use private, exclusively created staging files with RAII cleanup. Finalize only after checks succeed. Preserve the source until a cross-volume copy is verified. Report residual paths in the UI if cleanup fails. For settings, validate size and schema, migrate known versions, preserve damaged data and use a same-directory atomic replacement with appropriate flushes. Never overwrite a newer unknown schema on fallback.

[Security inspections](SECURITY.md) record the checks and remaining risks at each gate.

## X11 renderer selection

On Linux, an eligible local X11 launch starts one short-lived adapter probe before creating a long-lived wgpu instance. The decision uses the current executable and a separate X11 event loop with the same instance descriptor. [Discovery](../vendor/warpui/src/rendering/wgpu/linux.rs) accepts exactly one private result code after verifying the parent and both software backends. Mixed or unknown devices, backend overrides, Wayland and probe failure keep normal wgpu behavior. The worker waits for its child and joins on teardown. The two-second timeout bounds discovery before fallback. It is separate from the interactive startup budget.

The [X11 renderer](../vendor/warpui/src/rendering/wgpu/renderer/x11.rs) consumes the existing scene. It rasterizes visible shapes, images and glyphs into a bounded buffer and stages the pieces in a server pixmap. Only a complete, checked frame reaches the window. The client checks visual masks, depth, pitch, request size, dimensions up to 8192 per side and an area cap of 12 × 1024² pixels. Its immediate glyph cache is bounded. A failed upload or an unsupported scene returns the original scene to wgpu. See [the measurements](PHASE_2.md) for the separate lifetime costs of discovery, steady state and fallback.

## Directory snapshots and visible views

The [directory model](../crates/ferric-core/src/directory.rs) appends immutable 512-entry pages with one shared UTF-8 name pool per page. Native non-Unicode names retain their OS representation. Optional metadata is stored separately. The caps are 131,072 entries and 16 MiB of names. A partial listing is marked, and bulk and range operations require a complete snapshot. The shell uses the lightweight reader. [Scan](../crates/ferric-fs/src/scan.rs) exposes Basic and Details pages to worker clients with the same local-path restrictions. Size and modification time can be unknown.

[Order](../crates/ferric-core/src/directory/order.rs) contains source IDs, so sorting never moves entries. Natural ordering compares runs of digits without integer conversion, folds Unicode case and breaks ties by native name and ID. Filters accept name, kind, size and modification time. Grouping works by initial, kind, size band or UTC day. Cancellation is checked between bounded runs. The UI shares a single job slot between enumeration and sorting. A replacement navigation cancels the job and only the newest intent can publish. On reorder, selected IDs survive, the visible focus position is remapped and the previous generation of hit targets expires.

[Grid layout](../crates/ferric-ui/src/paint/listing/grid.rs) and rows build at most 256 entries per frame, with a narrower row fallback. One normal click activates a folder. Modifier clicks select without navigating. Bulk selection uses one bit per entry and materializes the identity permutation only when needed. Navigation and refresh invalidate all IDs.

[Watch](../crates/ferric-fs/src/scan/watch.rs) is a worker API for nonrecursive, cancellable snapshots. It accepts at most one poll per 500 ms. A quiet poll publishes a pending change and four successive changed polls force a publication. The comparison uses ordered native names, kinds and available metadata. Transient edits or replacements preserving these fields may be missed. This O(n log n) poller is exercised in tests. The [active view](../crates/ferric-ui/src/browse/refresh.rs) instead takes the pinned directory modification time before the first page and arms one cancellable timer after the last page, including an empty result. Each 500 ms probe rechecks the drive or shortcut, ancestors and leaf with the same guards as enumeration. No child entries are read and no handles are retained between polls. Home, drive overview, errors and inactive tabs do not poll. A missing initial timestamp retries every two seconds. Recovery requests a fresh snapshot.

One quiet sample after a change, four consecutive changes or two probe errors cause a validated reread. A pending sort finishes first. A background worker builds a bounded replacement and reapplies the chosen name order while the old view remains visible. Publication clamps the scroll offset, clears the prior selection and invalidates hit targets. A location change aborts the timer and cancels the read. A queued timer callback has to match the live token. Retired large snapshots are dropped on workers.

A directory timestamp is a refresh hint. Same-tick changes, in-place writes and restored timestamps can be invisible. Manual refresh remains available. No always-on scanner starts at launch.
