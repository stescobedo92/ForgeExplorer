#Requires -Version 7
param([switch]$DirectoryFixtures)
# Source coverage of the adapters, fixture generator and shell state on Windows.
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) {
    throw 'This coverage harness expects Windows LLVM executables.'
}

Push-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
$originalFlags = $env:RUSTFLAGS
$originalProfile = $env:LLVM_PROFILE_FILE
try {
    $sysroot = rustc --print sysroot
    $hostLine = rustc --version --verbose | Select-String -Pattern '^host: (.+)$'
    $triple = $hostLine.Matches[0].Groups[1].Value
    $bin = Join-Path $sysroot "lib/rustlib/$triple/bin"
    $cov = Join-Path $bin 'llvm-cov.exe'
    $merge = Join-Path $bin 'llvm-profdata.exe'
    if (-not (Test-Path -LiteralPath $cov) -or -not (Test-Path -LiteralPath $merge)) {
        throw 'Run rustup component add llvm-tools-preview first.'
    }

    # Only merge data produced by this run. Keep instrumented artifacts in a
    # separate build directory so that normal release and test flags stay intact.
    $run = Join-Path (Get-Location) ('target/qa/coverage-' + [guid]::NewGuid().ToString('N'))
    $null = New-Item -ItemType Directory -Path $run
    $env:RUSTFLAGS = '-C instrument-coverage'
    $env:LLVM_PROFILE_FILE = Join-Path $run 'test-%m-%p.profraw'
    $output = Join-Path $run 'results.jsonl'
    $packages = @(
        'command', 'markdown_parser', 'rstar@0.12.3+ferric', 'string-offset',
        'sum_tree', 'warp_errors', 'warp_util', 'ferric-platform', 'ferric-fs', 'ferric-core', 'ferric-settings'
    )
    $selection = foreach ($package in $packages) { '-p'; $package }
    cargo test --locked --target-dir target/qa/coverage @selection --message-format=json > $output
    if ($LASTEXITCODE -ne 0) { throw "Test failure. Inspect $output" }

    if ($DirectoryFixtures) {
        & (Join-Path $PSScriptRoot 'fixtures_windows.ps1') -Coverage
        if ($LASTEXITCODE -ne 0) { throw 'Junction coverage failed.' }
        $fixture = cargo test --frozen --target-dir target/qa/coverage -p ferric-fs --lib scan::tests::benchmark_real_directory -- --ignored --exact --test-threads=1
        if ($LASTEXITCODE -ne 0 -or !($fixture -cmatch '^test result: ok\. 1 passed; 0 failed; 0 ignored;')) {
            throw 'Directory fixture coverage failed.'
        }
        Write-Output 'PASS. Additional directory and junction cases instrumented.'
    }

    $objects = @(Get-Content -LiteralPath $output |
        Where-Object { $_.StartsWith('{') } |
        ConvertFrom-Json |
        Where-Object { $_.reason -eq 'compiler-artifact' -and $_.profile.test -and $_.executable } |
        ForEach-Object { "--object=$($_.executable)" })
    $profiles = @(Get-ChildItem -LiteralPath $run -Filter '*.profraw' | Select-Object -ExpandProperty FullName)
    if ($objects.Count -lt $packages.Count -or $profiles.Count -lt $objects.Count) {
        throw 'Incomplete coverage data. Check the compiler flags and the test output.'
    }
    $profile = Join-Path $run 'coverage.profdata'
    & $merge merge -sparse -o $profile @profiles
    if ($LASTEXITCODE -ne 0) { throw 'LLVM profile merge failed.' }
    & $cov report "--instr-profile=$profile" '--ignore-filename-regex=[\\/]\.cargo[\\/]registry' @objects |
        Tee-Object -FilePath (Join-Path $run 'summary.txt')
    if ($LASTEXITCODE -ne 0) { throw 'LLVM coverage report failed.' }
    Write-Output "Coverage files saved in $run"
}
finally {
    $env:RUSTFLAGS = $originalFlags
    $env:LLVM_PROFILE_FILE = $originalProfile
    Pop-Location
}
