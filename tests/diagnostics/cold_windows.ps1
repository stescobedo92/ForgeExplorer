#Requires -Version 7.3
# One child after a separately calibrated full boot. No trace, display capture or cache control.
[CmdletBinding(DefaultParameterSetName='None')]
param(
    [Parameter(ParameterSetName='Status', Mandatory)][switch]$Status,
    [Parameter(ParameterSetName='Preflight', Mandatory)][switch]$Preflight,
    [Parameter(ParameterSetName='Calibrate', Mandatory)][switch]$Calibrate,
    [Parameter(ParameterSetName='Observe', Mandatory)][switch]$Observe,
    [Parameter(ParameterSetName='Feasibility', Mandatory)][switch]$Feasibility,
    [ValidatePattern('\A[0-9a-fA-F]{64}\z')]
    [string]$ExpectedSha256 = '1758adc65bbab1e3171d0eaef62409939141ac810565214e623b9bdc8586c08e'
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$expected = $ExpectedSha256.ToLowerInvariant()

function Get-BootDigest {
    # Only the first field of the latest Kernel-Boot 27 (BootType) is relevant.
    $event = Get-WinEvent -FilterHashtable @{
        LogName='System'; ProviderName='Microsoft-Windows-Kernel-Boot'; Id=27
    } -MaxEvents 1
    try {
        $kind = $event.Properties[0].Value
        $age = ([DateTime]::UtcNow - $event.TimeCreated.ToUniversalTime()).TotalMilliseconds
        if ($event.Version -notin 0,1 -or $kind -isnot [uint32] -or $kind -ne 0 -or
            $event.RecordId -le 0 -or $age -lt 0 -or
            [Math]::Abs($age - [Environment]::TickCount64) -gt 120000) {
            throw 'No current full-boot record.'
        }
        # Status must not load the desktop capture helper or touch the executable.
        $key = "boot27/$($event.RecordId)/$($event.TimeCreated.ToUniversalTime().Ticks)"
        [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($key)))
    }
    finally { $event.Dispose() }
}

function Assert-LocalItem([string]$Path, [bool]$Directory) {
    $item = Get-Item -LiteralPath $Path -Force
    if ($item.PSIsContainer -ne $Directory -or $item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Expected a regular checkout item.'
    }
}

function Write-Exclusive([string]$Path, $Record) {
    $bytes = [Text.Encoding]::UTF8.GetBytes(($Record | ConvertTo-Json -Compress -Depth 4))
    $file = [IO.File]::Open($Path, 'CreateNew', 'Write', 'None')
    try { $file.Write($bytes); $file.Flush($true) }
    finally { $file.Dispose() }
}

function Measure-One([string]$Token) {
    if ($Token -cnotmatch '\A[A-F0-9]{64}:[A-F0-9]{64}:[A-F0-9]{64}\z') { throw 'Invalid token.' }
    $image, $initial, $focused = $Token.Split(':')
    if ($image -ne $expected -or $initial -ceq $focused) { throw 'Unexpected calibration.' }
    $reference = [pscustomobject]@{
        geometry = '1120x720@96'; initial = $initial; focused = $focused; hashed = $true
    }
    $start = [Diagnostics.ProcessStartInfo]::new($binary)
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $release
    $clock = [Diagnostics.Stopwatch]::new()
    # Bound the stopwatch origin with the same QPC clock for an external observer.
    $before = [Diagnostics.Stopwatch]::GetTimestamp()
    $clock.Start()
    $after = [Diagnostics.Stopwatch]::GetTimestamp()
    $child = [Diagnostics.Process]::Start($start)
    try {
        do {
            if ($child.HasExited -or $clock.ElapsedMilliseconds -gt 30000) { throw 'No responsive window.' }
            $child.Refresh()
            if ($child.MainWindowHandle -ne [IntPtr]::Zero -and
                $child.MainWindowTitle -ceq 'Ferric Files' -and $child.Responding) { break }
            Start-Sleep -Milliseconds 5
        } while ($true)
        $sample = Measure-FerricFocus $child $clock 1 $reference
        # Keep the acknowledged frame around for the independent observer.
        if ($child.WaitForExit(500)) { throw 'Premature exit.' }
        $child.Refresh()
        $close = [Diagnostics.Stopwatch]::GetTimestamp()
        if ($child.MainWindowTitle -cne 'Ferric Files' -or -not $child.Responding -or
            -not $child.CloseMainWindow() -or -not $child.WaitForExit(10000) -or $child.ExitCode -ne 0) {
            throw 'Clean shutdown required.'
        }
        [ordered]@{
            child_pid = $child.Id; qpc_hz = [Diagnostics.Stopwatch]::Frequency
            start_before = $before; start_after = $after; close_before = $close; sample = $sample
        }
    }
    finally {
        try {
            if (-not $child.HasExited) {
                $child.Kill()
                if (-not $child.WaitForExit(5000)) { throw 'Child cleanup failed.' }
            }
        }
        finally { $child.Dispose() }
    }
}

$stage = 'preflight'
try {
    if ((-not $Status -and -not $Preflight -and -not $Calibrate -and -not $Observe -and -not $Feasibility) -or
        -not $IsWindows -or
        -not [Environment]::Is64BitProcess -or -not [Environment]::UserInteractive -or
        -not [Diagnostics.Stopwatch]::IsHighResolution -or (Test-Path Env:CI) -or
        (Test-Path Env:WGPU_BACKEND) -or (Test-Path Env:WARP_USE_DIRECT_COMPOSITION) -or
        $root -cnotmatch '\A[A-Za-z]:\\') { throw 'Private local Windows desktop required.' }
    if ($Status -or $Preflight -or $Observe) {
        $stage = 'read-only series check'
        $checkedBoot = try { (Get-BootDigest).ToLowerInvariant() } catch { 'unavailable' }
        # Keep the private digest out of command lines and output. The reader only
        # accesses the selected series and its corresponding reservation files.
        $python = (Get-Command python.exe -CommandType Application | Select-Object -First 1).Source
        $PSNativeCommandUseErrorActionPreference = $false
        $mode = if ($Status) { '--status' } else { '--preflight' }
        $json = $checkedBoot | & $python -I -B (Join-Path $PSScriptRoot 'cold_validate.py') $mode --sha256 $expected
        if (-not $Observe) { $json; exit $LASTEXITCODE }
        if ($LASTEXITCODE -ne 0) { throw 'Observation not eligible.' }
        $check = $json | ConvertFrom-Json
        if ($check.preflight -cne 'local-checks-passed' -or $check.expected_sha256 -cne $expected -or
            $check.boot -cne 'unreserved' -or $check.calibration -cne 'present' -or
            $check.candidates -notin (0..19)) { throw 'Invalid preflight.' }
    }
    $stage = 'trusted release tree'
    $target = Join-Path $root 'target'
    $release = Join-Path $target 'release'
    $binary = Join-Path $release 'ferric-app.exe'
    foreach ($directory in $root, $target, $release) { Assert-LocalItem $directory $true }
    Assert-LocalItem $binary $false
    . (Join-Path $root 'tests/measure_windows_focus.ps1')
    $stage = 'current full boot check'
    $boot = (Get-BootDigest).ToLowerInvariant()
    if ($Observe -and $boot -cne $checkedBoot) { throw 'Boot changed during preflight.' }
    $stage = 'private output check'
    $output = Join-Path $target 'phase1-diag'
    $reservations = Join-Path $output 'cold-boots'
    $store = Join-Path $output "cold-$expected"
    foreach ($directory in $output, $reservations, $store) {
        if (-not $Observe -and -not (Test-Path -LiteralPath $directory)) {
            $null = New-Item -ItemType Directory -Path $directory
        }
        Assert-LocalItem $directory $true
    }
    $file = Join-Path $store 'calibration.json'
    if ($Calibrate -and (Test-Path -LiteralPath $file)) { throw 'Calibration already exists.' }
    if ($Observe) {
        $stage = 'calibration and distinct boot check'
        Assert-LocalItem $file $false
        if ((Get-Item -LiteralPath $file).Length -gt 1024) { throw 'Oversized token.' }
        $calibration = [IO.File]::ReadAllText($file) | ConvertFrom-Json
        if ($calibration.boot -cnotmatch '\A[0-9a-f]{64}\z' -or $calibration.boot -eq $boot) {
            throw 'Calibration boot excluded.'
        }
        $token = $calibration.token
    }
    # Even failed warm probes consume the boot before any executable content is read.
    $stage = 'exclusive boot reservation'
    $reservation = Join-Path $reservations "$boot.claim"
    if (-not $Observe -and (Test-Path -LiteralPath $reservation)) {
        # Allow warm calibration of other releases on an already warm calibration boot.
        Assert-LocalItem $reservation $false
        if ((Get-Item -LiteralPath $reservation).Length -gt 64 -or
            [IO.File]::ReadAllText($reservation) -cne '{"observed":false}') { throw 'Reserved boot.' }
    }
    else { Write-Exclusive $reservation @{ observed = [bool]$Observe } }
    if ($Observe) {
        # Never remove failed attempts. A retry would reuse a warmed session.
        Write-Exclusive (Join-Path $store "$boot.claim") @{ reserved = $true }
    }
    else {
        $stage = 'warm calibration'
        if ((Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash -ne $expected) { throw 'Wrong release.' }
        $token = & (Join-Path $root 'scripts/measure-windows.ps1') -CalibrateSession
        if ($Calibrate) {
            Write-Exclusive $file @{ token = $token; boot = $boot }
            'Saved private calibration. This boot is ineligible.'
            return
        }
    }
    $stage = 'child and calibrated F6'
    $run = Measure-One $token
    $stage = 'post-exit verification'
    if ((Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash -ne $expected -or
        (Get-BootDigest) -ne $boot) { throw 'Image or boot changed.' }
    if ($Feasibility) {
        [ordered]@{ mode='warm-feasibility'; sha256=$expected; sample=$run.sample } | ConvertTo-Json
        return
    }
    $stage = 'exclusive observation save'
    $record = [ordered]@{
        format='ferric-candidate-v1'; sha256=$expected; boot=$boot; boot_type=0
        calibration_boot=$calibration.boot; reference=(Get-FerricFocusDigest $token).ToLowerInvariant()
        profile='windows-default-home-1120x720@96'; cache_state='unverified'
        presentation='unverified'; run=$run
    }
    Write-Exclusive (Join-Path $store "$boot.json") $record
    'Saved one unverified observation. Independent cache and first-presentation evidence required.'
}
catch {
    [Console]::Error.WriteLine("No observation accepted ($stage).")
    exit 1
}
