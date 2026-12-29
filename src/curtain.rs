//! The first picture of a film where the window will be, while OpenGL still starts.
//!
//! OpenGL takes about 250 ms to load, and nothing can be drawn into the window before. The picture
//! is decoded much sooner. So a plain window without OpenGL shows it at the same place, looking the
//! same, until the real one lies on it.
use crate::{
    glass::{self, Area},
    mini::{Rect, work_area},
    still::Still,
    title_bar::Handle,
    window_state::Placement,
};
use std::{
    ffi::c_void,
    mem::MaybeUninit,
    ptr,
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};

/// As in `ui/main.slint`.
const TITLE: f32 = 32.;
const BAR: f32 = 76.;
/// winit moves the inside of a window down by this much, for its shadow.
const SHADOW: i32 = 1;
/// The real window failed to open by then.
const LIMIT: Duration = Duration::from_secs(3);
/// How often it answers other programs.
const ANSWER: Duration = Duration::from_millis(10);
/// The colors for the bars are taken from squares of the picture of this size, in pixels. Smoothed
/// this often, they are blurred as much as the glass is.
const CELL: usize = 16;
const SMOOTH: usize = 4;

const CLASS: &[u16] = &[
    71, 108, 105, 115, 115, 97, 100, 101, 67, 117, 114, 116, 97, 105, 110, 0,
];
const WS_POPUP: u32 = 0x8000_0000;
/// Layered, never active, and not in the taskbar.
const EXTENDED: u32 = 0x0008_0000 | 0x0800_0000 | 0x80;
const ULW_OPAQUE: u32 = 4;
/// Neither moves, resizes nor activates it, but shows it.
const SHOW: u32 = 0x1 | 0x2 | 0x10 | 0x40;
const PM_REMOVE: u32 = 1;
const IDC_ARROW: usize = 32512;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point {
    x: i32,
    y: i32,
}
#[repr(C)]
struct WindowClass {
    style: u32,
    procedure: unsafe extern "system" fn(Handle, u32, usize, isize) -> isize,
    extra: [i32; 2],
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu: *const u16,
    name: *const u16,
}
#[repr(C)]
struct Message {
    window: Handle,
    kind: u32,
    first: usize,
    second: isize,
    time: u32,
    at: Point,
}
#[repr(C)]
#[derive(Default)]
struct BitmapHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    compression: u32,
    rest: [u32; 6],
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(class: *const WindowClass) -> u16;
    fn LoadCursorW(instance: Handle, name: usize) -> Handle;
    fn CreateWindowExW(
        extended: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Handle,
        menu: Handle,
        instance: Handle,
        data: *mut c_void,
    ) -> Handle;
    fn DefWindowProcW(window: Handle, message: u32, first: usize, second: isize) -> isize;
    fn DestroyWindow(window: Handle) -> i32;
    fn SetWindowPos(window: Handle, after: Handle, x: i32, y: i32, w: i32, h: i32, how: u32)
    -> i32;
    fn UpdateLayeredWindow(
        window: Handle,
        screen: Handle,
        at: *const Point,
        size: *const Point,
        source: Handle,
        from: *const Point,
        key: u32,
        blend: *const c_void,
        how: u32,
    ) -> i32;
    fn GetDpiForWindow(window: Handle) -> u32;
    fn PeekMessageW(message: *mut Message, window: Handle, from: u32, to: u32, how: u32) -> i32;
    fn DispatchMessageW(message: *const Message) -> isize;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(other: Handle) -> Handle;
    fn DeleteDC(context: Handle) -> i32;
    fn CreateDIBSection(
        context: Handle,
        header: *const BitmapHeader,
        usage: u32,
        bits: *mut *mut u32,
        section: Handle,
        offset: u32,
    ) -> Handle;
    fn SelectObject(context: Handle, object: Handle) -> Handle;
    fn DeleteObject(object: Handle) -> i32;
}
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmFlush() -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
}

/// Where the window will be, and how its bars look.
pub struct Place {
    pub placement: Placement,
    pub glass: bool,
}

/// Whether the real window is there, or none is to come.
#[derive(Default)]
pub struct Opened(Mutex<bool>, Condvar);

impl Opened {
    pub fn tell(&self) {
        *self.0.lock().expect("no panics while locked") = true;
        self.1.notify_all();
    }
    fn already(&self) -> bool {
        *self.0.lock().expect("no panics while locked")
    }
    /// Whether it is by then.
    fn within(&self, time: Duration) -> bool {
        let opened = self.0.lock().expect("no panics while locked");
        let result = self.1.wait_timeout_while(opened, time, |opened| !*opened);
        *result.expect("no panics while locked").0
    }
}

/// Belongs to the thread that shows it.
pub struct Curtain(Handle);

impl Curtain {
    pub fn show(still: &Still, place: &Place, opened: &Opened) -> Option<Self> {
        let Rect {
            left,
            top,
            right,
            bottom,
        } = rect(&place.placement)?;
        let size = Point {
            x: right - left,
            y: bottom - top,
        };
        // SAFETY: the structures outlive the calls, and the window gets a procedure of its own.
        let curtain = unsafe {
            let instance = GetModuleHandleW(ptr::null());
            RegisterClassW(&WindowClass {
                style: 0,
                procedure: DefWindowProcW,
                extra: [0; 2],
                instance,
                icon: ptr::null_mut(),
                cursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                background: ptr::null_mut(),
                menu: ptr::null(),
                name: CLASS.as_ptr(),
            });
            let none = ptr::null_mut();
            let window = CreateWindowExW(
                EXTENDED,
                CLASS.as_ptr(),
                ptr::null(),
                WS_POPUP,
                left,
                top,
                size.x,
                size.y,
                none,
                none,
                instance,
                none,
            );
            (!window.is_null()).then_some(Self(window))?
        };
        // SAFETY: the window is alive.
        let scale = unsafe { GetDpiForWindow(curtain.0) } as f32 / 96.;
        let pixels = paint(
            still,
            (size.x as usize, size.y as usize),
            scale,
            place.glass,
        );
        if opened.already() || !curtain.fill(&pixels, size) {
            return None;
        }
        #[cfg(feature = "self-test")]
        crate::self_test::keep_curtain((size.x, size.y), &pixels);
        // SAFETY: as above.
        unsafe { SetWindowPos(curtain.0, ptr::null_mut(), 0, 0, 0, 0, SHOW) };
        Some(curtain)
    }

    fn fill(&self, pixels: &[u32], size: Point) -> bool {
        let header = BitmapHeader {
            size: size_of::<BitmapHeader>() as u32,
            width: size.x,
            // From the top.
            height: -size.y,
            planes: 1,
            bits: 32,
            ..Default::default()
        };
        let mut bits = ptr::null_mut();
        // SAFETY: the bitmap has one value for every pixel, and is freed once.
        unsafe {
            let context = CreateCompatibleDC(ptr::null_mut());
            let none = ptr::null_mut();
            let bitmap = CreateDIBSection(context, &header, 0, &mut bits, none, 0);
            let mut done = false;
            if !bitmap.is_null() {
                ptr::copy_nonoverlapping(pixels.as_ptr(), bits, pixels.len());
                let old = SelectObject(context, bitmap);
                done = UpdateLayeredWindow(
                    self.0,
                    ptr::null_mut(),
                    ptr::null(),
                    &size,
                    context,
                    &Point::default(),
                    0,
                    ptr::null(),
                    ULW_OPAQUE,
                ) != 0;
                SelectObject(context, old);
                DeleteObject(bitmap);
            }
            DeleteDC(context);
            done
        }
    }

    /// Other programs that ask the window for something would wait for the answer.
    fn answer(&self) {
        let mut message = MaybeUninit::uninit();
        // SAFETY: the window belongs to this thread, and a message is there when it says so.
        unsafe {
            while PeekMessageW(message.as_mut_ptr(), self.0, 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(message.as_ptr());
            }
        }
    }

    /// Stays until the real window has been on the screen for a moment.
    pub fn wait(self, opened: &Opened) {
        let until = Instant::now() + LIMIT;
        while !opened.within(ANSWER) && Instant::now() < until {
            self.answer();
        }
        // SAFETY: waits for the desktop to be drawn, at most for a frame.
        unsafe { DwmFlush() };
    }
}

impl Drop for Curtain {
    fn drop(&mut self) {
        // SAFETY: made by this thread, and destroyed once.
        unsafe { DestroyWindow(self.0) };
    }
}

/// A maximized window fills what the taskbar leaves.
fn rect(placement: &Placement) -> Option<Rect> {
    let (width, height) = (placement.width as i32, placement.height as i32);
    if placement.maximized {
        return work_area(placement.monitor());
    }
    let top = placement.y + SHADOW;
    Some(Rect {
        left: placement.x,
        top,
        right: placement.x + width,
        bottom: top + height,
    })
}

fn pixel(color: [f32; 3]) -> u32 {
    let [red, green, blue] = color.map(|part| part.clamp(0., 255.) as u32);
    red << 16 | green << 8 | blue
}

/// The picture between the bars, just as `video.rs` and `glass.rs` draw it.
fn paint(still: &Still, (width, height): (usize, usize), scale: f32, glass: bool) -> Vec<u32> {
    let mut pixels = vec![0; width * height];
    let (above, below) = (
        (TITLE * scale).round() as usize,
        (BAR * scale).round() as usize,
    );
    let Some(room) = height.checked_sub(above + below).filter(|room| *room > 0) else {
        return pixels;
    };
    let whole = Area {
        x: 0.,
        y: 0.,
        width: width as f32,
        height: room as f32,
    };
    let place = glass::fit(whole, Some(still.size));
    let (left, right) = (
        place.x.round() as usize,
        (place.x + place.width).round() as usize,
    );
    let (top, bottom) = (
        place.y.round() as usize,
        (place.y + place.height).round() as usize,
    );
    let (across, down) = (right.min(width) - left, bottom.min(room) - top);
    if across == 0 || down == 0 {
        return pixels;
    }

    let (wide, high) = (
        still.picture.width() as usize,
        still.picture.height() as usize,
    );
    let from = still.picture.as_bytes();
    // Like OpenGL's linear filter, with eight bits for the part between two pixels.
    let between = |index: usize, count: usize, size: usize| {
        let at = ((index as f32 + 0.5) * size as f32 / count as f32 - 0.5).max(0.);
        let first = (at as usize).min(size - 1);
        (
            first,
            (first + 1).min(size - 1),
            ((at - first as f32) * 256.) as u32,
        )
    };
    let columns: Vec<_> = (0..across).map(|x| between(x, across, wide)).collect();
    for y in 0..down {
        let (first, second, part) = between(y, down, high);
        let line = |row: usize| &from[row * wide * 4..][..wide * 4];
        let (first, second) = (line(first), line(second));
        let row = &mut pixels[(above + top + y) * width + left..][..across];
        for (pixel, &(a, b, aside)) in row.iter_mut().zip(&columns) {
            let mix = |channel: usize| {
                let of = |line: &[u8]| {
                    u32::from(line[a * 4 + channel]) * (256 - aside)
                        + u32::from(line[b * 4 + channel]) * aside
                };
                (of(first) * (256 - part) + of(second) * part) >> 16
            };
            *pixel = mix(0) << 16 | mix(1) << 8 | mix(2);
        }
    }
    if glass {
        bars(&mut pixels, (width, height), (above, below), place, scale);
    }
    pixels
}

/// The bars mirror the blurred picture, darker.
fn bars(
    pixels: &mut [u32],
    (width, height): (usize, usize),
    (above, below): (usize, usize),
    place: Area,
    scale: f32,
) {
    let room = height - above - below;
    // A denser display gets a wider blur, as in `glass.rs`.
    let cell = if scale < 1.75 { CELL } else { 2 * CELL };
    let (columns, rows) = (width.div_ceil(cell), room.div_ceil(cell));
    let mut colors = vec![[0_f32; 3]; columns * rows];
    for (index, color) in colors.iter_mut().enumerate() {
        let (x, y) = (index % columns * cell, index / columns * cell);
        let (mut sum, mut count) = ([0_u32; 3], 0_u32);
        for y in y..(y + cell).min(room) {
            for pixel in &pixels[(above + y) * width..][x..(x + cell).min(width)] {
                for (part, shift) in sum.iter_mut().zip([16, 8, 0]) {
                    *part += pixel >> shift & 255;
                }
                count += 1;
            }
        }
        *color = sum.map(|part| part as f32 / count as f32);
    }
    for _ in 0..SMOOTH {
        colors = blurred(&colors, columns, rows);
    }

    let color_at = |x: f32, y: f32| {
        let at = |value: f32, count: usize| {
            let at = (value / cell as f32 - 0.5).clamp(0., (count - 1) as f32);
            (at as usize, (at as usize + 1).min(count - 1), at.fract())
        };
        let ((a, b, aside), (c, d, down)) = (at(x, columns), at(y, rows));
        std::array::from_fn::<f32, 3, _>(|part| {
            let of = |row: usize| {
                let row = row * columns;
                colors[row + a][part] * (1. - aside) + colors[row + b][part] * aside
            };
            of(c) * (1. - down) + of(d) * down
        })
    };
    let inside = (24. * scale).min(place.height / 4.);
    let (first, last) = (place.y + inside, place.y + place.height - inside);
    let shades = (0..above)
        .map(|y| (y, first + (above - y) as f32 - 0.5))
        .chain((0..below).map(|y| (above + room + y, last - y as f32 - 0.5)));
    for (row, from) in shades {
        for (x, pixel) in pixels[row * width..][..width].iter_mut().enumerate() {
            let across = place.x + (x as f32 + 0.5) * place.width / width as f32;
            *pixel = shade(color_at(across, from));
        }
    }
}

/// As the glass does in `glass.rs`.
fn shade(color: [f32; 3]) -> u32 {
    let bright = color[0] * 0.2126 + color[1] * 0.7152 + color[2] * 0.0722;
    let light = 0.75 / (1. + 1.8 * bright / 255.);
    pixel(color.map(|part| (bright + (part - bright) * 1.6).max(0.) * light + 0.5))
}

/// The mean of three by three cells.
fn blurred(colors: &[[f32; 3]], columns: usize, rows: usize) -> Vec<[f32; 3]> {
    let near = |at: usize, count: usize| [at.saturating_sub(1), at, (at + 1).min(count - 1)];
    (0..colors.len())
        .map(|index| {
            let mut sum = [0.; 3];
            for y in near(index / columns, rows) {
                for x in near(index % columns, columns) {
                    for (part, value) in sum.iter_mut().zip(colors[y * columns + x]) {
                        *part += value / 9.;
                    }
                }
            }
            sum
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::Picture;

    /// Red above and blue below, twice as wide as high.
    fn still() -> Still {
        let mut picture = Picture::new(200, 100);
        for (index, pixel) in picture.make_mut_slice().iter_mut().enumerate() {
            let upper = index < 200 * 50;
            (pixel.r, pixel.b, pixel.a) = (255 * u8::from(upper), 255 * u8::from(!upper), 255);
        }
        let size = (200., 100.);
        Still { picture, size }
    }

    #[test]
    fn it_lies_on_the_inside_of_the_window() {
        let placement = Placement {
            x: -50,
            y: 40,
            width: 900,
            height: 500,
            maximized: false,
        };
        let Rect {
            left,
            top,
            right,
            bottom,
        } = rect(&placement).unwrap();
        assert_eq!((left, top, right, bottom), (-50, 41, 850, 541));
    }

    #[test]
    fn the_picture_is_where_the_window_draws_it() {
        // 400 by 292 pixels are left for the video, which needs 400 by 200.
        let pixels = paint(&still(), (400, 400), 1., true);
        let at = |x: usize, y: usize| pixels[y * 400 + x];
        assert_eq!((at(200, 32 + 45), at(200, 32 + 47)), (0, 0xff0000));
        assert_eq!((at(0, 32 + 245), at(399, 32 + 247)), (0xff, 0));
    }

    #[test]
    fn the_bars_take_the_nearest_colors_darker() {
        let pixels = paint(&still(), (400, 308), 1., true);
        let parts = |y: usize| [16, 8, 0].map(|shift| pixels[y * 400 + 200] >> shift & 255);
        let ([red, _, none], [other, _, blue]) = (parts(10), parts(240));
        assert!((100..255).contains(&red) && none < 20, "{red} {none}");
        assert!((100..=255).contains(&blue) && other < 20, "{blue} {other}");
        let plain = paint(&still(), (400, 308), 1., false);
        assert!(plain[..32 * 400].iter().all(|pixel| *pixel == 0));
    }

    #[test]
    fn a_window_without_room_for_a_video_stays_black() {
        let pixels = paint(&still(), (100, 100), 1., true);
        assert!(pixels.len() == 10_000 && pixels.iter().all(|pixel| *pixel == 0));
    }
}
