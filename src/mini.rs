//! The small window that stays in a corner of the screen, above all others.
use crate::{
    AppWindow, Player, memory, title_bar,
    window_state::{self, Placement},
};
use slint::{
    ComponentHandle,
    winit_030::{
        WinitWindowAccessor,
        winit::{dpi::LogicalSize, window::WindowLevel},
    },
};
#[cfg(windows)]
use std::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicIsize, AtomicU32, Ordering},
};

/// The longer side, in logical pixels.
const USUAL: f64 = 400.;
const SHORTEST: f64 = 240.;
const LONGEST: f64 = 1200.;
/// The same as in `ui/main.slint`.
const LEAST: (f64, f64) = (130., 100.);
const LEAST_IN_WINDOW: (f64, f64) = (840., 430.);
/// From the edges of the screen.
const GAP: f64 = 20.;

#[cfg(windows)]
const MONITOR_DEFAULTTONEAREST: u32 = 2;
#[cfg(windows)]
const GWLP_WNDPROC: i32 = -4;
#[cfg(windows)]
const SWP_NOZORDER: u32 = 4;
#[cfg(windows)]
const SWP_NOACTIVATE: u32 = 16;
#[cfg(windows)]
const WM_SIZING: u32 = 0x0214;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rect {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}
#[cfg(windows)]
#[repr(C)]
struct Monitor {
    size: u32,
    whole: Rect,
    work: Rect,
    flags: u32,
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn MonitorFromRect(place: *const Rect, flags: u32) -> *mut c_void;
    fn MonitorFromWindow(window: *mut c_void, flags: u32) -> *mut c_void;
    fn GetMonitorInfoW(monitor: *mut c_void, info: *mut Monitor) -> i32;
    fn GetWindowRect(window: *mut c_void, place: *mut Rect) -> i32;
    fn GetClientRect(window: *mut c_void, place: *mut Rect) -> i32;
    fn SetWindowPos(
        window: *mut c_void,
        after: *mut c_void,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
    fn SetWindowLongPtrW(window: *mut c_void, index: i32, value: isize) -> isize;
    fn CallWindowProcW(
        procedure: isize,
        window: *mut c_void,
        message: u32,
        first: usize,
        second: isize,
    ) -> isize;
}

#[cfg(windows)]
/// The width of the film divided by its height, while the window keeps to it. The bits of an `f32`.
static RATIO: AtomicU32 = AtomicU32::new(0);
#[cfg(windows)]
static PROCEDURE: AtomicIsize = AtomicIsize::new(0);

#[cfg(windows)]
/// Keeps the proportions of the film while an edge is dragged. `extra` is what the frame adds.
fn keep_ratio(edge: usize, place: &mut Rect, ratio: f32, extra: (i32, i32)) {
    // Windows counts: left, right, top, top left, top right, bottom, bottom left, bottom right.
    if matches!(edge, 3 | 6) {
        let height = (place.bottom - place.top - extra.1) as f32;
        place.right = place.left + (height * ratio).round() as i32 + extra.0;
        return;
    }
    let width = (place.right - place.left - extra.0) as f32;
    let height = (width / ratio).round() as i32 + extra.1;
    if matches!(edge, 4 | 5) {
        place.top = place.bottom - height;
    } else {
        place.bottom = place.top + height;
    }
}

#[cfg(windows)]
unsafe extern "system" fn procedure(
    window: *mut c_void,
    message: u32,
    first: usize,
    second: isize,
) -> isize {
    let ratio = f32::from_bits(RATIO.load(Ordering::Relaxed));
    if message == WM_SIZING && ratio > 0. {
        let (mut outer, mut inner) = (Rect::default(), Rect::default());
        // SAFETY: Windows passes a place that may be changed, and both others are valid.
        unsafe {
            GetWindowRect(window, &mut outer);
            GetClientRect(window, &mut inner);
            let extra = (
                outer.right - outer.left - inner.right,
                outer.bottom - outer.top - inner.bottom,
            );
            keep_ratio(first, &mut *(second as *mut Rect), ratio, extra);
        }
        return 1;
    }
    let before = PROCEDURE.load(Ordering::Relaxed);
    // SAFETY: the procedure that this one replaced, with its own arguments.
    unsafe { CallWindowProcW(before, window, message, first, second) }
}

#[cfg(windows)]
fn watch_edges(window: *mut c_void) {
    if PROCEDURE.load(Ordering::Relaxed) == 0 {
        // SAFETY: the window belongs to this thread, which handles no message meanwhile.
        let before =
            unsafe { SetWindowLongPtrW(window, GWLP_WNDPROC, procedure as *const () as isize) };
        PROCEDURE.store(before, Ordering::Relaxed);
    }
}

/// What the taskbar leaves of a monitor.
#[cfg(windows)]
pub(crate) fn work_area(monitor: *mut c_void) -> Option<Rect> {
    let mut info = Monitor {
        size: size_of::<Monitor>() as u32,
        whole: Rect::default(),
        work: Rect::default(),
        flags: 0,
    };
    // SAFETY: `info` is valid and knows its size.
    (unsafe { GetMonitorInfoW(monitor, &mut info) } != 0).then_some(info.work)
}

/// The size of the window for a film, when the longer side is given.
fn size(film: (f64, f64), long: f64, least: (f64, f64)) -> (f64, f64) {
    let (width, height) = if film.0 > 0. && film.1 > 0. {
        film
    } else {
        (16., 9.)
    };
    let factor = (long / width.max(height))
        .max(least.0 / width)
        .max(least.1 / height);
    ((width * factor).round(), (height * factor).round())
}

/// Keeps the lower right corner, and stays inside the screen.
fn put(corner: (i32, i32), size: (i32, i32), work: Rect) -> (i32, i32) {
    let within =
        |end: i32, length: i32, from: i32, to: i32| (end - length).min(to - length).max(from);
    (
        within(corner.0, size.0, work.left, work.right),
        within(corner.1, size.1, work.top, work.bottom),
    )
}

/// The same proportions, inside the screen.
#[cfg(any(target_os = "linux", test))]
fn fit((width, height): (i32, i32), work: Rect) -> (i32, i32) {
    let factor = (f64::from(work.right - work.left) / f64::from(width))
        .min(f64::from(work.bottom - work.top) / f64::from(height))
        .min(1.);
    let shorter = |side: i32| (f64::from(side) * factor).floor() as i32;
    (shorter(width), shorter(height))
}

fn set_least(ui: &AppWindow, (width, height): (f64, f64)) {
    // Slint does the same, but only with the next frame.
    ui.window().with_winit_window(|window| {
        window.set_min_inner_size(Some(LogicalSize::new(width, height)));
    });
}

fn set_level(ui: &AppWindow, above: bool) {
    let level = if above {
        WindowLevel::AlwaysOnTop
    } else {
        WindowLevel::Normal
    };
    ui.window()
        .with_winit_window(|window| window.set_window_level(level));
}

#[cfg(target_os = "linux")]
fn keep_proportions(ui: &AppWindow, size: Option<(i32, i32)>) {
    // Its answer shows that what winit has set before, in the same place, has arrived.
    let _ = window_state::now(ui);
    if let Some(window) = title_bar::handle(ui) {
        crate::desktop::keep_proportions(window as usize as u32, size);
    }
}

impl Player {
    pub fn toggle_mini(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if ui.get_mini() {
            self.leave_mini(&ui);
        } else if ui.get_loaded() {
            self.enter_mini(&ui);
        }
        self.wake();
    }

    fn enter_mini(&self, ui: &AppWindow) {
        #[cfg(windows)]
        let Some(handle) = title_bar::handle(ui) else {
            return;
        };
        // From here on the place of the usual window is left alone.
        self.window.update(ui);
        // Leaving full screen moves the window, which is noted once it is small.
        let place = self.mini.get().or_else(|| {
            let remember = self.memory.borrow().settings.remember_window;
            remember
                .then(|| window_state::saved_as("mini.txt"))
                .flatten()
        });
        let place = place.or_else(|| {
            #[cfg(windows)]
            // SAFETY: the window is alive.
            let work = work_area(unsafe { MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST) })?;
            #[cfg(target_os = "linux")]
            let work = {
                let now = window_state::now(ui)?;
                let (width, height) = (now.width as i32, now.height as i32);
                crate::desktop::work_area((now.x + width / 2, now.y + height / 2))?
            };
            let scale = f64::from(ui.window().scale_factor());
            let (side, gap) = ((USUAL * scale) as u32, (GAP * scale) as i32);
            Some(Placement {
                x: work.right - gap - side as i32,
                y: work.bottom - gap - side as i32,
                width: side,
                height: side,
                maximized: false,
            })
        });
        ui.set_mini(true);
        if ui.window().is_fullscreen() {
            ui.window().set_fullscreen(false);
            ui.set_fullscreen(false);
        }
        if ui.window().is_maximized() {
            ui.window().set_maximized(false);
        }
        set_least(ui, LEAST);
        #[cfg(windows)]
        watch_edges(handle);
        self.put_mini(ui, place);
        set_level(ui, true);
        self.mpv.set("panscan", "1");
    }

    /// Gives the window the proportions of the film.
    fn put_mini(&self, ui: &AppWindow, place: Option<Placement>) {
        let Some(place) = place else { return };
        let scale = f64::from(ui.window().scale_factor());
        let long = f64::from(place.width.max(place.height)) / scale;
        let film = self.size.get();
        let least = size(film, long.clamp(SHORTEST, LONGEST), LEAST);
        let size = (
            (least.0 * scale).round() as i32,
            (least.1 * scale).round() as i32,
        );
        let corner = (place.x + place.width as i32, place.y + place.height as i32);
        let wanted = Rect {
            left: corner.0 - size.0,
            top: corner.1 - size.1,
            right: corner.0,
            bottom: corner.1,
        };
        #[cfg(target_os = "linux")]
        let work = crate::desktop::work_area((
            (wanted.left + wanted.right) / 2,
            (wanted.top + wanted.bottom) / 2,
        ));
        #[cfg(windows)]
        // SAFETY: a valid place.
        let work = work_area(unsafe { MonitorFromRect(&wanted, MONITOR_DEFAULTTONEAREST) });
        #[cfg(target_os = "linux")]
        let size = work.map_or(size, |work| fit(size, work));
        let (x, y) = work.map_or((wanted.left, wanted.top), |work| put(corner, size, work));
        #[cfg(windows)]
        RATIO.store((size.0 as f32 / size.1 as f32).to_bits(), Ordering::Relaxed);
        #[cfg(target_os = "linux")]
        {
            // Window managers would rather keep to the least size than to the proportions.
            let least = self::size(film, 0., LEAST);
            ui.set_mini_least_width(least.0 as f32);
            ui.set_mini_least_height(least.1 as f32);
            set_least(ui, least);
            keep_proportions(ui, Some(size));
        }
        #[cfg(target_os = "linux")]
        window_state::put(
            ui,
            Placement {
                x,
                y,
                width: size.0 as u32,
                height: size.1 as u32,
                maximized: false,
            },
        );
        #[cfg(windows)]
        // winit would add a frame that the window does not have while it leaves full screen.
        if let Some(window) = title_bar::handle(ui) {
            // SAFETY: the window is alive.
            unsafe {
                SetWindowPos(
                    window,
                    ptr::null_mut(),
                    x,
                    y,
                    size.0,
                    size.1,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
        }
    }

    /// Another film, or this one turned.
    pub fn refit_mini(&self) {
        if let Some(ui) = self.ui.upgrade()
            && ui.get_mini()
        {
            self.put_mini(&ui, self.mini.get());
        }
    }

    pub fn leave_mini(&self, ui: &AppWindow) {
        if !ui.get_mini() {
            return;
        }
        #[cfg(windows)]
        RATIO.store(0, Ordering::Relaxed);
        self.save_mini();
        let place = self.window.get();
        set_least(ui, LEAST_IN_WINDOW);
        #[cfg(target_os = "linux")]
        keep_proportions(ui, None);
        ui.set_mini(false);
        if let Some(place) = place {
            window_state::put(ui, place);
        }
        set_level(ui, ui.get_pinned());
        for (name, value) in self.view_options(&self.view.borrow()) {
            self.mpv.set(name, &value);
        }
    }

    /// Notes where the small window is, after every move.
    pub fn note_place(&self, ui: &AppWindow) {
        self.window.update(ui);
        if ui.get_mini()
            && let Some(place) = window_state::now(ui)
        {
            self.mini.set(Some(place));
        }
    }

    pub fn save_mini(&self) {
        if self.memory.borrow().settings.remember_window
            && let (Some(folder), Some(place)) = (memory::folder(), self.mini.get())
        {
            let _ = std::fs::create_dir_all(&folder);
            let _ = std::fs::write(folder.join("mini.txt"), place.text());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_has_the_proportions_of_the_film() {
        assert_eq!(size((1920., 1080.), 400., LEAST), (400., 225.));
        assert_eq!(size((1080., 1920.), 400., LEAST), (225., 400.));
        // Never too small for its buttons.
        assert_eq!(size((2400., 1000.), 200., LEAST), (240., 100.));
        assert_eq!(size((0., 0.), 320., LEAST), (320., 180.));
    }

    #[test]
    fn a_large_window_fits_the_screen_in_its_proportions() {
        let work = Rect {
            left: 66,
            top: 32,
            right: 1920,
            bottom: 1080,
        };
        assert_eq!(fit((675, 1200), work), (589, 1048));
        assert_eq!(fit((400, 225), work), (400, 225));
    }

    #[cfg(windows)]
    #[test]
    fn edges_keep_the_proportions() {
        let start = Rect {
            left: 100,
            top: 100,
            right: 500,
            bottom: 325,
        };
        let drag = |edge, change: fn(&mut Rect)| {
            let mut place = start;
            change(&mut place);
            keep_ratio(edge, &mut place, 16. / 9., (0, 0));
            (place.left, place.top, place.right, place.bottom)
        };
        assert_eq!(drag(2, |p| p.right = 580), (100, 100, 580, 370));
        assert_eq!(drag(4, |p| p.left = 20), (20, 55, 500, 325));
        assert_eq!(drag(6, |p| p.bottom = 370), (100, 100, 580, 370));
    }

    #[test]
    fn it_stays_on_the_screen() {
        let work = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        assert_eq!(put((1900, 1020), (400, 225), work), (1500, 795));
        assert_eq!(put((2500, 2000), (400, 225), work), (1520, 815));
        assert_eq!(put((100, 100), (400, 225), work), (0, 0));
    }
}
