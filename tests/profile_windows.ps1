#Requires -Version 7
# Test-only. Launch a fixed local release, sample only our verified child and emit aggregate JSON.
[CmdletBinding()]
param(
    [switch]$SelfTest,
    [ValidateSet('all','default','dx12','gl','vulkan','dx12,gl','dx12-dxgi')]
    [string]$Backend = 'all'
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows -or [Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture -ne 'X64') {
    throw 'Run this probe in 64-bit PowerShell on Windows x64.'
}
Add-Type -LiteralPath (Join-Path $PSScriptRoot 'WindowsAllocationProfile.cs')
[WindowsAllocationProfile]::SelfTest()
if ($SelfTest) {
    Write-Output 'PASS. Native structures, page accounting, source classes, guarded subset and size bins.'
    return
}

$target = Join-Path (Split-Path -Parent $PSScriptRoot) 'target'
$release = Join-Path $target 'release'
$binary = Join-Path $release 'ferric-app.exe'

function Get-FerricProfileDigest {
    foreach ($directory in $target, $release) {
        $item = Get-Item -LiteralPath $directory
        if (-not $item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'The profiler requires local build directories without links.'
        }
    }
    $file = Get-Item -LiteralPath $binary
    if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        $file.Length -eq 0) {
        throw 'Build a regular Windows release executable first.'
    }
    (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Assert-FerricProfileWindow {
    param([Diagnostics.Process]$Child, [IntPtr]$Window)
    $Child.Refresh()
    if ($Child.HasExited -or $Window -eq [IntPtr]::Zero -or $Child.MainWindowHandle -ne $Window -or
        $Child.MainWindowTitle -cne 'Ferric Files' -or -not $Child.Responding) {
        throw 'The measured child lost its responsive application window.'
    }
}

function Invoke-FerricAllocationRun {
    param([string]$Request)
    $start = [Diagnostics.ProcessStartInfo]::new($binary)
    $start.WorkingDirectory = $release
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $null = $start.Environment.Remove('WGPU_BACKEND')
    $null = $start.Environment.Remove('WARP_USE_DIRECT_COMPOSITION')
    if ($Request -eq 'dx12-dxgi') {
        $start.Environment['WGPU_BACKEND'] = 'dx12'
        $start.Environment['WARP_USE_DIRECT_COMPOSITION'] = '0'
    }
    elseif ($Request -ne 'default') {
        $start.Environment['WGPU_BACKEND'] = $Request
    }

    $row = [ordered]@{ backend_request = $Request; samples = @(); exit_code = $null }
    $stage = 'launch'
    $child = $null
    try {
        $child = [Diagnostics.Process]::Start($start)
        # Do not incorporate child diagnostics or arbitrary output into the report.
        $stdout = $child.StandardOutput.BaseStream.CopyToAsync([IO.Stream]::Null)
        $stderr = $child.StandardError.BaseStream.CopyToAsync([IO.Stream]::Null)
        $stage = 'window'
        $startup = [Diagnostics.Stopwatch]::StartNew()
        do {
            if ($child.WaitForExit(20) -or $startup.ElapsedMilliseconds -gt 30000) {
                throw 'The child failed to present a responsive window within 30 seconds.'
            }
            $child.Refresh()
            $window = $child.MainWindowHandle
        } until ($window -ne [IntPtr]::Zero -and $child.MainWindowTitle -ceq 'Ferric Files' -and $child.Responding)

        $clock = [Diagnostics.Stopwatch]::StartNew()
        foreach ($second in 3, 30) {
            $stage = "wait-$second"
            $remaining = [Math]::Max(0L, $second * 1000 - $clock.ElapsedMilliseconds)
            if ($child.WaitForExit([int]$remaining)) { throw 'Early child exit.' }
            $stage = "verify-$second"
            Assert-FerricProfileWindow $child $window
            $stage = "query-$second"
            $began = $clock.ElapsedMilliseconds
            $snapshot = [WindowsAllocationProfile]::Capture($child, $window)
            $ended = $clock.ElapsedMilliseconds
            Assert-FerricProfileWindow $child $window
            $row.samples += [ordered]@{
                target_second = $second
                query_start_ms = $began
                query_end_ms = $ended
                snapshot = $snapshot
            }
            Write-Verbose "$Request $second s completed in $($ended - $began) ms."
        }

        $stage = 'close'
        if (-not $child.CloseMainWindow() -or -not $child.WaitForExit(10000) -or $child.ExitCode -ne 0) {
            throw 'The release child did not exit normally.'
        }
        if (-not [Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]@($stdout, $stderr), 3000)) {
            throw 'Child output pipes failed to close.'
        }
    }
    catch {
        # Preserve a nonzero failure signal and enough context for diagnosis, without
        # exception text that could include paths, handles or arbitrary command output.
        $cause = $_.Exception.GetBaseException()
        $row.failure = [ordered]@{ stage = $stage; kind = $cause.GetType().Name }
        if ($cause -is [ComponentModel.Win32Exception]) {
            $row.failure.win32_error = $cause.NativeErrorCode
        }
    }
    finally {
        if ($null -ne $child) {
            try {
                if (-not $child.HasExited -and
                    (-not $child.CloseMainWindow() -or -not $child.WaitForExit(5000))) {
                    $child.Kill()
                    if (-not $child.WaitForExit(5000)) { throw 'Child process cleanup failed.' }
                }
                $row.exit_code = $child.ExitCode
            }
            finally { $child.Dispose() }
        }
    }
    $row
}

$requests = @('default', 'dx12', 'gl', 'vulkan', 'dx12,gl', 'dx12-dxgi')
if ($Backend -ne 'all') { $requests = @($Backend.ToLowerInvariant()) }
$digest = Get-FerricProfileDigest
$runs = @(foreach ($request in $requests) {
    if ((Get-FerricProfileDigest) -cne $digest) { throw 'Release changed before measurement.' }
    Invoke-FerricAllocationRun $request
    if ((Get-FerricProfileDigest) -cne $digest) { throw 'Release changed during measurement.' }
})
[ordered]@{ sha256 = $digest; runs = $runs } | ConvertTo-Json -Depth 9
if (@($runs | Where-Object { $_.Contains('failure') }).Count) {
    throw 'One or more allocation measurements failed. See the sanitized report.'
}
