// Test-only, 64-bit Windows. Only query the process and window started by the harness.
// The returned data has no addresses, filenames, process IDs, window handles or contents.
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

[assembly: DefaultDllImportSearchPaths(DllImportSearchPath.System32)]

public static class WindowsAllocationProfile {
    private const uint Commit = 0x1000, Reserve = 0x2000, Free = 0x10000;
    private const uint Private = 0x20000, Mapped = 0x40000, Image = 0x1000000;
    private const uint Guard = 0x100, Execute = 0xf0, Write = 0x0c;
    private const ulong Valid = 1, Shared = 1 << 15;
    private const int Batch = 4096;
    private const long KiB = 1024, MiB = 1024 * KiB;

    [StructLayout(LayoutKind.Sequential)]
    private struct SystemInfo {
        public ushort Architecture, Reserved;
        public uint PageSize;
        public IntPtr Minimum, Maximum;
        public UIntPtr ProcessorMask;
        public uint Processors, ProcessorType, Granularity;
        public ushort Level, Revision;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct Region {
        public IntPtr Base, AllocationBase;
        public uint AllocationProtect;
        public ushort Partition;
        public UIntPtr Length;
        public uint State, Protect, Type;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct AllocationInfo {
        public IntPtr Base;
        public uint Protect, Flags;
        public UIntPtr Size, Charge;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct Page {
        public IntPtr Address;
        public UIntPtr Flags;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct CountersEx2 {
        public uint Size, Faults;
        public UIntPtr PeakWorkingSet, WorkingSet, PeakPaged, Paged, PeakNonPaged,
            NonPaged, Pagefile, PeakPagefile, PrivateUsage, PrivateWorkingSet;
        public ulong SharedCommit;
    }

    [DllImport("kernel32.dll", ExactSpelling = true)]
    private static extern void GetNativeSystemInfo(out SystemInfo info);
    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern bool IsWow64Process2(SafeProcessHandle process, out ushort guest, out ushort host);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern UIntPtr VirtualQueryEx(SafeProcessHandle process, IntPtr address,
        out Region info, UIntPtr bytes);
    [DllImport("api-ms-win-core-memory-l1-1-4.dll", ExactSpelling = true, SetLastError = true)]
    private static extern bool QueryVirtualMemoryInformation(SafeProcessHandle process,
        IntPtr address, int informationClass, out AllocationInfo info, UIntPtr bytes, out UIntPtr written);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern bool K32QueryWorkingSetEx(SafeProcessHandle process,
        [In, Out] Page[] pages, uint bytes);
    [DllImport("kernel32.dll", ExactSpelling = true, SetLastError = true)]
    private static extern bool K32GetProcessMemoryInfo(SafeProcessHandle process,
        out CountersEx2 counters, uint bytes);

    public sealed class Counters {
        public long working_set_bytes, peak_working_set_bytes, private_resident_bytes,
            private_commit_bytes, shared_commit_bytes;
    }

    public sealed class Totals {
        public int allocations;
        public long committed_bytes, charge_bytes, resident_bytes, private_resident_bytes,
            executable_resident_bytes, writable_nonexec_resident_bytes;

        internal void Add(Totals other) {
            checked {
                allocations += other.allocations;
                committed_bytes += other.committed_bytes;
                charge_bytes += other.charge_bytes;
                resident_bytes += other.resident_bytes;
                private_resident_bytes += other.private_resident_bytes;
                executable_resident_bytes += other.executable_resident_bytes;
                writable_nonexec_resident_bytes += other.writable_nonexec_resident_bytes;
            }
        }

        internal void PageFlags(ulong flags, uint protect, long size) {
            // Only Valid pages define Shared. ShareCount is independent and can be zero.
            if ((flags & Valid) == 0) return;
            resident_bytes += size;
            if ((flags & Shared) == 0) private_resident_bytes += size;
            if ((protect & Execute) != 0) executable_resident_bytes += size;
            else if ((protect & Write) != 0) writable_nonexec_resident_bytes += size;
        }
    }

    public sealed class Snapshot {
        public Counters before, after;
        public int page_size, regions_visited;
        public Totals all = new Totals();
        public Dictionary<string, Totals> by_source = new Dictionary<string, Totals>();
        public Dictionary<string, Totals> private_by_commit = new Dictionary<string, Totals>();
        public Totals private_with_guard = new Totals();

        private static void Add(Dictionary<string, Totals> groups, string key, Totals entry) {
            if (!groups.TryGetValue(key, out var group)) groups.Add(key, group = new Totals());
            group.Add(entry);
        }

        internal void Record(string source, Totals totals, bool guarded) {
            all.Add(totals);
            Add(by_source, source, totals);
            if (source == "private") {
                Add(private_by_commit, SizeBin(totals.committed_bytes), totals);
                if (guarded) private_with_guard.Add(totals);
            }
        }
    }

    private static string SizeBin(long bytes) {
        if (bytes <= 64 * KiB) return "le_64_KiB";
        if (bytes <= 256 * KiB) return "gt_64_to_256_KiB";
        if (bytes <= MiB) return "gt_256_KiB_to_1_MiB";
        if (bytes <= 4 * MiB) return "gt_1_to_4_MiB";
        if (bytes <= 16 * MiB) return "gt_4_to_16_MiB";
        return "gt_16_MiB";
    }

    private static string Source(uint type, uint flags) {
        if (type == Private) return "private";
        if (type == Image) return "image";
        if (type != Mapped) throw new InvalidOperationException("Unexpected committed type.");
        // WIN32_MEMORY_REGION_INFORMATION.MappedDataFile and MappedPageFile.
        if ((flags & (1u << 1)) != 0) return "mapped_file";
        if ((flags & (1u << 3)) != 0) return "mapped_pagefile";
        return "mapped_other";
    }

    private static Counters ReadCounters(SafeProcessHandle handle) {
        uint bytes = (uint)Marshal.SizeOf<CountersEx2>();
        if (!K32GetProcessMemoryInfo(handle, out var c, bytes))
            throw new Win32Exception(Marshal.GetLastWin32Error());
        if (c.Size != bytes || c.WorkingSet == UIntPtr.Zero || c.PrivateUsage == UIntPtr.Zero ||
            c.PrivateWorkingSet == UIntPtr.Zero || c.WorkingSet.ToUInt64() < c.PrivateWorkingSet.ToUInt64() ||
            c.PeakWorkingSet.ToUInt64() < c.WorkingSet.ToUInt64())
            throw new InvalidOperationException("Incomplete PROCESS_MEMORY_COUNTERS_EX2.");
        return new Counters {
            working_set_bytes = checked((long)c.WorkingSet.ToUInt64()),
            peak_working_set_bytes = checked((long)c.PeakWorkingSet.ToUInt64()),
            private_resident_bytes = checked((long)c.PrivateWorkingSet.ToUInt64()),
            private_commit_bytes = checked((long)c.PrivateUsage.ToUInt64()),
            shared_commit_bytes = checked((long)c.SharedCommit)
        };
    }

    private static void CheckOwner(Process child, IntPtr hwnd) {
        if (child == null) throw new ArgumentNullException(nameof(child));
        child.Refresh();
        if (hwnd == IntPtr.Zero || child.HasExited ||
            GetWindowThreadProcessId(hwnd, out uint pid) == 0 || pid != child.Id ||
            child.MainWindowHandle != hwnd || child.MainWindowTitle != "Ferric Files")
            throw new InvalidOperationException("The release child or window changed.");
    }

    private static void CheckLayout() {
        if (IntPtr.Size != 8 || Marshal.SizeOf<SystemInfo>() != 48 || Marshal.SizeOf<Region>() != 48 ||
            Marshal.SizeOf<AllocationInfo>() != 32 || Marshal.SizeOf<Page>() != 16 ||
            Marshal.SizeOf<CountersEx2>() != 96)
            throw new PlatformNotSupportedException("Expected 64-bit Windows structure sizes.");
    }

    public static Snapshot Capture(Process child, IntPtr hwnd) {
        CheckLayout();
        CheckOwner(child, hwnd);
        var handle = child.SafeHandle;
        if (!IsWow64Process2(handle, out var guest, out var host))
            throw new Win32Exception(Marshal.GetLastWin32Error());
        if (guest != 0 || host != 0x8664)
            throw new PlatformNotSupportedException("Expected a native x64 Windows child.");
        GetNativeSystemInfo(out var system);
        long size = system.PageSize, limit = system.Maximum.ToInt64();
        if (size != Environment.SystemPageSize || size != 4096 || limit <= 0)
            throw new PlatformNotSupportedException("Unexpected virtual address range.");
        var pages = new Page[Batch];
        int stride = Marshal.SizeOf<Page>();
        var regionBytes = new UIntPtr((uint)Marshal.SizeOf<Region>());
        var infoBytes = new UIntPtr((uint)Marshal.SizeOf<AllocationInfo>());
        var clock = Stopwatch.StartNew();
        var result = new Snapshot { page_size = (int)size, before = ReadCounters(handle) };

        // VirtualQueryEx splits allocations at state/protection changes. Merge committed
        // runs sharing AllocationBase before bucketing, including across reserved gaps.
        var allocations = new Dictionary<IntPtr, (string source, Totals totals, bool guard)>();
        long examined = 0;
        for (long address = system.Minimum.ToInt64(); address <= limit;) {
            if (++result.regions_visited > 100000 || clock.ElapsedMilliseconds > 8000)
                throw new TimeoutException("Exceeded region or query time limit.");
            // SAFETY: the process handle belongs to our child. All pointer values below
            // are numeric query keys only. This process never dereferences a child address.
            var read = VirtualQueryEx(handle, new IntPtr(address), out var region, regionBytes);
            if (read == UIntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
            long length = checked((long)region.Length.ToUInt64());
            if (read != regionBytes || region.Base.ToInt64() != address || length <= 0 ||
                length % size != 0 || length - 1 > limit + system.Granularity - address)
                throw new InvalidOperationException("Malformed virtual memory range.");
            address = checked(address + length);
            if (region.State == Free || region.State == Reserve) continue;
            if (region.State != Commit || region.AllocationBase == IntPtr.Zero ||
                region.AllocationBase.ToInt64() > region.Base.ToInt64())
                throw new InvalidOperationException("Unexpected allocation metadata.");
            examined = checked(examined + length);
            if (examined > 8 * 1024 * MiB)
                throw new InvalidOperationException("Exceeded the 8 GiB query limit.");

            if (!allocations.TryGetValue(region.AllocationBase, out var allocation)) {
                const int MemoryRegionInfo = 0;
                if (!QueryVirtualMemoryInformation(handle, region.Base, MemoryRegionInfo,
                    out var info, infoBytes, out var written))
                    throw new Win32Exception(Marshal.GetLastWin32Error());
                if (written != infoBytes || info.Base != region.AllocationBase)
                    throw new InvalidOperationException("Allocation changed during query.");
                var totals = new Totals { allocations = 1, charge_bytes = checked((long)info.Charge.ToUInt64()) };
                allocation = (Source(region.Type, info.Flags), totals, false);
            }
            allocation.totals.committed_bytes += length;
            allocation.guard |= (region.Protect & Guard) != 0;
            allocations[region.AllocationBase] = allocation;

            for (long offset = 0; offset < length;) {
                if (clock.ElapsedMilliseconds > 8000) throw new TimeoutException("Page query timeout.");
                int count = (int)Math.Min(Batch, (length - offset) / size);
                for (int i = 0; i < count; i++, offset += size)
                    pages[i].Address = new IntPtr(checked(region.Base.ToInt64() + offset));
                // SAFETY: only the initialized array prefix is submitted. Its byte count
                // fits DWORD and the SafeHandle remains alive across the call.
                if (!K32QueryWorkingSetEx(handle, pages, checked((uint)(count * stride))))
                    throw new Win32Exception(Marshal.GetLastWin32Error());
                for (int i = 0; i < count; i++)
                    allocation.totals.PageFlags(pages[i].Flags.ToUInt64(), region.Protect, size);
            }
        }
        result.after = ReadCounters(handle);
        CheckOwner(child, hwnd);
        foreach (var item in allocations.Values)
            result.Record(item.source, item.totals, item.guard);
        if (result.all.committed_bytes != examined || result.all.private_resident_bytes <= 0 ||
            !result.by_source.ContainsKey("image") || !result.by_source.ContainsKey("private"))
            throw new InvalidOperationException("Incomplete allocation accounting.");
        return result;
    }

    // Pure tests of the native layout, counters and grouping. Do not launch or open a process.
    public static void SelfTest() {
        CheckLayout();
        var pages = new Totals { allocations = 1, committed_bytes = 16384, charge_bytes = 16384 };
        pages.PageFlags(Shared, 0x04, 4096);                // not Valid
        pages.PageFlags(Valid | Shared, 0x20, 4096);       // shareable executable
        pages.PageFlags(Valid | 14, 0x04, 4096);           // private regardless of ShareCount
        pages.PageFlags(Valid, 0x40, 4096);                // executable writable
        var sample = new Snapshot();
        sample.Record("private", pages, true);
        sample.Record("image", pages, false);
        if (sample.all.allocations != 2 || sample.all.committed_bytes != 32768 ||
            sample.all.resident_bytes != 24576 || sample.all.private_resident_bytes != 16384 ||
            sample.all.executable_resident_bytes != 16384 ||
            sample.all.writable_nonexec_resident_bytes != 8192 ||
            sample.private_by_commit["le_64_KiB"].allocations != 1 ||
            sample.private_with_guard.resident_bytes != 12288 ||
            Source(Mapped, 2) != "mapped_file" || Source(Mapped, 8) != "mapped_pagefile" ||
            Source(Mapped, 16) != "mapped_other" || Source(Image, 4) != "image" ||
            Source(Private, 1) != "private")
            throw new InvalidOperationException("Metadata accounting regression.");
        foreach (long boundary in new [] { 64 * KiB, 256 * KiB, MiB, 4 * MiB, 16 * MiB })
            if (SizeBin(boundary - 4096) != SizeBin(boundary) || SizeBin(boundary) == SizeBin(boundary + 4096))
                throw new InvalidOperationException("Incorrect bin boundary.");
    }
}
