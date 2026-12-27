// Opt in on a clean private English Windows 11 desktop only, never CI.
// CopyFromScreen reads only the verified button's central 32x32 square.
// A transparent overlay can evade hit tests. Inspect locally before sharing.
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows.Automation;

[assembly: DefaultDllImportSearchPaths(DllImportSearchPath.System32)]

public static class FerricTaskbar {
    [DllImport("user32.dll", ExactSpelling = true, CharSet = CharSet.Unicode)]
    private static extern IntPtr FindWindowW(string name, string title);
    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern IntPtr GetShellWindow();
    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern uint GetWindowThreadProcessId(IntPtr window, out uint owner);
    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern IntPtr GetAncestor(IntPtr window, uint flags);
    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern uint GetDpiForWindow(IntPtr window);

    private const int Size = 32;

    private static uint Owner(IntPtr window) {
        if (window == IntPtr.Zero || GetWindowThreadProcessId(window, out uint pid) == 0 || pid == 0)
            throw new InvalidOperationException("No window owner.");
        return pid;
    }

    private static AutomationElementCollection FindButtons(string path, out IntPtr tray) {
        tray = FindWindowW("Shell_TrayWnd", null);
        if (Owner(tray) != Owner(GetShellWindow()) || GetDpiForWindow(tray) != 96)
            throw new InvalidOperationException("Expected the primary Windows taskbar at 100% scale.");
        var target = new PropertyCondition(AutomationElement.AutomationIdProperty, "Appid: " + path,
            PropertyConditionFlags.IgnoreCase);
        return AutomationElement.FromHandle(tray).FindAll(TreeScope.Descendants, target);
    }

    public static Task Preflight(string path) => Task.Run(() => {
        if (FindButtons(path, out _).Count != 0)
            throw new InvalidOperationException("Expected no pre-existing Ferric Files taskbar button.");
    });

    private static (IntPtr window, Point position) Locate(string path, IntPtr child, uint pid) {
        if (Owner(child) != pid)
            throw new InvalidOperationException("Unexpected application owner.");
        var matches = FindButtons(path, out var tray);
        if (matches.Count != 1)
            throw new InvalidOperationException("Expected a unique Ferric Files taskbar button.");
        var button = matches[0];
        var info = button.Current;
        var box = info.BoundingRectangle;
        uint shell = Owner(tray);
        if (info.ProcessId != shell || info.ControlType != ControlType.Button || info.IsOffscreen ||
            (info.Name != "ferric-app - 1 running window" && info.Name != "Ferric Files - 1 running window") ||
            !(box.Width >= 36 && box.Width <= 64 && box.Height >= 36 && box.Height <= 64))
            throw new InvalidOperationException("Expected an isolated English Windows 11 taskbar button.");

        // Verify the entire 32 px square is inset, uncovered and in a single client HWND.
        int x = checked((int)(box.Left + box.Width / 2)) - Size / 2;
        int y = checked((int)(box.Top + box.Height / 2)) - Size / 2;
        var center = WindowFromPoint(new Point(x + Size / 2, y + Size / 2));
        if (Owner(center) != shell || GetAncestor(center, 2) != tray)
            throw new InvalidOperationException("Not the native primary taskbar.");
        // XAML may expose its content bridge rather than the button in FromPoint.
        var bridge = AutomationElement.FromHandle(center);
        foreach (var point in new [] { new Point(x, y), new Point(x + Size - 1, y),
            new Point(x, y + Size - 1), new Point(x + Size - 1, y + Size - 1),
            new Point(x + Size / 2, y + Size / 2) }) {
            var hit = AutomationElement.FromPoint(new System.Windows.Point(point.X, point.Y));
            if (!Automation.Compare(button, hit) && !Automation.Compare(bridge, hit))
                throw new InvalidOperationException("Unexpected taskbar element.");
        }
        for (int j = 0; j < Size; j++)
            for (int i = 0; i < Size; i++)
                if (WindowFromPoint(new Point(x + i, y + j)) != center)
                    throw new InvalidOperationException("The icon is obscured.");
        if (button.Current.BoundingRectangle != box || Owner(child) != pid)
            throw new InvalidOperationException("The button or application changed.");
        return (center, new Point(x, y));
    }

    // Shell scaling can change the antialiasing and place the icon a pixel off center.
    // Reject blank, generic or unrelated pixels before writing out any evidence.
    private static bool MatchesIcon(Bitmap image, string icons) {
        foreach (int size in new [] { 16, 24, 32 }) {
            using var expected = new Bitmap(Path.Combine(icons, size + ".png"));
            if (expected.Width != size || expected.Height != size)
                throw new InvalidOperationException("Unexpected icon reference dimensions.");
            int inset = (Size - size) / 2;
            for (int dy = inset - 2; dy <= inset + 2; dy++) {
                for (int dx = inset - 2; dx <= inset + 2; dx++) {
                    int matched = 0, total = 0;
                    for (int y = 2; y < size - 2; y++) {
                        for (int x = 2; x < size - 2; x++) {
                            var reference = expected.GetPixel(x, y);
                            if (reference.A < 240) continue;
                            var actual = image.GetPixel(dx + x, dy + y);
                            total++;
                            if (Math.Abs(actual.R - reference.R) <= 30 &&
                                Math.Abs(actual.G - reference.G) <= 30 &&
                                Math.Abs(actual.B - reference.B) <= 30) matched++;
                        }
                    }
                    if (total >= 100 && matched >= total * 0.7) return true;
                }
            }
        }
        return false;
    }

    public static Task<byte[]> Read(string path, IntPtr child, uint pid, string icons) => Task.Run(() => {
        using var image = new Bitmap(Size, Size, PixelFormat.Format24bppRgb);
        using (var graphics = Graphics.FromImage(image)) {
            var area = Locate(path, child, pid);
            // Taskbar DCs return black for the XAML surface. Only request this
            // checked 32 px square. Never read a full taskbar or desktop image.
            graphics.CopyFromScreen(area.position, Point.Empty, image.Size, CopyPixelOperation.SourceCopy);
            if (Locate(path, child, pid) != area)
                throw new InvalidOperationException("Button changed during capture.");
        }
        if (!MatchesIcon(image, icons))
            throw new InvalidOperationException("Taskbar icon did not match the Ferric Files artwork.");
        using var png = new MemoryStream();
        image.Save(png, ImageFormat.Png);
        return png.ToArray();
    });
}
