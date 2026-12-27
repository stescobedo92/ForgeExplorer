#Requires -Version 7
# The default and interactive probes each use one warm-up and 20 new processes.
param(
    [switch]$Residency,
    [switch]$BackendProfile,
    [switch]$ImageProfile,
    [switch]$Interactive,
    [switch]$PrewarmComparison,
    [switch]$CalibrateSession,
    [ValidatePattern('\A[0-9A-Fa-f]{64}:[0-9A-Fa-f]{64}:[0-9A-Fa-f]{64}\z')]
    [string]$SessionReference
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) {
    throw 'Run this probe on an interactive Windows desktop.'
}
$sessionProbe = $CalibrateSession -or [bool]$SessionReference
if ($sessionProbe -and ($env:CI -or ![Environment]::UserInteractive -or
    (Test-Path Env:WGPU_BACKEND) -or (Test-Path Env:WARP_USE_DIRECT_COMPOSITION))) {
    throw 'Session measurements require a local interactive desktop with the default backend.'
}
$modes = $Residency, $BackendProfile, $ImageProfile, $Interactive, $PrewarmComparison, $CalibrateSession, [bool]$SessionReference
if (@($modes | Where-Object { [bool]$_ }).Count -gt 1) {
    throw 'Choose a single probe.'
}

$root = Split-Path -Parent $PSScriptRoot
$target = Join-Path $root 'target'
function Get-FerricRelease {
    param([switch]$Prewarm)
    $directories = @($target)
    if ($Prewarm) { $directories += Join-Path $target 'prewarm' }
    $release = Join-Path $directories[-1] 'release'
    foreach ($directory in ($directories + $release)) {
        if ((Get-Item -LiteralPath $directory).Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw 'Measurement requires a local build directory without links.'
        }
    }
    $file = Get-Item -LiteralPath (Join-Path $release 'ferric-app.exe')
    if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        $file.Length -eq 0) {
        throw 'Expected a nonempty regular release executable.'
    }
    $file
}
if ($ImageProfile) {
    Add-Type -LiteralPath (Join-Path $root 'tests/WindowsImageResidency.cs')
}
if ($Interactive -or $PrewarmComparison -or $sessionProbe) {
    . (Join-Path $root 'tests/measure_windows_focus.ps1')
}
$binary = Get-FerricRelease

function Measure-FerricResidency {
    param(
        [Diagnostics.Process]$Child,
        [int[]]$Seconds = @(1, 5, 15, 30),
        [int]$Run = 1,
        [string]$Backend = 'default'
    )
    $clock = [Diagnostics.Stopwatch]::StartNew()
    foreach ($second in $Seconds) {
        $remaining = [Math]::Max(0L, $second * 1000 - $clock.ElapsedMilliseconds)
        if ($Child.WaitForExit([int]$remaining)) {
            throw "Run $Run ($Backend) exited with code $($Child.ExitCode) before the $second s sample."
        }
        $started = $clock.ElapsedMilliseconds
        $row = Get-CimInstance -ClassName Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($Child.Id)" -OperationTimeoutSec 5
        $ended = $clock.ElapsedMilliseconds
        $Child.Refresh()
        if ($Child.HasExited -or -not $Child.Responding -or @($row).Count -ne 1 -or
            $row.IDProcess -ne $Child.Id -or $row.WorkingSetPrivate -le 0 -or
            $row.WorkingSetPrivate -gt $row.WorkingSet -or
            $row.WorkingSetPeak -lt $row.WorkingSet -or $row.PrivateBytes -le 0) {
            throw 'Missing or inconsistent process counters.'
        }
        [pscustomobject]@{
            target_second = $second
            query_start_ms = $started
            query_end_ms = $ended
            working_set_bytes = $row.WorkingSet
            private_resident_bytes = $row.WorkingSetPrivate
            nonprivate_resident_bytes = $row.WorkingSet - $row.WorkingSetPrivate
            peak_working_set_bytes = $row.WorkingSetPeak
            private_commit_bytes = $row.PrivateBytes
        }
    }
}

function Measure-FerricWindow {
    param([int]$Run, [string]$Backend = 'default', $Reference, [switch]$Prewarm)
    $file = if ($Prewarm) { $candidate } else { $binary }
    $start = [Diagnostics.ProcessStartInfo]::new($file.FullName)
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $file.DirectoryName
    if ($BackendProfile -or $ImageProfile) {
        $null = $start.Environment.Remove('WGPU_BACKEND')
        $null = $start.Environment.Remove('WARP_USE_DIRECT_COMPOSITION')
        if ($Backend -eq 'dx12-dxgi') {
            $start.Environment['WGPU_BACKEND'] = 'dx12'
            $start.Environment['WARP_USE_DIRECT_COMPOSITION'] = '0'
        }
        elseif ($Backend -ne 'default') {
            $start.Environment['WGPU_BACKEND'] = $Backend
        }
    }
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $child = [Diagnostics.Process]::Start($start)
    try {
        do {
            if ($child.HasExited -or $watch.ElapsedMilliseconds -gt 30000) {
                throw "Run $Run failed to present a responsive window in 30 seconds."
            }
            $child.Refresh()
            if ($child.MainWindowHandle -ne [IntPtr]::Zero -and
                $child.MainWindowTitle -ceq 'Ferric Files' -and $child.Responding) {
                break
            }
            Start-Sleep -Milliseconds 5
        } while ($true)
        if ($Interactive -or $PrewarmComparison -or $sessionProbe) {
            $observations = Measure-FerricFocus $child $watch $Run $Reference
        }
        elseif ($BackendProfile -or $ImageProfile) {
            $watch.Stop()
            $counters = Measure-FerricResidency -Child $child -Seconds 3 -Run $Run -Backend $Backend
            $child.Refresh()
            $modules = $child.Modules
            $images = 0L
            $executable = 0L
            $drivers = 0L
            $graphics = foreach ($module in $modules) {
                if ($ImageProfile) {
                    $resident = [FerricImageResidency]::ResidentBytes($child, $module)
                    $images += $resident
                    if ($module.ModuleName -eq 'ferric-app.exe') {
                        $executable = $resident
                    }
                }
                if ($module.ModuleName -match '^(?:vulkan-1|d3d\d+(?:core|sdklayers)?|d3dcompiler_\d+|dcomp|dxgi|opengl32|libegl|libglesv2|igd\w+|igvk\w+|igc\w*|igxelpicd\w*)\.dll$') {
                    $image = [ordered]@{
                        name = $module.ModuleName.ToLowerInvariant()
                        mapped_bytes = $module.ModuleMemorySize
                    }
                    if ($ImageProfile) {
                        $image.resident_bytes = $resident
                        $drivers += $resident
                    }
                    [pscustomobject]$image
                }
            }
            $profile = [ordered]@{
                backend = $Backend
                responsive_window_ms = [Math]::Round($watch.Elapsed.TotalMilliseconds, 3)
                counters = $counters
                loaded_module_count = $modules.Count
                graphics_images = @($graphics | Sort-Object name)
            }
            if ($ImageProfile) {
                $child.Refresh()
                if ($child.HasExited -or $executable -le 0 -or $images -lt $drivers + $executable) {
                    throw 'Failed to sample loaded images.'
                }
                $profile.run = $Run
                $profile.images_resident_bytes = $images
                $profile.graphics_resident_bytes = $drivers
                $profile.executable_resident_bytes = $executable
            }
            $observations = [pscustomobject]$profile
        }
        elseif ($Residency) {
            $observations = @(Measure-FerricResidency -Child $child)
        }
        else {
            $watch.Stop()
            if ($child.WaitForExit(1000)) {
                throw "Run $Run closed before the working set sample."
            }
            $child.Refresh()
            if ($child.MainWindowHandle -eq [IntPtr]::Zero -or
                $child.MainWindowTitle -cne 'Ferric Files' -or -not $child.Responding) {
                throw "Run $Run lost its responsive window before sampling."
            }
            $observations = [pscustomobject]@{
                run = $Run
                responsive_window_ms = [Math]::Round($watch.Elapsed.TotalMilliseconds, 3)
                working_set_bytes = $child.WorkingSet64
            }
        }
        if (-not $child.CloseMainWindow() -or -not $child.WaitForExit(10000) -or $child.ExitCode -ne 0) {
            throw "Run $Run did not exit cleanly."
        }
        $observations
    }
    finally {
        try {
            if (-not $child.HasExited) {
                $child.Kill()
                if (-not $child.WaitForExit(5000)) {
                    throw "Run $Run failed to stop the child process."
                }
            }
        }
        finally {
            $child.Dispose()
        }
    }
}

# Only use a trusted build in an exclusive checkout. A pre-launch file hash
# would read all executable pages into cache. Check the identity after close.
if ($SessionReference) {
    $expected, $initialDigest, $focused = $SessionReference.ToUpperInvariant().Split(':')
    if ($initialDigest -ceq $focused) { throw 'Need two distinct states.' }
    $reference = [pscustomobject]@{
        geometry = '1120x720@96'; initial = $initialDigest; focused = $focused; hashed = $true
    }
    $sample = Measure-FerricWindow -Run 1 -Reference $reference
    if ($expected -cne (Get-FileHash -LiteralPath $binary.FullName -Algorithm SHA256).Hash) {
        throw 'The executable does not match the calibrated build.'
    }
    [ordered]@{ sha256 = $expected.ToLowerInvariant(); client_geometry_px_at_dpi = $reference.geometry
        cache_state = 'unverified'; sample = $sample } | ConvertTo-Json -Depth 4
    return
}

$digest = (Get-FileHash -LiteralPath $binary.FullName -Algorithm SHA256).Hash
if ($CalibrateSession) {
    $reference = Measure-FerricWindow -Run 0
    if ($reference.geometry -cne '1120x720@96' -or
        $digest -cne (Get-FileHash -LiteralPath $binary.FullName -Algorithm SHA256).Hash) {
        throw 'Expected an unchanged build at 1120x720 and 96 DPI.'
    }
    $digest, (Get-FerricFocusDigest $reference.initial), (Get-FerricFocusDigest $reference.focused) -join ':'
    return
}
if ($PrewarmComparison) {
    $candidate = Get-FerricRelease -Prewarm
    $candidateDigest = (Get-FileHash -LiteralPath $candidate.FullName -Algorithm SHA256).Hash
    if ($candidateDigest -eq $digest) {
        throw 'A comparison requires two different builds.'
    }
    $reference = Measure-FerricWindow -Run 0
    $other = Measure-FerricWindow -Run 0 -Prewarm
    if ($reference.geometry -ne $other.geometry -or $reference.initial -ne $other.initial -or
        $reference.focused -ne $other.focused) {
        throw 'The two builds must paint the same reference states.'
    }
    # Alternate AB and BA to give each build ten first and ten second positions.
    $samples = @(foreach ($run in 1..20) {
        $first = $run % 2 -eq 1
        $trial = [ordered]@{ pair = $run; baseline_first = $first }
        $order = if ($first) { 'baseline', 'prewarm' } else { 'prewarm', 'baseline' }
        foreach ($name in $order) {
            $trial[$name] = Measure-FerricWindow -Run $run -Reference $reference -Prewarm:($name -eq 'prewarm')
        }
        [pscustomobject]$trial
    })
    if ($candidateDigest -ne (Get-FileHash -LiteralPath $candidate.FullName -Algorithm SHA256).Hash) {
        throw 'The comparison build changed during measurement.'
    }
}
elseif ($BackendProfile) {
    $samples = @(foreach ($name in 'default', 'dx12', 'vulkan', 'gl', 'dx12-dxgi') {
        Measure-FerricWindow -Run 1 -Backend $name
    })
}
elseif ($ImageProfile) {
    # Each mask occurs first, second and third twice across all six orders.
    $run = 0
    $samples = @(foreach ($order in '012','120','201','210','102','021') {
        foreach ($index in $order.ToCharArray()) {
            $name = @('default', 'dx12,gl', 'gl')[[int][string]$index]
            Measure-FerricWindow -Run (++$run) -Backend $name
        }
    })
}
elseif ($Residency) {
    $samples = @(Measure-FerricWindow -Run 1)
}
elseif ($Interactive) {
    $reference = Measure-FerricWindow -Run 0
    $samples = @(foreach ($run in 1..20) { Measure-FerricWindow -Run $run -Reference $reference })
}
else {
    $null = Measure-FerricWindow -Run 0
    $samples = @(foreach ($run in 1..20) { Measure-FerricWindow -Run $run })
}
if ($digest -ne (Get-FileHash -LiteralPath $binary.FullName -Algorithm SHA256).Hash) {
    throw 'The executable changed during measurement.'
}
if ($PrewarmComparison) {
    [ordered]@{
        baseline_sha256 = $digest.ToLowerInvariant()
        prewarm_sha256 = $candidateDigest.ToLowerInvariant()
        client_geometry_px_at_dpi = $reference.geometry
        comparison = @(Compare-FerricFocus $samples)
        samples = $samples
    } | ConvertTo-Json -Depth 5
    return
}
if ($Residency -or $BackendProfile -or $ImageProfile) {
    [ordered]@{sha256 = $digest.ToLowerInvariant(); samples = $samples} | ConvertTo-Json -Depth 6
    return
}
# Nearest ranks for 20 observations are 10 and 19 (zero-based indices 9, 18).
$times = @($samples.responsive_window_ms | Sort-Object)
if ($Interactive) {
    $painted = @($samples.initial_client_ms | Sort-Object)
    $focused = @($samples.focused_client_ms | Sort-Object)
    [ordered]@{
        sha256 = $digest.ToLowerInvariant()
        client_geometry_px_at_dpi = $reference.geometry
        warm_window_p50_ms = $times[9]
        warm_window_p95_ms = $times[18]
        warm_initial_client_p50_ms = $painted[9]
        warm_initial_client_p95_ms = $painted[18]
        warm_focused_client_p50_ms = $focused[9]
        warm_focused_client_p95_ms = $focused[18]
        samples = $samples
    } | ConvertTo-Json -Depth 3
    return
}
$memory = @($samples.working_set_bytes | Sort-Object)
[ordered]@{
    sha256 = $digest.ToLowerInvariant()
    warm_window_p50_ms = $times[9]
    warm_window_p95_ms = $times[18]
    working_set_p50_bytes = $memory[9]
    working_set_p95_bytes = $memory[18]
    samples = $samples
} | ConvertTo-Json -Depth 3
