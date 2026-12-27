#Requires -Version 7
# Run from a trusted desktop checkout with no concurrent input or writers.
[CmdletBinding()]
param(
    [ValidateSet('interactive','allocations','transitions','recovery','matched')]
    [string]$Mode = 'interactive',
    [ValidateSet('all','default','dx12','gl','vulkan','dx12,gl','dx12-dxgi')]
    [string]$Backend = 'all',
    [switch]$RejectPrimary
)
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'This comparison runs on Windows.' }
if ($RejectPrimary -and ($Mode -ne 'recovery' -or $Backend -ne 'default')) {
    throw 'Fault injection requires a default recovery probe.'
}
$tests = Split-Path -Parent $PSScriptRoot
. (Join-Path $tests 'measure_windows_focus.ps1')
$target = Join-Path (Split-Path -Parent $tests) 'target'
$masks = @('default', 'dx12', 'gl', 'vulkan', 'dx12,gl', 'dx12-dxgi')
if ($Backend -ne 'all') { $masks = @($Backend) }

$paths = @{}
if ($Mode -eq 'matched') {
    if ($Backend -ne 'all') { throw 'Use all configurations for a balanced comparison.' }
    # The two Dx12 rows explicitly restrict the mask. Other rows use automatic selection.
    $paths = [ordered]@{
        default = ''; s = 'opt-s'; z = 'opt-z'; control = 'render-control'
        memory = 'render-memory'; deferred = 'render-deferred'
        'control-dx12' = 'render-control'; 'memory-dx12' = 'render-memory'
    }
    $masks = @($paths.Keys)
}

function Get-FerricBuild {
    param([string]$Label)
    $directories = @($target)
    $request = $Label
    if ($Mode -eq 'allocations') { $directories += Join-Path $target 'diagnostics' }
    if ($Mode -eq 'matched') {
        if ($paths[$Label]) { $directories += Join-Path $target $paths[$Label] }
        $request = if ($Label.EndsWith('-dx12')) { 'dx12' } else { 'default' }
    }
    $release = Join-Path $directories[-1] 'release'
    [pscustomobject]@{
        directories = $directories; release = $release; request = $request
        binary = Join-Path $release 'ferric-app.exe'
    }
}

function Get-FerricImageHash {
    param($Build)
    $directories, $release, $binary = $Build.directories, $Build.release, $Build.binary
    foreach ($item in ($directories + $release + $binary)) {
        $file = Get-Item -LiteralPath $item
        if (($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            $file.PSIsContainer -ne ($item -ne $binary)) { throw 'Unexpected build path.' }
    }
    if ($file.Length -eq 0) { throw 'Empty application.' }
    (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash.ToLowerInvariant()
}

function ConvertFrom-FerricStages {
    param([string]$Text)
    $rows = [ordered]@{}
    foreach ($line in ($Text.Trim() -split '\r?\n')) {
        if ($line -cmatch '^device (Dx11|Dx12|Gl|Vulkan) (Cpu|VirtualGpu|DiscreteGpu|IntegratedGpu|Other)$') {
            if ($rows.Contains('device')) { throw 'Multiple device events.' }
            $rows.device = @($Matches[1], $Matches[2])
        }
        elseif ($line -cmatch '^(MAIN|BUILDER|CONTEXT|FONT|APPEARANCE|GPU|VIEW|ELEMENTS|DRAWN|CLOSE)(?: [0-9]{1,18}){6}$') {
            $name, $time, $alloc, $realloc, $free, $inBytes, $outBytes = $line -split ' '
            if ($rows.Contains($name)) { throw 'Duplicate allocation stage.' }
            $rows[$name] = [long[]]@($time,$alloc,$realloc,$free,$inBytes,$outBytes)
        }
        else { throw 'Invalid diagnostic output.' }
    }
    if ($rows.Count -ne 11) { throw 'Missing allocator or renderer observations.' }
    $rows
}

function Measure-FerricTransitions {
    param($Child,$Watch,$Reference)
    $window = $Child.MainWindowHandle
    $samples = foreach ($i in 1..24) {
        $state = if ($i % 2) { 'focused' } else { 'initial' }
        $sent = $Watch.Elapsed.TotalMilliseconds
        [FerricWindowCapture]::PressF6($window, $Child.Id)
        do {
            $frame = Read-FerricFocus $Child $window $Watch
            if ($frame.geometry -ne $Reference.geometry -or ($frame.captured_ms - $sent) -gt 3000) {
                throw "Focus transition $i did not settle."
            }
        } until ($frame.signature -ceq $Reference.$state)
        [Math]::Round($frame.captured_ms - $sent, 3)
    }
    [pscustomobject]@{ response_ms = $samples }
}

function Invoke-FerricTrial {
    param($Build,[int]$Run,$Reference)
    $binary, $release, $Request = $Build.binary, $Build.release, $Build.request
    $start = [Diagnostics.ProcessStartInfo]::new($binary)
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $release
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $null = $start.Environment.Remove('WGPU_BACKEND')
    $null = $start.Environment.Remove('WARP_USE_DIRECT_COMPOSITION')
    $null = $start.Environment.Remove('FERRIC_PROBE_REPORT')
    $null = $start.Environment.Remove('FERRIC_PROBE_REJECT_PRIMARY')
    if ($Mode -eq 'recovery') {
        $start.Environment['FERRIC_PROBE_REPORT'] = '1'
        if ($RejectPrimary) { $start.Environment['FERRIC_PROBE_REJECT_PRIMARY'] = '1' }
    }
    if ($Request -eq 'dx12-dxgi') {
        $start.Environment['WGPU_BACKEND'] = 'dx12'
        $start.Environment['WARP_USE_DIRECT_COMPOSITION'] = '0'
    }
    elseif ($Request -ne 'default') { $start.Environment['WGPU_BACKEND'] = $Request }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $child = [Diagnostics.Process]::Start($start)
    try {
        $out = $child.StandardOutput.ReadToEndAsync()
        $err = $child.StandardError.ReadToEndAsync()
        do {
            $child.Refresh()
            if ($child.HasExited -or $clock.ElapsedMilliseconds -gt 30000) {
                throw "Failed to start $Request trial $Run."
            }
            if ($child.MainWindowHandle -ne [IntPtr]::Zero -and
                $child.MainWindowTitle -ceq 'Ferric Files' -and $child.Responding) { break }
            Start-Sleep -Milliseconds 5
        } while ($true)
        if ($Mode -eq 'allocations') {
            if ($child.WaitForExit(3000)) { throw 'Allocator probe exited early.' }
        }
        elseif ($Mode -in 'transitions','recovery') {
            $ref = Measure-FerricFocus $child $clock 0
            $sample = Measure-FerricTransitions $child $clock $ref
        }
        else {
            $sample = Measure-FerricFocus $child $clock $Run $Reference
            if ($Run -eq 0) {
                $task = [FerricWindowCapture]::Read($child.MainWindowHandle, $child.Id)
                if (!$task.Wait(3000)) { throw 'Client comparison timed out.' }
                $frameHash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($task.Result))
                $sample | Add-Member -NotePropertyName frameHash -NotePropertyValue $frameHash
            }
        }
        $child.Refresh()
        if ($child.HasExited -or $child.MainWindowTitle -cne 'Ferric Files' -or -not $child.Responding -or
            -not $child.CloseMainWindow() -or -not $child.WaitForExit(10000) -or $child.ExitCode -ne 0) {
            throw "Abnormal exit for $Request trial $Run."
        }
        if (!$out.Wait(2000) -or !$err.Wait(2000)) { throw 'Open diagnostic stream.' }
        if ($Mode -eq 'recovery') {
            $marker = '^(retry\r?\n)?selected (Dx12|Gl|Vulkan) (Cpu|VirtualGpu|DiscreteGpu|IntegratedGpu|Other)$'
            if ($out.Result.Length -or $err.Result.Trim() -cnotmatch $marker) {
                throw 'Unexpected renderer markers.'
            }
            $retried = [bool]$Matches[1]
            $device = @($Matches[2], $Matches[3])
            if (($RejectPrimary -and !$retried) -or ($Request -ne 'default' -and $retried)) {
                throw 'Unexpected renderer retry behavior.'
            }
            return [ordered]@{retried=$retried; device=$device; response_ms=$sample.response_ms}
        }
        if ($err.Result.Length -ne 0) {
            throw "Unexpected diagnostic stream for $Request trial $Run."
        }
        if ($Mode -eq 'allocations') { return ConvertFrom-FerricStages $out.Result }
        if ($out.Result.Length) { throw 'Unexpected product output.' }
        $sample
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

$builds = @{}
$hashes = [ordered]@{}
$rows = [ordered]@{}
$references = @{}
$count = switch ($Mode) { interactive {20} matched {20} allocations {3} transitions {1} recovery {1} }
foreach ($mask in $masks) {
    $builds[$mask] = Get-FerricBuild $mask
    $hashes[$mask] = Get-FerricImageHash $builds[$mask]
    $rows[$mask] = [Collections.Generic.List[object]]::new()
    if ($Mode -in 'interactive','matched') {
        $references[$mask] = Invoke-FerricTrial $builds[$mask] 0
        if ($references[$mask].geometry -ne '1120x720@96') { throw 'Expected reference client.' }
    }
}
$matching = [ordered]@{}
if ($Mode -in 'interactive','matched') {
    $primary = $references[$masks[0]]
    foreach ($mask in $masks) {
        $compare = $references[$mask]
        $matching[$mask] = [ordered]@{
            full_client = $primary.frameHash -ceq $compare.frameHash
            initial = $primary.initial -ceq $compare.initial
            focused = $primary.focused -ceq $compare.focused
        }
    }
}
# Williams design. Within a cycle, each ordered pair occurs once within rows.
$offsets = @(0,1,5,2,4,3)
if ($Mode -eq 'matched') { $offsets = @(0,1,7,2,6,3,5,4) }
for ($run = 1; $run -le $count; $run++) {
    for ($i = 0; $i -lt $masks.Count; $i++) {
        $mask = $masks[($offsets[$i] + $run - 1) % $masks.Count]
        $sample = Invoke-FerricTrial $builds[$mask] $run $references[$mask]
        $rows[$mask].Add($sample)
    }
}
foreach ($mask in $masks) {
    if ($hashes[$mask] -cne (Get-FerricImageHash $builds[$mask])) {
        throw 'Executable changed during comparison.'
    }
}
$hash = $hashes[$masks[0]]
if ($Mode -eq 'matched') { $hash = $hashes }
[ordered]@{sha256=$hash; mode=$Mode; matches_first=$matching; samples=$rows} | ConvertTo-Json -Depth 8
