//! Hands a video to the window that is already open, through a named pipe.
use crate::memory;
use std::{
    ffi::c_void,
    io::{Read, Write},
    os::windows::io::FromRawHandle,
    path::Path,
    time::Duration,
};

const PIPE_ACCESS_INBOUND: u32 = 1;
const PIPE_REJECT_REMOTE_CLIENTS: u32 = 8;
const PIPE_UNLIMITED_INSTANCES: u32 = 255;
const INVALID: *mut c_void = -1isize as *mut c_void;
const ERROR_PIPE_BUSY: i32 = 231;
const ANY_PROCESS: u32 = u32::MAX;
/// Far longer than any path.
const LONGEST: u64 = 256 * 1024;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateNamedPipeW(
        name: *const u16,
        open_mode: u32,
        pipe_mode: u32,
        instances: u32,
        output: u32,
        input: u32,
        timeout: u32,
        security: *const c_void,
    ) -> *mut c_void;
    fn ConnectNamedPipe(pipe: *mut c_void, overlapped: *mut c_void) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn AllowSetForegroundWindow(process: u32) -> i32;
}

/// One for each user, and for each folder of data that a test uses.
fn name() -> Option<String> {
    let folder = memory::folder()?.to_string_lossy().to_lowercase();
    let safe: String = folder
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    Some(format!(r"\\.\pipe\glissade-{safe}"))
}

/// Returns whether another window took the video.
pub fn hand_over(video: &Path) -> bool {
    let Ok(video) = std::path::absolute(video) else {
        return false;
    };
    let Some(name) = name() else { return false };
    let open = || std::fs::OpenOptions::new().write(true).open(&name);
    let mut pipe = open();
    // The window may be taking another video at this moment.
    for _ in 0..20 {
        if !matches!(&pipe, Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        pipe = open();
    }
    let Ok(mut pipe) = pipe else { return false };
    // Windows lets only the program that was just started bring a window to the front.
    // SAFETY: a plain value.
    unsafe { AllowSetForegroundWindow(ANY_PROCESS) };
    pipe.write_all(video.to_string_lossy().as_bytes()).is_ok()
}

/// Waits on a thread for videos from later launches.
pub fn listen(received: impl Fn(String) + Send + 'static) {
    let Some(name) = name() else { return };
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    std::thread::spawn(move || {
        loop {
            // SAFETY: the name ends with NUL. The file below owns the handle and closes it.
            let mut pipe = unsafe {
                let pipe = CreateNamedPipeW(
                    name.as_ptr(),
                    PIPE_ACCESS_INBOUND,
                    PIPE_REJECT_REMOTE_CLIENTS,
                    PIPE_UNLIMITED_INSTANCES,
                    0,
                    4096,
                    0,
                    std::ptr::null(),
                );
                if pipe == INVALID {
                    return;
                }
                ConnectNamedPipe(pipe, std::ptr::null_mut());
                std::fs::File::from_raw_handle(pipe)
            };
            let mut video = Vec::new();
            let _ = (&mut pipe).take(LONGEST).read_to_end(&mut video);
            if let Ok(video) = String::from_utf8(video)
                && !video.is_empty()
            {
                received(video);
            }
        }
    });
}
