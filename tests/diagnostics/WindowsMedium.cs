// Test-only. No desktop captures, OCR service, global input or changes to profile settings.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;

[assembly: DefaultDllImportSearchPaths(DllImportSearchPath.System32)]

public static class WindowsMedium {
    const int Rows = 13; // floor((720 - 183 - 44) / 37) for the reference client
    const uint DirectoryFlag = 16, Reparse = 1024;

    [StructLayout(LayoutKind.Sequential)]
    struct Startup {
        public int size;
        public IntPtr reserved, desktop, title;
        public uint x, y, width, height, columns, lines, fill, flags;
        public ushort show, bytes;
        public IntPtr data, input, output, error;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct Created { public IntPtr process, thread; public int id, tid; }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    static extern bool CreateProcessW(string image, StringBuilder command, IntPtr pa, IntPtr ta,
        bool inherit, uint flags, string environment, string cwd, ref Startup info, out Created created);
    [DllImport("kernel32.dll", ExactSpelling = true)]
    static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll", ExactSpelling = true)]
    static extern bool TerminateProcess(IntPtr handle, uint code);

    // A request to avoid activation on the standard desktop. No focus manipulation.
    public static Process Start(ProcessStartInfo start) {
        var env = string.Join("\0", start.Environment.OrderBy(p => p.Key, StringComparer.OrdinalIgnoreCase)
            .Select(p => p.Key + "=" + p.Value)) + "\0\0";
        var info = new Startup { size = Marshal.SizeOf<Startup>(), flags = 1, show = 4 };
        var command = new StringBuilder("\"" + start.FileName + "\"");
        if (!CreateProcessW(start.FileName, command, IntPtr.Zero, IntPtr.Zero, false, 0x400,
                            env, start.WorkingDirectory, ref info, out var owned))
            throw new InvalidOperationException("Startup failed.");
        try {
            var child = Process.GetProcessById(owned.id);
            _ = child.SafeHandle;
            return child;
        } catch {
            TerminateProcess(owned.process, 1);
            throw;
        } finally {
            CloseHandle(owned.thread);
            CloseHandle(owned.process);
        }
    }

    [DllImport("kernel32.dll", ExactSpelling = true)]
    static extern uint GetLogicalDrives();
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    static extern uint QueryDosDeviceW(string name, [Out] char[] target, uint length);

    public static void CheckDisk() {
        var buffer = new char[1024];
        uint n = QueryDosDeviceW("C:", buffer, (uint)buffer.Length);
        if ((GetLogicalDrives() & 7) != 4 || n == 0 || n > buffer.Length)
            throw new InvalidOperationException("A local C: as first drive is required.");
        int end = Array.IndexOf(buffer, '\0', 0, (int)n);
        const string prefix = @"\Device\HarddiskVolume";
        if (end <= prefix.Length || !new string(buffer, 0, end).StartsWith(prefix, StringComparison.Ordinal)
            || buffer.Skip(prefix.Length).Take(end - prefix.Length).Any(c => !char.IsAsciiDigit(c)))
            throw new InvalidOperationException("Invalid drive mapping.");
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Found {
        public uint attributes;
        public System.Runtime.InteropServices.ComTypes.FILETIME created, access, written;
        public uint sizeHigh, sizeLow, tag, reserved;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string name;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 14)] public string alternate;
    }
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    static extern IntPtr FindFirstFileExW(string pattern, int level, out Found result,
                                           int search, IntPtr filter, uint flags);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
    static extern bool FindNextFileW(IntPtr handle, out Found result);
    [DllImport("kernel32.dll", ExactSpelling = true)]
    static extern bool FindClose(IntPtr handle);

    public static void CheckDirectory(string path) {
        if (!path.StartsWith(@"C:\", StringComparison.OrdinalIgnoreCase)
            || !string.Equals(Path.GetFullPath(path), path, StringComparison.Ordinal))
            throw new InvalidOperationException("Expected an absolute local directory.");
        var parent = Directory.GetParent(path);
        if (parent != null) CheckDirectory(parent.FullName);
        if ((File.GetAttributes(path) & (FileAttributes.Directory | FileAttributes.ReparsePoint))
            != FileAttributes.Directory) throw new InvalidOperationException("Unexpected directory type.");
    }

    // Keep only expected path position and row classes. No sibling names are retained.
    public sealed class Step {
        internal int index;
        internal byte[] types;
        public int Page => index / Rows;
        public int Y => 211 + 37 * (index % Rows);

        public bool Same(Step other) => other.index == index && types.SequenceEqual(other.types);
        public bool Matches(View view, int page) {
            if (!view.computer || page < 0 || page > Page) return false;
            for (int i = 0; i < Rows; ++i) {
                int pos = page * Rows + i;
                if (view.rows[i] != (pos < types.Length ? types[pos] : 0)) return false;
            }
            return true;
        }
    }

    public static Step Locate(string next) {
        CheckDisk();
        CheckDirectory(next);
        string parent = Path.GetDirectoryName(next);
        string wanted = Path.GetFileName(next);
        var handle = FindFirstFileExW(Path.Combine(parent, "*"), 1, out var found, 0, IntPtr.Zero, 2);
        if (handle == new IntPtr(-1)) throw new InvalidOperationException("Directory order unavailable.");
        int index = -1;
        var types = new List<byte>();
        try {
            do {
                if (found.name == "." || found.name == "..") continue;
                if (types.Count >= 4096) throw new InvalidOperationException("Unexpectedly large ancestor.");
                bool folder = (found.attributes & (Reparse | DirectoryFlag)) == DirectoryFlag;
                if (string.Equals(wanted, found.name, StringComparison.OrdinalIgnoreCase)) {
                    if (!folder || index >= 0) throw new InvalidOperationException("Ambiguous target.");
                    index = types.Count;
                }
                types.Add((byte)(folder ? 2 : 1));
            } while (FindNextFileW(handle, out found));
            if (Marshal.GetLastWin32Error() != 18 || index < 0 || index / Rows > 40)
                throw new InvalidOperationException("No bounded native route.");
        } finally { FindClose(handle); }
        return new Step { index = index, types = types.ToArray() };
    }

    // Signatures are used only for in-memory equality checks, never persisted.
    public sealed class View {
        internal ulong address, header, status;
        internal byte[] rows;
        internal bool computer;
        public bool Home { get; internal set; }
        public bool ThisPC => computer && rows[0] == 2;
        public bool FirstSelected { get; internal set; }
        public bool Listed => computer && rows.All(v => v == 1);
        public bool Focused { get; internal set; }
        public bool CountReady { get; internal set; }
        public bool SameAddress(View v) => address == v.address;
        public bool SamePage(View v) => header == v.header && status == v.status;
    }

    public static View Inspect(Bitmap b) {
        if (b.Width != 1120 || b.Height != 720) throw new InvalidOperationException("Unexpected dimensions.");
        int RGB(int x, int y) => b.GetPixel(x, y).ToArgb() & 0xffffff;
        bool dark = RGB(4, 200) == 0x141920;
        int tint = dark ? 0x183e3c : 0xd9f3ed;
        int focus = dark ? 0x55e1cb : 0x007769;
        bool Ring(int x) => RGB(x, 539) == focus || RGB(x - 1, 539) == focus || RGB(x + 1, 539) == focus;
        bool active = RGB(156, 539) == tint;
        ulong Digest(int x1, int x2, int y1, int y2) {
            ulong hash = 14695981039346656037UL;
            for (int y = y1; y < y2; y += 2)
                for (int x = x1; x < x2; x += 2)
                    hash = unchecked((hash ^ (uint)RGB(x, y)) * 1099511628211UL);
            return hash;
        }
        var v = new View {
            Home = RGB(156, 180) == tint,
            computer = active,
            Focused = Ring(13) && Ring(203),
            FirstSelected = RGB(788, 211) == tint,
            address = Digest(205, 735, 60, 85),
            header = Digest(894, 1033, 155, 186),
            status = Digest(16, 160, 690, 717),
            rows = new byte[Rows]
        };
        if (active) {
            for (int row = 0; row < Rows; row++) {
                int accent = 0, secondary = 0;
                for (int x = 241; x < 265; x++) {
                    for (int y = 199 + 37 * row; y < 224 + 37 * row; y++) {
                        var p = b.GetPixel(x, y);
                        if (p.G - p.R > 55) accent++;
                        else if (dark ? p.R > 90 : p.R < 185) secondary++;
                    }
                }
                v.rows[row] = (byte)(accent >= 4 ? 2 : secondary >= 4 ? 1 : 0);
            }
        }
        if (v.Listed) {
            // The 12px "10000 items" status is wider than Loading… and narrower
            // than the partial-list warning. Exact fixture size is checked on disk.
            int right = 0;
            for (int x = 16; x < 160; ++x)
                for (int y = 694; y < 714; ++y) {
                    var p = b.GetPixel(x, y);
                    if (dark ? p.R > 90 : p.R < 185) right = x;
                }
            v.CountReady = right >= 75 && right <= 92;
        }
        return v;
    }

    public static void SelfTest() {
        var folders = Enumerable.Repeat((byte)2, Rows).ToArray();
        var first = new View { computer = true, rows = folders };
        var last = new Step { index = 12, types = folders };
        var next = new Step { index = 13, types = folders.Append((byte)2).ToArray() };
        var single = new View { computer = true, rows = new byte[Rows] };
        single.rows[0] = 2;
        if (last.Page != 0 || last.Y != 655 || next.Page != 1 || next.Y != 211 ||
            !last.Matches(first, 0) || last.Matches(single, 0) || last.Same(next) ||
            !next.Matches(single, 1) || next.Matches(first, 1) || next.Matches(single, 2) ||
            next.Matches(single, -1) || first.Listed || !single.ThisPC)
            throw new InvalidOperationException("Route self-test failed.");
        single.computer = false;
        if (next.Matches(single, 1)) throw new InvalidOperationException("Inactive sidebar accepted.");

        using var frame = new Bitmap(1120, 720);
        using (var g = Graphics.FromImage(frame)) g.Clear(Color.White);
        frame.SetPixel(156, 539, Color.FromArgb(0xd9, 0xf3, 0xed));
        for (int row = 0; row < Rows; ++row)
            for (int x = 248; x < 255; ++x) frame.SetPixel(x, 211 + 37 * row, Color.Black);
        var plain = Inspect(frame);
        frame.SetPixel(13, 539, Color.FromArgb(0, 0x77, 0x69));
        frame.SetPixel(203, 539, Color.FromArgb(0, 0x77, 0x69));
        frame.SetPixel(80, 704, Color.Black);
        var focused = Inspect(frame);
        if (!plain.Listed || plain.Focused || plain.CountReady || !focused.Focused ||
            !focused.CountReady || !plain.SameAddress(focused) || plain.SamePage(focused))
            throw new InvalidOperationException("Frame self-test failed.");
    }

    [StructLayout(LayoutKind.Sequential)]
    struct FileInfoNative {
        public uint attributes;
        public System.Runtime.InteropServices.ComTypes.FILETIME created, access, written;
        public uint serial, high, low, links, indexHigh, indexLow;
    }
    [DllImport("kernel32.dll", ExactSpelling = true)]
    static extern bool GetFileInformationByHandle(Microsoft.Win32.SafeHandles.SafeFileHandle h,
                                                   out FileInfoNative info);

    // Same names, bytes and last-write times as scripts/fixtures.rs. Never merge or overwrite.
    public static void Fixture(string folder, bool create) {
        CheckDirectory(folder);
        if (Directory.EnumerateFileSystemEntries(folder).Take(10001).Count() != (create ? 0 : 10000))
            throw new InvalidOperationException("Invalid fixture count.");
        for (int i = 1; i <= 10000; ++i) {
            var n = i.ToString(CultureInfo.InvariantCulture);
            string file = Path.Combine(folder, "Survey " + n + ".txt");
            var bytes = Encoding.ASCII.GetBytes("North Cove sampling record " + n + "\n");
            var modified = DateTimeOffset.FromUnixTimeSeconds(1767225600 + i * 60).UtcDateTime;
            if (create) {
                using var writable = new FileStream(file, FileMode.CreateNew, FileAccess.Write, FileShare.None);
                writable.Write(bytes);
                writable.Flush();
                File.SetLastWriteTimeUtc(writable.SafeFileHandle, modified);
            } else {
                if ((File.GetAttributes(file) & (FileAttributes.Directory | FileAttributes.ReparsePoint)) != 0)
                    throw new InvalidOperationException("Unexpected fixture path.");
                using var read = new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.Read);
                if (!GetFileInformationByHandle(read.SafeFileHandle, out var info) || info.links != 1 ||
                    (info.attributes & (Reparse | DirectoryFlag)) != 0 || read.Length != bytes.Length ||
                    File.GetLastWriteTimeUtc(read.SafeFileHandle) != modified)
                    throw new InvalidOperationException("Unexpected fixture metadata.");
                var contents = new byte[bytes.Length];
                read.ReadExactly(contents);
                if (!contents.SequenceEqual(bytes)) throw new InvalidOperationException("Unexpected fixture data.");
            }
        }
    }
}
