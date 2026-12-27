#Requires -Version 7.3
# Private local measurement only. Keep this checkout and every ancestor stable,
# with no competing file changes or interaction with the app. This uses native
# order, which Windows does not guarantee, and checks it repeatedly. Do not run
# on a shared desktop. The fresh 10,000-file fixture remains in ignored target/.
# Choose -SelfTest, -Baseline, or -CandidateSha256 <independently verified hash>.
# The latter accepts only the production build at target/release/ferric-app.exe.
# Exit 1 for invalid evidence, 2 for a complete measurement over the RSS budget.
[CmdletBinding(DefaultParameterSetName = 'Dry')]
param(
    [Parameter(ParameterSetName = 'Dry')] [switch]$SelfTest,
    [Parameter(ParameterSetName = 'Reference')] [switch]$Baseline,
    [Parameter(ParameterSetName = 'Candidate')]
    [ValidatePattern('\A[0-9a-fA-F]{64}\z')] [string]$CandidateSha256,
    [Parameter(ParameterSetName = 'Candidate')] [switch]$ExerciseRefresh
)
$ErrorActionPreference = 'Stop'
if (!$SelfTest -and !$Baseline -and !$CandidateSha256) {
    throw 'Choose -SelfTest, -Baseline or -CandidateSha256.'
}
if (!$IsWindows -or [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture -ne 'X64') {
    throw 'Windows x64 required.'
}
if (!$SelfTest -and ($env:CI -or ![Environment]::UserInteractive)) {
    throw 'Run only on a private, interactive Windows desktop.'
}
$tests = Split-Path -Parent $PSScriptRoot
$root = Split-Path -Parent $tests
$target = Join-Path $root 'target'
if ($CandidateSha256) {
    $binary = Join-Path $target 'release/ferric-app.exe'
    $digest = $CandidateSha256.ToLowerInvariant()
} else {
    $binary = Join-Path $target 'p1-win-baseline-48d17ad/ferric-app.exe'
    $digest = '4e6e7952450dd925c2ff7d23a02fac68539aa6634dcbe8162c7758c2e905bafa'
}
. (Join-Path $tests 'load_windows_capture.ps1')
$refs = @([Drawing.Bitmap].Assembly.Location,[Drawing.Point].Assembly.Location,
    [Diagnostics.Process].Assembly.Location,[Linq.Enumerable].Assembly.Location)
$refs += @(Get-ChildItem -LiteralPath $PSHOME -Filter 'System.Private.Windows.*.dll' |
    Select-Object -ExpandProperty FullName)
$refs += @('System.Runtime.InteropServices','System.Collections','System.ComponentModel.Primitives',
    'System.ComponentModel.TypeConverter','System.Diagnostics.Process','System.Linq','System.IO.FileSystem','System.Threading')
Add-Type -ReferencedAssemblies $refs -LiteralPath (Join-Path $PSScriptRoot 'WindowsMedium.cs')
Add-Type -LiteralPath (Join-Path $tests 'WindowsAllocationProfile.cs')
[WindowsAllocationProfile]::SelfTest()

function Assert-Image {
    [WindowsMedium]::CheckDisk()
    [WindowsMedium]::CheckDirectory((Split-Path -Parent $binary))
    $item = Get-Item -LiteralPath $binary
    if ($item.PSIsContainer -or $item.Length -le 0 -or ($Baseline -and $item.Length -ne 13513216) -or
        ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash -ne $digest) {
        throw 'Expected the verified P1 production image.'
    }
    $item.Length
}

# Module presence alone cannot identify the adapter used to render frames.
# Only these fixed boolean fields may be included in the aggregate.
function Get-RendererPresence($Modules) {
    $present = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($module in $Modules) { $null = $present.Add($module.ModuleName) }
    if (!$present.Contains('ferric-app.exe')) { throw 'Missing process image.' }
    $flags = [ordered]@{}
    foreach ($key in 'd3d11.dll','d3d12.dll','d3d12core.dll','dxgi.dll','dcomp.dll',
        'opengl32.dll','vulkan-1.dll','d3d10warp.dll','d3d12warp.dll',
        'igd10iumd64.dll','igd12umd64.dll','igxelpicd64.dll','igvk64.dll','igc64.dll',
        'nvwgf2umx.dll','nvldumdx.dll','nvoglv64.dll',
        'atidxx64.dll','amdxx64.dll','amdvlk64.dll','atio6axx.dll') {
        $flags[$key] = $present.Contains($key)
    }
    $flags
}

function Test-RssBudget([long]$Before, [long]$After) {
    if ($Before -le 0 -or $After -le 0) { throw 'Missing memory counter.' }
    $Before -le 80000000 -and $After -le 80000000
}

function Assert-Owner {
    $child.Refresh()
    if ($child.HasExited -or $child.MainWindowHandle -ne $window -or
        $child.MainWindowTitle -cne 'Ferric Files' -or !$child.Responding -or
        [FerricWindowCapture]::Dpi($window, $child.Id) -ne 96) {
        throw 'Invalid client.'
    }
}

function Read-View {
    Assert-Owner
    $task = [FerricWindowCapture]::ReadBitmap($window, $child.Id)
    if (!$task.Wait(3000)) { throw 'Timed out.' }
    $bitmap = $task.Result
    try {
        Assert-Owner
        [WindowsMedium]::Inspect($bitmap)
    }
    finally { $bitmap.Dispose() }
}

function Wait-View([scriptblock]$Condition) {
    $limit = [Diagnostics.Stopwatch]::StartNew()
    do {
        $seen = Read-View
        if (& $Condition $seen) { return $seen }
        Start-Sleep -Milliseconds 4
    } while ($limit.ElapsedMilliseconds -lt 5000)
    throw 'View did not settle.'
}

function Click-Client([int]$X, [int]$Y) {
    [WindowsMedium]::CheckDisk()
    Assert-Owner
    [FerricWindowCapture]::ClickStable($window, $child.Id, $X, $Y, 96, 1120, 720)
}

function Measure-Idle {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    foreach ($second in 1, 5, 15, 30) {
        if ($child.WaitForExit([int][Math]::Max(0L, $second * 1000 - $clock.ElapsedMilliseconds))) {
            throw 'Early exit.'
        }
        Assert-Owner
        $begin = $clock.ElapsedMilliseconds
        $snap = [WindowsAllocationProfile]::Capture($child, $window)
        $end = $clock.ElapsedMilliseconds
        Assert-Owner
        [ordered]@{ target_second = $second; query_start_ms = $begin; query_end_ms = $end
            before = $snap.before; after = $snap.after
            process_threads = $child.Threads.Count
            resident = [ordered]@{ private = $snap.by_source['private'].resident_bytes
                image = $snap.by_source['image'].resident_bytes
                mapped_pagefile = $snap.by_source['mapped_pagefile'].resident_bytes
                mapped_file = $snap.by_source['mapped_file'].resident_bytes } }
    }
}

function Test-Route {
    $script:stage = 'home'
    $initial = Wait-View { param($v) $v.Home }
    $homeSamples = @(Measure-Idle)
    $script:stage = 'drive-overview'
    $current = Read-View
    if (!$current.Home -or !$current.SameAddress($initial)) { throw 'Home changed during sampling.' }
    Click-Client 32 539
    $previous = Wait-View { param($v) $v.ThisPC -and !$v.SameAddress($initial) }
    Click-Client 250 211
    $script:stage = 'directory'
    foreach ($next in $route) {
        $plan = $plans[$next]
        if (!$plan.Same([WindowsMedium]::Locate($next))) { throw 'Route changed since preflight.' }
        $current = Wait-View { param($v) !$v.SameAddress($previous) -and $plan.Matches($v, 0) }
        for ($page = 1; $page -le $plan.Page; $page++) {
            $prior = $current
            Click-Client 1078 171
            $current = Wait-View {
                param($v) $v.SameAddress($prior) -and !$v.SamePage($prior) -and $plan.Matches($v, $page)
            }
        }
        Start-Sleep -Milliseconds 90
        $check = Read-View
        if (!$check.SameAddress($current) -or !$check.SamePage($current) -or
            !$plan.Matches($check, $plan.Page) -or !$plan.Same([WindowsMedium]::Locate($next))) {
            throw 'The route changed before activation.'
        }
        $previous = $current
        $click = [Diagnostics.Stopwatch]::StartNew()
        Click-Client 250 $plan.Y
    }
    $script:stage = 'first-visible-page'
    $populated = Wait-View { param($v) $v.Listed -and !$v.SameAddress($previous) -and !$v.Focused }
    $elapsed = [Math]::Round($click.Elapsed.TotalMilliseconds, 3)
    $script:stage = 'settled-folder'
    $sample = @(Measure-Idle)
    $ready = Read-View
    if (!$ready.SameAddress($populated) -or !$ready.Listed -or $ready.Focused -or !$ready.CountReady) {
        throw 'Expected a complete medium listing.'
    }
    $script:stage = 'reversible-focus'
    $observations = foreach ($i in 0..21) {
        $expected = ($i % 2) -eq 0
        Assert-Owner
        $watch = [Diagnostics.Stopwatch]::StartNew()
        [FerricWindowCapture]::PressF6($window, $child.Id)
        $null = Wait-View {
            param($v) $v.Listed -and $v.Focused -eq $expected -and
                $v.SameAddress($ready) -and $v.SamePage($ready)
        }
        $bound = [Math]::Round($watch.Elapsed.TotalMilliseconds, 3)
        if ($i -eq 0) { $resume = $bound }
        elseif ($i -eq 1) { $reset = $bound }
        else { $bound }
    }
    if ($ExerciseRefresh) {
        # All extra input follows the RSS and latency interval. This target
        # is a freshly verified synthetic data file. It must remain inert.
        $script:stage = 'select-file'
        Click-Client 250 211
        $null = Wait-View {
            param($v) $v.Listed -and $v.CountReady -and $v.FirstSelected -and $v.SameAddress($ready)
        }
        $script:stage = 'refresh-burst'
        foreach ($i in 1..8) { [FerricWindowCapture]::RefreshListing($window, $child.Id) }
        $null = Wait-View {
            param($v) $v.Listed -and $v.CountReady -and !$v.FirstSelected -and $v.SameAddress($ready)
        }
        $script:stage = 'refresh-back'
        [FerricWindowCapture]::RefreshListing($window, $child.Id)
        Click-Client 68 72
        $null = Wait-View {
            param($v) $v.SameAddress($previous) -and $plan.Matches($v, $plan.Page)
        }
        $script:stage = 'forward'
        Click-Client 104 72
        $null = Wait-View {
            param($v) $v.Listed -and $v.CountReady -and !$v.FirstSelected -and $v.SameAddress($ready)
        }
    }
    $script:stage = 'module-presence'
    Assert-Owner
    $flags = Get-RendererPresence $child.Modules
    Assert-Owner
    [ordered]@{
        sha256 = $digest; executable_bytes = $imageBytes; backend_request = 'default'
        renderer_modules_loaded = $flags
        file_selection_refresh_and_history = [bool]$ExerciseRefresh
        width = 1120; height = 720; dpi = 96; tabs = 1; fixture_files = 10000
        home = $homeSamples; first_observed_page_ms = $elapsed; listing = $sample
        first_post_idle_focus_ms = $resume; first_reset_ms = $reset
        focus_toggle_ms = @($observations); rss_limit_bytes = 80000000
        rss_at_30s_within_limit = Test-RssBudget $sample[-1].before.working_set_bytes $sample[-1].after.working_set_bytes
    }
}

$stage = 'preflight'
$child = $null
try {
    if ($SelfTest) {
        [WindowsMedium]::SelfTest()
        $fake = 'ferric-app.exe','D3D11.DLL','igD10Iumd64.dll','not-allowed.dll' |
            ForEach-Object { [pscustomobject]@{ ModuleName = $_ } }
        $flags = Get-RendererPresence $fake
        if (!$flags['d3d11.dll'] -or !$flags['igd10iumd64.dll'] -or $flags['d3d12.dll'] -or
            $flags.Contains('not-allowed.dll') -or $flags.Contains('ferric-app.exe') -or
            !(Test-RssBudget 80000000 80000000) -or (Test-RssBudget 79999999 80000001) -or
            (Test-RssBudget 80000001 79999999)) { throw 'Aggregate control failed.' }
        Write-Output 'PASS. Synthetic route, frame, module and memory controls. No GUI launched.'
        return
    }
    $imageBytes = Assert-Image
    $stage = 'fixture'
    $fresh = Join-Path $target ('00-ferric-10k-' + [guid]::NewGuid().ToString('N'))
    $fixture = Join-Path $fresh 'Ferric 10k'
    foreach ($p in $fresh,$fixture) {
        $null = New-Item -ItemType Directory -Path $p
        [WindowsMedium]::CheckDirectory($p)
    }
    [WindowsMedium]::Fixture($fixture, $true)
    [WindowsMedium]::Fixture($fixture, $false)
    $route = [Collections.Generic.Stack[string]]::new()
    for ($d = [IO.DirectoryInfo]::new($fixture); $null -ne $d.Parent; $d = $d.Parent) {
        $route.Push($d.FullName)
    }
    $plans = @{}
    foreach ($next in $route) { $plans[$next] = [WindowsMedium]::Locate($next) }
    $stage = 'launch'
    if ((Assert-Image) -ne $imageBytes) { throw 'Image changed before launch.' }
    $start = [Diagnostics.ProcessStartInfo]::new($binary)
    $start.UseShellExecute = $false
    $start.WorkingDirectory = Split-Path -Parent $binary
    foreach ($key in 'WGPU_BACKEND','WARP_USE_DIRECT_COMPOSITION','FERRIC_PROBE_REPORT','FERRIC_PROBE_REJECT_PRIMARY') {
        $null = $start.Environment.Remove($key)
    }
    $child = [WindowsMedium]::Start($start)
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        if ($child.WaitForExit(10) -or $timer.ElapsedMilliseconds -gt 30000) { throw 'Launch failed.' }
        $child.Refresh()
        $window = $child.MainWindowHandle
    } until ($window -ne [IntPtr]::Zero -and $child.MainWindowTitle -ceq 'Ferric Files' -and $child.Responding)
    $report = Test-Route
    $stage = 'close'
    Assert-Owner
    if ($ExerciseRefresh) { [FerricWindowCapture]::RefreshListing($window, $child.Id) }
    if (!$child.CloseMainWindow() -or !$child.WaitForExit(10000) -or $child.ExitCode -ne 0) {
        throw 'Abnormal shutdown.'
    }
    $stage = 'verification'
    if ((Assert-Image) -ne $imageBytes) { throw 'Image changed during test.' }
    [WindowsMedium]::Fixture($fixture, $false)
    $report.exit_code = $child.ExitCode
    $report | ConvertTo-Json -Depth 6
}
catch {
    # Do not emit exception strings, filenames, personal paths, PIDs or partial reports.
    throw "Incomplete medium-folder test ($stage, $($_.Exception.GetBaseException().GetType().Name))."
}
finally {
    if ($null -ne $child) {
        try {
            if (!$child.HasExited) {
                $child.Kill()
                if (!$child.WaitForExit(5000)) { throw 'Child did not exit.' }
            }
        }
        finally { $child.Dispose() }
    }
}
if (!$report.rss_at_30s_within_limit) { exit 2 }
exit 0
