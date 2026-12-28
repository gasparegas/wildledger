//! Read-only access to the memory of the running Arena process.
//!
//! The macOS approach (mach_vm_read, then freeing the copy in our own task)
//! follows NthPhantom10/MTGA-collection-exporter (MIT), see NOTICE.
//! Nothing here writes to the game.
use crate::Memory;

const MIN_PIECE: u64 = 64 * 1024;

/// A block that cannot be read whole is read in halves, skipping the holes.
fn in_pieces(address: u64, length: u64, once: &dyn Fn(u64, u64) -> Option<Vec<u8>>) -> Vec<u8> {
    if let Some(data) = once(address, length) {
        return data;
    }
    if length <= MIN_PIECE {
        return Vec::new();
    }
    let half = length / 2;
    let mut data = in_pieces(address, half, once);
    data.extend(in_pieces(address + half, length - half, once));
    data
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;
    use std::process::Command;

    extern "C" {
        static mach_task_self_: u32;
        fn getuid() -> u32;
        fn geteuid() -> u32;
        fn setuid(uid: u32) -> i32;
        fn pid_for_task(task: u32, pid: *mut i32) -> i32;
        fn proc_pidinfo(pid: i32, flavor: i32, arg: u64, buffer: *mut u32, size: i32) -> i32;
        fn proc_pidpath(pid: i32, buffer: *mut u8, size: u32) -> i32;
        fn task_for_pid(own: u32, pid: i32, task: *mut u32) -> i32;
        fn mach_vm_read(task: u32, address: u64, size: u64, data: *mut usize, count: *mut u32) -> i32;
        fn mach_vm_deallocate(task: u32, address: u64, size: u64) -> i32;
        fn mach_vm_region(task: u32, address: *mut u64, size: *mut u64, flavor: i32, info: *mut i32,
                          count: *mut u32, object: *mut u32) -> i32;
    }

    /// (who started the program, whose rights it has now).
    pub fn ids() -> (u32, u32) {
        // SAFETY: both calls only read.
        unsafe { (getuid(), geteuid()) }
    }

    /// Real, effective and saved user are all this one: not a program with more rights.
    pub fn same_user(pid: i32, user: u32) -> bool {
        let mut info = [0u32; 34]; // struct proc_bsdinfo, 136 bytes
        // SAFETY: the buffer is as large as the size passed.
        let read = unsafe { proc_pidinfo(pid, 3, 0, info.as_mut_ptr(), 136) };
        read == 136 && [info[5], info[7], info[9]] == [user; 3]
    }

    pub fn program_name(pid: i32) -> Option<String> {
        let mut path = [0u8; 4096];
        // SAFETY: the buffer is as large as the size passed.
        let length = unsafe { proc_pidpath(pid, path.as_mut_ptr(), 4096) };
        let path = std::str::from_utf8(path.get(..usize::try_from(length).ok()?)?).ok()?;
        path.rsplit('/').next().filter(|n| !n.is_empty()).map(String::from)
    }

    struct Mac {
        task: u32,
        pid: i32,
    }

    fn arena_pid() -> Option<i32> {
        // Full path: this runs as administrator, so nothing may come from PATH.
        let mut pgrep = Command::new("/usr/bin/pgrep");
        pgrep.env_clear();
        // Started by a person: only their own game, never somebody else's process.
        let (real, _) = ids();
        if real != 0 {
            pgrep.args(["-U", &real.to_string()]);
        }
        let found = pgrep.args(["-x", "MTGA"]).output().ok()?;
        String::from_utf8_lossy(&found.stdout).split_whitespace().next()?.parse().ok()
    }

    impl Memory for Mac {
        fn regions(&self) -> Vec<(u64, u64)> {
            let mut out = Vec::new();
            let (mut address, mut size) = (0u64, 0u64);
            let mut info = [0i32; 9]; // vm_region_basic_info_64; first field: protection
            loop {
                let (mut count, mut object) = (9u32, 0u32);
                // SAFETY: every pointer is a live local of the size the call expects.
                let failed = unsafe {
                    mach_vm_region(self.task, &mut address, &mut size, 9, info.as_mut_ptr(), &mut count, &mut object)
                };
                if failed != 0 {
                    return out;
                }
                if info[0] & 3 == 3 {
                    out.push((address, size));
                }
                address += size;
            }
        }

        fn alive(&self) -> bool {
            arena_pid() == Some(self.pid)
        }

        fn read(&self, address: u64, length: u64) -> Vec<u8> {
            in_pieces(address, length, &|address, length| {
                let (mut data, mut count) = (0usize, 0u32);
                // SAFETY: on success `data` points at `count` bytes mapped into our own task.
                unsafe {
                    if mach_vm_read(self.task, address, length, &mut data, &mut count) != 0 {
                        return None;
                    }
                    let copy = std::slice::from_raw_parts(data as *const u8, count as usize).to_vec();
                    // The copy lives in OUR task: freeing it in Arena's would crash the game.
                    mach_vm_deallocate(mach_task_self_, data as u64, u64::from(count));
                    Some(copy)
                }
            })
        }
    }

    pub fn open_arena() -> Result<Box<dyn Memory>, &'static str> {
        let pid = arena_pid().ok_or("arena_not_running")?;
        let mut task = 0;
        // SAFETY: `task` is a live local.
        if unsafe { task_for_pid(mach_task_self_, pid, &mut task) } != 0 {
            return Err("no_access");
        }
        // The rights were only needed to get hold of the game: give them up.
        let (real, effective) = ids();
        // SAFETY: plain calls; afterwards nothing here is privileged, for good.
        if real != 0 && effective == 0 && unsafe { setuid(real) != 0 || setuid(0) == 0 } {
            return Err("no_access");
        }
        // Started by a person: a name can be faked and a process number reused,
        // so ask the process actually held who it is, before reading anything.
        if real != 0 {
            let mut held = 0;
            // SAFETY: `held` is a live local.
            if unsafe { pid_for_task(task, &mut held) } != 0
                || !same_user(held, real)
                || program_name(held).as_deref() != Some("MTGA")
            {
                return Err("no_access");
            }
        }
        Ok(Box::new(Mac { task, pid }))
    }
}

#[cfg(windows)]
mod system {
    use super::*;
    use std::ffi::c_void;
    use std::process::Command;

    #[repr(C)]
    #[derive(Default)]
    struct RegionInfo {
        base: usize,
        allocation_base: usize,
        allocation_protect: u32,
        partition: u16,
        size: usize,
        state: u32,
        protect: u32,
        kind: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn VirtualQueryEx(process: *mut c_void, address: usize, info: *mut RegionInfo, size: usize) -> usize;
        fn GetExitCodeProcess(process: *mut c_void, code: *mut u32) -> i32;
        fn ReadProcessMemory(process: *mut c_void, address: usize, buffer: *mut u8, size: usize, read: *mut usize) -> i32;
    }

    // The handle is closed by Windows when this short-lived program exits.
    struct Windows {
        handle: *mut c_void,
    }

    impl Memory for Windows {
        fn regions(&self) -> Vec<(u64, u64)> {
            let mut out = Vec::new();
            let mut address = 0usize;
            let mut info = RegionInfo::default();
            // SAFETY: `info` is a live local and its size is passed along.
            while unsafe { VirtualQueryEx(self.handle, address, &mut info, std::mem::size_of::<RegionInfo>()) } != 0 {
                // Committed, read-write, not a guard page.
                if info.state == 0x1000 && info.protect & 0xCC != 0 && info.protect & 0x100 == 0 {
                    out.push((info.base as u64, info.size as u64));
                }
                address = info.base + info.size;
            }
            out
        }

        fn alive(&self) -> bool {
            let mut code = 0;
            // SAFETY: `code` is a live local. 259 means the process has not exited.
            unsafe { GetExitCodeProcess(self.handle, &mut code) != 0 && code == 259 }
        }

        fn read(&self, address: u64, length: u64) -> Vec<u8> {
            in_pieces(address, length, &|address, length| {
                let mut buffer = vec![0u8; length as usize];
                let mut got = 0;
                // SAFETY: the buffer holds `length` bytes.
                let ok = unsafe {
                    ReadProcessMemory(self.handle, address as usize, buffer.as_mut_ptr(), buffer.len(), &mut got)
                };
                (ok != 0).then(|| {
                    buffer.truncate(got);
                    buffer
                })
            })
        }
    }

    pub fn open_arena() -> Result<Box<dyn Memory>, &'static str> {
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let found = Command::new(format!(r"{system}\System32\tasklist.exe"))
            .args(["/FI", "IMAGENAME eq MTGA.exe", "/FO", "CSV", "/NH"])
            .output().map_err(|_| "arena_not_running")?;
        let pid: u32 = String::from_utf8_lossy(&found.stdout).split("\",\"").nth(1)
            .and_then(|p| p.parse().ok()).ok_or("arena_not_running")?;
        // PROCESS_QUERY_INFORMATION | PROCESS_VM_READ: no write access is requested.
        // SAFETY: plain call with numbers only.
        let handle = unsafe { OpenProcess(0x0400 | 0x0010, 0, pid) };
        if handle.is_null() {
            return Err("no_access");
        }
        Ok(Box::new(Windows { handle }))
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod system {
    use super::*;

    pub fn open_arena() -> Result<Box<dyn Memory>, &'static str> {
        Err("arena_not_running")
    }
}

pub use system::open_arena;
#[cfg(target_os = "macos")]
pub use system::{program_name, same_user};

/// (who started the program, whose rights it has now).
pub fn ids() -> (u32, u32) {
    #[cfg(target_os = "macos")]
    return system::ids();
    #[cfg(not(target_os = "macos"))]
    (0, 0)
}
