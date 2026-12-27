# Using Ferric Files

## What you can try

This early build lets you check that Ferric Files can display text in a native window and close cleanly. It has no folder view, file commands or settings. You do not need to select a folder, supply credentials or prepare sample files.

1. Follow the [build and launch instructions](../README.md#try-the-welcome-window).
2. Look for **Hello, world.** centered on a dark background, with the Ferric Files name above and a close hint below.
3. Close the window using your desktop's close command.

![The Windows welcome window showing Hello, world. and Press Alt + F4 to close](screenshots/00-hello/windows-x64.png)

The [evidence manifest](screenshots/EVIDENCE_MANIFEST.md) identifies the build and checks associated with this screenshot.

## Keyboard and window controls

| Desktop | How to close |
| --- | --- |
| Windows | Focus Ferric Files and press **Alt + F4**. |
| Linux | Use **Alt + F4** if assigned by your window manager, or its configured close command. |
| macOS | The startup text directs you to **Quit** in the Dock menu. This build has not been verified on macOS. |

The welcome window has no application shortcuts for browsing or editing. The close command comes from the desktop. There is no light theme or theme selector in this build.

## If the greeting does not appear

- **Build failed** — Review the last error from the [build script](../scripts/build-release.py). It can leave an executable behind after a failed privacy check. Use a successful build before running it.
- **No graphical session** — Open the app from a desktop session with graphics support. On Linux, check that the terminal has access to X11 or Wayland.
- **Missing font** — Install Noto Sans through your operating system, then restart Ferric Files. If no supported font loads, the app exits before opening a window. Windows can hide the startup message when launched from the desktop. Developers can run `cargo run --locked -p ferric-app` in a terminal to see diagnostics.

See [project status](PROJECT_STATUS.md) for platform gaps and the next phase.
