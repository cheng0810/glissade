//! Keeps the screen on and the computer awake while a film plays. mpv leaves this to whoever
//! owns the window.
use std::cell::Cell;

const CONTINUOUS: u32 = 0x8000_0000;
const SYSTEM_REQUIRED: u32 = 1;
const DISPLAY_REQUIRED: u32 = 2;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetThreadExecutionState(state: u32) -> u32;
}

/// Belongs to one thread, and Windows forgets the wish when that ends.
#[derive(Default)]
pub struct Awake(Cell<bool>);

impl Awake {
    pub fn keep(&self, awake: bool) {
        if self.0.replace(awake) != awake {
            let wish = if awake {
                CONTINUOUS | SYSTEM_REQUIRED | DISPLAY_REQUIRED
            } else {
                CONTINUOUS
            };
            // SAFETY: plain values.
            unsafe { SetThreadExecutionState(wish) };
        }
    }
}

/// Whether Windows holds this thread's wish. It tells the old state only when given a new one.
#[cfg(feature = "self-test")]
pub fn held() -> bool {
    // SAFETY: plain values, and the state is put back.
    unsafe {
        let state = SetThreadExecutionState(CONTINUOUS);
        SetThreadExecutionState(state | CONTINUOUS);
        state & DISPLAY_REQUIRED != 0
    }
}
