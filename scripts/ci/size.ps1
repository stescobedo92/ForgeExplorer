# Measure Cargo's stripped binary directly. The budget is decimal MB.
[CmdletBinding()]
param(
    [string]$Binary = $(if ($IsWindows) { 'target/release/ferric-app.exe' } else { 'target/release/ferric-app' }),
    [string]$Report = 'target/release/size.json'
)

$ErrorActionPreference = 'Stop'
$artifact = Get-Item -LiteralPath $Binary
# Cargo uses hard links to publish regular binaries from its build directory.
if ($artifact.PSIsContainer -or ($artifact.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $artifact.Length -eq 0) {
    throw 'Expected a nonempty regular release executable.'
}
$limit = 20000000
[ordered]@{
    binary = $artifact.Name
    bytes = $artifact.Length
    budget_bytes = $limit
    within_budget = $artifact.Length -le $limit
    stretch_bytes = 12000000
    sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $artifact.FullName).Hash.ToLowerInvariant()
    commit = $env:GITHUB_SHA
    os = $env:RUNNER_OS
    arch = $env:RUNNER_ARCH
} | ConvertTo-Json | Set-Content -LiteralPath $Report -Encoding utf8NoBOM
Get-Content -LiteralPath $Report
if ($artifact.Length -gt $limit) {
    throw "Release binary exceeds the $limit byte budget."
}
