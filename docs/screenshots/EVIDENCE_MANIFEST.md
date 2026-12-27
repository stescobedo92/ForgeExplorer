# Screenshot evidence

## Phase 0 · Native welcome window

Captured on 2026-12-26 from the stripped native executables. The app displayed its own three static labels. No home folder, personal files, other windows or desktop were captured. Each PNG contains a single 640 × 400 client surface, without editing or redaction.

| ID and scope | Capture | Tests and manual inspection | Security inspection | Source commit |
| --- | --- | --- | --- | --- |
| P0-WIN · Windows 11 x64, interactive desktop | [windows-x64.png](00-hello/windows-x64.png) | [smoke_windows.ps1 -Capture](../../tests/smoke_windows.ps1), named responsive child, exact client capture and normal exit. QA and security independently reproduced the image. | [Phase 0](../SECURITY.md#phase-0-inspection), P0-03, P0-04, P0-06 and window privacy | `28be449b0c55b6a99a9d633ba849f053c8e940be` |
| P0-LNX · Linux x64, Ubuntu 26.04.1 in WSL2, isolated X11 server | [linux-x64.png](00-hello/linux-x64.png) | [smoke_linux.py](../../tests/smoke_linux.py), visible child, PID, title, capture, WM_DELETE_WINDOW and normal exit. Repeat run matched the first PNG. | [Phase 0](../SECURITY.md#phase-0-inspection), P0-03, P0-04, P0-06 and X11 isolation | `28be449b0c55b6a99a9d633ba849f053c8e940be` |

Both captures and their smoke tests are recorded in `d137d4dc94688f09d98cc40e3dcf1a6cea156b35`. The source commit identifies the exact app, lockfile, compiler configuration and release driver. The later evidence and workflow commits leave the build inputs unchanged.

[Window tests](../../crates/ferric-ui/src/lib.rs) include `startup_has_a_named_and_bounded_window` and `absent_fonts_fail_before_creating_a_blank_window`. [Application lifecycle](../../crates/ferric-app/src/main.rs) includes `native_close_events_have_an_application_handler`. In each capture a reviewer checked the full product name, greeting, close hint, centering, background, legibility and absence of clipped or unrelated content. The lifecycle tests send native close requests. The printed keyboard hint has no automated keystroke coverage.

### SHA-256

| Artifact | Digest |
| --- | --- |
| Windows x64 executable | `7d2e64c674f80b9645bd5a1cf7dde6eec04a435179812435abb8b1fdee18ea03` |
| Windows x64 PNG | `bc3aa8755f68be65120a16ebbd495c6f1bd0a87792ee40a8c5ac0de8680980df` |
| Linux x64 executable | `e21922602d34b9099b3ac17cfede1caa02134be4dab6324af8dce307d5cee4cd` |
| Linux x64 PNG | `cd00e0d6bd3ae47f702bef7284168ed2257143fba1da883dc9f86c6edf4f078a` |

Follow the [build instructions](../DEVELOPER_GUIDE.md#reproduce-a-build) and [smoke procedures](../../tests/README.md) from a private checkout. Verify the executable digest separately. Compare new images visually when fonts, DPI or graphics drivers differ. The original Windows capture used PrintWindow. The checked-in driver reproduced its bytes. The Linux capture used Xvfb with Mesa software rendering and a lossless conversion of the X11 window dump.

The Phase 0 captures cover the greeting only. The following section records the later shell.

## Phase 1 shell

Captured on 2026-12-26 on Windows 11 x64 and Ubuntu 26.04.1 x64 under WSL2. **Every row in the original shell section uses production revision `6fb3e8ef4a941100e00056b69044d7961ebbd485`.** The icon exports and two icon captures are in `2735b31c2dad46cb7aee82d2e0a32e0fb78a154a`. Client captures and interaction tests are in `6e55bcd0744a103329c11ec2bfe5f3184ae5f594`. The tab stress harness and raw profiles are in `bfb97dbd72ad1fcfb8dcbd4491cce3d440120eae`. The [security decision](../SECURITY.md#phase-1-inspection) covers the following two release binaries.

| Stripped release | Bytes | SHA-256 |
| --- | ---: | --- |
| Windows MSVC | 13,433,856 | `11c7527e449fbc06ca4f0cf21354c29524d195e766bb5747c3b542d0b691d633` |
| Linux GNU | 17,468,720 | `10cdd2bef7f1d4805ac6900c3278b2409314111f33de0663487e733cbb28021e` |

[Windows pointer checks](../../tests/smoke_windows.ps1) and [Linux keyboard checks](../../tests/smoke_linux.py) launch, verify, exercise and close their own child. See the [reproduction guide](../../tests/README.md) for the exact commands. The shell contains only built-in shortcuts and empty states. It never opens a personal directory. These images show shell controls and section placeholders. They cannot prove file browsing, search, file metadata or session persistence.

| ID | Scope | Images | Tests | Security and source |
| --- | --- | --- | --- | --- |
| P1-HOME | 5.1, 5.2 and 5.10 · Home, commands, shortcuts, status and appearance | [windows-light](01-shell/windows-light.png) · [windows-dark](01-shell/windows-dark.png) · [linux-light](01-shell/linux-light.png) · [linux-dark](01-shell/linux-dark.png) | Test-FerricShell and check_shell, both explicit themes | [OWASP 1](../SECURITY.md#phase-1-inspection) · `6fb3e8ef4a94` |
| P1-TABS | 5.1 and 5.4 · active tab, independent destinations and section history | [windows-tabs](01-shell/windows-tabs.png) · [linux-tabs](01-shell/linux-tabs.png) | Test-FerricShell click sequence and check_shell keyboard sequence including reopen, Back, Forward and Up | [OWASP 1](../SECURITY.md#phase-1-inspection) · `6fb3e8ef4a94` |
| P1-NAV | 5.2 · hide and restore navigation | [windows-hidden-nav](01-shell/windows-hidden-nav.png) · [linux-hidden-nav](01-shell/linux-hidden-nav.png) | hidden-nav → home in both shell tests | [OWASP 1](../SECURITY.md#phase-1-inspection) · `6fb3e8ef4a94` |
| P1-PANE | 5.8 · location Details and layout reflow | [windows-details](01-shell/windows-details.png) · [linux-details](01-shell/linux-details.png) | details → home in both shell tests, P1-01 availability regression | [OWASP 1](../SECURITY.md#phase-1-inspection) · `6fb3e8ef4a94` |
| P1-LAYOUT | 5.2 and 5.3 · Home shortcuts as a list and separate section toggles | [windows-list](01-shell/windows-list.png) · [windows-collapsed](01-shell/windows-collapsed.png) · [windows-no-recent](01-shell/windows-no-recent.png) | Test-FerricHomeLayout with -Shell -HomeLayout, including restoration of the grid | [OWASP 1](../SECURITY.md#phase-1-inspection) · `6fb3e8ef4a94` |
| P1-SYSTEM | 5.10 · live appearance in one application window | [linux-system-dark](01-shell/linux-system-dark.png) · [linux-system-light](01-shell/linux-system-light.png) | [theme_linux.py](../../tests/theme_linux.py) with a private portal, dark → light → identical dark. Windows preference verified at launch with -HomeLayout | [OWASP 1](../SECURITY.md#phase-1-inspection) · `6fb3e8ef4a94` |
| P1-DPI | 5.10 · 300% full and compact clients | [linux-300](01-shell/linux-300.png) · [linux-compact-300](01-shell/linux-compact-300.png) | check_shell at nine scales, plus 200% and 300% on the small screen. The [scale table](../../tests/README.md#phase-1-local-release-results) lists the dimensions | [OWASP 1](../SECURITY.md#phase-1-inspection) · `6fb3e8ef4a94` |
| P1-OVERFLOW | 5.1 · active tab remains visible with 257 tabs | [linux-overflow](01-shell/linux-overflow.png) | [profile_tabs](../../tests/profile_linux.py) with --tabs. Three identical overflow frames plus three returns to Desktop | [OWASP 1](../SECURITY.md#phase-1-inspection) · `6fb3e8ef4a94` |
| P1-ICON | 8 · taskbar and launcher identity | [windows-taskbar](01-icon/windows-taskbar.png) · [linux-launcher](01-icon/linux-launcher.png) | VerifyIcons, -Taskbar and [Rofi desktop entry](../../tests/smoke_launcher_linux.py). Compare with [icon sources and export checks](../ICONS.md) | [OWASP 1](../SECURITY.md#phase-1-inspection) · `6fb3e8ef4a94` |

The two icon images document the host surfaces required by Section 8. The taskbar capture contains only the verified button center from a byte-identical executable at a fresh path. The earlier executable path had a stale icon. Rofi ran on a private Xvfb with just the staged desktop entry. It displayed the 24 px hicolor icon. No desktop configuration was changed. These are the original, unedited captures. System-mode examples use controlled Linux test preferences. No Windows preference capture is published here. No Dock or hosted images exist yet.

### Renderer verification

The [Windows visual comparison](../WINDOWS_ALLOCATIONS.md#windows-visual-comparison) replayed the shell checks on a fresh build of the same application sources. Its default matched all eight Windows client frames used as references. The [Linux comparison](../LINUX_PROFILING.md#warm-response) calibrated the initial and focused clients on a private X11 display. The [renderer experiments](../RENDERER_EXPERIMENTS.md) record all differences and the [profiling review](../SECURITY.md#phase-1-profiling-review) records the remaining findings. The experimental renderers did not replace the product or any accepted screenshot.

The product sources remain at `6fb3e8e`. Diagnostic evidence is recorded in `e8225700d` for Linux, `e86d38788` for the Windows profiles, `1a4c3b5e2` for paired and recovery trials and `dcc51ddd4` for the final interleaved series.

### Phase 1 image digests

| Image | Pixels | SHA-256 |
| --- | ---: | --- |
| [linux-launcher.png](01-icon/linux-launcher.png) | 400 × 65 | `f90333639a9847e95ec1f0869d61d91de53a42446eacd60e4f01cdb12acfd221` |
| [windows-taskbar.png](01-icon/windows-taskbar.png) | 32 × 32 | `829e8f115d660eed5e7f19a1111867acc443817ff3474958bddad2eff2c2d5bb` |
| [linux-300.png](01-shell/linux-300.png) | 3360 × 2160 | `06763740e4f7b0e461e9bdf0f5badc081b849f863b092c12d1ca1446ff02b1e6` |
| [linux-compact-300.png](01-shell/linux-compact-300.png) | 1800 × 840 | `be40fb293ed9ffc926d99ace0990ff77369b61ad113f4ea33f6e09732bf35bb9` |
| [linux-dark.png](01-shell/linux-dark.png) | 1120 × 720 | `b47af34b869586e255e543acc520065a04ec96a74867a1ba83be31de72a4e1ff` |
| [linux-details.png](01-shell/linux-details.png) | 1120 × 720 | `4f6497eb3d8641b625396a25659d8cd2ba7ff08e52bd293b1c5905e70d294808` |
| [linux-hidden-nav.png](01-shell/linux-hidden-nav.png) | 1120 × 720 | `22f4a9e0d9f8cfe6166353645ca0cce80480aa435d4a4f20c0f84dc0dc172d96` |
| [linux-light.png](01-shell/linux-light.png) | 1120 × 720 | `87110e34d97cbefdfe12cce8ed1724cdf212ebeffe08af29fa6e754b8b848d7d` |
| [linux-overflow.png](01-shell/linux-overflow.png) | 1120 × 720 | `2ac2d8fccd3542a274af841bbb5e7493bab1fead489f3f8a023eb2e63b05aa10` |
| [linux-system-dark.png](01-shell/linux-system-dark.png) | 1120 × 720 | `1d6f3bda5621ee440569cd8f469ab637fd8fd1771ecca2880c13e00d45b61db7` |
| [linux-system-light.png](01-shell/linux-system-light.png) | 1120 × 720 | `b029795b39f84726b027c53e5bc0bb39b7bb0f1d28d22da9dab27511c8359156` |
| [linux-tabs.png](01-shell/linux-tabs.png) | 1120 × 720 | `53b35705d66caf098b4fd314a5dfd0610dcd1342b8746171adb9acc4925213d6` |
| [windows-collapsed.png](01-shell/windows-collapsed.png) | 1120 × 720 | `a5f469eb12200fabf0abd30de5da97b31b145b06cb2050c42e30adf403d320c1` |
| [windows-dark.png](01-shell/windows-dark.png) | 1120 × 720 | `369c7eedf45748aead75d18657a03597373f22f2661910ca8e7fd4387f3fdf36` |
| [windows-details.png](01-shell/windows-details.png) | 1120 × 720 | `29f2e6b675bebba0f515336ffd113ea91df25ff165fe7d9c1554fb89552ba510` |
| [windows-hidden-nav.png](01-shell/windows-hidden-nav.png) | 1120 × 720 | `73bca1c5c58dd89bbb415e8640e78f8f91d1a74e53992dc62b19c05ff43b8e46` |
| [windows-light.png](01-shell/windows-light.png) | 1120 × 720 | `443911cb59776567bc99c7b71a70fab47abfe251be748ebc3807d6f87bdfce22` |
| [windows-list.png](01-shell/windows-list.png) | 1120 × 720 | `c75b8ec0c2b32dc9a32e46fc826ed539e6d94222e54d795198c52acadc695582` |
| [windows-no-recent.png](01-shell/windows-no-recent.png) | 1120 × 720 | `a0a09a13f6b4bd24c4b54352553629386421c6effeb778532ecde0b53ba27abb` |
| [windows-tabs.png](01-shell/windows-tabs.png) | 1120 × 720 | `349d9529f4e7a86f1dd4cfd46173a13734dcf52a6c82ab300fc772615c406bd0` |

## Phase 1 read-only navigation

Captured on 2026-12-26 from local release builds of the code in `6b6912b7d92c0489dc6b1eb0c68df9310861a9e0` with the renderer from `ccbc422d0d5d7120a31ea30cd4e1b86772971abd`. Every PNG is an unmodified 1120 × 720 client capture at 100% scale. Windows 11 x64 used the dark theme and Ubuntu 26.04 x64 under WSL2 used the light system appearance on a private Xvfb display. [OWASP inspection](../SECURITY.md#phase-1-shutdown-and-read-only-navigation) and [measurements](../PERFORMANCE.md#phase-1-local-listing) apply to these binaries.

| Platform | Stripped bytes | SHA-256 |
| --- | ---: | --- |
| Windows MSVC | 13,513,216 | `4e6e7952450dd925c2ff7d23a02fac68539aa6634dcbe8162c7758c2e905bafa` |
| Linux GNU | 17,505,488 | `91ad932fc54ed26d94161547681492f3f1d8d294e194f9727a30d5a0b8f7fca1` |

The [Windows driver](../../tests/smoke_windows.ps1) confirms This PC before saving the overview. After entering the drive, it checks only toolbar button states for Back, Forward and Up. The [Linux driver](../../tests/browse_linux.py) uses a fresh home and XDG configuration, clicks rows, tests selection and refresh, and verifies nested navigation, drive navigation and paging. The [fixture generator](../../scripts/fixtures.rs) supplies the larger directories. No personal directory or file contents appear in the evidence. See [local reproduction](../../tests/README.md#read-only-listings).

| Capture | Visible behavior | SHA-256 |
| --- | --- | --- |
| [windows-drives.png](01-browse/windows-drives.png) | This PC in a second tab before entering the local disk | `dc0cabe16e633e616bee8c174d569fc1ad16948050c43106c10aba286d911db0` |
| [linux-files.png](01-browse/linux-files.png) | Click Desktop to see three files and a folder | `57f1a7abaecccf9b57bc83439adc2a1c01df88b964db8e4a19e21645acc82510` |
| [linux-nested.png](01-browse/linux-nested.png) | Click Projects to view its contents and breadcrumb | `883538d8a500522991a8c3d50f1315a9059ea2ce718a0ed7296683f3320d2389` |
| [linux-10k.png](01-browse/linux-10k.png) | The first 13 rows of the 10,000-file Documents fixture | `49590efdc6736fc20852aeb436d286137e4a34f1721a6385cb4d3924add9e8f7` |
| [linux-100k.png](01-browse/linux-100k.png) | The first 13 rows of the 100,000-file Documents fixture | `f56cf6ef7b5502fcbc3c9fdfe86e6df39056e0479b9540b35a6d24f40ca57902` |

## Phase 1 hardware and memory

Captured 2026-12-26 at 1120 × 720 pixels and 96 DPI. The runtime changes are in `5ef5dfdf5962935a7a1418c2068a84e4604beb68` and `7baf12158fc54d3b0939cb6b1c4ef091ee37f05c`. Windows 11 Pro x64 used the default hardware renderer on Intel UHD 770. Ubuntu 26.04 x64 on WSL2 used private Xvfb and Mesa software rendering. The [measurement report](../WINDOWS_HARDWARE.md) separates the observed client frames from physical presentation. Every PNG is an unedited image of the running release client.

| Release | Stripped bytes | SHA-256 |
| --- | ---: | --- |
| Windows MSVC | 13,415,936 | `1758adc65bbab1e3171d0eaef62409939141ac810565214e623b9bdc8586c08e` |
| Linux GNU | 17,325,776 | `66576f0b2afbcb96c26f846b7ab8627e3a1376eb8a8032632848f52ae9085b98` |

The [independent security review](../SECURITY.md#phase-1-windows-hardware-review) covers both builds. The scripts in `ee9f22f65288cfa0a154224f7661712e091223dc` identify the test conditions. The [Windows smoke test](../../tests/smoke_windows.ps1) checked titles, icon resources, colors, panel state and tab navigation. The drive picker was captured before navigating into the drive. Only the synthetic Linux [Documents fixture](../../tests/browse_linux.py) is shown as a file listing. Windows directory navigation and selection are covered by the [10,000-file test](../../tests/diagnostics/windows_medium.ps1), which exports aggregate measurements.

| Capture | Visible behavior | SHA-256 |
| --- | --- | --- |
| [windows-light.png](01-gpu/windows-light.png) | Light Home with all six folder shortcuts | `443911cb59776567bc99c7b71a70fab47abfe251be748ebc3807d6f87bdfce22` |
| [windows-dark.png](01-gpu/windows-dark.png) | Dark Home with the same layout | `369c7eedf45748aead75d18657a03597373f22f2661910ca8e7fd4387f3fdf36` |
| [windows-tabs.png](01-gpu/windows-tabs.png) | Two independent Home tabs before navigating | `748026e425fe1db238f14410066311df2585876a077987981c820ae3fa1a6081` |
| [windows-drives.png](01-gpu/windows-drives.png) | This PC in the second tab, local drive visible | `dc0cabe16e633e616bee8c174d569fc1ad16948050c43106c10aba286d911db0` |
| [windows-collapsed.png](01-gpu/windows-collapsed.png) | Quick access folded with Recent visible | `a5f469eb12200fabf0abd30de5da97b31b145b06cb2050c42e30adf403d320c1` |
| [windows-no-recent.png](01-gpu/windows-no-recent.png) | Recent folded with Quick access visible | `a0a09a13f6b4bd24c4b54352553629386421c6effeb778532ecde0b53ba27abb` |
| [windows-taskbar.png](01-gpu/windows-taskbar.png) | Verified button center, 32 × 32 pixels at 100% | `54a6cb0c7c4b48417149e571942a35bc02d30f641f94a504721ad9e6ef2ffa3c` |
| [linux-light.png](01-gpu/linux-light.png) | Light Home on X11 | `0ca0680fbc83df62745c9a175a0e7507aa75e73946a2e28b5099d96e3a996eac` |
| [linux-dark.png](01-gpu/linux-dark.png) | Dark Home on X11 | `6a9b1f732f9eaf69a4f9f8a8279dbf873da2c0182fb9ddd64e68a70603caae5e` |
| [linux-10k.png](01-gpu/linux-10k.png) | Documents with 13 rows visible, 10,000 synthetic files loaded | `1f302b3c0f198d7783d9234738cc4b15869f1abc85efaaf29a7c4fb20dcf9cd1` |

The separate `-Shell -HomeLayout -Capture -Taskbar` run verified the executable digest before and after a launch from a clean path. The [taskbar helper](../../tests/WindowsTaskbar.cs) retained only the checked application icon. The [nine Home views](../measurements/windows-p1-dx11-v7-taskbar-rgb.json) also matched the first default run. Existing Explorer cache behavior remains untested.

## X11 software and Phase 2 views

2026-12-27 on Ubuntu 26.04 x64 under WSL2. Each original PNG is the 1120 × 720 client of a release child on a private Xvfb display at 96 DPI. The isolated Home and synthetic Survey folders contain no personal files. The reviewer inspected all six images. [Security scope](../SECURITY.md#x11-and-directory-inspection) covers the local X11 socket, verified client, names and interaction boundaries.

| ID | Capture | Observed state | SHA-256 |
| --- | --- | --- | --- |
| P1-X11-LIGHT | [linux-light.png](01-x11/linux-light.png) | Home in light mode. Checked against forced GL. | `f3d8861f8b22874a7f9b15ad47c71ad6f0670418edbfd375d7fb57dc3c78b87a` |
| P1-X11-DARK | [linux-dark.png](01-x11/linux-dark.png) | Home in dark mode. Checked against forced GL. | `0efbaae74496d147d138e8b471e0bc84479822c22bff9c67a25e70e1946ca690` |
| P2-ASCENDING | [linux-ascending.png](02-views/linux-ascending.png) | Natural name order, 1 through 13 of 10,000 | `fe5d3371860e59392f80a1c4f70310bc7c369b219a484143003a8864d90e5911` |
| P2-ICONS | [linux-icons.png](02-views/linux-icons.png) | Twenty visible tiles out of 10,000 | `36f8ad657bdc662de2deaa12ac791f1e9b4306f5759e8664e5d9164173c8b646` |
| P2-RANGE | [linux-range.png](02-views/linux-range.png) | Two selected files and matching status count | `2f88ebc4afac700994e347a218c257619dd9c404ceef8549c830b2a8bb028bdf` |
| P2-100K | [linux-100k.png](02-views/linux-100k.png) | First 13 entries after the count reached 100,000 | `c650431dd238a112a792b540cf8ee9e9d1c525b1eafad6e29b4965fb780d758a` |

The first two captures use `85520bb1934809549c728489962bfd4ee68c5beb` and [smoke_linux.py](../../tests/smoke_linux.py) with the default renderer. The five matched scenes at 100% were light, dark, two tabs, hidden sidebar and Details. Maximum absolute RGB channel difference against GL was 3/255 for dark and 2/255 elsewhere. The same smoke checks passed at 150% and 300%.

The remaining captures use `d5a861344f9d8492b3d1a374cd66ee9cb577311f`. [phase2_linux.py](../../tests/phase2_linux.py) recorded 26 states and 10 client hashes at each size, [10k](../measurements/linux-p2-views.json) and [100k](../measurements/linux-p2-views-large.json). [browse_linux.py](../../tests/browse_linux.py) exercised [100,000 files](../measurements/linux-p2-large.json), paging and refresh. Windows at this revision reproduced the exact [Home](01-gpu/windows-light.png) and [drive overview](01-gpu/windows-drives.png) bytes listed in the previous hardware table. [Local measurements](../PHASE_2.md) bind both executables to these results. No Mac capture or physical Linux GPU observation is claimed.

## Automatic folder refresh

Application `d328b1f46cb7cf27ad67fdf1271edc379a92ad63` and [test](../../tests/phase2_linux.py) `a1448a09bca5451650ed938edcbacdfd683fe3d7`. On private X11, both [10k](../measurements/linux-refresh-views.json) and [100k](../measurements/linux-refresh-views-large.json) runs matched all ten prior client PNG hashes per size, including [P2-ASCENDING](02-views/linux-ascending.png), [P2-ICONS](02-views/linux-icons.png), [P2-RANGE](02-views/linux-range.png) and [P2-100K](02-views/linux-100k.png). The live checks measured creation, rename, deletion, sorted order and Home stability without F5. The images show the stable listing. The timed pixel tests establish the transitions. See [independent inspection](../SECURITY.md#hosted-dependencies-and-directory-refresh).

## macOS pointer navigation

Captured on 2026-12-27 from [source and test driver](https://github.com/stescobedo92/ForgeExplorer/commit/db50a109e9c380d7b56d24676863092f3c9e9f8a), using release optimization and an AppKit driver linked only to a separate test executable. The [native controller](../../tests/navigation_macos.m) posts 14 clicks per architecture and checks all 28 button events and 15 states. The [fixture and verifier](../../tests/navigation_macos.py) preserve the original window PNGs and validate them before upload. See the [test procedure](../MACOS_VERIFICATION.md#pointer-and-window-verification) and [security review](../SECURITY.md#native-pointer-tests-and-cold-measurement-controls).

Back, Forward and Up each have live checks. The last two clicks return from the volume folder to the drive picker. The images below cover the nine distinct views. The `--hosted` run of `tests/navigation_macos.py` checks the event sequence and images. The [reader tests](../../crates/ferric-fs/tests/macos_navigation.rs) `macos_navigation` and `mounted_volume` cover path and drive behavior. All file names and the mounted disk image belong to isolated fixtures. The startup disk is listed only.

### Apple Silicon

[Native job](https://github.com/stescobedo92/ForgeExplorer/actions/runs/52107419536/job/161122334175) · 1120 × 684 pixels. SHA-256 of the click build `9cf054fbdf7ed5d5accab61f7d032336df1f6b72d0b0e96613d96eba76c9b577`. SHA-256 of the separately tested distribution executable `570b66fe9207534b5337044e4b4a3f49b25fa7f7085a5b537276993867c6ef6d`.

| ID | Window | PNG SHA-256 |
| --- | --- | --- |
| MAC-arm64-01 | [Home before the first click](02-macos/arm64/macos-home.png) | `b2ab3fcb69d7590660be7669a82e6cb8e6d4b9e805a2c1ccc35ff375bb886549` |
| MAC-arm64-02 | [Documents with the Workshop folder](02-macos/arm64/macos-documents.png) | `1c34daf3d37669e6998e6a32b710600f32b65024cfbb9d2246d5a56562cb16bf` |
| MAC-arm64-03 | [File list in Workshop](02-macos/arm64/macos-folder.png) | `dded8bd51bf56eab6386cb90b4f70a5c76c6c2d471d70e324d35c9855749b874` |
| MAC-arm64-04 | [Selected local file](02-macos/arm64/macos-selection.png) | `eb2d67df08b86488c0eeba949d73ddce656daeeae2ad54f65865d3bb866daa7a` |
| MAC-arm64-05 | [Details of the selected local file](02-macos/arm64/macos-details.png) | `7b94f1c3e57042532707bbf86e54a471df3ffdf480954e84d8d21267e757b9e5` |
| MAC-arm64-06 | [This PC and two drives](02-macos/arm64/macos-drives.png) | `b3219f6e6c3600b1a743e4a078f7bb0ee2beea8eb4a78a4c6142fecfb94d0030` |
| MAC-arm64-07 | [Read-only HFS+ root](02-macos/arm64/macos-volume.png) | `3327996ec62c29628babb92ffb27922cba1bea01e52909b0e5f7cfb35e2bb060` |
| MAC-arm64-08 | [Test Folder on the removable volume](02-macos/arm64/macos-portfolio.png) | `d38a8f9d9211ba6968258e37cffe521f647d9f5828f7bfe421ce6b2d7663b3bc` |
| MAC-arm64-09 | [Selected notes.txt on the volume](02-macos/arm64/macos-disk-selection.png) | `ee78d3eafe44584cb16c1a84a777d8c4c97109076db628ca571c0fb44cfba599` |

### Intel

[Native job](https://github.com/stescobedo92/ForgeExplorer/actions/runs/52107419536/job/161122334413) · 1120 × 720 pixels. SHA-256 of the click build `6a6f168fbb4f972b21492cea9fea5d9db21dd461a68c59f503907e90dc081b35`. SHA-256 of the separately tested distribution executable `65f1db682624be4711a4a6b5621c12dbbea9e40a590e7f8ff0891c64d133ace2`.

| ID | Window | PNG SHA-256 |
| --- | --- | --- |
| MAC-x86_64-01 | [Home before the first click](02-macos/x86_64/macos-home.png) | `93a91aa8114d5cebeff8f3751f01f17e48e0e2b5c7c41085d024ad22f13c7f9d` |
| MAC-x86_64-02 | [Documents with the Workshop folder](02-macos/x86_64/macos-documents.png) | `708328aca30d5ba3962bf9fb5b62d6aaafe7a370a92f657fb5736c20e2de3370` |
| MAC-x86_64-03 | [File list in Workshop](02-macos/x86_64/macos-folder.png) | `27fde3d853bf7a5d0b9384d792031fa65f001f9ab1e95bc7e1c7912e20ddc3b2` |
| MAC-x86_64-04 | [Selected local file](02-macos/x86_64/macos-selection.png) | `82fb9ecbae45fcecfcc7cbf4bc8e17ba67fdab2f1b63605765244abedeaf6125` |
| MAC-x86_64-05 | [Details of the selected local file](02-macos/x86_64/macos-details.png) | `60dba971acb7b7a9bbd6cee8223ab83ab3586fbb65b91ff2fafd2bb23f06a3c6` |
| MAC-x86_64-06 | [This PC and two drives](02-macos/x86_64/macos-drives.png) | `a49030fd2cb922d7e8e0e5c8bdb3f1e2dec8e4b20ee0b7c1fe4f93a9f9542f25` |
| MAC-x86_64-07 | [Read-only HFS+ root](02-macos/x86_64/macos-volume.png) | `e399a054a7e91e995341ca628085c4e23618a893a4b985980aa46891cf97fb7c` |
| MAC-x86_64-08 | [Test Folder on the removable volume](02-macos/x86_64/macos-portfolio.png) | `50e8f867bcf941e485239a5935776676ad5b110078dd3ec6a579f782548c930a` |
| MAC-x86_64-09 | [Selected notes.txt on the volume](02-macos/x86_64/macos-disk-selection.png) | `0dd8a731db00684cd936f1302bf1c8da210908f6a003bf5fe6cc77d95f536170` |
