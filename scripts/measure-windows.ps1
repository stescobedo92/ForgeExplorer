#Requires -Version 7
# One warm-up and 20 launches of the trusted local Windows build.
# Observe the window separately from any later first-frame or input marker.
param([switch]$Residency, [switch]$BackendProfile)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) {
    throw 'Run this probe on an interactive Windows desktop.'
}
if ($Residency -and $BackendProfile) {
    throw 'Choose a single probe.'
}

$release = Join-Path (Split-Path -Parent $PSScriptRoot) 'target/release'
$binary = Get-Item -LiteralPath (Join-Path $release 'ferric-app.exe')
if ($binary.PSIsContainer -or ($binary.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
    $binary.Length -eq 0) {
    throw 'Expected a nonempty regular release executable.'
}

function Measure-FerricResidency {
    param([Diagnostics.Process]$Child, [int[]]$Seconds = @(1, 5, 15, 30))
    $clock = [Diagnostics.Stopwatch]::StartNew()
    foreach ($second in $Seconds) {
        $remaining = [Math]::Max(0L, $second * 1000 - $clock.ElapsedMilliseconds)
        if ($Child.WaitForExit([int]$remaining)) {
            throw 'The child exited before the residency sample.'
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
    param([int]$Run, [string]$Backend = 'default')
    $start = [Diagnostics.ProcessStartInfo]::new($binary.FullName)
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $release
    if ($BackendProfile) {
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
        $watch.Stop()
        if ($BackendProfile) {
            $counters = Measure-FerricResidency -Child $child -Seconds 3
            $child.Refresh()
            $modules = $child.Modules
            $graphics = foreach ($module in $modules) {
                if ($module.ModuleName -match '^(?:vulkan-1|d3d\d+(?:core|sdklayers)?|d3dcompiler_\d+|dcomp|dxgi|opengl32|libegl|libglesv2|igd\w+|igvk\w+|igc\w*|igxelpicd\w*)\.dll$') {
                    [pscustomobject]@{
                        name = $module.ModuleName.ToLowerInvariant()
                        mapped_bytes = $module.ModuleMemorySize
                    }
                }
            }
            $observations = [pscustomobject]@{
                backend = $Backend
                responsive_window_ms = [Math]::Round($watch.Elapsed.TotalMilliseconds, 3)
                counters = $counters
                loaded_module_count = $modules.Count
                graphics_images = @($graphics | Sort-Object name)
            }
        }
        elseif ($Residency) {
            $observations = @(Measure-FerricResidency -Child $child)
        }
        else {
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

$digest = (Get-FileHash -LiteralPath $binary.FullName -Algorithm SHA256).Hash
if ($BackendProfile) {
    $samples = @(foreach ($name in 'default', 'dx12', 'vulkan', 'gl', 'dx12-dxgi') {
        Measure-FerricWindow -Run 1 -Backend $name
    })
}
elseif ($Residency) {
    $samples = @(Measure-FerricWindow -Run 1)
}
else {
    $null = Measure-FerricWindow -Run 0
    $samples = @(foreach ($run in 1..20) { Measure-FerricWindow -Run $run })
}
if ($digest -ne (Get-FileHash -LiteralPath $binary.FullName -Algorithm SHA256).Hash) {
    throw 'The executable changed during measurement.'
}
if ($Residency -or $BackendProfile) {
    [ordered]@{sha256 = $digest.ToLowerInvariant(); samples = $samples} | ConvertTo-Json -Depth 6
    return
}
# Nearest ranks for 20 observations are 10 and 19 (zero-based indices 9, 18).
$times = @($samples.responsive_window_ms | Sort-Object)
$memory = @($samples.working_set_bytes | Sort-Object)
[ordered]@{
    sha256 = $digest.ToLowerInvariant()
    warm_window_p50_ms = $times[9]
    warm_window_p95_ms = $times[18]
    working_set_p50_bytes = $memory[9]
    working_set_p95_bytes = $memory[18]
    samples = $samples
} | ConvertTo-Json -Depth 3
