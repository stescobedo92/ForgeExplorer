#Requires -Version 7.3
# Requires native_recovery.py in a trusted checkout on the reference Intel PC.
# No injected code is present in the application or in either reviewed vendor tree.
$ErrorActionPreference = 'Stop'
if (!$IsWindows -or $env:CI -or ![Environment]::UserInteractive) { throw 'Private Windows desktop only.' }
$tests = Split-Path -Parent $PSScriptRoot
. (Join-Path $tests 'measure_windows_focus.ps1')
$target = Join-Path (Split-Path $tests -Parent) 'target'
$probe = Join-Path $target 'native-transport'
$debug = Join-Path $probe 'debug'
$binary = Join-Path $debug 'ferric-app.exe'
$manifest = Join-Path $probe 'probe.json'
foreach ($item in $target, $probe, $debug, $binary, $manifest) {
    $file = Get-Item -LiteralPath $item
    if (($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        $file.PSIsContainer -ne ($item -in $target,$probe,$debug)) { throw 'Untrusted recovery input.' }
}
$raw = Get-Content -LiteralPath $manifest -Raw | ConvertFrom-Json -AsHashtable
function Assert-Digest([object]$Value) {
    if ($Value -isnot [string] -or $Value -cnotmatch '\A[a-f0-9]{64}\z') {
        throw 'Expected a SHA-256 hash.'
    }
    $Value
}
$modified = [ordered]@{}
foreach ($path in 'crates/ferric-platform/src/windows/d3d11.rs','vendor/warpui/src/rendering/wgpu/resources.rs') {
    $modified[$path] = Assert-Digest $raw.modified[$path]
}
$info = [ordered]@{ debug_sha256 = Assert-Digest $raw.debug_sha256
    lock = Assert-Digest $raw.lock
    modified = $modified }
if ((Get-FileHash -LiteralPath (Join-Path (Split-Path $tests -Parent) 'Cargo.lock')).Hash -ne $info.lock) {
    throw 'Dependency lock changed.'
}
function Assert-Probe {
    if ((Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash -ne $info.debug_sha256) {
        throw 'Recovery binary changed.'
    }
}

function Test-Restore($child, $timer, $reference, $maximized) {
    $window = $child.MainWindowHandle
    [FerricWindowCapture]::SetMaximized($window, $child.Id, $maximized)
    $limit = [Diagnostics.Stopwatch]::StartNew()
    do {
        if ($child.WaitForExit(80) -or $limit.ElapsedMilliseconds -gt 8000) {
            throw 'Resize did not settle.'
        }
        $current = Read-FerricFocus $child $window $timer
    } until (($maximized -and $current.geometry -ne $reference.geometry) -or
        (!$maximized -and $current.geometry -eq $reference.geometry -and $current.signature -ceq $reference.initial))
}

function Test-Recovery([string]$case) {
    Assert-Probe
    $start = [Diagnostics.ProcessStartInfo]::new($binary)
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $debug
    $start.RedirectStandardError = $true
    $start.RedirectStandardOutput = $true
    foreach ($name in 'WGPU_BACKEND','WARP_USE_DIRECT_COMPOSITION','FERRIC_LAB_FAILURE') {
        $null = $start.Environment.Remove($name)
    }
    if ($case -eq 'mask') { $start.Environment['WGPU_BACKEND'] = 'gl' }
    elseif ($case -ne 'control') { $start.Environment['FERRIC_LAB_FAILURE'] = $case }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $child = [Diagnostics.Process]::Start($start)
    try {
        $err = $child.StandardError.ReadToEndAsync()
        $out = $child.StandardOutput.ReadToEndAsync()
        do {
            if ($child.WaitForExit(10) -or $timer.ElapsedMilliseconds -gt 15000) { throw "Launch failed ($case)." }
            $child.Refresh()
        } until ($child.MainWindowHandle -ne [IntPtr]::Zero -and
            $child.MainWindowTitle -ceq 'Ferric Files' -and $child.Responding)
        $initial = Measure-FerricFocus $child $timer 0
        if ($case -in 'control','resize') {
            Test-Restore $child $timer $initial $true
            Test-Restore $child $timer $initial $false
        }
        if ($case -eq 'control' -and $child.WaitForExit(6200)) { throw 'Idle exit.' }
        $restored = Measure-FerricFocus $child $timer 0
        if ($restored.geometry -ne $initial.geometry) { throw 'Geometry changed.' }
        if (!$child.CloseMainWindow() -or !$child.WaitForExit(10000) -or $child.ExitCode -ne 0) {
            throw "Abnormal close ($case)."
        }
        if (!$err.Wait(2000) -or !$out.Wait(2000) -or $out.Result.Length) { throw 'Unexpected output.' }
        $lines = @($err.Result.Trim() -split '\r?\n')
        $presented = @($lines | Where-Object { $_ -ceq 'presented Dx11 IntegratedGpu' }).Count
        $marker = @(if ($case -eq 'control') { @() }
            elseif ($case -eq 'mask') { @('selected Gl IntegratedGpu') }
            else { @("rejected $case", 'selected Gl IntegratedGpu') })
        $expected = @(@('presented Dx11 IntegratedGpu') * $presented) + @($marker)
        if (($lines -join '|') -cne ($expected -join '|') -or
            (($case -in 'control','after','resize') -ne ($presented -gt 0))) {
            throw "Unexpected transport sequence ($case, $presented successful native frames)."
        }
        Assert-Probe
        [ordered]@{ case = $case; dx11_present_count = $presented; outcome = @($marker)
                    geometry = $restored.geometry; reversible_f6_cycles = 2; exit_code = $child.ExitCode }
    }
    finally {
        if (!$child.HasExited) { $child.Kill(); $null = $child.WaitForExit(5000) }
        $child.Dispose()
    }
}

$trials = foreach ($case in 'control','device','target','composition','first','after','resize','mask') {
    Test-Recovery $case
}
[ordered]@{ probe = $info; trials = @($trials) } | ConvertTo-Json -Depth 5
