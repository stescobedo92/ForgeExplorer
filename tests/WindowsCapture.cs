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

    // The 96-DPI reference layout keeps the first Home label in this rectangle
    // across themes, tab selection and panel toggles. Flat fills can arrive first.
    public static bool HomeTabText(Bitmap frame) {
        if (frame.Width != 1120 || frame.Height != 720)
            throw new InvalidOperationException("Expected the reference client.");
        int ink = 0;
        for (int x = 85; x < 125; x++) {
            int background = frame.GetPixel(x, 10).R;
            for (int y = 13; y < 31; y++)
                if (Math.Abs(frame.GetPixel(x, y).R - background) > 60)
                    ink++;
        }
        return ink >= 25;
    }

    public static void SetMaximized(IntPtr window, uint pid, bool maximized) {
        // WM_SYSCOMMAND, restricted to maximize/restore on the owned test client.
        Post(window, pid, 0x112, maximized ? 0xF030u : 0xF120u, 0);
    }

    public static void RefreshListing(IntPtr window, uint pid) {
        // VK_F5 with scan code 0x3f. Only post to the verified test client.
        Post(window, pid, 0x100, 0x74, 0x003f0001);
        Post(window, pid, 0x101, 0x74, unchecked((int)0xc03f0001));
    }

    public static void PressF6(IntPtr window, uint pid) {
        // VK_F6. One press with scan code 0x40, then the previous-state and release bits.
        Post(window, pid, 0x100, 0x75, 0x00400001);
        Post(window, pid, 0x101, 0x75, unchecked((int)0xc0400001));
    }

    public static void PressUp(IntPtr window, uint pid) {
        // VK_UP, extended scan code E0 48. This moves focus without activating a folder.
        Post(window, pid, 0x100, 0x26, 0x01480001);
        Post(window, pid, 0x101, 0x26, unchecked((int)0xc1480001));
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

    public static void ClickStable(IntPtr window, uint pid, int x, int y, uint dpi, int width, int height) {
        if (Dpi(window, pid) != dpi || !GetClientRect(window, out Rect r) ||
            r.Right != width || r.Bottom != height)
            throw new InvalidOperationException("Click layout changed.");
        Click(window, pid, x, y);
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
    private static Bitmap Capture(IntPtr window, uint pid, int maxWidth, int maxHeight,
                                  int clipWidth = 0, int clipHeight = 0) {
        VerifyOwner(window, pid);
        if (!GetClientRect(window, out Rect r) || r.Left != 0 || r.Top != 0 ||
            r.Right < 300 || r.Right > maxWidth || r.Bottom < 200 || r.Bottom > maxHeight)
            throw new InvalidOperationException("Unexpected client bounds.");
        // The destination DC itself is bounded. Never take a full image and crop it.
        if (clipWidth > r.Right || clipHeight > r.Bottom)
            throw new InvalidOperationException("Clip outside the application client.");
        var image = new Bitmap(clipWidth == 0 ? r.Right : clipWidth,
                               clipHeight == 0 ? r.Bottom : clipHeight, PixelFormat.Format24bppRgb);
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

    // Only used on the second dark tab. Drive rows are checked before opening a disk.
    // After that, only a 160x96 logical toolbar corner fits in the DC. This excludes
    // the address, second tab caption, sidebar and page. No bitmap leaves this method.
    public static Task<int> NavigationBits(IntPtr window, uint pid, uint dpi,
                                           int width, int height, bool drivePicker) => Task.Run(() => {
        int Px(int logical) => (int)Math.Round(logical * dpi / 96.0);
        void VerifyLayout() {
            if (Dpi(window, pid) != dpi || !GetClientRect(window, out Rect r) ||
                r.Right != width || r.Bottom != height || width < Px(760) || height < Px(420))
                throw new InvalidOperationException("Drive test layout changed.");
        }
        VerifyLayout();
        using var clip = Capture(window, pid, 4096, 3072, Px(160), Px(96));
        VerifyLayout();
        int bits = 0;
        for (int i = 0; i < 3; i++) {
            int cx = 68 + 36 * i, peak = 0;
            for (int x = Px(cx - 9); x < Px(cx + 9); x++)
                for (int y = Px(63); y < Px(82); y++)
                    peak = Math.Max(peak, (int)clip.GetPixel(x, y).R);
            // Enabled arrow red = 239, disabled = 117. A blank frame must never pass.
            if (peak < 70) return -1;
            if (peak >= 167) bits |= 1 << i;
        }
        if (drivePicker) {
            int rail = height * 96.0 / dpi < 690 ? 60 : 216;
            // In compact mode the drive icon ends to the left of the Up arrow.
            using var picker = Capture(window, pid, 4096, 3072, Px(rail + 55), Px(224));
            VerifyLayout();
            int accent = 0;
            for (int x = Px(rail + 20); x < Px(rail + 55); x++)
                for (int y = Px(194); y < Px(224); y++) {
                    Color p = picker.GetPixel(x, y);
                    if (p.G > 155 && p.G - p.R > 75 && p.B - p.R > 40) accent++;
                }
            if (accent >= 6) bits |= 8;
        }
        return bits;
    });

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
