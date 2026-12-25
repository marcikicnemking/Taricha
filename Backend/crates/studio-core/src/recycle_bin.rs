//! The Windows recycle bin. Taricha calls this itself on Windows, and through the
//! window helper (screens_helper.rs) from WSL.

#[repr(C)]
struct FileOp { h: isize, what: u32, from: *const u16, to: *const u16, flags: u16, stopped: i32, names: isize, title: *const u16 }

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHFileOperationW(op: *mut FileOp) -> i32;
}

/// Puts a file or folder in the bin: 0, 1223 when the user said no, or what
/// went wrong. 0x4454: quiet, but Windows asks before it deletes something the
/// bin can't take.
pub fn put(path: &std::ffi::OsStr) -> i32 {
    use std::os::windows::ffi::OsStrExt;
    let from: Vec<u16> = path.encode_wide().chain([0, 0]).collect();
    let none = std::ptr::null();
    let mut op = FileOp { h: 0, what: 3, from: from.as_ptr(), to: none, flags: 0x4454, stopped: 0, names: 0, title: none };
    match unsafe { SHFileOperationW(&mut op) } {
        0 if op.stopped != 0 => 1223,
        code => code,
    }
}
