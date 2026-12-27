# Requires an interactive Windows desktop and python -I scripts/build-release.py.
# Only the release process launched below receives a close request.
#Requires -Version 7
param([switch]$Capture)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) {
    throw 'The native window smoke test requires Windows.'
}

$root = Split-Path -Parent $PSScriptRoot
$target = Join-Path $root 'target'
$release = Join-Path $target 'release'
$binary = Join-Path $release 'ferric-app.exe'
if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) {
    throw 'Build the release executable before running the smoke test.'
}
$file = Get-Item -LiteralPath $binary
if (($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $file.Length -eq 0) {
    throw 'Expected a nonempty regular release executable.'
}

if ($Capture) {
    foreach ($directory in @($target, $release)) {
        if ((Get-Item -LiteralPath $directory).Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw 'Capture requires a local build directory without links.'
        }
    }
    # Newer .NET versions split some Drawing types into private Windows assemblies.
    $refs = @([System.Drawing.Bitmap].Assembly.Location, [System.Drawing.Point].Assembly.Location)
    $refs += @(Get-ChildItem -LiteralPath $PSHOME -Filter 'System.Private.Windows.*.dll' |
        Select-Object -ExpandProperty FullName)
    Add-Type -ReferencedAssemblies $refs -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading.Tasks;

public static class FerricWindowCapture {
    [StructLayout(LayoutKind.Sequential)]
    private struct Rect { public int Left, Top, Right, Bottom; }

    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern uint GetWindowThreadProcessId(IntPtr window, out uint owner);
    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern bool GetClientRect(IntPtr window, out Rect bounds);
    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);

    private static void VerifyOwner(IntPtr window, uint pid) {
        if (GetWindowThreadProcessId(window, out uint owner) == 0 || owner != pid)
            throw new InvalidOperationException("Window ownership changed.");
    }

    // PrintWindow is synchronous. The worker owns the DC until the call returns,
    // even if the harness times out and terminates its unresponsive child.
    public static Task<byte[]> Read(IntPtr window, uint pid) => Task.Run(() => {
        VerifyOwner(window, pid);
        if (!GetClientRect(window, out Rect r) || r.Left != 0 || r.Top != 0 ||
            r.Right < 300 || r.Right > 2048 || r.Bottom < 200 || r.Bottom > 2048)
            throw new InvalidOperationException("Unexpected client bounds.");
        using var image = new Bitmap(r.Right, r.Bottom, PixelFormat.Format24bppRgb);
        using (var graphics = Graphics.FromImage(image)) {
            var dc = graphics.GetHdc();
            try {
                const uint PW_CLIENTONLY = 1, PW_RENDERFULLCONTENT = 2;
                VerifyOwner(window, pid);
                if (!PrintWindow(window, dc, PW_CLIENTONLY | PW_RENDERFULLCONTENT))
                    throw new InvalidOperationException("Could not capture the client window.");
                VerifyOwner(window, pid);
            } finally {
                graphics.ReleaseHdc(dc);
            }
        }
        using var png = new MemoryStream();
        image.Save(png, ImageFormat.Png);
        return png.ToArray();
    });
}
'@
}

$start = [System.Diagnostics.ProcessStartInfo]::new()
$start.FileName = $binary
$start.WorkingDirectory = $release
$start.UseShellExecute = $false
$app = [System.Diagnostics.Process]::Start($start)
try {
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    do {
        if ($app.WaitForExit(100)) {
            throw "The application exited during startup with code $($app.ExitCode)."
        }
        $app.Refresh()
        if ($timer.ElapsedMilliseconds -gt 30000) {
            throw 'No visible Ferric Files window appeared within 30 seconds.'
        }
    } until ($app.MainWindowHandle -ne [IntPtr]::Zero -and $app.MainWindowTitle -ceq 'Ferric Files')

    # Do not treat a short-lived window as a successful launch.
    if ($app.WaitForExit(1000)) {
        throw 'The application closed before the responsiveness check.'
    }
    $app.Refresh()
    if ($app.MainWindowHandle -eq [IntPtr]::Zero -or
        $app.MainWindowTitle -cne 'Ferric Files' -or -not $app.Responding) {
        throw 'The welcome window disappeared, changed title or stopped responding.'
    }
    if ($Capture) {
        $window = $app.MainWindowHandle
        $task = [FerricWindowCapture]::Read($window, $app.Id)
        if (-not $task.Wait(10000)) {
            throw 'Window capture timed out.'
        }
        $app.Refresh()
        if ($app.HasExited -or $app.MainWindowHandle -ne $window -or $app.MainWindowTitle -cne 'Ferric Files') {
            throw 'The application window changed during capture.'
        }
    }
    if (-not $app.CloseMainWindow() -or -not $app.WaitForExit(10000)) {
        throw 'The window did not close normally within 10 seconds.'
    }
    if ($app.ExitCode -ne 0) {
        throw "Abnormal shutdown with exit code $($app.ExitCode)."
    }
    if ($Capture) {
        $folder = Join-Path $target ('smoke-' + [guid]::NewGuid().ToString('N'))
        $null = New-Item -ItemType Directory -Path $folder
        $path = Join-Path $folder 'windows-x64.png'
        $stream = [IO.File]::Open($path, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
        try {
            $stream.Write($task.Result, 0, $task.Result.Length)
        }
        finally {
            $stream.Dispose()
        }
        Write-Output "Evidence at $path"
    }
    Write-Output 'PASS. Ferric Files opened, responded and closed normally with exit code 0.'
}
finally {
    try {
        if (-not $app.HasExited) {
            $app.Kill()
            if (-not $app.WaitForExit(5000)) {
                throw 'Cleanup failed for the child process.'
            }
        }
    }
    finally {
        $app.Dispose()
    }
}
