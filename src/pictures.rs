//! Where screenshots go: a folder of Glissade's own among the user's pictures.
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};

const PICTURES: Guid = Guid(
    0x33E2_8130,
    0x4E1E,
    0x4676,
    [0x83, 0x5A, 0x98, 0x39, 0x5C, 0x3B, 0xC3, 0xBB],
);

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetKnownFolderPath(
        folder: *const Guid,
        flags: u32,
        token: *mut std::ffi::c_void,
        path: *mut *mut u16,
    ) -> i32;
}
#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(memory: *mut std::ffi::c_void);
}

pub fn folder() -> Option<PathBuf> {
    if let Some(folder) = std::env::var_os("GLISSADE_DATA") {
        return Some(PathBuf::from(folder).join("pictures"));
    }
    let mut path = std::ptr::null_mut();
    // SAFETY: Windows fills `path` with a NUL-terminated string, which is freed once.
    unsafe {
        let result = SHGetKnownFolderPath(&PICTURES, 0, std::ptr::null_mut(), &mut path);
        let folder = (result == 0 && !path.is_null()).then(|| {
            let length = (0..).take_while(|index| *path.add(*index) != 0).count();
            OsString::from_wide(std::slice::from_raw_parts(path, length))
        });
        CoTaskMemFree(path.cast());
        folder.map(|folder| PathBuf::from(folder).join("Glissade"))
    }
}
