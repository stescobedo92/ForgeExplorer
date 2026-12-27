#Requires -Version 7.3
# Offline only. Compare whole, unedited -Shell -Capture -HomeLayout PNG sets.
# Supply leaf names under target, e.g. ./tests/diagnostics/windows_visual.ps1 -Baseline $a -Compare $b,$c
# RGB deltas >2 also have an inclusive [left,top,right,bottom] box for triage.
# Exact equality always requires zero changed pixels. No pixels or areas are excluded.
param(
    [Parameter(Mandatory)][string]$Baseline,
    [Parameter(Mandatory)][ValidateCount(1, 12)][string[]]$Compare,
    [switch]$RequireIdentical
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'Windows and System.Drawing are required.' }
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$target = Join-Path $root 'target'
$golden = Join-Path $root 'docs/screenshots/01-shell'
foreach ($dir in 'docs', 'docs/screenshots', 'docs/screenshots/01-shell') {
    $item = Get-Item -LiteralPath (Join-Path $root $dir)
    if (!$item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Expected unlinked reference directories.'
    }
}
$names = 'light','dark','system','tabs','hidden-nav','details','list','collapsed','no-recent'
$refs = @([System.Drawing.Bitmap].Assembly.Location,[System.Drawing.Point].Assembly.Location)
$refs += @(Get-ChildItem -LiteralPath $PSHOME -Filter 'System.Private.Windows.*.dll' | Select-Object -ExpandProperty FullName)
Add-Type -ReferencedAssemblies $refs -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class FerricVisualDiff {
    public sealed class Diff {
        public int changed_pixels, red_max, green_max, blue_max;
        public long absolute_channel_sum;
        public int changed_channels, pixels_over_two;
        public int[] bounds_over_two;
    }

    // Read the decoded channels in row order. Row stride can include padding.
    private static byte[] Decode(string path) {
        using var bmp = new Bitmap(path);
        if (bmp.Width != 1120 || bmp.Height != 720 || bmp.RawFormat.Guid != ImageFormat.Png.Guid)
            throw new InvalidOperationException("Expected a 1120x720 PNG client frame.");
        int stride = bmp.Width * 3;
        var rgb = new byte[stride * bmp.Height];
        var data = bmp.LockBits(new Rectangle(0,0,bmp.Width,bmp.Height),
            ImageLockMode.ReadOnly, PixelFormat.Format24bppRgb);
        try {
            if (Math.Abs(data.Stride) < stride)
                throw new InvalidOperationException("Unexpected bitmap stride.");
            // SAFETY: copy only one complete row of our locked, decoded bitmap.
            for (int y = 0; y < bmp.Height; y++)
                Marshal.Copy(IntPtr.Add(data.Scan0, checked(y * data.Stride)), rgb, y * stride, stride);
        } finally { bmp.UnlockBits(data); }
        return rgb;
    }

    public static Diff Compare(string original, string candidate) {
        byte[] a = Decode(original), b = Decode(candidate);
        var result = new Diff();
        for (int i = 0; i < a.Length; i += 3) {
            int blue = Math.Abs(a[i] - b[i]);
            int green = Math.Abs(a[i + 1] - b[i + 1]);
            int red = Math.Abs(a[i + 2] - b[i + 2]);
            if ((blue | green | red) != 0) result.changed_pixels++;
            result.red_max = Math.Max(red, result.red_max);
            result.green_max = Math.Max(green, result.green_max);
            result.blue_max = Math.Max(blue, result.blue_max);
            result.absolute_channel_sum += red + green + blue;
            result.changed_channels += (red > 0 ? 1 : 0) + (green > 0 ? 1 : 0) + (blue > 0 ? 1 : 0);
            // Diagnostic localization only. Every delta, including +/-1, counts above.
            if (red > 2 || green > 2 || blue > 2) {
                result.pixels_over_two++;
                int x = i / 3 % 1120, y = i / 3 / 1120;
                var bounds = result.bounds_over_two ??= new [] { x, y, x, y };
                bounds[0] = Math.Min(bounds[0], x);
                bounds[1] = Math.Min(bounds[1], y);
                bounds[2] = Math.Max(bounds[2], x);
                bounds[3] = Math.Max(bounds[3], y);
            }
        }
        return result;
    }
}
'@

function Get-FerricCapture {
    param([string]$Name)
    if ($Name -cnotmatch '\Asmoke-[0-9a-f]{32}\z') { throw 'Expected a smoke capture folder name.' }
    $folder = Join-Path $target $Name
    foreach ($dir in $target, $folder) {
        $item = Get-Item -LiteralPath $dir
        if (!$item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Expected unlinked capture directories.'
        }
    }
    $folder
}

function Get-FerricPng {
    param([string]$Folder, [string]$Name)
    $file = Get-Item -LiteralPath (Join-Path $Folder "windows-$Name.png")
    if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        $file.Length -lt 26 -or $file.Length -gt 8MB) {
        throw 'Unexpected screenshot file.'
    }
    # Validate PNG header and dimensions before allocating any decoded bitmap.
    $stream = [IO.File]::OpenRead($file.FullName)
    try {
        $header = [byte[]]::new(26)
        $stream.ReadExactly($header, 0, $header.Length)
        if ([Convert]::ToHexString($header) -cne '89504E470D0A1A0A0000000D4948445200000460000002D00802') {
            throw 'Expected 1120x720 8-bit RGB PNG header.'
        }
    }
    finally { $stream.Dispose() }
    $file.FullName
}

function Compare-FerricPngs {
    param([string]$Reference, [string]$Candidate, [switch]$Established)
    $frames = [ordered]@{}
    $changed = 0L
    $over = 0L
    foreach ($name in $names) {
        # No System image is checked in. All live comparisons include it.
        if ($Established -and $name -eq 'system') { continue }
        $key = if ($name -eq 'light') { 'x64' } else { $name }
        $source = if ($Established) { $name } else { $key }
        $original = Get-FerricPng $Reference $source
        $trial = Get-FerricPng $Candidate $key
        $delta = [FerricVisualDiff]::Compare($original, $trial)
        $changed += $delta.changed_pixels
        $over += $delta.pixels_over_two
        $frames[$name] = $delta
    }
    [ordered]@{
        exact = $changed -eq 0
        total_pixels = 1120 * 720 * $frames.Count
        changed_pixels = $changed
        pixels_over_two = $over
        frames = $frames
    }
}

$reference = Get-FerricCapture $Baseline
$established = Compare-FerricPngs $golden $reference -Established
$trials = @(foreach ($folder in $Compare) {
    Compare-FerricPngs $reference (Get-FerricCapture $folder)
})
[ordered]@{ baseline_vs_checked_in = $established; comparisons_in_input_order = $trials } |
    ConvertTo-Json -Depth 8
if ($RequireIdentical -and (-not $established.exact -or @($trials | Where-Object { -not $_.exact }).Count)) {
    throw 'At least one RGB difference was detected.'
}
