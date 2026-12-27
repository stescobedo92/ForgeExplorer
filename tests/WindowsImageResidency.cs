// Test process only. Query page residency without reading the child's memory.
using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

public static class FerricImageResidency {
    [StructLayout(LayoutKind.Sequential)]
    private struct Page {
        public IntPtr Address;
        public UIntPtr Flags;
    }

    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    private static extern bool K32QueryWorkingSetEx(
        SafeProcessHandle process, [In, Out] Page[] pages, uint bytes);

    // The caller supplies only the process it launched and a module from that process.
    public static long ResidentBytes(Process child, ProcessModule image) {
        int size = Environment.SystemPageSize;
        long length = image.ModuleMemorySize;
        if (length <= 0 || child.HasExited || image.BaseAddress.ToInt64() % size != 0) {
            throw new InvalidOperationException("Invalid module or exited child.");
        }
        long resident = 0;
        var pages = new Page[Math.Min(4096, (length + size - 1) / size)];
        int stride = Marshal.SizeOf<Page>();
        for (long offset = 0; offset < length; ) {
            int count = 0;
            while (count < pages.Length && offset < length) {
                pages[count++].Address = IntPtr.Add(image.BaseAddress, checked((int)offset));
                offset += size;
            }
            // SAFETY: SafeHandle keeps the child's handle alive for this call. The initialized
            // prefix fits the marshalled array and its checked byte length fits a DWORD.
            if (!K32QueryWorkingSetEx(child.SafeHandle, pages, checked((uint)(count * stride)))) {
                throw new Win32Exception(Marshal.GetLastWin32Error());
            }
            for (int i = 0; i < count; i++) {
                // PSAPI_WORKING_SET_EX_BLOCK.Valid is bit zero.
                if ((pages[i].Flags.ToUInt64() & 1UL) != 0) {
                    resident += size;
                }
            }
        }
        return resident;
    }
}
