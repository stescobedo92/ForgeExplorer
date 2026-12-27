#Requires -Version 7.3
param([switch]$Coverage)
# Run in a trusted checkout without concurrent writers. No symlink privilege required.
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'This fixture requires Windows.' }
$root = [IO.Path]::GetFullPath((Split-Path -Parent $PSScriptRoot))
if ($root -cnotmatch '^[A-Za-z]:\\' -or [Management.Automation.WildcardPattern]::ContainsWildcardCharacters($root)) {
    throw 'Use a local checkout without wildcard characters.'
}

function Assert-FixtureDirectory([string]$Path) {
    # Check parents from the drive down before accessing each subsequent component.
    $item = [IO.DirectoryInfo]::new($Path)
    if ($null -ne $item.Parent) { Assert-FixtureDirectory $item.Parent.FullName }
    if (!$item.Exists -or $item.FullName -cne $Path -or
        ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Expected a canonical unlinked directory.'
    }
}

function Assert-FixtureJunction {
    Assert-FixtureDirectory $child
    $item = Get-Item -LiteralPath $alias -Force
    if (!$item.PSIsContainer -or $item.FullName -cne $alias -or
        $item.LinkType -cne 'Junction' -or $item.LinkTarget -cne $child) {
        throw 'Expected only the synthetic sibling junction.'
    }
}

Assert-FixtureDirectory $root
$target = Join-Path $root 'target'
if (![IO.Directory]::Exists($target)) { $null = New-Item -ItemType Directory -Path $target }
Assert-FixtureDirectory $target
$build = Join-Path $target 'qa-junction-tests'
if ($Coverage) {
    $build = Join-Path $target 'qa/coverage'
    Assert-FixtureDirectory $build
}
if (![IO.Directory]::Exists($build)) { $null = New-Item -ItemType Directory -Path $build }
Assert-FixtureDirectory $build
$token = [guid]::NewGuid().ToString('N')
$base = Join-Path $target "junction-$token"
$child = Join-Path $base 'child'
$nested = Join-Path $child 'nested'
$alias = Join-Path $base 'alias'
$created = [Collections.Generic.Stack[string]]::new()
$linked = $false
try {
    foreach ($folder in $base, $child, $nested) {
        $null = New-Item -ItemType Directory -Path $folder
        $created.Push($folder)
        Assert-FixtureDirectory $folder
    }
    $null = New-Item -ItemType Junction -Path $alias -Target $child
    $linked = $true
    Assert-FixtureJunction

    $case = 'windows_tests::directory_rejects_a_reparse_point_as_target_and_ancestor'
    $cargo = (Get-Command cargo.exe -CommandType Application | Select-Object -First 1).Source
    $start = [Diagnostics.ProcessStartInfo]::new($cargo)
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $root
    $start.RedirectStandardOutput = $true
    $start.Environment['FERRIC_JUNCTION_TOKEN'] = $token
    foreach ($arg in 'test', '--frozen', '-p', 'ferric-fs', '--lib', '--target-dir', $build,
             '--color', 'never', '--', '--ignored', '--exact', $case, '--format', 'pretty') {
        $start.ArgumentList.Add($arg)
    }
    $process = [Diagnostics.Process]::Start($start)
    try {
        $output = $process.StandardOutput.ReadToEndAsync()
        if (!$process.WaitForExit(300000)) {
            $process.Kill($true)
            $null = $process.WaitForExit(5000)
            throw 'Junction test timed out.'
        }
        if (!$output.Wait(5000)) { throw 'Test output remained open.' }
        $rows = $output.Result -split '\r?\n'
        if ($process.ExitCode -ne 0 -or $rows -cnotcontains "test $case ... ok" -or
            !($rows -cmatch '^test result: ok\. 1 passed; 0 failed; 0 ignored;')) {
            throw 'The named junction test did not run and pass exactly once.'
        }
    }
    finally { $process.Dispose() }
}
finally {
    if ($linked) {
        Assert-FixtureJunction
        [IO.Directory]::Delete($alias, $false)
    }
    while ($created.Count) {
        $folder = $created.Pop()
        Assert-FixtureDirectory $folder
        [IO.Directory]::Delete($folder, $false)
    }
}
Write-Output 'PASS. One junction test ran. The ordinary child opened and both junction paths were denied.'
