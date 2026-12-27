# Requires an interactive Windows desktop and python -I scripts/build-release.py.
# Only the release process launched below receives a close request.
#Requires -Version 7
param([switch]$Capture, [switch]$Shell, [switch]$Taskbar, [switch]$DebugBuild, [switch]$HomeLayout, [switch]$DriveOverview)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) {
    throw 'The native window smoke test requires Windows.'
}

$root = Split-Path -Parent $PSScriptRoot
$target = Join-Path $root 'target'
$profileDir = if ($DebugBuild) { 'debug' } else { 'release' }
$release = Join-Path $target $profileDir
$binary = Join-Path $release 'ferric-app.exe'
if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) {
    throw 'Build the selected executable before running the smoke test.'
}
$file = Get-Item -LiteralPath $binary
if (($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $file.Length -eq 0) {
    throw 'Expected a nonempty regular executable.'
}

if ($DriveOverview -and (-not $Shell -or -not $Capture -or $DebugBuild -or $env:CI)) {
    throw 'Drive picker evidence requires an explicit local shell capture.'
}
if ($HomeLayout -and -not $Shell) { throw 'Use -HomeLayout with -Shell.' }
if ($Taskbar -and (-not $Shell -or -not $Capture -or $DebugBuild -or $env:CI)) {
    throw 'Taskbar capture requires -Shell -Capture on a clean, private local release desktop.'
}
if ($Capture -or $Shell) {
    foreach ($directory in @($target, $release)) {
        if ((Get-Item -LiteralPath $directory).Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw 'Capture requires a local build directory without links.'
        }
    }
    . (Join-Path $PSScriptRoot 'load_windows_capture.ps1')
}
if ($Shell) {
    $spec = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'shell_frames.json') |
        ConvertFrom-Json -AsHashtable
    $icons = Join-Path $root 'assets/icons'
}
if ($Taskbar) {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, WindowsBase
    $taskbarRefs = @([Drawing.Bitmap].Assembly.Location, [Drawing.Point].Assembly.Location,
        [Windows.Automation.AutomationElement].Assembly.Location,
        [Windows.Automation.ControlType].Assembly.Location, [Windows.Point].Assembly.Location)
    $taskbarRefs += @(Get-ChildItem -LiteralPath $PSHOME -Filter 'System.Private.Windows.*.dll' |
        Select-Object -ExpandProperty FullName)
    Add-Type -ReferencedAssemblies $taskbarRefs -LiteralPath (Join-Path $PSScriptRoot 'WindowsTaskbar.cs')
}

function Assert-FerricWindow {
    param([Diagnostics.Process]$Child, [IntPtr]$Window)
    $Child.Refresh()
    if ($Child.HasExited -or $Window -eq [IntPtr]::Zero -or $Child.MainWindowHandle -ne $Window -or
        $Child.MainWindowTitle -cne 'Ferric Files' -or -not $Child.Responding) {
        throw 'The application window disappeared, changed title or stopped responding.'
    }
}

function Test-FerricShell {
    param([Diagnostics.Process]$Child, [IntPtr]$Window, [string]$Theme)
    [FerricWindowCapture]::VerifyIcons($Window, $Child.Id, (Join-Path $icons 'app-icon.ico'))
    $dpi = [FerricWindowCapture]::Dpi($Window, $Child.Id)
    $scale = $dpi / 96.0
    $client = @{}

    # Extra full-height checks target two regions away from dividers and text.
    # The grid has Downloads on the right. The list has Videos in row six.
    function Test-FerricHomeLayout {
        param([Drawing.Bitmap]$Frame, [string]$Expected)
        if ($Frame.Width -ne 1120 -or $Frame.Height -ne 720 -or $dpi -ne 96) {
            throw 'Home layout checks require the 1120x720 reference client at 96 DPI.'
        }
        $grid = 0
        $list = 0
        $recent = 0
        for ($x = 0; $x -lt 64; $x += 2) {
            for ($y = 0; $y -lt 36; $y += 2) {
                $a = $Frame.GetPixel(544 + $x, 290 + $y)
                # Stop above the Recent label, whose hover tint can be blue.
                $b = $Frame.GetPixel(248 + $x, 454 + $y)
                if ($a.G - $a.R -gt 35) { $grid++ }
                if ($b.B - $b.R -gt 35) { $list++ }
                if ($Frame.GetPixel(640 + $x, 557 + $y).R -lt 254) { $recent++ }
            }
        }
        $client.probes = "grid $grid, list $list, Recent $recent"
        switch ($Expected) {
            'grid'      { return $grid -gt 50 -and !$list -and $recent -gt 100 }
            'list'      { return !$grid -and $list -gt 30 }
            'collapsed' { return !$grid -and !$list }
            'no-recent' { return $grid -gt 50 -and !$list -and !$recent }
            default     { throw 'Unknown Home layout.' }
        }
    }

    # Poll stable colors in both tabs, pane edges, selection and tab bar.
    # Negative coordinates count from the right or bottom of the client.
    function Assert-FerricFrame {
        param([string]$State, [int]$X, [int]$Y, [string]$Save, [string]$Palette = 'light',
            [string]$Layout, [switch]$ComputerFocus)
        if ($client.restricted) { throw 'Full client checks may only run on Home.' }
        Assert-FerricWindow $Child $Window
        if ($X -or $Y) {
            $px = [int]($X * $scale)
            $py = [int]($Y * $scale)
            if ($X -lt 0) { $px += $client.width }
            if ($Y -lt 0) { $py += $client.height }
            [FerricWindowCapture]::ClickStable($Window, $Child.Id, $px, $py, $dpi, $client.width, $client.height)
        }
        $previousGood = $null
        $timer = [Diagnostics.Stopwatch]::StartNew()
        do {
            $task = [FerricWindowCapture]::ReadBitmap($Window, $Child.Id)
            if (-not $task.Wait(10000)) { throw 'Window capture timed out.' }
            $frame = $task.Result
            try {
                Assert-FerricWindow $Child $Window
                if (!$client.Count) {
                    $client.width = $frame.Width
                    $client.height = $frame.Height
                    if ($client.width / $scale -lt 760 -or $client.height / $scale -lt 360 -or
                        $client.width / $scale -gt 1121 -or $client.height / $scale -gt 721) {
                        throw "Expected a 760x360 to 1120x720 logical client, saw $($frame.Size) at $dpi DPI."
                    }
                    $client.row = [Math]::Clamp(($client.height / $scale - 196) / 10, 26.0, 36.0)
                }
                if ($client.width -ne $frame.Width -or $client.height -ne $frame.Height -or
                    [FerricWindowCapture]::Dpi($Window, $Child.Id) -ne $dpi) {
                    throw 'Window dimensions or scale changed during the test.'
                }
                $failure = $null
                $compact = $client.height / $scale -lt 690 -or
                    ($State -eq 'details' -and $client.width / $scale -lt 940)
                for ($i = 0; $i -lt $spec.samples.Count; $i++) {
                    $name, $sampleX, $sampleY = $spec.samples[$i]
                    if ($compact -and $name -in 'homeRow', 'desktopRow') {
                        # When hidden, check the newly exposed page margin away from labels.
                        $sampleX = if ($State -eq 'hidden-nav') { 4 } else { 44 }
                        $offset = if ($name -eq 'homeRow') { 0.5 } else { 1.5 }
                        $sampleY = 155 + $client.row * $offset
                    }
                    $sx = [int]($sampleX * $scale)
                    if ($sampleX -lt 0) { $sx += $client.width }
                    $color = $frame.GetPixel($sx, [int]($sampleY * $scale))
                    $actual = ($color.ToArgb() -band 0xffffff).ToString('x6')
                    $expected = $spec[$Palette][$spec.states[$State][$i]]
                    if ($actual -cne $expected) {
                        $failure = "$Palette $State $name expected $expected, got $actual."
                        break
                    }
                }
                if ($Layout -and -not (Test-FerricHomeLayout $frame $Layout)) {
                    $failure = "Home did not reach the expected $Layout layout ($($client.probes))."
                }
                if ($HomeLayout -and -not [FerricWindowCapture]::HomeTabText($frame)) {
                    $failure = 'First Home tab text missing from the reference frame.'
                }
                if ($ComputerFocus) {
                    # Still on Home. Require both edges of the dark focus ring
                    # at This PC before sending any activating click to the rail.
                    $xEdges = if ($compact) { 10, 50 } else { 13, 203 }
                    foreach ($edge in $xEdges) {
                        $found = $false
                        foreach ($dx in -1..1) {
                            $ring = $frame.GetPixel([int]($edge * $scale) + $dx, [int]($client.computerY * $scale))
                            if ($ring.G -ge 170 -and $ring.G - $ring.R -ge 70) { $found = $true }
                        }
                        if (!$found) {
                            $failure = 'This PC keyboard focus was not confirmed on Home.'
                        }
                    }
                }
                if ($failure) {
                    $previousGood = $null
                }
                elseif ($Capture -and $Save) {
                    # Only retain two consecutive, matching, fully checked Home frames.
                    $stream = [IO.MemoryStream]::new()
                    try {
                        $frame.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
                        $bytes = $stream.ToArray()
                        $digest = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
                        if ($previousGood -ceq $digest) {
                            $images[$Save] = $bytes
                            return
                        }
                        $previousGood = $digest
                        $failure = "The $State capture did not stabilize."
                    }
                    finally { $stream.Dispose() }
                }
                else { return }
            }
            finally { $frame.Dispose() }
            Start-Sleep -Milliseconds 50
        } while ($timer.ElapsedMilliseconds -lt 5000)
        throw $failure
    }

    function Assert-FerricHistory {
        param([int]$Expected, [int]$ClickX, [int]$ClickY = 72, [switch]$DrivePicker)
        Assert-FerricWindow $Child $Window
        if ($DrivePicker -and $client.opened) { throw 'Drive contents must never be captured.' }
        if ($ClickX) {
            [FerricWindowCapture]::ClickStable($Window, $Child.Id, [int]($ClickX * $scale),
                [int]($ClickY * $scale), $dpi, $client.width, $client.height)
            # Adjacent history entries can share the same enabled controls.
            Start-Sleep -Milliseconds 150
        }
        $timer = [Diagnostics.Stopwatch]::StartNew()
        do {
            $task = [FerricWindowCapture]::NavigationBits(
                $Window, $Child.Id, $dpi, $client.width, $client.height, $DrivePicker.IsPresent)
            if (!$task.Wait(10000)) { throw 'Toolbar check timed out.' }
            $bits = $task.Result
            Assert-FerricWindow $Child $Window
            if ($bits -eq $Expected) { return }
            Start-Sleep -Milliseconds 50
        } while ($timer.ElapsedMilliseconds -lt 5000)
        throw "Expected navigation flags $Expected, got $bits."
    }

    if ($Theme -eq 'system') {
        $preference = Get-ItemPropertyValue -LiteralPath 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize' -Name AppsUseLightTheme
        if ($preference -notin 0, 1) { throw 'Unexpected application theme preference.' }
        $palette = if ($preference) { 'light' } else { 'dark' }
        Assert-FerricFrame home -Palette $palette -Save system
        Write-Output "PASS. The System palette matched the Windows application preference."
        return
    }
    if ($Theme -eq 'dark') {
        Assert-FerricFrame home -Palette dark -Save dark
        if ($client.height / $scale -lt 420) {
            if ($DriveOverview) { throw 'Drive evidence requires a 420-pixel logical client.' }
            Write-Output 'Drive history requires at least 420 logical pixels of height. Shell checks only.'
            return
        }
        Assert-FerricFrame new-tab 260 22 -Palette dark
        $compact = $client.height / $scale -lt 690
        $rail = if ($compact) { 60 } else { 216 }
        $client.computerY = if ($compact) { 155 + 7.5 * $client.row } else { 539 }
        # Start on Home and wrap upward through Trash and Network without activating either.
        [FerricWindowCapture]::PressF6($Window, $Child.Id)
        foreach ($i in 1..3) { [FerricWindowCapture]::PressUp($Window, $Child.Id) }
        Assert-FerricFrame new-tab -Palette dark -ComputerFocus

        # Restrict navigation checks to aggregate flags. A separate local opt-in
        # can save the picker once, before there has been any drive activation.
        $client.restricted = $true
        Assert-FerricHistory 0
        Assert-FerricHistory 13 32 $client.computerY -DrivePicker # Back + Up + drive icon
        if ($DriveOverview) {
            if ($client.opened) { throw 'Refusing capture after drive activation.' }
            $task = [FerricWindowCapture]::ReadBitmap($Window, $Child.Id)
            if (-not $task.Wait(10000)) { throw 'Drive picker capture timed out.' }
            $frame = $task.Result
            try {
                Assert-FerricWindow $Child $Window
                $marker = $frame.GetPixel([int](($rail - 17) * $scale), [int]($client.computerY * $scale))
                if ($frame.Width -ne $client.width -or $frame.Height -ne $client.height -or
                    ($marker.ToArgb() -band 0xffffff) -ne 0x183e3c) {
                    throw 'This PC selection changed during capture.'
                }
                Assert-FerricHistory 13 -DrivePicker
                $stream = [IO.MemoryStream]::new()
                try {
                    $frame.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
                    $images['drives'] = $stream.ToArray()
                }
                finally { $stream.Dispose() }
            }
            finally { $frame.Dispose() }
        }
        Assert-FerricHistory 0 142 22                            # First tab stayed at Home
        Assert-FerricHistory 13 323 22 -DrivePicker              # Second tab retained This PC
        $client.opened = $true
        Assert-FerricHistory 5 ($rail + 39) 212                # drive root
        Assert-FerricHistory 7 68                              # Back to This PC, Forward available
        Assert-FerricHistory 5 104                             # Forward to root, history exhausted
        Assert-FerricHistory 5 140                             # Up to This PC
        Assert-FerricHistory 1 140                             # Up to Home
        Assert-FerricHistory 7 68                              # Back to This PC
        Assert-FerricHistory 1 104                             # Forward to Home
        Write-Output 'PASS. This PC drive navigation, Back, Forward and Up.'
        return
    }
    Assert-FerricFrame home -Save x64
    if ($Taskbar) {
        Assert-FerricWindow $Child $Window
        $read = [FerricTaskbar]::Read($binary, $Window, $Child.Id, (Join-Path $icons 'png'))
        if (-not $read.Wait(10000)) { throw 'Taskbar capture timed out.' }
        Assert-FerricWindow $Child $Window
        $images['taskbar'] = $read.Result
    }
    Assert-FerricFrame new-tab 260 22 -Save tabs
    Assert-FerricFrame home 142 22
    Assert-FerricFrame new-tab 323 22
    Assert-FerricFrame home 424 22
    Assert-FerricFrame hidden-nav 32 72 -Save hidden-nav
    Assert-FerricFrame home 32 72
    Assert-FerricFrame details -60 125 -Save details
    Assert-FerricFrame home -60 125
    if ($HomeLayout) {
        Assert-FerricFrame home -Layout grid
        Assert-FerricFrame home 474 124 -Layout list -Save list
        Assert-FerricFrame home 474 124 -Layout grid
        Assert-FerricFrame home 260 239 -Layout collapsed -Save collapsed
        Assert-FerricFrame home 260 239 -Layout grid
        Assert-FerricFrame home 260 498 -Layout no-recent -Save no-recent
        Assert-FerricFrame home 260 498 -Layout grid
        Write-Output 'PASS. Home list, grid and both collapsible sections.'
    }
    Assert-FerricFrame home -45 -17 -Palette dark
    Write-Output "PASS. $($client.width)x$($client.height) at $dpi DPI, native icons, independent tabs, navigation, details and theme toggle."
}

function Invoke-FerricSmoke {
    param([string]$Theme)
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $binary
    $start.WorkingDirectory = $release
    $start.UseShellExecute = $false
    if ($Theme) { $start.ArgumentList.Add("--theme=$Theme") }
    $app = [Diagnostics.Process]::Start($start)
    try {
        $timer = [Diagnostics.Stopwatch]::StartNew()
        do {
            if ($app.WaitForExit(100)) {
                throw "The application exited during startup with code $($app.ExitCode)."
            }
            $app.Refresh()
            if ($timer.ElapsedMilliseconds -gt 30000) {
                throw 'No visible Ferric Files window appeared within 30 seconds.'
            }
        } until ($app.MainWindowHandle -ne [IntPtr]::Zero -and $app.MainWindowTitle -ceq 'Ferric Files')
        $window = $app.MainWindowHandle
        if ($app.WaitForExit(1000)) { throw 'The application closed before the responsiveness check.' }
        Assert-FerricWindow $app $window
        if ($Shell) {
            Test-FerricShell $app $window $Theme
        }
        elseif ($Capture) {
            $task = [FerricWindowCapture]::Read($window, $app.Id)
            if (-not $task.Wait(10000)) { throw 'Window capture timed out.' }
            $images['x64'] = $task.Result
        }
        Assert-FerricWindow $app $window
        if (-not $app.CloseMainWindow() -or -not $app.WaitForExit(10000)) {
            throw 'The window did not close normally within 10 seconds.'
        }
        if ($app.ExitCode -ne 0) {
            throw "Abnormal shutdown with exit code $($app.ExitCode)."
        }
    }
    finally {
        try {
            if (-not $app.HasExited) {
                $app.Kill()
                if (-not $app.WaitForExit(5000)) {
                    throw 'Cleanup failed for the child process.'
                }
            }
        }
        finally { $app.Dispose() }
    }
}

function Invoke-FerricTaskbar {
    # Explorer can retain the old icon at the original path. Test a clean path
    # without modifying the user's cache. Scope the path override to this call.
    $releaseFile = $binary
    $digest = (Get-FileHash -LiteralPath $releaseFile -Algorithm SHA256).Hash
    $launch = Join-Path $target ('qa-taskbar-' + [guid]::NewGuid().ToString('N'))
    $null = New-Item -ItemType Directory -Path $launch
    $binary = Join-Path $launch 'ferric-app.exe'
    $copied = $false
    try {
        [IO.File]::Copy($releaseFile, $binary, $false)
        $copied = $true
        if ((Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash -ne $digest) {
            throw 'Taskbar executable differs from the release build.'
        }
        if (-not [FerricTaskbar]::Preflight($binary).Wait(10000)) {
            throw 'Taskbar preflight timed out.'
        }
        Invoke-FerricSmoke light
        if ((Get-FileHash -LiteralPath $releaseFile -Algorithm SHA256).Hash -ne $digest) {
            throw 'The release build changed during capture.'
        }
    }
    finally {
        # Only remove this run's verified copy and its now-empty directory.
        $dir = Get-Item -LiteralPath $launch
        if ($dir.Parent.FullName -cne $target -or $dir.Name -cnotmatch '^qa-taskbar-[0-9a-f]{32}$' -or
            ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            ($dir.Parent.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Refusing cleanup of a changed launch directory.'
        }
        if ($copied) {
            $file = Get-Item -LiteralPath $binary
            if ($file.PSIsContainer -or $file.DirectoryName -cne $dir.FullName -or
                $file.Name -cne 'ferric-app.exe' -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
                (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash -ne $digest) {
                throw 'Refusing cleanup of a changed taskbar executable.'
            }
            Remove-Item -LiteralPath $binary
        }
        [IO.Directory]::Delete($dir.FullName, $false)
    }
    Write-Output "Verified taskbar executable SHA-256 $digest."
}

$images = [ordered]@{}
if ($Shell) {
    if ($Taskbar) { Invoke-FerricTaskbar }
    else { Invoke-FerricSmoke light }
    Invoke-FerricSmoke dark
    if ($HomeLayout) { Invoke-FerricSmoke system }
}
else {
    Invoke-FerricSmoke
}
if ($Capture) {
    $folder = Join-Path $target ('smoke-' + [guid]::NewGuid().ToString('N'))
    $null = New-Item -ItemType Directory -Path $folder
    foreach ($name in $images.Keys) {
        $path = Join-Path $folder "windows-$name.png"
        $stream = [IO.File]::Open($path, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
        try { $stream.Write($images[$name], 0, $images[$name].Length) }
        finally { $stream.Dispose() }
        Write-Output "Evidence at $path"
    }
}
Write-Output 'PASS. Ferric Files opened, responded and closed normally with exit code 0.'
