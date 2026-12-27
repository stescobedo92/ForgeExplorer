# Changelog

The [workspace manifest](Cargo.toml) defines the application version. No release has been published.

## Unreleased

### Phase 0

- Added a native WarpUI welcome window with a close hint and fallback system fonts.
- Established the Rust workspace, pinned the compiler and WarpUI revision, and replaced six upstream workspace dependencies with local adapters.
- Added synthetic demo, 10,000-file and 100,000-file fixtures for future explorer tests.
- Added checks for dependency provenance, known advisories, executable size and private build paths.
- Prepared local CI, security and release preflight workflows. Packaging and hosted verification remain pending.

### Corrections during verification

- Centered the greeting across the full window and requested application shutdown when the last window closes.
- Made font lookup fail before opening an empty window when no supported font is available.
- Updated the spatial index through a local compatibility layer to remove the affected `heapless` version. See the [security record](docs/SECURITY.md).
