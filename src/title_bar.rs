//! The title bar Glissade draws in place of the system one, so the window reads as one surface.
use crate::AppWindow;
#[cfg(target_os = "linux")]
use slint::platform::{
    PointerEventButton,
    WindowEvent::{PointerExited, PointerReleased},
};
use slint::{
    ComponentHandle,
    winit_030::{
        WinitWindowAccessor,
        winit::{
            error::ExternalError,
            raw_window_handle::{HasWindowHandle, RawWindowHandle},
            window::{ResizeDirection, Window},
        },
    },
};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

pub type Handle = *mut std::ffi::c_void;

#[cfg(windows)]
const SM_CXDOUBLECLK: i32 = 36;
#[cfg(windows)]
const SM_CYDOUBLECLK: i32 = 37;
#[cfg(windows)]
const DWMWA_TRANSITIONS_FORCEDISABLED: u32 = 3;

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct Point {
    x: i32,
    y: i32,
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn GetDoubleClickTime() -> u32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
}
#[cfg(windows)]
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(window: Handle, attribute: u32, value: *const i32, size: u32) -> i32;
}

/// The order of the `resize-window` directions in `ui/title-bar.slint`.
const DIRECTIONS: [ResizeDirection; 8] = [
    ResizeDirection::North,
    ResizeDirection::South,
    ResizeDirection::West,
    ResizeDirection::East,
    ResizeDirection::NorthWest,
    ResizeDirection::NorthEast,
    ResizeDirection::SouthWest,
    ResizeDirection::SouthEast,
];

fn toggle_maximized(ui: &AppWindow) {
    let maximized = ui.window().is_maximized();
    ui.window().set_maximized(!maximized);
}

/// Windows moves the window itself once a drag starts, so the second press of a
/// double-click never reaches Slint as a click and is recognized here instead.
/// Presses are compared on the screen: a dragged window carries the pointer's window position along.
struct Presses(Cell<Option<(Instant, i32, i32)>>);

#[cfg(windows)]
fn cursor() -> (i32, i32) {
    let mut point = Point::default();
    // SAFETY: `point` is valid for the call.
    unsafe { GetCursorPos(&mut point) };
    (point.x, point.y)
}

#[cfg(target_os = "linux")]
fn cursor() -> (i32, i32) {
    crate::desktop::cursor().unwrap_or_default()
}

/// How soon the second press of a double-click follows, and the room for it.
#[cfg(windows)]
fn double_click() -> (Duration, i32, i32) {
    // SAFETY: plain queries of system settings.
    unsafe {
        (
            Duration::from_millis(u64::from(GetDoubleClickTime())),
            GetSystemMetrics(SM_CXDOUBLECLK),
            GetSystemMetrics(SM_CYDOUBLECLK),
        )
    }
}

/// The usual values of GNOME.
#[cfg(target_os = "linux")]
fn double_click() -> (Duration, i32, i32) {
    (Duration::from_millis(400), 10, 10)
}

impl Presses {
    fn is_double(&self, (x, y): (i32, i32)) -> bool {
        let now = Instant::now();
        let (limit, width, height) = double_click();
        let double = self.0.take().is_some_and(|(at, px, py)| {
            now - at <= limit && (x - px).abs() * 2 <= width && (y - py).abs() * 2 <= height
        });
        if !double {
            self.0.set(Some((now, x, y)));
        }
        double
    }
}

/// The window, once the system has made it.
pub fn handle(ui: &AppWindow) -> Option<Handle> {
    ui.window()
        .with_winit_window(|window| match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as Handle),
            RawWindowHandle::Xlib(handle) => Some(handle.window as usize as Handle),
            _ => None,
        })
        .flatten()
}

/// The window opens without an animation, which would only delay the video. Later ones are kept.
#[cfg(windows)]
pub fn animate_after_launch(ui: &AppWindow) {
    let weak = ui.as_weak();
    slint::Timer::single_shot(Duration::from_millis(500), move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let enabled = ui.window().with_winit_window(|window| {
            if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) {
                // SAFETY: the window is alive and the value is a BOOL.
                unsafe {
                    DwmSetWindowAttribute(
                        handle.hwnd.get() as Handle,
                        DWMWA_TRANSITIONS_FORCEDISABLED,
                        &0,
                        size_of::<i32>() as u32,
                    )
                };
            }
        });
        if enabled.is_none() {
            // The window is still being created.
            animate_after_launch(&ui);
        }
    });
}

/// Hands the window over to the system while the left button is held, to move or resize it.
pub fn drag(ui: &AppWindow, start: impl FnOnce(&Window) -> Result<(), ExternalError>) {
    let started = ui.window().with_winit_window(start);
    #[cfg(target_os = "linux")]
    if matches!(started, Some(Ok(()))) {
        let_go(ui);
    }
    #[cfg(windows)]
    let _ = started;
}

#[cfg(target_os = "linux")]
thread_local! {
    /// Slint's backend still waits for the button to be released, and passes over a pointer that leaves.
    static LET_GO: Cell<bool> = const { Cell::new(false) };
}

/// Under X11 the window manager keeps the release of the button to itself. Without one, everything
/// that is pressed later would go to the title bar. On Windows winit sends it.
#[cfg(target_os = "linux")]
fn let_go(ui: &AppWindow) {
    let weak = ui.as_weak();
    // Not while the press is still being handled.
    slint::Timer::single_shot(Duration::ZERO, move || {
        if let Some(ui) = weak.upgrade() {
            LET_GO.set(true);
            ui.window().dispatch_event(PointerReleased {
                // Outside, so that it is no click.
                position: slint::LogicalPosition::new(-1., -1.),
                button: PointerEventButton::Left,
            });
        }
    });
}

/// After a drag nothing under the pointer may stay lit once it leaves.
#[cfg(target_os = "linux")]
pub fn pointer_left(ui: &AppWindow) {
    if LET_GO.get() {
        ui.window().dispatch_event(PointerExited);
    }
}

/// The backend knows about the button again.
#[cfg(target_os = "linux")]
pub fn button_used() {
    LET_GO.set(false);
}

pub fn install(ui: &AppWindow) {
    let presses = Rc::new(Presses(Cell::new(None)));
    let weak = ui.as_weak();
    ui.on_drag_window(move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        if presses.is_double(cursor()) {
            toggle_maximized(&ui);
            return;
        }
        drag(&ui, |window| window.drag_window());
    });
    let weak = ui.as_weak();
    ui.on_resize_window(move |direction| {
        let Some(direction) = usize::try_from(direction)
            .ok()
            .and_then(|index| DIRECTIONS.get(index))
        else {
            return;
        };
        if let Some(ui) = weak.upgrade() {
            drag(&ui, |window| window.drag_resize_window(*direction));
        }
    });
    let weak = ui.as_weak();
    ui.on_window_menu(move |_x, _y| {
        if let Some(ui) = weak.upgrade() {
            #[cfg(windows)]
            ui.window().with_winit_window(|window| {
                window.show_window_menu(slint::winit_030::winit::dpi::LogicalPosition::new(_x, _y));
            });
            // winit does nothing here.
            #[cfg(target_os = "linux")]
            if let Some(window) = handle(&ui) {
                crate::desktop::show_window_menu(window as usize as u32);
            }
        }
    });
    let weak = ui.as_weak();
    ui.on_minimize_window(move || {
        if let Some(ui) = weak.upgrade() {
            ui.window().set_minimized(true);
        }
    });
    let weak = ui.as_weak();
    ui.on_toggle_maximized(move || {
        if let Some(ui) = weak.upgrade() {
            toggle_maximized(&ui);
        }
    });
    let weak = ui.as_weak();
    ui.on_close_window(move || {
        if let Some(ui) = weak.upgrade() {
            // Goes through the same check as closing from the taskbar or Alt+F4.
            ui.window()
                .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_second_press_nearby_is_a_double_click() {
        let presses = Presses(Cell::new(None));
        assert!(!presses.is_double((10, 10)));
        assert!(presses.is_double((11, 10)));
        // The pair is used up, so a third press starts over.
        assert!(!presses.is_double((11, 10)));
        // A window dragged away leaves the pointer elsewhere on the screen.
        assert!(!presses.is_double((300, 10)));
    }
}
