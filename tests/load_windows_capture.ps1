# Load only the local smoke-test helper and the managed libraries shipped with PowerShell.
if (-not $IsWindows) { throw 'The native window helper requires Windows.' }
if (-not ('FerricWindowCapture' -as [type])) {
    $ferricCaptureRefs = @([System.Drawing.Bitmap].Assembly.Location, [System.Drawing.Point].Assembly.Location)
    # Newer .NET versions split some Drawing types into private Windows assemblies.
    $ferricCaptureRefs += @(Get-ChildItem -LiteralPath $PSHOME -Filter 'System.Private.Windows.*.dll' |
        Select-Object -ExpandProperty FullName)
    Add-Type -ReferencedAssemblies $ferricCaptureRefs -LiteralPath (Join-Path $PSScriptRoot 'WindowsCapture.cs')
}
