#Requires -Version 7.3
# Exercise the real size guard with private fixtures and no external tools.
$ErrorActionPreference = 'Stop'
$guard = Join-Path $PSScriptRoot 'size.ps1'
$root = [IO.Directory]::CreateTempSubdirectory('ferric-size-').FullName
$binary = Join-Path $root 'sample'
$report = Join-Path $root 'sample.json'
$hard = Join-Path $root 'hard'
$symbolic = Join-Path $root 'symbolic'

function Test-FerricMeasurement([string]$Path, [long]$Bytes, [string]$ExpectedError) {
    $failure = ''
    [IO.File]::Delete($report)
    try {
        & $guard -Binary $Path -Report $report | Out-Null
    } catch {
        $failure = $_.Exception.Message
    }
    if ($failure -cne $ExpectedError) {
        throw "Unexpected size decision for $Path ($Bytes bytes). Error was '$failure'."
    }
    if ($Bytes -eq 0) {
        if (Test-Path -LiteralPath $report) { throw 'Invalid input produced a report.' }
        return
    }
    $result = Get-Content -Raw -LiteralPath $report | ConvertFrom-Json
    if ($result.bytes -ne $Bytes -or $result.within_budget -ne ($Bytes -le 20000000) -or
        $result.sha256 -ne (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash) {
        throw 'Incorrect size report.'
    }
}

try {
    $invalid = 'Expected a nonempty regular release executable.'
    foreach ($bytes in @(0, 11999999, 20000000, 20000001)) {
        $stream = [IO.File]::Create($binary)
        try { $stream.SetLength($bytes) } finally { $stream.Dispose() }
        $expected = switch ($bytes) {
            0 { $invalid }
            20000001 { 'Release binary exceeds the 20000000 byte budget.' }
            default { '' }
        }
        Test-FerricMeasurement $binary $bytes $expected
    }
    [IO.File]::WriteAllBytes($binary, [byte[]]@(1, 2, 3))
    New-Item -ItemType HardLink -Path $hard -Target $binary | Out-Null
    New-Item -ItemType SymbolicLink -Path $symbolic -Target $binary | Out-Null
    Test-FerricMeasurement $hard 3 ''
    Test-FerricMeasurement $symbolic 0 $invalid
    Write-Output 'PASS. Four size boundaries, regular hard link and rejected symbolic link.'
} finally {
    foreach ($file in @($symbolic, $hard, $binary, $report)) {
        [IO.File]::Delete($file)
    }
    [IO.Directory]::Delete($root)
}
