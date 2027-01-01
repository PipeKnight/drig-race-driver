//! Windows functions that several modules of this program call, declared
//! once: a second declaration with other types is a compiler error in the
//! checks (`clashing_extern_declarations`).

use core::ffi::{c_char, c_void};

#[repr(C)]
#[derive(Default)]
pub struct FileTime {
    low: u32,
    high: u32,
}

impl FileTime {
    /// 100 ns units.
    pub fn ticks(self) -> u64 {
        (u64::from(self.high) << 32) | u64::from(self.low)
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetCurrentProcess() -> isize;
    pub fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcessTimes(
        process: isize,
        creation: *mut FileTime,
        exit: *mut FileTime,
        kernel: *mut FileTime,
        user: *mut FileTime,
    ) -> i32;
}

/// A function of a system DLL that is loaded now and never unloaded; nothing when it is missing.
pub fn late_export(dll: &str, name: &core::ffi::CStr) -> Option<*mut c_void> {
    let dll: Vec<u16> = dll.encode_utf16().chain(Some(0)).collect();
    // SAFETY: two strings that end with a zero; the module stays loaded.
    let found = unsafe {
        let module = LoadLibraryW(dll.as_ptr());
        if module.is_null() {
            return None;
        }
        GetProcAddress(module, name.as_ptr())
    };
    (!found.is_null()).then_some(found)
}

/// Processor time of this process so far, kernel and user, in 100 ns units.
pub fn process_ticks() -> Option<u64> {
    let [mut c, mut e, mut k, mut u] = std::array::from_fn(|_| FileTime::default());
    // SAFETY: this process's pseudo handle and four out-pointers to locals.
    let ok = unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) } != 0;
    ok.then(|| k.ticks() + u.ticks())
}
