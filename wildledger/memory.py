"""Read-only access to the memory of the running Arena process.

The macOS approach (mach_vm_read, then freeing the copy in our own task) follows
NthPhantom10/MTGA-collection-exporter (MIT), see NOTICE.
Nothing here writes to the game.
"""
import ctypes
import subprocess
import sys

MAX_REGION = 256 * 1024 * 1024
MIN_PIECE = 64 * 1024


class ProcessNotFound(Exception):
    pass


class MacMemory:
    def __init__(self):
        found = subprocess.run(["pgrep", "-x", "MTGA"], capture_output=True, text=True).stdout.split()
        if not found:
            raise ProcessNotFound("Arena is not running.")
        lib = self.lib = ctypes.CDLL("/usr/lib/libSystem.dylib", use_errno=True)
        self.me = ctypes.c_uint.in_dll(lib, "mach_task_self_")
        u32, u64 = ctypes.c_uint32, ctypes.c_uint64
        lib.task_for_pid.argtypes = [u32, ctypes.c_int, ctypes.POINTER(u32)]
        lib.mach_vm_read.argtypes = [u32, u64, u64, ctypes.POINTER(ctypes.c_void_p), ctypes.POINTER(u32)]
        lib.mach_vm_deallocate.argtypes = [u32, ctypes.c_void_p, u64]
        lib.mach_vm_region.argtypes = [u32, ctypes.POINTER(u64), ctypes.POINTER(u64), ctypes.c_int,
                                       ctypes.c_void_p, ctypes.POINTER(u32), ctypes.POINTER(u32)]
        self.task = u32()
        if lib.task_for_pid(self.me, int(found[0]), ctypes.byref(self.task)) != 0:
            raise PermissionError("macOS only lets an administrator read another program: use sudo.")

    def regions(self):
        """(address, size) of every readable and writable region."""
        address, size = ctypes.c_uint64(0), ctypes.c_uint64(0)
        info = (ctypes.c_int * 9)()  # vm_region_basic_info_64; first field: protection
        while True:
            count, port = ctypes.c_uint32(9), ctypes.c_uint32(0)
            if self.lib.mach_vm_region(self.task, ctypes.byref(address), ctypes.byref(size), 9,
                                       info, ctypes.byref(count), ctypes.byref(port)) != 0:
                return
            if info[0] & 3 == 3:
                yield address.value, size.value
            address.value += size.value

    def read(self, address: int, length: int) -> bytes:
        pointer, got = ctypes.c_void_p(), ctypes.c_uint32()
        if self.lib.mach_vm_read(self.task, address, length, ctypes.byref(pointer), ctypes.byref(got)) == 0:
            try:
                return ctypes.string_at(pointer, got.value)
            finally:
                # The copy lives in OUR task: freeing it in Arena's would crash the game.
                self.lib.mach_vm_deallocate(self.me, pointer, got.value)
        if length <= MIN_PIECE:
            return b""
        half = length // 2
        return self.read(address, half) + self.read(address + half, length - half)


class _RegionInfo(ctypes.Structure):
    _fields_ = [("BaseAddress", ctypes.c_void_p), ("AllocationBase", ctypes.c_void_p),
                ("AllocationProtect", ctypes.c_uint32), ("PartitionId", ctypes.c_uint16),
                ("RegionSize", ctypes.c_size_t), ("State", ctypes.c_uint32),
                ("Protect", ctypes.c_uint32), ("Type", ctypes.c_uint32)]


class WindowsMemory:
    def __init__(self):
        if sys.maxsize <= 2 ** 32:
            raise ProcessNotFound("Use the 64-bit version of Python to read Arena.")
        found = subprocess.run(["tasklist", "/FI", "IMAGENAME eq MTGA.exe", "/FO", "CSV", "/NH"],
                               capture_output=True, text=True, errors="replace").stdout
        fields = found.strip().split('","')
        if len(fields) < 2 or not fields[1].isdigit():
            raise ProcessNotFound("Arena is not running.")
        k = self.kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        k.OpenProcess.restype = ctypes.c_void_p
        k.VirtualQueryEx.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t]
        k.VirtualQueryEx.restype = ctypes.c_size_t
        k.ReadProcessMemory.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p,
                                        ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t)]
        # PROCESS_QUERY_INFORMATION | PROCESS_VM_READ: no write access is requested.
        self.handle = k.OpenProcess(0x0400 | 0x0010, False, int(fields[1]))
        if not self.handle:
            raise PermissionError("Windows refused access to Arena: run as administrator.")

    def regions(self):
        address, info = 0, _RegionInfo()
        while self.kernel.VirtualQueryEx(self.handle, address, ctypes.byref(info), ctypes.sizeof(info)):
            base = info.BaseAddress or 0
            # Committed, read-write, not a guard page.
            if info.State == 0x1000 and info.Protect & 0xCC and not info.Protect & 0x100:
                yield base, info.RegionSize
            address = base + info.RegionSize

    def read(self, address: int, length: int) -> bytes:
        buffer, got = ctypes.create_string_buffer(length), ctypes.c_size_t()
        if self.kernel.ReadProcessMemory(self.handle, address, buffer, length, ctypes.byref(got)):
            return buffer.raw[:got.value]
        if length <= MIN_PIECE:
            return b""
        half = length // 2
        return self.read(address, half) + self.read(address + half, length - half)


def open_arena():
    if sys.platform == "darwin":
        return MacMemory()
    if sys.platform == "win32":
        return WindowsMemory()
    raise ProcessNotFound("Reading the collection is supported on macOS and Windows.")
