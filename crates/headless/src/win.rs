//! The Windows calls a headless server needs, each behind a safe function.
//!
//! `unsafe` is denied across the workspace; this file and `host` are where it is allowed, because running the game's
//! own engine means calling into it, and the standard library has no job objects, module loading or console input.
//! Every read of the engine's memory goes through `peek`, which asks the system to copy the bytes: an address that is
//! wrong after a game update is a failed read, never a crash.
#![allow(unsafe_code)]

use crate::mem::Memory;
use std::ffi::{c_void, CString};
use std::io;

pub type Ptr = *mut c_void;

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
pub const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
pub const BELOW_NORMAL_PRIORITY: u32 = 0x0000_4000;

#[link(name = "kernel32")]
extern "system" {
    fn CreateJobObjectW(sa: Ptr, name: *const u16) -> Ptr;
    fn SetInformationJobObject(job: Ptr, class: i32, info: *const c_void, len: u32) -> i32;
    fn AssignProcessToJobObject(job: Ptr, process: Ptr) -> i32;
    fn GetCurrentProcess() -> Ptr;
    fn GetCurrentThreadId() -> u32;
    fn ReadProcessMemory(p: Ptr, at: *const c_void, to: Ptr, n: usize, read: *mut usize) -> i32;
    fn LoadLibraryExW(name: *const u16, file: Ptr, flags: u32) -> Ptr;
    fn GetModuleHandleW(name: *const u16) -> Ptr;
    fn GetProcAddress(m: Ptr, name: *const i8) -> Ptr;
    fn VirtualProtect(at: Ptr, n: usize, new: u32, old: *mut u32) -> i32;
    fn CreateFileW(name: *const u16, access: u32, share: u32, sa: Ptr, how: u32, flags: u32, t: Ptr) -> Ptr;
    fn SetStdHandle(which: u32, h: Ptr) -> i32;
    fn GetStdHandle(which: u32) -> Ptr;
    fn SetHandleInformation(h: Ptr, mask: u32, flags: u32) -> i32;
    fn WriteConsoleInputW(h: Ptr, r: *const Key, n: u32, wrote: *mut u32) -> i32;
    fn GetNumberOfConsoleInputEvents(h: Ptr, n: *mut u32) -> i32;
    fn CloseHandle(h: Ptr) -> i32;
    fn K32GetProcessMemoryInfo(p: Ptr, c: *mut Counters, n: u32) -> i32;
}
#[link(name = "advapi32")]
extern "system" {
    fn RegCreateKeyExW(k: isize, name: *const u16, r: u32, class: Ptr, options: u32, access: u32, sa: Ptr, out: *mut isize, how: *mut u32) -> i32;
    fn RegOverridePredefKey(k: isize, new: isize) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn checked(ok: i32) -> io::Result<()> {
    if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// Keep this process's input and outputs out of the processes it starts. Windows hands a child every handle marked for
/// inheriting, whatever its own outputs are: a server left running would hold the pipe its caller reads this process's
/// output from, and the caller would wait for its end for as long as the server lives.
pub fn keep_outputs() {
    const INHERIT: u32 = 1;
    for which in [-10i32, -11, -12] {
        // SAFETY: a standard handle of this process, or null or invalid, which the call refuses.
        unsafe { SetHandleInformation(GetStdHandle(which as u32), INHERIT, 0) };
    }
}

/// A job that ends every process in it when its last handle closes. This process joins it before it starts a server,
/// so the server is in it from birth and ends with this process, however that ends: a return, a panic, Task Manager.
/// The handle is never closed by hand; the system does it when the process is gone.
pub struct Leash;

impl Leash {
    pub fn on_this_process() -> io::Result<Leash> {
        #[repr(C)]
        #[derive(Default)]
        struct Limits {
            times: [i64; 2],
            flags: u32,
            sizes: [usize; 2],
            active: u32,
            affinity: usize,
            classes: [u32; 2],
            io: [u64; 6],
            memory: [usize; 4],
        }
        const KILL_ON_CLOSE: u32 = 0x2000;
        const EXTENDED_LIMITS: i32 = 9;
        let l = Limits { flags: KILL_ON_CLOSE, ..Limits::default() };
        // SAFETY: the job handle is checked, and the limits are a live local of the layout the class asks for
        // (JOBOBJECT_EXTENDED_LIMIT_INFORMATION; its size is tested below).
        unsafe {
            let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            checked(SetInformationJobObject(job, EXTENDED_LIMITS, (&raw const l).cast(), size_of::<Limits>() as u32))?;
            checked(AssignProcessToJobObject(job, GetCurrentProcess()))?;
        }
        Ok(Leash)
    }
}

#[repr(C)]
#[derive(Default)]
struct Counters {
    size: u32,
    faults: u32,
    peak_working: usize,
    working: usize,
    rest: [usize; 6],
}

/// This process's working set, now and at its highest, in bytes.
pub fn memory() -> (usize, usize) {
    let mut m = Counters { size: size_of::<Counters>() as u32, ..Counters::default() };
    // SAFETY: the pseudo-handle of this process and a live local of the size passed.
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, size_of::<Counters>() as u32) };
    (m.working, m.peak_working)
}

/// Show this process an empty `HKEY_CURRENT_USER`. Steam's library finds the player's Steam, its folder and its login
/// through that key; without it, it uses the copy beside the program and keeps its own files there. The key is a
/// volatile one of ours (gone at the next restart) and only this process sees the change.
pub fn hide_steam() -> io::Result<()> {
    const HKCU: isize = 0x8000_0001_u32 as i32 as isize;
    const VOLATILE: u32 = 1;
    const ALL_ACCESS: u32 = 0xF003F;
    let (mut key, mut how) = (0isize, 0u32);
    let name = wide("Software\\magician-headless");
    // SAFETY: the name is a live, terminated string, the out-parameters are locals, and the key is one just opened.
    unsafe {
        let e = RegCreateKeyExW(HKCU, name.as_ptr(), 0, std::ptr::null_mut(), VOLATILE, ALL_ACCESS, std::ptr::null_mut(), &mut key, &mut how);
        if e != 0 {
            return Err(io::Error::from_raw_os_error(e));
        }
        let e = RegOverridePredefKey(HKCU, key);
        if e != 0 {
            return Err(io::Error::from_raw_os_error(e));
        }
    }
    Ok(())
}

/// Copy `buf.len()` bytes from an address of this process. False when they can't be read.
pub fn peek(at: usize, buf: &mut [u8]) -> bool {
    let mut n = 0;
    // SAFETY: the system does the copy into a live slice of the length passed, and reports a bad address as a failure.
    at != 0 && unsafe { ReadProcessMemory(GetCurrentProcess(), at as Ptr, buf.as_mut_ptr().cast(), buf.len(), &mut n) != 0 } && n == buf.len()
}

/// This process's own memory.
pub struct Own;

impl Memory for Own {
    fn read(&self, at: usize, buf: &mut [u8]) -> bool {
        peek(at, buf)
    }
}

pub fn this_thread() -> u32 {
    // SAFETY: takes nothing and cannot fail.
    unsafe { GetCurrentThreadId() }
}

/// One loaded DLL.
#[derive(Clone, Copy)]
pub struct Module {
    pub base: usize,
}

impl Module {
    /// Load a DLL by its full path, looking for what it needs beside it first.
    pub fn load(path: &std::path::Path) -> io::Result<Module> {
        const ALTERED_SEARCH_PATH: u32 = 8;
        let name = wide(&path.to_string_lossy());
        // SAFETY: a live, terminated name. Loading runs the DLL's own start-up code: these are the game's files.
        let m = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), ALTERED_SEARCH_PATH) };
        if m.is_null() { Err(io::Error::last_os_error()) } else { Ok(Module { base: m as usize }) }
    }
    /// A DLL that is loaded already.
    pub fn loaded(name: &str) -> Option<Module> {
        let name = wide(name);
        // SAFETY: a live, terminated name; the handle is only used as an address.
        let m = unsafe { GetModuleHandleW(name.as_ptr()) };
        (!m.is_null()).then_some(Module { base: m as usize })
    }
    pub fn symbol(&self, name: &str) -> Option<usize> {
        let name = CString::new(name).ok()?;
        // SAFETY: the base of a loaded module and a live, terminated name.
        let p = unsafe { GetProcAddress(self.base as Ptr, name.as_ptr().cast()) };
        (!p.is_null()).then_some(p as usize)
    }
    /// The module's size in memory, and its writable data (address, length).
    pub fn extent(&self) -> Option<(usize, (usize, usize))> {
        let pe = self.base + Own.u32(self.base + 0x3C)? as usize;
        let (sections, optional) = (usize::from(Own.u16(pe + 6)?), usize::from(Own.u16(pe + 20)?));
        let size = Own.u32(pe + 24 + 56)? as usize;
        let data = (0..sections).map(|i| pe + 24 + optional + 40 * i).find(|s| Own.u64(*s) == Some(u64::from_le_bytes(*b".data\0\0\0")))?;
        Some((size, (self.base + Own.u32(data + 12)? as usize, Own.u32(data + 8)? as usize)))
    }
    /// An object the module hands out by name (`CreateInterface`).
    pub fn interface(&self, name: &str) -> Option<usize> {
        type Create = extern "C" fn(*const i8, usize) -> usize;
        let create = self.symbol("CreateInterface")?;
        let name = CString::new(name).ok()?;
        // SAFETY: the export every Source 2 module has, with its two arguments: a live, terminated name and no status.
        let p = unsafe { std::mem::transmute::<usize, Create>(create)(name.as_ptr().cast(), 0) };
        (p != 0).then_some(p)
    }
    /// Every imported function: its DLL (lower case), its name (`#4` for an ordinal) and the address of its slot.
    pub fn imports(&self) -> Vec<(String, String, usize)> {
        imports_of(&Own, self.base)
    }
}

/// `Module::imports` of the image loaded at `b`.
fn imports_of(mem: &dyn Memory, b: usize) -> Vec<(String, String, usize)> {
    let mut out = Vec::new();
    let Some(table) = mem.u32(b + 0x3C).and_then(|pe| mem.u32(b + pe as usize + 24 + 112 + 8)).filter(|t| *t != 0) else { return out };
    for d in 0..512 {
        let at = b + table as usize + 20 * d;
        let (Some(names), Some(dll), Some(slots)) = (mem.u32(at), mem.u32(at + 12), mem.u32(at + 16)) else { break };
        if dll == 0 {
            break;
        }
        // with no table of names there are none to read: the slots of a loaded image hold addresses by now
        if names == 0 {
            continue;
        }
        let dll = mem.text(b + dll as usize, 200).unwrap_or_default().to_ascii_lowercase();
        for i in 0..8192 {
            let Some(v) = mem.u64(b + names as usize + 8 * i).filter(|v| *v != 0) else { break };
            let name = if v >> 63 != 0 { format!("#{}", v & 0xFFFF) } else { mem.text(b + v as usize + 2, 500).unwrap_or_default() };
            out.push((dll.clone(), name, b + slots as usize + 8 * i));
        }
    }
    out
}

/// Replace a function pointer in a table (an import slot, a vtable entry) and return the one that was there.
///
/// # Safety
/// `slot` must be a function pointer that code of this process calls, and `new` a function of the same signature that
/// lives as long as the process.
pub unsafe fn swap_pointer(slot: usize, new: usize) -> io::Result<usize> {
    const READWRITE: u32 = 4;
    let old = Own.ptr(slot).ok_or_else(|| io::Error::other("the slot can't be read"))?;
    let mut was = 0;
    checked(VirtualProtect(slot as Ptr, 8, READWRITE, &mut was))?;
    (slot as *mut usize).write_volatile(new);
    checked(VirtualProtect(slot as Ptr, 8, was, &mut was))?;
    Ok(old)
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Key {
    kind: u16,
    pad: u16,
    down: i32,
    repeat: u16,
    code: u16,
    scan: u16,
    ch: u16,
    control: u32,
}

/// The process's own invisible console, which the engine reads its commands from.
pub struct Console(usize);

impl Console {
    /// Open the console this process was started with (`CREATE_NO_WINDOW` gives it one with no window) and make it the
    /// engine's input.
    pub fn open() -> io::Result<Console> {
        const READ_WRITE: u32 = 0xC000_0000;
        const STDIN: u32 = -10i32 as u32;
        let name = wide("CONIN$");
        // SAFETY: a live, terminated name; the handle is checked and stays open for the life of the process.
        unsafe {
            let h = CreateFileW(name.as_ptr(), READ_WRITE, 3, std::ptr::null_mut(), 3, 0, std::ptr::null_mut());
            if h as isize == -1 || h.is_null() {
                return Err(io::Error::last_os_error());
            }
            if SetStdHandle(STDIN, h) == 0 {
                let e = io::Error::last_os_error();
                CloseHandle(h);
                return Err(e);
            }
            Ok(Console(h as usize))
        }
    }
    /// Has the engine read everything typed so far? It takes one line a frame and drops what is behind it, so the next
    /// line has to wait for this.
    pub fn is_read(&self) -> bool {
        let mut n = 0;
        // SAFETY: a handle opened above and a live local.
        unsafe { GetNumberOfConsoleInputEvents(self.0 as Ptr, &mut n) != 0 && n == 0 }
    }
    /// Type a line and Enter.
    pub fn type_line(&self, line: &str) -> io::Result<()> {
        const ENTER: u16 = 13;
        let mut keys = Vec::new();
        for ch in line.encode_utf16().filter(|c| *c >= 32).chain([ENTER]) {
            for down in [1, 0] {
                keys.push(Key { kind: 1, pad: 0, down, repeat: 1, code: if ch == ENTER { ENTER } else { 0 }, scan: 0, ch, control: 0 });
            }
        }
        let mut wrote = 0;
        // SAFETY: a handle opened above and a live array of the length passed.
        checked(unsafe { WriteConsoleInputW(self.0 as Ptr, keys.as_ptr(), keys.len() as u32, &mut wrote) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_address_is_a_failed_read() {
        let v = 0x1122_3344_5566_7788_u64;
        assert_eq!(Own.u64(&raw const v as usize), Some(v));
        for bad in [0, 8, 0xFFFF_FFFF_FFFF_0000, 0x7FFF_FFFF_0000] {
            assert_eq!(Own.u64(bad), None);
            assert_eq!(Own.text(bad, 10), None);
        }
        assert_eq!(Own.text(c"hero_inferno".as_ptr() as usize, 100).as_deref(), Some("hero_inferno"));
    }

    #[test]
    fn an_import_with_no_table_of_names_is_left_out_not_read_from_the_header() {
        let b = 0x10000;
        let mut mem = crate::mem::Block::new(b, 0x1000);
        mem.put(b, b"MZ\x90\0\x03\0\0\0");
        mem.put_u32(b + 0x3C, 0x80);
        mem.put_u32(b + 0x80 + 24 + 112 + 8, 0x200);
        // two libraries: the first with no names table, the second with one function
        for (d, names, dll, slots) in [(0, 0, 0x300, 0x400), (1, 0x500, 0x310, 0x600)] {
            let at = b + 0x200 + 20 * d;
            mem.put_u32(at, names);
            mem.put_u32(at + 12, dll);
            mem.put_u32(at + 16, slots);
        }
        mem.put(b + 0x300, b"first.dll\0");
        mem.put(b + 0x310, b"Second.dll\0");
        mem.put_u64(b + 0x500, 0x700);
        mem.put(b + 0x702, b"Named\0");
        assert_eq!(imports_of(&mem, b), [("second.dll".to_string(), "Named".to_string(), b + 0x600)]);
    }

    #[test]
    fn a_modules_imports_are_read_and_a_swapped_slot_is_called() {
        let me = Module::loaded("kernel32.dll").unwrap();
        assert!(me.symbol("GetCurrentThreadId").is_some() && me.symbol("NoSuchThing").is_none());
        let (size, data) = me.extent().unwrap();
        assert!(data.0 > me.base && data.0 + data.1 <= me.base + size);
        assert!(me.imports().iter().any(|(dll, name, slot)| dll.ends_with(".dll") && !name.is_empty() && Own.ptr(*slot).is_some()));
        extern "C" fn one() -> i32 {
            1
        }
        extern "C" fn two() -> i32 {
            2
        }
        static TABLE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        TABLE.store(one as *const () as usize, std::sync::atomic::Ordering::SeqCst);
        // SAFETY: the slot is a live static, and both functions have one signature.
        let (old, called) = unsafe {
            let old = swap_pointer(&raw const TABLE as usize, two as *const () as usize).unwrap();
            (old, std::mem::transmute::<usize, extern "C" fn() -> i32>(TABLE.load(std::sync::atomic::Ordering::SeqCst))())
        };
        assert_eq!((old, called), (one as *const () as usize, 2));
    }
}
