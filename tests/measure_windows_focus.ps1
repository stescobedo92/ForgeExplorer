# A test-only client paint probe. The release application has no test hooks.
. (Join-Path $PSScriptRoot 'load_windows_capture.ps1')

function Compare-FerricFocus {
    param([object[]]$Samples)
    if ($Samples.Count -ne 20) { throw 'Expected 20 complete pairs.' }
    foreach ($metric in 'responsive_window_ms', 'initial_client_ms', 'focused_client_ms') {
        $base = @($Samples.baseline.$metric | Sort-Object)
        $other = @($Samples.prewarm.$metric | Sort-Object)
        if ($base.Count -ne 20 -or $other.Count -ne 20) { throw 'Missing timing data.' }
        $delta = @($Samples | ForEach-Object { $_.prewarm.$metric - $_.baseline.$metric } | Sort-Object)
        # Use the midpoint of the two central differences and unscaled median absolute deviation.
        $median = ($delta[9] + $delta[10]) / 2
        $deviations = @($delta | ForEach-Object { [Math]::Abs($_ - $median) } | Sort-Object)
        [pscustomobject]@{
            metric = $metric
            baseline_p50_ms = $base[9]
            baseline_p95_ms = $base[18]
            prewarm_p50_ms = $other[9]
            prewarm_p95_ms = $other[18]
            paired_median_delta_ms = [Math]::Round($median, 4)
            paired_mad_ms = [Math]::Round(($deviations[9] + $deviations[10]) / 2, 4)
            prewarm_faster_pairs = @($delta | Where-Object { $_ -lt 0 }).Count
        }
    }
}

function Read-FerricFocus {
    param([Diagnostics.Process]$Child, [IntPtr]$Window, [Diagnostics.Stopwatch]$Watch)
    $Child.Refresh()
    if ($Child.HasExited -or $Child.MainWindowHandle -ne $Window -or
        $Child.MainWindowTitle -cne 'Ferric Files' -or -not $Child.Responding) {
        throw 'The measured child no longer owns a responsive Ferric Files window.'
    }
    $dpi = [FerricWindowCapture]::Dpi($Window, $Child.Id)
    $task = [FerricWindowCapture]::ReadBitmap($Window, $Child.Id)
    if (-not $task.Wait(3000)) {
        throw 'Client capture timed out.'
    }
    $captured = $Watch.Elapsed.TotalMilliseconds
    $frame = $task.Result
    try {
        $scale = $dpi / 96.0
        if ($frame.Width / $scale -lt 360 -or $frame.Height / $scale -lt 240) {
            throw 'The window is too small to show the navigation pane.'
        }
        # Two vertical strips straddle the Home icon in the wide and compact rails.
        # Compare only in memory. Never persist the capture or individual pixels.
        $colors = foreach ($x in 18, 42) {
            foreach ($y in 96..224) {
                $frame.GetPixel([int]($x * $scale), [int]($y * $scale)).ToArgb()
            }
        }
        [pscustomobject]@{
            geometry = "$($frame.Width)x$($frame.Height)@$dpi"
            signature = $colors -join ','
            captured_ms = [Math]::Round($captured, 3)
        }
    }
    finally {
        $frame.Dispose()
    }
}

function Get-FerricFocusDigest([string]$Signature) {
    [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($Signature)))
}

function Measure-FerricFocus {
    param([Diagnostics.Process]$Child, [Diagnostics.Stopwatch]$Watch, [int]$Run, $Reference)
    $window = $Child.MainWindowHandle
    $responsive = [Math]::Round($Watch.Elapsed.TotalMilliseconds, 3)
    if ($Run -eq 0) {
        # Calibrate on a settled launch. Toggling back rules out a one-way startup transition.
        if ($Child.WaitForExit(1000)) { throw 'The calibration child exited early.' }
        $initial = Read-FerricFocus $Child $window $Watch
        [FerricWindowCapture]::PressF6($window, $Child.Id)
        if ($Child.WaitForExit(500)) { throw 'The calibration child exited early.' }
        $focused = Read-FerricFocus $Child $window $Watch
        [FerricWindowCapture]::PressF6($window, $Child.Id)
        if ($Child.WaitForExit(500)) { throw 'The calibration child exited early.' }
        $reset = Read-FerricFocus $Child $window $Watch
        if ($initial.geometry -ne $focused.geometry -or $initial.geometry -ne $reset.geometry -or
            $initial.signature -eq $focused.signature -or $initial.signature -ne $reset.signature) {
            throw 'F6 must produce a visible, reversible focus change on a stable client.'
        }
        return [pscustomobject]@{
            geometry = $initial.geometry
            initial = $initial.signature
            focused = $focused.signature
        }
    }

    foreach ($state in 'initial', 'focused') {
        do {
            $frame = Read-FerricFocus $Child $window $Watch
            if ($frame.geometry -ne $Reference.geometry) {
                throw "Run $Run changed geometry before the $state capture."
            }
            if ($Watch.ElapsedMilliseconds -gt 30000) {
                if ($Reference.PSObject.Properties['hashed']) { throw "Run $Run timed out on $state." }
                $observed = $frame.signature.Split(',')
                $expected = $Reference.$state.Split(',')
                $different = @(for ($i = 0; $i -lt $expected.Count; $i++) {
                    if ($expected[$i] -ne $observed[$i]) { $i }
                })
                throw "Run $Run timed out on $state with $($different.Count) mismatched pixels."
            }
            if ($Reference.PSObject.Properties['hashed']) {
                if ((Get-FerricFocusDigest $frame.signature) -ceq $Reference.$state) { break }
            }
            elseif ($frame.signature -eq $Reference.$state) { break }
            Start-Sleep -Milliseconds 5
        } while ($true)
        if ($state -eq 'initial') {
            $painted = $frame.captured_ms
            $sent = [Math]::Round($Watch.Elapsed.TotalMilliseconds, 3)
            [FerricWindowCapture]::PressF6($window, $Child.Id)
        }
    }
    [pscustomobject]@{
        run = $Run
        responsive_window_ms = $responsive
        initial_client_ms = $painted
        f6_dispatch_ms = $sent
        focused_client_ms = $frame.captured_ms
    }
}
