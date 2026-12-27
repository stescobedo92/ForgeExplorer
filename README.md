# Ferric Files

Ferric Files is a native Rust and WarpUI file explorer. **Phase 1 runs locally on Windows and Linux.** Open **This PC** to browse local disks, or click a folder in **Quick access** to see its contents. Use Back, Forward, Up and Refresh within each tab. Browsing is read-only. Clicking a file selects it and leaves its contents untouched.

![Ferric Files Home with six shortcut folders in the Windows light theme](docs/screenshots/01-gpu/windows-light.png)

[Local drives](docs/screenshots/01-browse/windows-drives.png) · [Folder contents](docs/screenshots/01-browse/linux-files.png) · [100,000 files](docs/screenshots/01-browse/linux-100k.png) · [Dark theme](docs/screenshots/01-shell/windows-dark.png) · [Linux at 300%](docs/screenshots/01-shell/linux-compact-300.png) · [Application icon](docs/ICONS.md)

[Project status](docs/PROJECT_STATUS.md) · [Screenshot evidence](docs/screenshots/EVIDENCE_MANIFEST.md) · [User guide](docs/USER_GUIDE.md) · [Developer guide](docs/DEVELOPER_GUIDE.md)

## Try the shell

Start in the repository root on an interactive desktop. Install Rustup, Git, Python 3.11 or newer and the [native build tools for your platform](docs/DEVELOPER_GUIDE.md#prerequisites). The first build downloads the pinned compiler and dependencies. The application needs no account or network connection.

**Windows** with PowerShell

```powershell
python -I scripts/build-release.py
if ($LASTEXITCODE -eq 0) { & .\target\release\ferric-app.exe }
```

**Linux** with X11 or Wayland

```sh
python3 -I scripts/build-release.py && ./target/release/ferric-app
```

The build script remaps private source paths and checks the executable for leaked paths. The commands assume Cargo's default target directory. On Windows and most Linux desktops, use **Alt + F4** to close the window. Try **Ctrl + T** to open a tab and **Ctrl + Shift + L** to cycle through appearance settings. System appearance is the default. See the [keyboard guide](docs/USER_GUIDE.md#keyboard-controls).

The project is local. There is no published installer or release. macOS and hosted CI checks await approval of the GitHub remote. The [Windows release](docs/WINDOWS_HARDWARE.md) used 79.49 MB and 78.71 MB at idle with 10,000 files on the reference PC. [Cold startup and Linux memory](docs/PERFORMANCE.md#phase-1-windows-hardware-follow-up) remain open.

## Build and license boundaries

The [toolchain](rust-toolchain.toml) pins stable **Rust 1.101.0**, edition 2024. The [workspace](Cargo.toml) and [lockfile](Cargo.lock) select `warpui` and `warpui_core` at [`1ee63fe1878495b0a28875e95e1531d5cbb349a5`](https://github.com/warpdotdev/warp/commit/1ee63fe1878495b0a28875e95e1531d5cbb349a5). These are the only two packages from that repository in the dependency graph. Both declare MIT. Six independent local adapters replace required AGPL workspace libraries.

See the [license review](docs/DEPENDENCIES_AND_LICENSES.md) for the embedded font and remaining distribution checks. The original work is [all rights reserved](LICENSE). Third-party components retain their [own terms](THIRD_PARTY_NOTICES.md).

## Engineering records

- [Architecture](docs/ARCHITECTURE.md), [platform matrix](docs/PLATFORM_MATRIX.md) and [WarpUI capabilities](docs/WARPUI_CAPABILITY_REPORT.md)
- [Security inspection](docs/SECURITY.md), [test procedures](tests/README.md) and [performance measurements](docs/PERFORMANCE.md)
- [CI and release checks](docs/CI.md) and [changelog](CHANGELOG.md)
