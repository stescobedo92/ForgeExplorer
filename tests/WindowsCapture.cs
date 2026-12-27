// Test-only client capture and input. No screen capture, global hooks or keystrokes.
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading.Tasks;

[assembly: DefaultDllImportSearchPaths(DllImportSearchPath.System32)]

public static class FerricWindowCapture {
    [StructLayout(LayoutKind.Sequential)]
    private struct Rect { public int Left, Top, Right, Bottom; }

    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern uint GetWindowThreadProcessId(IntPtr window, out uint owner);
    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern bool GetClientRect(IntPtr window, out Rect bounds);
    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);
    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern bool PostMessageW(IntPtr window, uint message, UIntPtr key, IntPtr data);
    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern uint GetDpiForWindow(IntPtr window);
    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern IntPtr SendMessageTimeoutW(IntPtr window, uint message, UIntPtr kind,
        IntPtr dpi, uint flags, uint timeout, out IntPtr result);

    private static void VerifyOwner(IntPtr window, uint pid) {
        if (window == IntPtr.Zero || window == new IntPtr(0xffff) || pid == 0 ||
            GetWindowThreadProcessId(window, out uint owner) == 0 || owner != pid)
            throw new InvalidOperationException("Window ownership changed.");
    }

    public static uint Dpi(IntPtr window, uint pid) {
        VerifyOwner(window, pid);
        uint dpi = GetDpiForWindow(window);
        if (dpi < 96 || dpi > 288)
            throw new InvalidOperationException("Expected a 100–300% window scale.");
        return dpi;
    }

    private static void Post(IntPtr window, uint pid, uint message, uint key, int data) {
        VerifyOwner(window, pid);
        if (!PostMessageW(window, message, new UIntPtr(key), new IntPtr(data)))
            throw new InvalidOperationException("Could not post to the application window.");
    }

    public static void PressF6(IntPtr window, uint pid) {
        // VK_F6. One press with scan code 0x40, then the previous-state and release bits.
        Post(window, pid, 0x100, 0x75, 0x00400001);
        Post(window, pid, 0x101, 0x75, unchecked((int)0xc0400001));
    }

    public static void Click(IntPtr window, uint pid, int x, int y) {
        VerifyOwner(window, pid);
        if (!GetClientRect(window, out Rect r) || x < 0 || y < 0 || x >= r.Right || y >= r.Bottom ||
            x >= 4096 || y >= 3072)
            throw new InvalidOperationException("Target outside the application client.");
        int point = (y << 16) | x;
        Post(window, pid, 0x200, 0, point); // WM_MOUSEMOVE
        Post(window, pid, 0x201, 1, point); // WM_LBUTTONDOWN with MK_LBUTTON
        Post(window, pid, 0x202, 0, point); // WM_LBUTTONUP
    }

    public static void VerifyIcons(IntPtr window, uint pid, string ico) {
        const uint WM_GETICON = 0x7f, SMTO_ABORTIFHUNG = 2, SMTO_ERRORONEXIT = 32;
        uint dpi = Dpi(window, pid);
        foreach (uint kind in new uint[] { 0, 1 }) { // ICON_SMALL, ICON_BIG
            VerifyOwner(window, pid);
            if (SendMessageTimeoutW(window, WM_GETICON, new UIntPtr(kind), new IntPtr(dpi),
                SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT, 2000, out var handle) == IntPtr.Zero ||
                handle == IntPtr.Zero)
                throw new InvalidOperationException("Missing native window icon for kind " + kind);
            // FromHandle borrows the application's HICON. Do not destroy it.
            using var borrowed = Icon.FromHandle(handle);
            using var actual = borrowed.ToBitmap();
            using var reference = new Icon(ico, actual.Width, actual.Height);
            using var expected = reference.ToBitmap();
            if (actual.Size != expected.Size || actual.Width < 16 || actual.Width > 256)
                throw new InvalidOperationException("Unexpected native icon dimensions.");
            for (int y = 0; y < actual.Height; y++)
                for (int x = 0; x < actual.Width; x++)
                    if (actual.GetPixel(x, y) != expected.GetPixel(x, y))
                        throw new InvalidOperationException("Native icon pixels differ from the ICO for kind " + kind);
            VerifyOwner(window, pid);
        }
    }

    // PrintWindow is synchronous. The worker owns the DC until the call returns,
    // even if the harness times out and terminates its unresponsive child.
    private static Bitmap Capture(IntPtr window, uint pid, int maxWidth, int maxHeight) {
        VerifyOwner(window, pid);
        if (!GetClientRect(window, out Rect r) || r.Left != 0 || r.Top != 0 ||
            r.Right < 300 || r.Right > maxWidth || r.Bottom < 200 || r.Bottom > maxHeight)
            throw new InvalidOperationException("Unexpected client bounds.");
        var image = new Bitmap(r.Right, r.Bottom, PixelFormat.Format24bppRgb);
        try {
            using var graphics = Graphics.FromImage(image);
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
            return image;
        } catch {
            image.Dispose();
            throw;
        }
    }

    // The caller must dispose the returned bitmap.
    public static Task<Bitmap> ReadBitmap(IntPtr window, uint pid) =>
        Task.Run(() => Capture(window, pid, 4096, 3072));

    public static Task<byte[]> Read(IntPtr window, uint pid) => Task.Run(() => {
        using var image = Capture(window, pid, 2048, 2048);
        using var png = new MemoryStream();
        image.Save(png, ImageFormat.Png);
        return png.ToArray();
    });
}
