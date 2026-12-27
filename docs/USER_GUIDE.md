# Using Ferric Files

[Launch Ferric Files](../README.md#try-the-shell) to open **Home**. Your folders stay closed until you choose one. Click a Quick access card or a sidebar shortcut to list files. **This PC** shows local disks. Click a disk or folder to enter it. Click a file to select it, then use **Details** to see its name and kind.

## Browse local files

- Scroll with the wheel or use **Page Up** and **Page Down**. The arrows above a long list move by one page. In a directory, **View** cycles through normal rows, [icons](screenshots/02-views/linux-icons.png) and compact rows. A narrow window may show rows until it has room for an icon and caption.
- Once the folder finishes loading, use **Sort** or **Ctrl + Shift + S** to switch from filesystem order to [ascending](screenshots/02-views/linux-ascending.png), descending and back. Folders stay first in both name orders. Refresh and navigation start a new listing in filesystem order.
- **Ctrl + click** toggles one item, **Shift + click** selects a range and **Ctrl + Shift + click** adds a range. These clicks select folders without entering them. Multiple selection needs a complete listing. **Esc** clears the selection.
- Use **↑** and **↓** to select a row and **Enter** to enter a folder or drive. **F6** moves focus to the sidebar. **Alt + Up** returns to the parent, to This PC from a drive root, or to Home from a shortcut.
- The open folder refreshes automatically after names are added, renamed or removed. The current name order stays in place and selection clears. Changes made within one timestamp tick and edits inside files may be missed. Press **F5** or click the circular arrow to reread the folder or drive list. Unavailable or restricted folders show a message. Try another local location if a shortcut points to a disconnected drive, a link or a redirected folder.
- Local browsing starts in filesystem order. It does not open files, follow links, modify files or save history on disk. File operations, path editing, filter and group controls, Network, Trash and search remain pending.

Windows shows letters mapped to local disk volumes. Linux shows the local filesystem root and recognized disks mounted under `/media`, `/run/media` or `/mnt`. On macOS, **This PC** shows the startup disk as `/` and accessible local volumes as `/Volumes/<name>`. **Videos** points to **Movies**. Click the circular arrow after connecting or ejecting a disk. If macOS denies folder access, choose another location or review that folder’s permission in System Settings. Virtual, remote and unrecognized mounts may be unavailable. A very large directory can display a partial-list warning at 131,072 entries or 16 MiB of raw names.

[Mac drive picker](screenshots/02-macos/x86_64/macos-drives.png) · [Inside a read-only volume](screenshots/02-macos/x86_64/macos-disk-selection.png) · [All Mac navigation screenshots](screenshots/EVIDENCE_MANIFEST.md#macos-pointer-navigation)

![Selected text file with its Details panel in a private macOS test folder](screenshots/02-macos/arm64/macos-details.png)

![A local folder in the private Linux test profile](screenshots/01-browse/linux-files.png)

![Home in the dark theme on Windows](screenshots/01-gpu/windows-dark.png)

## Try two tabs

1. Click **+** or press **Ctrl + T**. Choose **Desktop** in the new tab.
2. Switch to **Home** in the first tab. The second tab keeps its location and its own Back and Forward history.
3. Close the Desktop tab and press **Ctrl + Shift + T** to restore it. Closing the last tab closes the window.

![This PC in the second tab on Windows](screenshots/01-gpu/windows-drives.png)

## Controls and appearance

Use the leftmost navigation button to hide or show the sidebar. **Details** shows information about the current location. At full height, **View** switches Home shortcuts between cards and a list. Collapse or expand **Quick access** and **Recent** using the section arrows. The status bar shows the shortcut count or loading state, tab position when applicable, and the appearance control.

Choose the appearance control to cycle **System → Light → Dark → System**. System follows the desktop preference reported to WarpUI. You can also launch with one option, `--theme=system`, `--theme=light` or `--theme=dark`. Appearance and tab history last only until you quit.

On small screens the sidebar collapses into icons. Arrow keys bring hidden locations into view. The narrowest layout uses the main area for Details. Very short windows prioritize shortcuts and hide the command row. See the [compact layout at 300%](screenshots/01-shell/linux-compact-300.png).

![Details for Home on Linux](screenshots/01-shell/linux-details.png)

## Keyboard controls

| Keys on Windows and Linux | Action |
| --- | --- |
| **Ctrl + T**, **Ctrl + W** | Open or close a tab |
| **Ctrl + Shift + T** | Restore the most recently closed tab, up to 32 per window |
| **Ctrl + Tab**, **Ctrl + Shift + Tab** | Next or previous tab |
| **Alt + Left**, **Alt + Right** | Back or forward in the active tab |
| **Alt + Up** | Go to the parent location |
| **F5** | Refresh the active listing |
| **Page Up**, **Page Down** | Move one page through the list |
| **F6**, **↑** or **↓**, **Enter** | Focus navigation, move through locations and open the focused location |
| **Home**, **End** | Select the first or last loaded item |
| **Left**, **Right** | Move one item in a multi-column grid |
| **Shift + Up**, **Shift + Down** | Extend the selection by a row |
| **Ctrl + A**, **Ctrl + I** | Select all or invert the selection after loading |
| **Ctrl + Shift + S** | Cycle name order |
| **Esc** | Clear the navigation highlight and file selection |
| **Ctrl + B** | Show or hide navigation |
| **Alt + Shift + P** | Show or hide Details |
| **Ctrl + Shift + L** | Cycle appearance |
| **Alt + F4** | Close the window on Windows or where assigned by the Linux window manager |

Windows mouse and Linux keyboard scenarios are recorded in the [evidence manifest](screenshots/EVIDENCE_MANIFEST.md). macOS keyboard shortcuts, screen readers and system high contrast still need validation.

## If the window does not appear

Check the last [build result](DEVELOPER_GUIDE.md#reproduce-a-build) before running the executable. Verify that you have a graphical session and a supported font such as Noto Sans. On Windows a release launch can hide diagnostics. Launch `cargo run --locked -p ferric-app` in a terminal to inspect startup errors. If a previous build's icon remains in the Windows taskbar, Explorer may be displaying a cached icon for that executable path.
