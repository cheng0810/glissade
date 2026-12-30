//! Drives the real window for `gui_test.py` and writes what happened.
use crate::{AppWindow, Player, Video, rest, video::Seen};
use slint::{
    ComponentHandle, LogicalPosition, SharedString, Timer, TimerMode,
    platform::{PointerEventButton, WindowEvent},
};
use std::{
    cell::RefCell,
    collections::VecDeque,
    fmt::Write,
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
    thread::JoinHandle,
    time::{Duration, Instant},
};

#[link(name = "opengl32")]
unsafe extern "system" {
    fn glGetString(name: u32) -> *const std::ffi::c_char;
}
const GL_RENDERER: u32 = 0x1F01;

#[link(name = "user32")]
unsafe extern "system" {
    fn FindWindowW(class: *const u16, title: *const u16) -> isize;
    fn SendMessageW(window: isize, message: u32, first: usize, second: isize) -> isize;
    fn GetWindowLongPtrW(window: isize, index: i32) -> isize;
    fn PostMessageW(window: isize, message: u32, first: usize, second: isize) -> i32;
}
const WM_CLOSE: u32 = 0x0010;
const WM_SIZING: u32 = 0x0214;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOPMOST: isize = 8;
static FRAMES: AtomicU32 = AtomicU32::new(0);

/// Counts the frames drawn in 1.5 seconds while a file dialog is open, then closes it.
/// On a thread, because the dialog might hold up the window.
fn watch_dialog() -> JoinHandle<Option<u32>> {
    std::thread::spawn(|| {
        let class: Vec<u16> = "#32770\0".encode_utf16().collect();
        // SAFETY: the class name ends with a zero, and a title is not asked for.
        // The test has a desktop of its own, so the only dialog there is ours.
        let find = || unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
        let pause = |time| std::thread::sleep(Duration::from_millis(time));
        let mut tries = 0;
        while find() == 0 {
            tries += 1;
            if tries > 100 {
                return None;
            }
            pause(50);
        }
        pause(700);
        let before = FRAMES.load(Ordering::Relaxed);
        pause(1500);
        let drawn = FRAMES.load(Ordering::Relaxed) - before;
        // SAFETY: a message without pointers.
        unsafe { PostMessageW(find(), WM_CLOSE, 0, 0) };
        Some(drawn)
    })
}

thread_local! {
    static RENDERER: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Notes the graphics card. Called while the context is current.
pub fn note_renderer() {
    FRAMES.fetch_add(1, Ordering::Relaxed);
    // SAFETY: the context is current, and the string is static.
    let name = unsafe { std::ffi::CStr::from_ptr(glGetString(GL_RENDERER)) };
    RENDERER.set(name.to_string_lossy().into_owned());
}

struct Test {
    ui: AppWindow,
    player: Rc<Player>,
    video: Rc<RefCell<Option<Video>>>,
    folder: PathBuf,
    report: RefCell<String>,
}

impl Test {
    fn note(&self, name: &str, value: impl std::fmt::Display) {
        writeln!(self.report.borrow_mut(), "{name}={value}").unwrap();
    }
    fn picture(&self, name: &str) {
        // Drawn off screen, because a hidden desktop keeps no window contents.
        let pixels = self.ui.window().take_snapshot().expect("Unable to draw");
        let mut image = format!("P6\n{} {}\n255\n", pixels.width(), pixels.height()).into_bytes();
        for pixel in pixels.as_slice() {
            image.extend_from_slice(&[pixel.r, pixel.g, pixel.b]);
        }
        std::fs::write(self.folder.join(format!("{name}.ppm")), image)
            .expect("Unable to save the picture");
    }
    fn state(&self, name: &str) {
        self.note(&format!("{name}.shown"), self.ui.get_visible_controls());
        self.note(&format!("{name}.playing"), self.ui.get_playing());
        self.note(&format!("{name}.position"), self.ui.get_position());
        self.note(&format!("{name}.sub-pos"), self.player.mpv.read("sub-pos"));
    }
    /// Notes a place as parts of the window.
    fn note_point(&self, name: &str, x: f32, y: f32) {
        let window = self.ui.window();
        let size = window.size().to_logical(window.scale_factor());
        self.note(name, format!("{},{}", x / size.width, y / size.height));
    }
    fn click(&self, x: f32, y: f32) {
        let position = LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        for event in [
            WindowEvent::PointerMoved { position },
            WindowEvent::PointerPressed { position, button },
            WindowEvent::PointerReleased { position, button },
        ] {
            self.ui.window().dispatch_event(event);
        }
    }
    fn right_click(&self, x: f32, y: f32) {
        let position = LogicalPosition::new(x, y);
        let button = PointerEventButton::Right;
        for event in [
            WindowEvent::PointerMoved { position },
            WindowEvent::PointerPressed { position, button },
            WindowEvent::PointerReleased { position, button },
        ] {
            self.ui.window().dispatch_event(event);
        }
    }
    /// What the start screen lists, and how many films `films.txt` has.
    fn unfinished(&self, name: &str) {
        use slint::Model;
        let films = self.ui.get_unfinished();
        let names: Vec<_> = films
            .iter()
            .map(|film| format!("{} {}", film.name, film.at))
            .collect();
        self.note(name, names.join(","));
        let file = crate::memory::folder().unwrap().join("films.txt");
        let text = std::fs::read_to_string(file).unwrap_or_default();
        self.note(&format!("{name}.kept"), text.lines().count());
    }
    fn hover(&self, x: f32, y: f32) {
        let position = LogicalPosition::new(x, y);
        let event = WindowEvent::PointerMoved { position };
        self.ui.window().dispatch_event(event);
    }
    /// Points at a row of the right-click menu that leads on, counted from the chapters.
    fn hover_row(&self, row: u8) {
        let y = self.ui.get_context_y() + 95. + 36. * f32::from(row) + 18.;
        self.hover(self.ui.get_context_x() + 100., y);
    }
    /// Which list is open, whether the right-click menu is, and how far the list is from it.
    fn beside(&self, name: &str) {
        let ui = &self.ui;
        let right = ui.get_menu_x() - ui.get_context_x() - ui.get_context_width();
        let left = ui.get_context_x() - ui.get_menu_right();
        let state = (ui.get_menu(), ui.get_context_open());
        self.note(
            &format!("beside.{name}"),
            format!("{} {} {}", state.0, state.1, right.max(left)),
        );
    }
    fn context(&self, name: &str) {
        let ui = &self.ui;
        self.note(&format!("{name}.open"), ui.get_context_open());
        self.note(&format!("{name}.x"), ui.get_context_x());
        self.note(&format!("{name}.y"), ui.get_context_y());
        let size = ui.window().size().to_logical(ui.window().scale_factor());
        self.note(
            &format!("{name}.right"),
            size.width - ui.get_context_x() - ui.get_context_width(),
        );
        self.note(
            &format!("{name}.below"),
            size.height - ui.get_context_y() - ui.get_context_height(),
        );
    }
    fn key(&self, text: &str) {
        let text = SharedString::from(text);
        self.ui
            .window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        self.ui
            .window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    }
}

/// Points along the timeline, for the time until each has its picture.
fn preview_times(test: Rc<Test>, mut points: VecDeque<f32>, mut times: Vec<String>) {
    test.ui.invoke_preview_at(-1.);
    let Some(point) = points.pop_front() else {
        test.note("preview-ms", times.join(","));
        return;
    };
    let start = Instant::now();
    test.ui.invoke_preview_at(point);
    let timer = Rc::new(Timer::default());
    let own = timer.clone();
    timer.start(TimerMode::Repeated, Duration::from_millis(2), move || {
        if test.ui.get_previewed() || start.elapsed() > Duration::from_secs(3) {
            times.push(format!("{:.0}", start.elapsed().as_secs_f64() * 1000.));
            own.stop();
            preview_times(test.clone(), points.clone(), times.clone());
        }
    });
}

type Step = (u64, Box<dyn FnOnce(&Test)>);

fn advance(test: Rc<Test>, mut steps: VecDeque<Step>) {
    let Some((delay, step)) = steps.pop_front() else {
        std::fs::write(test.folder.join("report.txt"), &*test.report.borrow())
            .expect("Unable to save the report");
        let _ = slint::quit_event_loop();
        return;
    };
    Timer::single_shot(Duration::from_millis(delay), move || {
        step(&test);
        advance(test, steps);
    });
}

fn wait_until_loaded(test: Rc<Test>, steps: VecDeque<Step>) {
    Timer::single_shot(Duration::from_millis(50), move || {
        if test.ui.get_loaded() && test.ui.get_position() > 0.3 {
            advance(test, steps);
        } else {
            wait_until_loaded(test, steps);
        }
    });
}

macro_rules! steps {
    ($($delay:literal => $action:expr;)*) => {{
        let mut steps: VecDeque<Step> = VecDeque::new();
        $(steps.push_back(($delay, Box::new($action)));)*
        steps
    }};
}

/// A part that repeats and single frames, both from the right-click menu.
fn repeat_steps() -> VecDeque<Step> {
    fn note(t: &Test, name: &str) {
        let read = |property: &str| t.player.mpv.read(property);
        let marks = (t.ui.get_repeat_from() * 60., t.ui.get_repeat_to() * 60.);
        let (a, b, at) = (read("ab-loop-a"), read("ab-loop-b"), t.ui.get_position());
        t.note(name, format!("{} {} {a} {b} {at}", marks.0, marks.1));
    }
    fn frames(t: &Test, name: &str) {
        let state = (t.ui.get_framing(), t.player.mpv.read("pause"));
        let at = t.player.mpv.read("time-pos");
        t.note(name, format!("{} {} {at}", state.0, state.1));
    }
    fn drag(t: &Test, from: f32, to: f32) {
        let (y, width) = (t.ui.get_panel_y(), t.ui.get_panel_width());
        let at = |time: f32| LogicalPosition::new(time / 60. * width, y);
        let button = PointerEventButton::Left;
        for event in [
            WindowEvent::PointerMoved { position: at(from) },
            WindowEvent::PointerPressed {
                position: at(from),
                button,
            },
            WindowEvent::PointerMoved {
                position: at((from + to) / 2.),
            },
            WindowEvent::PointerMoved { position: at(to) },
            WindowEvent::PointerReleased {
                position: at(to),
                button,
            },
        ] {
            t.ui.window().dispatch_event(event);
        }
    }
    /// A row of the menu after the first line, in a film with chapters.
    fn row(t: &Test, index: f32) {
        let height = (t.ui.get_context_height() - 59.) / 15.;
        let y = t.ui.get_context_y() + 23. + height * (index + 1.5);
        t.click(t.ui.get_context_x() + 100., y);
    }
    fn tool(t: &Test, x: f32) {
        t.click(t.ui.get_tools_x() + x, t.ui.get_panel_y() + 42.);
    }
    fn press(t: &Test, x: f32, down: bool) {
        let position = LogicalPosition::new(t.ui.get_tools_x() + x, t.ui.get_panel_y() + 42.);
        let button = PointerEventButton::Left;
        t.ui.window()
            .dispatch_event(WindowEvent::PointerMoved { position });
        t.ui.window().dispatch_event(if down {
            WindowEvent::PointerPressed { position, button }
        } else {
            WindowEvent::PointerReleased { position, button }
        });
    }
    let seek = |t: &Test, to: f32| t.ui.invoke_seek_to(to / 60., true);
    steps! {
        0 => move |t| seek(t, 5.7);
        500 => |t| t.right_click(400., 150.);
        200 => |t| { t.picture("menu"); row(t, 7.); };
        300 => |t| { note(t, "line"); t.picture("line"); };
        900 => |t| note(t, "once");
        800 => |t| {
            note(t, "twice");
            t.note("room", t.ui.get_tools_room());
            // The sign after B, twice, and the one before A.
            tool(t, 162. + 154. - 17.);
            tool(t, 162. + 154. - 17.);
            tool(t, 39.);
        };
        300 => |t| {
            note(t, "wider");
            tool(t, 356. - 16.);
        };
        // The line has just ended.
        200 => move |t| { note(t, "closed"); seek(t, 8.); };
        300 => |t| t.key("r");
        300 => |t| { note(t, "ended-line"); t.key("r"); };
        200 => move |t| { note(t, "off"); t.picture("off"); seek(t, 20.); };
        300 => |t| t.key("r");
        300 => |t| { note(t, "silent"); drag(t, t.ui.get_repeat_to() * 60., 40.); };
        300 => |t| { note(t, "longer"); drag(t, t.ui.get_repeat_from() * 60., 35.); };
        500 => |t| { note(t, "later"); t.picture("later"); drag(t, 40., 60.); };
        200 => move |t| seek(t, 59.);
        1900 => |t| {
            note(t, "again");
            t.note("ended", t.ui.get_ended());
            // The marks do not pass each other.
            drag(t, 35., 70.);
        };
        300 => |t| {
            note(t, "short");
            t.ui.window().set_size(slint::LogicalSize::new(840., 480.));
        };
        500 => |t| {
            t.note("narrow", t.ui.get_tools_room());
            t.picture("narrow");
            // The volume unfolds and leaves less room.
            t.hover(840. - 14. - 4. * 44. - 58. - 22., t.ui.get_panel_y() + 42.);
        };
        500 => |t| {
            t.note("tight", t.ui.get_tools_room());
            t.picture("tight");
            t.ui.invoke_toggle_fullscreen();
        };
        900 => |t| { t.picture("full"); t.ui.invoke_toggle_fullscreen(); };
        600 => |t| t.ui.invoke_toggle_mini();
        600 => |t| {
            t.picture("mini");
            t.ui.invoke_toggle_mini();
            let film = PathBuf::from(&*t.player.path.borrow());
            t.player.open(&film.with_file_name("other.mkv"));
        };
        900 => |t| { note(t, "other"); t.right_click(400., 150.); };
        200 => |t| row(t, 8.);
        400 => |t| { frames(t, "frames"); tool(t, 66.); };
        500 => |t| { frames(t, "next"); t.picture("frames"); tool(t, 22.); };
        600 => |t| { frames(t, "back"); press(t, 66., true); };
        1200 => |t| press(t, 66., false);
        500 => |t| { frames(t, "held"); t.ui.invoke_toggle_play(); };
        600 => |t| {
            frames(t, "played");
            t.right_click(400., 150.);
        };
        200 => |t| row(t, 8.);
        400 => |t| tool(t, 110.);
        200 => |t| {
            frames(t, "ended-frames");
            t.ui.set_offer_default_app(true);
            t.ui.set_settings_tab(0);
            t.ui.set_settings_open(true);
        };
        300 => |t| t.picture("default");
    }
}

/// Jumps from the keyboard and on the timeline, the way back, and the time that is left.
fn jump_steps() -> VecDeque<Step> {
    fn note(t: &Test, name: &str) {
        let at = t.player.mpv.read("time-pos");
        t.note(name, format!("{at} {}", t.ui.get_hint_text()));
    }
    fn drag(t: &Test, times: [f32; 4]) {
        let (y, width) = (t.ui.get_panel_y(), t.ui.get_panel_width());
        let at = |time: f32| LogicalPosition::new(time / 60. * width, y);
        let button = PointerEventButton::Left;
        let send = |event| t.ui.window().dispatch_event(event);
        send(WindowEvent::PointerMoved {
            position: at(times[0]),
        });
        send(WindowEvent::PointerPressed {
            position: at(times[0]),
            button,
        });
        for time in times {
            send(WindowEvent::PointerMoved { position: at(time) });
        }
        send(WindowEvent::PointerReleased {
            position: at(times[3]),
            button,
        });
        send(WindowEvent::PointerExited);
    }
    fn bar(t: &Test, name: &str) {
        let ui = &t.ui;
        let (x, room) = (ui.get_tools_x(), ui.get_tools_room());
        t.note(name, format!("{x} {room} {}", ui.get_left_text()));
        t.picture(name);
    }
    const BACK: &str = "\u{8}";
    steps! {
        0 => |t| { t.player.mpv.set("pause", "yes"); t.ui.invoke_seek_to(0.1, true); };
        400 => |t| t.key("5");
        400 => |t| { note(t, "half"); t.picture("half"); t.key(BACK); };
        400 => |t| { note(t, "back"); t.picture("back"); t.key(BACK); };
        400 => |t| { note(t, "again"); drag(t, [36., 40., 45., 50.]); };
        400 => |t| { note(t, "dragged"); t.key(BACK); };
        // A short step is no jump, so this returns to the end of the drag.
        400 => |t| { note(t, "before-drag"); t.key("\u{f703}"); };
        400 => |t| t.key(BACK);
        // Nor is what the repeated part does.
        400 => |t| { note(t, "past-step"); t.key("r"); };
        400 => |t| { t.key("r"); t.key(BACK); };
        400 => |t| {
            note(t, "past-repeat");
            t.player.mpv.set("pause", "yes");
            t.note("left-later", t.ui.get_left_text());
            // Without a length there are no tenths.
            let length = t.player.duration.replace(0.);
            t.key("1");
            t.player.duration.set(length);
        };
        400 => |t| { note(t, "no-length"); t.key("0"); };
        400 => |t| {
            note(t, "start");
            bar(t, "total");
            t.click(t.ui.get_total_x() + 20., t.ui.get_panel_y() + 42.);
            // Without the light under the pointer, so that only the text can differ.
            t.ui.window().dispatch_event(WindowEvent::PointerExited);
        };
        300 => |t| {
            bar(t, "left");
            t.click(t.ui.get_total_x() + 20., t.ui.get_panel_y() + 42.);
            t.ui.window().dispatch_event(WindowEvent::PointerExited);
        };
        300 => |t| {
            bar(t, "length");
            t.click(t.ui.get_total_x() + 20., t.ui.get_panel_y() + 42.);
            // The keys, and there the one for muting.
            t.ui.set_settings_open(true);
            t.ui.set_settings_tab(5);
        };
        300 => |t| t.click(t.ui.get_settings_x() + 324., t.ui.get_settings_y() + 94. + 9. * 40. + 20.);
        200 => |t| t.key("7");
        300 => |t| { note(t, "given"); t.key("\u{1b}"); t.key("7"); };
        300 => |t| {
            note(t, "own-key");
            t.note("muted", t.player.mpv.read("mute"));
            t.key("9");
        };
        400 => |t| {
            note(t, "other-key");
            let film = PathBuf::from(&*t.player.path.borrow());
            t.player.open(&film.with_file_name("another.mkv"));
        };
        900 => |t| t.key(BACK);
        200 => |t| note(t, "new-film");
    }
}

/// Two subtitles at once, chosen in a menu that folds most of them away.
fn dual_steps() -> VecDeque<Step> {
    fn row(t: &Test, index: f32) -> f32 {
        t.ui.get_menu_y() + 12. + index * 42. + 19.
    }
    fn note(t: &Test, name: &str) {
        let listed = |tracks: slint::ModelRc<crate::Track>| {
            let names = tracks.iter().map(|track| {
                let mark = match (track.selected, track.second, track.addable) {
                    (true, ..) => "1",
                    (_, true, _) => "2",
                    (.., true) => "+",
                    _ => "",
                };
                format!("{} {}{mark}", track.start, track.detail)
            });
            names.collect::<Vec<_>>().join("|")
        };
        t.note(&format!("{name}.listed"), listed(t.ui.get_subtitles()));
        t.note(&format!("{name}.folded"), listed(t.ui.get_more_subtitles()));
        let read = |property: &str| t.player.mpv.read(property);
        t.note(
            &format!("{name}.shown"),
            format!("{} {}", read("sid"), read("secondary-sid")),
        );
        t.note(&format!("{name}.at"), read("secondary-sub-pos"));
        t.picture(name);
    }
    use slint::Model;
    let seek = |t: &Test, to: f32| t.ui.invoke_seek_to(to / 60., true);
    steps! {
        0 => |t| { t.ui.set_menu(1); t.player.mpv.set("pause", "yes"); };
        300 => |t| {
            note(t, "before");
            // The sign on the row of English.
            t.click(t.ui.get_menu_right() - 32., row(t, 1.));
        };
        500 => |t| { note(t, "both"); t.ui.set_menu(0); };
        0 => move |t| seek(t, 25.);
        600 => |t| note(t, "two-lines");
        0 => move |t| seek(t, 45.);
        600 => |t| {
            note(t, "broken");
            t.ui.invoke_scale_subtitles(1.5);
        };
        400 => |t| {
            note(t, "large");
            t.ui.invoke_scale_subtitles(1.);
            t.ui.invoke_toggle_fullscreen();
        };
        900 => |t| { note(t, "lifted"); t.ui.invoke_toggle_fullscreen(); };
        600 => |t| t.ui.set_menu(1);
        // The row that unfolds the rest.
        300 => |t| t.click(t.ui.get_menu_x() + 100., row(t, 5.));
        300 => |t| {
            t.note("unfolded", t.ui.get_unfolded());
            t.picture("unfolded");
            // The second becomes the first.
            t.ui.invoke_choose_subtitle(t.ui.get_subtitles().row_data(1).unwrap().id);
        };
        500 => |t| { note(t, "swapped"); t.ui.set_menu(0); };
        // It is found again after another film, which has no part of it.
        0 => |t| {
            let film = PathBuf::from(&*t.player.path.borrow());
            t.player.open(&film.with_file_name("other.mkv"));
        };
        900 => |t| {
            note(t, "other");
            let film = PathBuf::from(&*t.player.path.borrow());
            t.player.open(&film.with_file_name("film.mkv"));
        };
        900 => |t| { note(t, "again"); t.ui.set_menu(1); };
        // The cross on the second row.
        300 => |t| t.click(t.ui.get_menu_right() - 12. - 20., row(t, 1.));
        400 => |t| { note(t, "single"); t.ui.invoke_choose_subtitle(0); };
        400 => |t| note(t, "off");
    }
}

/// Beside the middle of the handle of the volume, while that is open.
fn handle(t: &Test, by: f32) -> LogicalPosition {
    let middle = volume(t) - 198. + 52. + 88. * t.ui.get_volume() / 100.;
    LogicalPosition::new(middle + by, t.ui.get_panel_y() + 42.)
}

/// Drives the settings panel by pointer and keys, and reads what mpv got.
fn settings_steps() -> VecDeque<Step> {
    // The middle of the control at the right end of a row.
    let press = |t: &Test, row: f32| {
        let ui = &t.ui;
        let y = ui.get_settings_y() + 94. + row * 40. + 20.;
        t.click(ui.get_settings_x() + 360. - 8. - 12. - 16., y);
    };
    let tab = |t: &Test, index: i32| {
        let part = (index as f32 + 0.5) / 6.;
        let ui = &t.ui;
        t.click(
            ui.get_settings_x() + 12. + 336. * part,
            ui.get_settings_y() + 70.,
        );
    };
    steps! {
        0 => |t| t.hover(volume(t) - 22., t.ui.get_panel_y() + 42.);
        400 => |t| {
            // The handle, taken a little beside its middle, and then dragged.
            let position = handle(t, -5.);
            let button = PointerEventButton::Left;
            t.ui.window().dispatch_event(WindowEvent::PointerMoved { position });
            t.ui.window().dispatch_event(WindowEvent::PointerPressed { position, button });
        };
        200 => |t| {
            t.note("grip", t.ui.get_volume());
            let position = handle(t, -5. - 17.6);
            t.ui.window().dispatch_event(WindowEvent::PointerMoved { position });
        };
        200 => |t| {
            t.note("grip.dragged", t.ui.get_volume());
            let (position, button) = (handle(t, -5.), PointerEventButton::Left);
            t.ui.window().dispatch_event(WindowEvent::PointerReleased { position, button });
            t.ui.invoke_set_level(100.);
        };
        // The gear, beside the button for full screen.
        0 => |t| {
            let size = t.ui.window().size().to_logical(t.ui.window().scale_factor());
            t.click(size.width - 80., t.ui.get_panel_y() + 42.);
        };
        300 => move |t| {
            t.note("opened", t.ui.get_settings_open());
            t.picture("general");
            tab(t, 1);
        };
        300 => move |t| {
            t.picture("play");
            // 30 seconds.
            press(t, 2.);
        };
        100 => |t| {
            t.note("skip", t.ui.get_settings().skip);
            t.note("before-skip", t.ui.get_position());
            t.key("\u{f703}");
        };
        500 => move |t| { t.note("after-skip", t.ui.get_position()); t.picture("hint-beside"); tab(t, 2); };
        300 => move |t| {
            t.note("tab", t.ui.get_settings_tab());
            t.picture("picture");
            // Brightness.
            let ui = &t.ui;
            t.click(ui.get_settings_x() + 360. - 8. - 12. - 16., ui.get_settings_y() + 94. + 2. * 40. + 20.);
            // The advanced ones unfold.
            t.click(ui.get_settings_x() + 60., ui.get_settings_y() + 94. + 5. * 40. + 20.);
        };
        300 => move |t| { t.note("brightness", t.player.mpv.read("brightness")); t.picture("advanced"); tab(t, 3); };
        300 => move |t| { t.picture("sound"); press(t, 2.); };
        200 => move |t| { t.note("night", t.player.mpv.read("af")); tab(t, 4); };
        300 => |t| {
            t.picture("subtitles");
            let mut settings = t.ui.get_settings();
            (settings.color, settings.outline, settings.font, settings.boost) = (1, 2, 2, true);
            t.ui.set_settings(settings);
            t.ui.invoke_apply_settings();
            t.ui.invoke_set_level(140.);
        };
        300 => |t| {
            for name in ["sub-color", "sub-outline-size", "sub-font", "volume"] {
                t.note(name, t.player.mpv.read(name));
            }
            t.picture("styled");
        };
        0 => move |t| { tab(t, 5); };
        300 => move |t| { t.picture("keys"); press(t, 9.); };
        100 => |t| { t.picture("capturing"); t.key("Q"); };
        100 => |t| t.key("\u{1b}");
        100 => |t| { t.note("closed", !t.ui.get_settings_open()); t.key("q"); };
        200 => |t| {
            t.note("muted", t.player.mpv.read("mute"));
            t.key("m");
        };
        200 => |t| {
            t.note("old-key", t.player.mpv.read("mute"));
            let text = SharedString::from("\u{f703}");
            let window = t.ui.window();
            window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            window.dispatch_event(WindowEvent::KeyPressRepeated { text });
        };
        300 => |t| {
            t.note("held", t.player.mpv.read("speed"));
            let text = SharedString::from("\u{f703}");
            t.ui.window().dispatch_event(WindowEvent::KeyReleased { text });
        };
        200 => |t| {
            t.note("released", t.player.mpv.read("speed"));
            let mut settings = t.ui.get_settings();
            (settings.language, settings.boost) = (2, false);
            t.ui.set_settings(settings);
            t.ui.invoke_apply_settings();
            t.ui.set_settings_open(true);
            t.ui.set_settings_tab(1);
        };
        300 => |t| { t.note("lowered", t.player.mpv.read("volume")); t.picture("en-play"); t.ui.set_settings_tab(3); };
        300 => |t| { t.picture("en-sound"); t.ui.set_settings_tab(4); };
        300 => |t| { t.picture("en-subtitles"); t.ui.set_settings_tab(0); };
        300 => |t| { t.picture("en-general"); t.ui.set_settings_open(false); t.right_click(300., 200.); };
        300 => |t| {
            t.picture("en-context");
            // The last row opens the settings again.
            let ui = &t.ui;
            t.click(ui.get_context_x() + 100., ui.get_context_y() + ui.get_context_height() - 10. - 19.);
        };
        300 => |t| {
            t.note("from-menu", t.ui.get_settings_open() && !t.ui.get_context_open());
            t.ui.invoke_forget_films();
        };
        200 => |t| t.picture("forgotten");
    }
}

/// Goes through the controls with Tab and Enter alone, and reads the words at the pointer.
fn keyboard_steps() -> VecDeque<Step> {
    const TAB: &str = "\t";
    const ENTER: &str = "\n";
    const ESCAPE: &str = "\u{1b}";
    let ring = |t: &Test, name: &str| {
        let keyboard = t.ui.global::<crate::Keyboard>();
        let (at, width) = (keyboard.get_at(), keyboard.get_width());
        let text = format!("{} {:.0} {:.0} {width:.0}", keyboard.get_on(), at.x, at.y);
        t.note(name, text);
    };
    let bar = |t: &Test, from_right: f32| {
        let size =
            t.ui.window()
                .size()
                .to_logical(t.ui.window().scale_factor());
        t.hover(size.width - from_right, t.ui.get_panel_y() + 42.);
    };
    steps! {
        300 => move |t| { ring(t, "before"); bar(t, 124.); };
        250 => |t| t.note("tip.early", t.ui.get_tip_shown());
        400 => move |t| {
            t.note("tip", format!("{} {} {}", t.ui.get_tip_shown(), t.ui.get_tip_solid(), t.ui.get_tip_text()));
            t.picture("tip");
            bar(t, 36.);
        };
        600 => |t| {
            t.note("tip.key", t.ui.get_tip_text());
            t.picture("tip-right");
            t.hover(300., 200.);
        };
        200 => |t| {
            t.note("tip.left", !t.ui.get_tip_shown());
            // The folder and the three buttons of the window, then playing.
            for _ in 0..5 { t.key(TAB); }
        };
        400 => move |t| {
            ring(t, "play");
            t.picture("ring");
            t.key(ENTER);
        };
        300 => |t| { t.note("entered", t.ui.get_playing()); t.key(" "); };
        300 => |t| {
            t.note("space", t.ui.get_playing());
            // To the video before. There is none after it, so then to the time and the volume.
            t.key(TAB);
        };
        300 => |t| t.key(TAB);
        300 => |t| t.key(TAB);
        300 => move |t| { ring(t, "volume"); t.key(TAB); };
        300 => |t| { t.key("\u{f702}"); t.key("\u{f702}"); };
        200 => |t| {
            t.note("slid", t.player.mpv.read("volume"));
            t.picture("ring-volume");
            // Past the playlist and the chapters.
            t.key(TAB);
            t.key(TAB);
            t.key(TAB);
        };
        300 => |t| t.key(ENTER);
        400 => move |t| {
            t.note("speeds", t.ui.get_menu());
            ring(t, "list");
            t.picture("ring-list");
            // From 1x over the first to the last, and round to the first again.
            for _ in 0..3 {
                t.key("\u{f700}");
            }
        };
        200 => move |t| { ring(t, "list.last"); t.key("\u{f701}"); };
        200 => move |t| {
            ring(t, "list.first");
            t.key("\u{f701}");
            t.key("\u{f701}");
            // With Shift they do nothing here, where it would turn Tab round.
            let shift = SharedString::from("\u{10}");
            let held = WindowEvent::KeyPressed { text: shift.clone() };
            t.ui.window().dispatch_event(held);
            t.key("\u{f700}");
            let released = WindowEvent::KeyReleased { text: shift };
            t.ui.window().dispatch_event(released);
            t.key(TAB);
        };
        200 => |t| t.key(ENTER);
        400 => move |t| {
            t.note("speed", t.player.mpv.read("speed"));
            t.note("closed", t.ui.get_menu());
            ring(t, "returned");
            t.key(TAB);
        };
        200 => |t| t.key(ENTER);
        400 => |t| { t.picture("ring-subtitles"); t.key(TAB); };
        200 => |t| t.key(ENTER);
        400 => move |t| {
            t.note("subtitles", format!("{} {}", t.ui.get_menu(), t.ui.get_subtitled()));
            ring(t, "kept");
            t.key(ESCAPE);
        };
        300 => |t| t.key(TAB);
        100 => |t| t.key(ENTER);
        300 => move |t| {
            t.note("settings", t.ui.get_settings_open());
            ring(t, "settings.ring");
            // The second of the six tabs, which has the switch first.
            for _ in 0..2 { t.key(TAB); }
            t.key(ENTER);
        };
        300 => |t| for _ in 0..5 { t.key(TAB); };
        300 => |t| { t.picture("ring-settings"); t.note("resume.before", t.ui.get_settings().resume); t.key(ENTER); };
        200 => |t| { t.note("resume.after", t.ui.get_settings().resume); t.key(ESCAPE); };
        300 => move |t| { ring(t, "gear"); t.key(TAB); };
        200 => |t| t.key(ENTER);
        900 => move |t| {
            t.note("fullscreen", t.ui.window().is_fullscreen());
            rest(&t.ui);
        };
        600 => |t| {
            // The controls left, and the first Tab brings them back.
            t.note("rested", !t.ui.get_visible_controls());
            t.key(TAB);
        };
        400 => move |t| {
            ring(t, "again");
            t.note("woken", t.ui.get_visible_controls());
            t.picture("ring-fullscreen");
            t.key(ESCAPE);
        };
        800 => move |t| {
            t.ui.invoke_release_focus();
            ring(t, "released");
            t.key(" ");
        };
        300 => |t| t.note("pressed", t.ui.get_playing());
    }
}

/// Looking for updates, in the settings.
fn switch(t: &Test, on: bool) {
    let mut settings = t.ui.get_settings();
    settings.updates = on;
    t.ui.set_settings(settings);
    t.ui.invoke_apply_settings();
}

/// Where a new version shows, and when its message does. `gui_test.py` is the server.
fn news_steps() -> VecDeque<Step> {
    fn note(t: &Test, name: &str) {
        let ui = &t.ui;
        let message = if ui.get_message_shown() {
            format!("{}|{}", ui.get_message(), ui.get_message_action())
        } else {
            String::new()
        };
        let state = (ui.get_update_state(), ui.get_update_words());
        t.note(name, format!("{} [{}] [{message}]", state.0, state.1));
        t.picture(name);
    }
    steps! {
        1500 => |t| { note(t, "off"); t.ui.invoke_toggle_fullscreen(); };
        900 => |t| switch(t, true);
        2500 => |t| t.player.wake();
        300 => |t| {
            note(t, "full");
            t.note("full.told", crate::memory::folder().unwrap().join("update/announced.txt").exists());
            t.note_point("full.dot", t.ui.get_panel_width() - 88. + 10.5, t.ui.get_panel_y() + 70. - 10.5);
            rest(&t.ui);
        };
        600 => |t| { note(t, "rested"); t.ui.invoke_toggle_fullscreen(); };
        2200 => |t| {
            note(t, "message");
            t.note_point("dot", t.ui.get_panel_width() - 80. + 10.5, t.ui.get_panel_y() + 42. - 10.5);
            t.note_point("message.at", t.ui.get_message_x(), t.ui.get_message_y());
            t.ui.invoke_toggle_fullscreen();
        };
        900 => |t| { note(t, "covered"); t.ui.invoke_toggle_fullscreen(); };
        5500 => |t| note(t, "stays");
        7000 => |t| { note(t, "left"); t.right_click(400., 60.); };
        // The first entry.
        300 => |t| {
            note(t, "menu");
            t.click(t.ui.get_context_x() + 100., t.ui.get_context_y() + 10. + 15.);
        };
        900 => |t| {
            note(t, "downloading");
            t.click(t.ui.get_panel_width() - 80., t.ui.get_panel_y() + 42.);
        };
        300 => |t| {
            note(t, "settings");
            t.click(t.ui.get_settings_x() + 100., t.ui.get_settings_y() + 48. + 18.);
        };
        500 => |t| { note(t, "stopped"); t.ui.set_settings_tab(0); t.ui.invoke_go_on_with_update(); };
        900 => |t| { t.note("part", t.ui.get_update_part()); switch(t, false); };
        300 => |t| { note(t, "switched-off"); switch(t, true); };
        1500 => |t| { note(t, "on-again"); t.note("part.after", t.ui.get_update_part()); };
    }
}

/// Finds an update, downloads it, and closes to install it. `update_test.py` is the server.
fn update_steps() -> VecDeque<Step> {
    let say = |t: &Test, name: &str| {
        let ui = &t.ui;
        let text = (ui.get_message(), ui.get_message_action());
        t.note(
            name,
            format!("{} {}|{}", ui.get_update_state(), text.0, text.1),
        );
        t.note(&format!("{name}.words"), ui.get_update_words());
        t.picture(name);
    };
    steps! {
        0 => |t| {
            // Opened again by the installer.
            if t.folder.join("report.txt").exists() {
                let state = format!("{}|{}", t.ui.get_name(), t.ui.get_position());
                std::fs::write(t.folder.join("again.txt"), state).unwrap();
                std::process::exit(0);
            }
        };
        2500 => move |t| { say(t, "found"); t.ui.invoke_go_on_with_update(); };
        // The first list has a wrong hash.
        5000 => move |t| { say(t, "failed"); t.ui.invoke_go_on_with_update(); };
        1500 => move |t| {
            say(t, "downloading");
            t.note("part", t.ui.get_update_part());
            t.ui.invoke_go_on_with_update();
        };
        500 => move |t| { say(t, "stopped"); t.right_click(400., 150.); };
        300 => |t| { t.picture("menu"); t.key("\u{1b}"); t.ui.invoke_go_on_with_update(); };
        5000 => move |t| {
            say(t, "ready");
            switch(t, false);
            t.note("ready.off", t.ui.get_update_state());
            switch(t, true);
            t.note("ready.on", t.ui.get_update_state());
            t.player.end_download_now();
            t.ui.invoke_go_on_with_update();
            say(t, "late");
            // Not found again either.
            switch(t, false);
            switch(t, true);
            t.note("late.on", t.ui.get_update_state());
            t.ui.invoke_go_on_with_update();
        };
        5000 => |t| { t.note("again", t.ui.get_update_state()); t.right_click(400., 150.); };
        300 => |t| { t.picture("ready-menu"); t.key("\u{1b}"); t.ui.set_settings_open(true); };
        // Installs it from the settings.
        300 => |t| {
            t.picture("ready-settings");
            t.click(t.ui.get_settings_x() + 100., t.ui.get_settings_y() + 48. + 18.);
        };
    }
}

/// How a film is shown: from the menu, with real presses.
fn view_steps() -> VecDeque<Step> {
    let say = |t: &Test, name: &str| {
        let read = |name: &str| t.player.mpv.read(name);
        let names = [
            "video-aspect-override",
            "panscan",
            "video-zoom",
            "video-rotate",
            "video-params/rotate",
        ];
        t.note(name, names.map(read).join(" "));
        t.picture(name);
    };
    // From the right edge of the list, and its row.
    let press = |t: &Test, from_right: f32, y: f32| {
        t.click(
            t.ui.get_menu_right() - from_right,
            t.ui.get_menu_y() + 12. + y,
        );
    };
    steps! {
        300 => |t| t.right_click(40., 60.);
        300 => |t| t.hover_row(4);
        400 => move |t| {
            t.beside("view");
            let shown = t.player.size.get();
            t.note("shape", format!("{}x{}", shown.0, shown.1));
            say(t, "usual");
            press(t, 41., 133.);
        };
        500 => move |t| {
            say(t, "turned");
            t.key("\u{1b}");
            t.key("\u{1b}");
            let size = t.ui.window().size().to_logical(t.ui.window().scale_factor());
            t.hover(size.width * 0.75, t.ui.get_panel_y());
        };
        1500 => |t| {
            let size = t.ui.get_preview().size();
            t.note("preview", format!("{} {}x{}", t.ui.get_previewed(), size.width, size.height));
            t.right_click(40., 60.);
            t.hover_row(4);
        };
        400 => move |t| press(t, 47., 57.);
        300 => move |t| { say(t, "filled"); press(t, 250., 184.); press(t, 250., 184.); };
        300 => move |t| {
            say(t, "reset");
            let mut view = t.ui.get_view();
            view.aspect = 2;
            t.ui.invoke_adjust_view(view.clone());
            view.zoom = 0.5;
            t.ui.invoke_adjust_view(view);
        };
        500 => move |t| {
            say(t, "adjusted");
            // The second press takes it all back.
            press(t, 250., 184.);
            press(t, 250., 184.);
            press(t, 41., 133.);
            press(t, 47., 57.);
            t.ui.invoke_seek_to(0.5, true);
        };
        500 => |t| t.player.remember();
    }
}

/// The small window, from a usual one and from full screen.
fn mini_steps() -> VecDeque<Step> {
    let say = |t: &Test, name: &str| {
        let (size, place) = (t.ui.window().size(), t.ui.window().position());
        let window = crate::title_bar::handle(&t.ui).unwrap() as isize;
        // SAFETY: the window is alive.
        let above = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } & WS_EX_TOPMOST != 0;
        let state = (
            t.ui.get_mini(),
            above,
            size.width,
            size.height,
            place.x,
            place.y,
        );
        t.note(
            name,
            format!(
                "{} {} {} {} {} {}",
                state.0, state.1, state.2, state.3, state.4, state.5
            ),
        );
        t.picture(name);
    };
    steps! {
        300 => move |t| { say(t, "before"); t.key("p"); };
        600 => move |t| { t.hover(60., 80.); };
        300 => move |t| {
            say(t, "small");
            // The middle, though the picture around it would do the same.
            let size = t.ui.window().size().to_logical(t.ui.window().scale_factor());
            t.click(size.width / 2., size.height / 2.);
        };
        300 => |t| {
            t.note("paused", !t.ui.get_playing());
            t.key(" ");
            let size = t.ui.window().size().to_logical(t.ui.window().scale_factor());
            t.click(size.width * 0.75, size.height - 15.);
        };
        500 => |t| {
            t.note("sought", t.ui.get_position());
            rest(&t.ui);
        };
        400 => move |t| {
            say(t, "resting");
            let window = crate::title_bar::handle(&t.ui).unwrap() as isize;
            // An edge on the right, dragged further.
            let mut place = [100, 100, 740, 200];
            // SAFETY: the window is alive, and so is the place.
            unsafe { SendMessageW(window, WM_SIZING, 2, (&raw mut place) as isize) };
            t.note("dragged", format!("{place:?}"));
            let mut view = t.ui.get_view();
            view.turn = 1;
            t.ui.invoke_adjust_view(view);
        };
        600 => move |t| {
            say(t, "turned");
            t.ui.invoke_adjust_view(crate::view::usual());
            t.player.wake();
            // The upper left button.
            t.click(26., 26.);
        };
        600 => move |t| { say(t, "back"); t.key("f"); };
        900 => |t| { t.note("full", t.ui.window().is_fullscreen()); t.key("p"); };
        900 => move |t| { say(t, "from-full"); t.key("\u{1b}"); };
        600 => move |t| { say(t, "again"); t.key("p"); };
        600 => |t| {
            let control = SharedString::from(slint::platform::Key::Control);
            t.ui.window().dispatch_event(WindowEvent::KeyPressed { text: control.clone() });
            t.key(",");
            t.ui.window().dispatch_event(WindowEvent::KeyReleased { text: control });
        };
        600 => move |t| { say(t, "settings"); t.note("open", t.ui.get_settings_open()); };
    }
}

/// The list on the right: what is on it, with real presses and drags. `again` finds it once more.
fn list_steps(again: bool) -> VecDeque<Step> {
    let say = |t: &Test, name: &str| {
        use slint::Model;
        let ui = &t.ui;
        let rows = ui.get_list_rows();
        let rows: Vec<_> = rows
            .iter()
            .map(|row| {
                let picture = row.picture.size();
                let seen = if row.seen { " seen" } else { "" };
                let picture = if picture.width > 1 { "" } else { " none" };
                format!("{} {}{seen}{picture}", row.name, row.length)
            })
            .collect();
        t.note(name, rows.join("|"));
        let state = (
            ui.get_list_open(),
            ui.get_list_now(),
            ui.get_list_own(),
            ui.get_list_text(),
        );
        let around = (ui.get_has_previous(), ui.get_has_next());
        t.note(
            &format!("{name}.state"),
            format!(
                "{} {} {} {} {} {}",
                state.0, state.1, state.2, around.0, around.1, state.3
            ),
        );
        t.picture(name);
    };
    // A point of a row, from the left edge of the panel.
    let place = |t: &Test, x: f32, row: f32| {
        LogicalPosition::new(
            t.ui.get_list_x() + x,
            t.ui.get_list_y() + 54. + 63. * row + 29.,
        )
    };
    if again {
        return steps! {
            600 => move |t| { say(t, "before"); t.key("l"); say(t, "again"); t.key("l"); };
        };
    }
    steps! {
        500 => move |t| { say(t, "closed"); t.key("l"); };
        1500 => move |t| {
            say(t, "folder");
            // The third film to the first place.
            let button = PointerEventButton::Left;
            let window = t.ui.window();
            window.dispatch_event(WindowEvent::PointerMoved { position: place(t, 200., 2.) });
            window.dispatch_event(WindowEvent::PointerPressed { position: place(t, 200., 2.), button });
            window.dispatch_event(WindowEvent::PointerMoved { position: place(t, 200., 1.) });
            window.dispatch_event(WindowEvent::PointerMoved { position: place(t, 200., 0.1) });
        };
        300 => move |t| {
            t.picture("held");
            let button = PointerEventButton::Left;
            t.ui.window().dispatch_event(WindowEvent::PointerReleased { position: place(t, 200., 0.1), button });
        };
        300 => move |t| {
            say(t, "moved");
            t.note("still", t.player.path.borrow());
            let other = t.player.path.borrow().replace("series\\ep 1.mkv", "phone.mp4");
            t.player.add_films(&[PathBuf::from(&other), PathBuf::from(&other), PathBuf::from("no.txt")]);
        };
        900 => move |t| {
            say(t, "added");
            let position = place(t, 200., 2.);
            t.hover(position.x, position.y);
        };
        200 => move |t| {
            t.picture("over");
            // The cross.
            let position = place(t, 322., 2.);
            t.click(position.x, position.y);
        };
        300 => move |t| {
            say(t, "removed");
            t.ui.invoke_seek_to(0.98, true);
        };
        // The one from another folder follows by itself.
        1500 => move |t| {
            say(t, "followed");
            t.note("name", t.ui.get_name());
            let position = place(t, 200., 0.);
            t.click(position.x, position.y);
        };
        900 => move |t| {
            say(t, "chosen");
            t.right_click(40., 60.);
        };
        300 => move |t| {
            t.picture("menu");
            // Without chapters the row after that of the picture.
            t.hover_row(5);
            t.click(t.ui.get_context_x() + 100., t.ui.get_context_y() + 95. + 36. * 5. + 18.);
        };
        300 => move |t| { say(t, "from-menu"); t.key("\u{1b}"); };
        200 => |t| { t.note("escaped", !t.ui.get_list_open()); t.picture("button"); };
    }
}

/// A folder with more films than fit.
fn long_list_steps() -> VecDeque<Step> {
    let say = |t: &Test, name: &str| {
        use slint::Model;
        let rows = t.ui.get_list_rows();
        let ready = rows
            .iter()
            .filter(|row| row.picture.size().width > 1)
            .count();
        t.note(
            name,
            format!("{} {ready} {}", t.ui.get_list_top(), rows.row_count()),
        );
        t.picture(name);
    };
    let wheel = |t: &Test, by: f32| {
        let position = LogicalPosition::new(t.ui.get_list_x() + 200., t.ui.get_list_y() + 200.);
        t.ui.window().dispatch_event(WindowEvent::PointerScrolled {
            position,
            delta_x: 0.,
            delta_y: by,
        });
    };
    steps! {
        600 => |t| t.key("l");
        2500 => move |t| { say(t, "opened"); wheel(t, 5000.); };
        2500 => move |t| {
            say(t, "scrolled");
            // Held at the lower edge, a film goes on to the end.
            let button = PointerEventButton::Left;
            let (x, y) = (t.ui.get_list_x() + 200., t.ui.get_list_y() + 83.);
            let window = t.ui.window();
            window.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
            window.dispatch_event(WindowEvent::PointerPressed { position: LogicalPosition::new(x, y), button });
            let end = t.ui.get_list_y() + t.ui.get_list_height() - 60.;
            window.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y + 20.) });
            window.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(x, end) });
        };
        2000 => |t| {
            t.picture("held");
            let button = PointerEventButton::Left;
            let end = t.ui.get_list_y() + t.ui.get_list_height() - 60.;
            let position = LogicalPosition::new(t.ui.get_list_x() + 200., end);
            t.ui.window().dispatch_event(WindowEvent::PointerReleased { position, button });
        };
        400 => move |t| {
            use slint::Model;
            say(t, "dropped");
            t.note("last", t.ui.get_list_rows().iter().last().map(|row| row.name).unwrap_or_default());
        };
    }
}

/// Stands in front of the rows of the list and counts how many are written.
struct Counted {
    rows: slint::ModelRc<crate::FilmRow>,
    written: Rc<std::cell::Cell<usize>>,
}
impl slint::Model for Counted {
    type Data = crate::FilmRow;
    fn row_count(&self) -> usize {
        self.rows.row_count()
    }
    fn row_data(&self, row: usize) -> Option<crate::FilmRow> {
        self.rows.row_data(row)
    }
    fn set_row_data(&self, row: usize, data: crate::FilmRow) {
        self.written.set(self.written.get() + 1);
        self.rows.set_row_data(row, data);
    }
    fn model_tracker(&self) -> &dyn slint::ModelTracker {
        self.rows.model_tracker()
    }
}

/// How long an action took, and how long it was until it could be seen, in milliseconds.
type Took = (f64, f64);

/// Does one thing after another, each once the one before is on the screen.
fn time_each(
    test: Rc<Test>,
    mut actions: VecDeque<Box<dyn FnOnce(&Test)>>,
    mut times: Vec<Took>,
    then: Box<dyn FnOnce(Rc<Test>, Vec<Took>)>,
) {
    let Some(action) = actions.pop_front() else {
        then(test, times);
        return;
    };
    let ms = |start: Instant| start.elapsed().as_secs_f64() * 1000.;
    let (frames, start) = (FRAMES.load(Ordering::Relaxed), Instant::now());
    action(&test);
    let took = ms(start);
    let mut rest = Some((test, actions, then));
    let timer = Rc::new(Timer::default());
    let own = timer.clone();
    timer.start(TimerMode::Repeated, Duration::from_millis(1), move || {
        if FRAMES.load(Ordering::Relaxed) == frames && ms(start) < 1000. {
            return;
        }
        own.stop();
        times.push((took, ms(start)));
        if let Some((test, actions, then)) = rest.take() {
            let times = std::mem::take(&mut times);
            Timer::single_shot(Duration::from_millis(25), move || {
                time_each(test, actions, times, then);
            });
        }
    });
}

/// A picture for a film of the list, of a width that no real one has.
fn deliver(t: &Test, row: usize, width: u32, length: f64) {
    let path = t.player.files.borrow()[row].clone();
    let picture = slint::Image::from_rgba8(slint::SharedPixelBuffer::new(width, 5));
    t.player.list_picture_ready(path, picture, length);
}

/// A folder with 1,000 films: how long the list takes, and what each picture changes.
fn large_steps(test: Rc<Test>) {
    use slint::Model;
    fn note(t: &Test, name: &str, times: &[Took]) {
        let list = |times: Vec<f64>| {
            let times: Vec<_> = times.iter().map(|time| format!("{time:.2}")).collect();
            times.join(",")
        };
        t.note(
            &format!("{name}.call"),
            list(times.iter().map(|time| time.0).collect()),
        );
        t.note(
            &format!("{name}.seen"),
            list(times.iter().map(|time| time.1).collect()),
        );
    }
    let key = || Box::new(|t: &Test| t.key("l")) as Box<dyn FnOnce(&Test)>;
    let shut = || Box::new(|t: &Test| t.ui.set_list_open(false)) as Box<dyn FnOnce(&Test)>;
    let keys = (0..5)
        .flat_map(|_| [key(), shut()])
        .chain([key()])
        .collect();
    let written = Rc::new(std::cell::Cell::new(0));
    test.note("closed.rows", test.ui.get_list_rows().row_count());
    time_each(
        test,
        keys,
        Vec::new(),
        Box::new(move |test, times| {
            let opened: Vec<_> = times.into_iter().step_by(2).collect();
            note(&test, "open", &opened);
            test.ui.set_list_rows(slint::ModelRc::new(Counted {
                rows: test.ui.get_list_rows(),
                written: written.clone(),
            }));
            let count = written.clone();
            // Until every row that can be seen has its picture.
            let start = Instant::now();
            let mut steps: VecDeque<Step> = VecDeque::new();
            steps.push_back((
                5000,
                Box::new(move |t| {
                    let top = t.ui.get_list_top() as usize;
                    let rows = t.ui.get_list_rows();
                    let ready = |row: usize| {
                        rows.row_data(row)
                            .is_some_and(|row| row.picture.size().width > 1)
                    };
                    t.note("view.ready", (top..top + 8).all(ready));
                    t.note("view.written", count.get());
                    t.note("view.after", start.elapsed().as_millis());
                    t.picture("opened");
                    count.set(0);
                }),
            ));
            let own = test.clone();
            steps.push_back((
                0,
                Box::new(move |_| {
                    let top = own.ui.get_list_top() as usize;
                    let arrivals = (0..40).map(|index| {
                        Box::new(move |t: &Test| {
                            deliver(t, top + index % 8, 90 + index as u32 / 8, 8.)
                        }) as Box<dyn FnOnce(&Test)>
                    });
                    let own = own.clone();
                    time_each(
                        own,
                        arrivals.collect(),
                        Vec::new(),
                        Box::new(move |test, times| {
                            note(&test, "arrive", &times);
                            test.note("arrive.written", written.replace(0));
                            let wheel = |t: &Test| {
                                let position = LogicalPosition::new(
                                    t.ui.get_list_x() + 200.,
                                    t.ui.get_list_y() + 200.,
                                );
                                t.ui.window().dispatch_event(WindowEvent::PointerScrolled {
                                    position,
                                    delta_x: 0.,
                                    delta_y: -189.,
                                });
                            };
                            let wheels = (0..60).map(|_| Box::new(wheel) as Box<dyn FnOnce(&Test)>);
                            time_each(
                                test,
                                wheels.collect(),
                                Vec::new(),
                                Box::new(move |test, times| {
                                    note(&test, "scroll", &times);
                                    test.note("scroll.written", written.replace(0));
                                    advance(test, large_checks());
                                }),
                            );
                        }),
                    );
                }),
            ));
            // The report is written by `large_checks` alone, so this must not come to its end.
            steps.push_back((600_000, Box::new(|_| ())));
            advance(test, steps);
        }),
    );
}

/// Whether pictures and lengths find their films in a long list.
fn large_checks() -> VecDeque<Step> {
    use slint::Model;
    /// The places of the pictures of a width.
    fn with_width(t: &Test, width: u32) -> String {
        let rows = t.ui.get_list_rows();
        let rows = rows.iter().enumerate();
        let rows = rows.filter(|(_, row)| row.picture.size().width == width);
        let places: Vec<_> = rows.map(|(index, _)| index.to_string()).collect();
        places.join(",")
    }
    fn pictures(t: &Test) -> usize {
        let rows = t.ui.get_list_rows();
        rows.iter()
            .filter(|row| row.picture.size().width > 1)
            .count()
    }
    steps! {
        3000 => move |t| {
            // Many more than are kept, none of them in view.
            for row in 500..900 { deliver(t, row, 41, 60.); }
            let top = t.ui.get_list_top() as usize;
            let rows = t.ui.get_list_rows();
            let kept = (top..top + 8).filter(|row| rows.row_data(*row).unwrap().picture.size().width > 1).count();
            t.note("kept", format!("{kept} {} {}", pictures(t), rows.row_data(899).unwrap().picture.size().width));
            for row in 0..1000 { deliver(t, row, 41, 60.); }
            t.note("total", t.ui.get_list_text());
            // The rows change their order while a picture is on its way.
            let moved = t.player.files.borrow()[700].clone();
            t.ui.invoke_move_film(700, 3);
            let picture = slint::Image::from_rgba8(slint::SharedPixelBuffer::new(43, 5));
            t.player.list_picture_ready(moved.clone(), picture.clone(), 60.);
            t.note("moved", with_width(t, 43));
            // One of another folder.
            let gone = moved.with_file_name("gone.mkv");
            t.player.list_picture_ready(gone, picture, 60.);
            t.note("gone", with_width(t, 43));
            // While the list is closed, a picture comes and the order changes.
            t.ui.invoke_show_list(false);
            deliver(t, 5, 47, 60.);
            t.ui.invoke_move_film(5, 1);
            let now = t.ui.get_list_now();
            t.ui.invoke_move_film(0, 999);
            t.note("closed.now", now - t.ui.get_list_now());
            t.ui.invoke_move_film(999, 0);
            t.ui.invoke_show_list(true);
            t.note("reopened", with_width(t, 47));
            // mpv tells the length of the film that plays, after its row was made.
            let now = t.ui.get_list_now() as usize;
            t.player.changed(&t.ui, "duration", &crate::mpv::Value::Number(3661.));
            let row = t.ui.get_list_rows().row_data(now).unwrap();
            t.note("lengthened", format!("{} {}", row.length, t.ui.get_list_text()));
            // Another film takes the pictures that wait off the list, and they come back at once.
            let top = t.ui.get_list_top() as usize;
            t.player.list_pictures.replace(Default::default());
            t.ui.invoke_play_film(top as i32 + 2);
            t.note("asked", t.player.previews.borrow().as_ref().map_or(0, |previews| previews.waiting()));
            t.note("reopened.name", t.ui.get_list_rows().row_data(1).unwrap().name == t.player.files.borrow()[1].file_name().unwrap().to_string_lossy().as_ref());
        };
        // Not before the folder was read again, which asks for pictures too.
        2500 => |t| {
            t.picture("reopened");
            // Higher than the rows that are made ready in any window.
            t.ui.window().set_size(slint::LogicalSize::new(900., 2160.));
        };
        5000 => |t| {
            let top = t.ui.get_list_top() as usize;
            let height = t.ui.get_list_height();
            let last = top + ((height - 120.) / 63.) as usize;
            let rows = t.ui.get_list_rows();
            let without = (top..=last).filter(|row| rows.row_data(*row).is_none_or(|row| row.picture.size().width < 2)).count();
            t.note("tall", format!("{height} {} {without}", last - top + 1));
            t.picture("tall");
        };
    }
}

/// Back to the folder, after the list was found again.
fn folder_steps() -> VecDeque<Step> {
    steps! {
        600 => |t| t.key("l");
        200 => |t| t.ui.invoke_use_folder();
        500 => |t| {
            use slint::Model;
            t.note("rows", t.ui.get_list_rows().iter().map(|row| row.name).collect::<Vec<_>>().join("|"));
            t.note("own", t.ui.get_list_own());
        };
    }
}

/// When the bar has a button for the playlist, and that no other button moves under the pointer.
fn button_steps() -> VecDeque<Step> {
    /// The button, the room beside the time, and the films there are.
    fn note(t: &Test, name: &str) {
        let ui = &t.ui;
        let films = t.player.files.borrow().len();
        t.note(
            name,
            format!("{} {} {films}", ui.get_list_offered(), ui.get_tools_room()),
        );
        t.picture(name);
    }
    fn open(t: &Test, name: &str) {
        let series = PathBuf::from(&*t.player.path.borrow());
        let media = series.parent().unwrap().parent().unwrap().to_owned();
        t.player.open(&media.join(name));
    }
    fn leave(t: &Test) {
        t.ui.window().dispatch_event(WindowEvent::PointerExited);
    }
    fn long(t: &Test) {
        t.ui.set_position_text("1:36:05".into());
        t.ui.set_duration_text("2:01:33".into());
    }
    steps! {
        600 => |t| { note(t, "several"); t.hover(volume(t) - 20., t.ui.get_panel_y() + 42.); };
        400 => |t| { note(t, "over"); open(t, "lone/film.mkv"); };
        900 => |t| { note(t, "held"); leave(t); };
        400 => |t| { note(t, "one"); t.hover(t.ui.get_panel_width() - 80., t.ui.get_panel_y() + 42.); };
        400 => |t| { note(t, "over-one"); open(t, "series/ep 1.mkv"); };
        // On the gear, where nothing unfolds.
        900 => |t| { note(t, "held-one"); leave(t); };
        400 => |t| { note(t, "again"); open(t, "lone/film.mkv"); };
        900 => |t| {
            note(t, "single");
            let other = PathBuf::from(&*t.player.path.borrow()).with_file_name("../phone.mp4");
            t.player.add_films(&[other]);
        };
        200 => |t| { note(t, "added"); t.ui.invoke_remove_film(1); };
        200 => |t| { note(t, "removed"); t.ui.invoke_use_folder(); open(t, "keys/../parts.mkv"); };
        // The narrowest window, with everything that can be in the bar.
        900 => |t| t.ui.window().set_size(slint::LogicalSize::new(840., 480.));
        600 => |t| { t.ui.invoke_repeat_part(); t.player.mpv.set("pause", "yes"); };
        400 => |t| { long(t); note(t, "narrow"); t.hover(36., t.ui.get_panel_y() + 42.); };
        400 => |t| {
            note(t, "narrow-play");
            // The end of the time, beside the button for the next video.
            let y = t.ui.get_panel_y() + 42.;
            t.click(t.ui.get_total_x() + 41., y);
            t.note("covered", t.ui.get_settings().time_left);
            leave(t);
            // The folder, the three buttons of the window, and playing.
            for _ in 0..5 { t.key("\t"); }
        };
        // The videos before and after, and the time, which was under them.
        300 => |t| t.key("\t");
        300 => |t| t.key("\t");
        300 => |t| t.key("\t");
        400 => |t| {
            let keyboard = t.ui.global::<crate::Keyboard>();
            t.note("tabbed", format!("{} {:.0}", keyboard.get_on(), keyboard.get_at().x - t.ui.get_total_x()));
            t.picture("tabbed");
            t.ui.invoke_release_focus();
            let mut settings = t.ui.get_settings();
            (settings.language, settings.time_left) = (2, true);
            t.ui.set_settings(settings);
            t.ui.invoke_apply_settings();
        };
        400 => |t| { long(t); t.ui.set_left_text("\u{2212}0:25:28".into()); note(t, "narrow-en"); t.ui.invoke_repeat_part(); t.ui.set_framing(true); };
        400 => |t| { long(t); note(t, "frames"); };
        100 => |t| {
            let rooms = ["1:11:11", "1:44:44"].map(|time| {
                t.ui.set_position_text(time.into());
                t.ui.get_tools_room().to_string()
            });
            t.note("steady", rooms.join(" "));
        };
    }
}

/// The right edge of the volume button while it is closed.
fn volume(t: &Test) -> f32 {
    use slint::Model;
    let window = t.ui.window();
    let size = window.size().to_logical(window.scale_factor());
    // Those for chapters and the playlist are there only with some.
    let more = [
        t.ui.get_chapter_rows().row_count() > 0,
        t.ui.get_list_offered(),
    ];
    let buttons = 3 + more.iter().filter(|there| **there).count();
    size.width - 14. - buttons as f32 * 44. - 58.
}

pub fn start(ui: &AppWindow, player: &Rc<Player>, video: &Rc<RefCell<Option<Video>>>) {
    if std::env::var_os("GLISSADE_TEST_LAUNCH").is_some() {
        return;
    }
    let folder =
        PathBuf::from(std::env::var_os("GLISSADE_TEST_OUTPUT").expect("GLISSADE_TEST_OUTPUT"));
    let test = Rc::new(Test {
        ui: ui.clone_strong(),
        player: player.clone(),
        video: video.clone(),
        folder,
        report: RefCell::default(),
    });
    if std::env::var_os("GLISSADE_TEST_RESUME").is_some() {
        let steps = steps! {
            300 => |t| {
                t.state("resumed");
                for name in ["sub-delay", "sub-scale", "volume", "video-rotate", "panscan"] {
                    t.note(name, t.player.mpv.read(name));
                }
                t.key("\u{f700}");
            };
            200 => |t| { t.picture("resumed"); t.ui.invoke_restart(); };
            500 => |t| t.state("restarted");
        };
        wait_until_loaded(test, steps);
        return;
    }
    for (name, steps) in [
        ("GLISSADE_TEST_VIEW", view_steps as fn() -> VecDeque<Step>),
        ("GLISSADE_TEST_MINI", mini_steps),
        ("GLISSADE_TEST_REPEAT", repeat_steps),
        ("GLISSADE_TEST_JUMP", jump_steps),
        ("GLISSADE_TEST_BUTTON", button_steps),
        ("GLISSADE_TEST_LIST", || list_steps(false)),
        ("GLISSADE_TEST_LISTED", || list_steps(true)),
        ("GLISSADE_TEST_FOLDER", folder_steps),
        ("GLISSADE_TEST_LONG", long_list_steps),
    ] {
        if std::env::var_os(name).is_some() {
            wait_until_loaded(test, steps());
            return;
        }
    }
    if std::env::var_os("GLISSADE_TEST_LARGE").is_some() {
        let own = test.clone();
        let steps = steps! {
            1500 => |t| t.player.mpv.set("pause", "yes");
            1500 => move |_| large_steps(own);
            // The steps after that write the report.
            600_000 => |_| ();
        };
        wait_until_loaded(test, steps);
        return;
    }
    if std::env::var_os("GLISSADE_TEST_PHONE").is_some() {
        let steps = steps! {
            0 => |t| {
                let size = t.ui.window().size().to_logical(t.ui.window().scale_factor());
                t.picture("film");
                t.hover(size.width * 0.5, t.ui.get_panel_y());
            };
            1500 => |t| {
                let picture = t.ui.get_preview().to_rgba8();
                let text = picture.map_or(String::new(), |picture| {
                    let red = |pixel: &slint::Rgba8Pixel| pixel.r > pixel.g;
                    let ends = (red(&picture.as_slice()[0]), red(picture.as_slice().last().unwrap()));
                    format!("{}x{} {} {}", picture.width(), picture.height(), ends.0, ends.1)
                });
                t.note("preview", text);
            };
        };
        wait_until_loaded(test, steps);
        return;
    }
    if std::env::var_os("GLISSADE_TEST_SETTINGS").is_some() {
        wait_until_loaded(test, settings_steps());
        return;
    }
    if std::env::var_os("GLISSADE_TEST_START").is_some() {
        let steps = steps! {
            600 => |_| ();
            // Counted from the first frame, which comes late on a busy computer.
            600 => |t| {
                t.unfinished("films");
                t.note_point("card", t.ui.get_start_x() + 20., t.ui.get_start_y() + 60.);
                t.picture("start");
                let size = t.ui.window().size().to_logical(t.ui.window().scale_factor());
                let y = t.ui.get_start_y() + 32. + 22.;
                t.note_point("button", size.width / 2., y - 15.);
                t.hover(size.width / 2., y);
            };
            900 => |t| t.picture("flowing");
            2200 => |t| {
                t.picture("flowed");
                t.ui.window().dispatch_event(WindowEvent::PointerExited);
                t.note("height", t.ui.get_start_height());
                // Too much for one line, as a name can be.
                t.ui.set_notice("無法播放這個檔案：湖面起霧了，我們再等一下.mkv".into());
            };
            300 => |t| {
                t.note("height.notice", t.ui.get_start_height());
                t.picture("notice");
                t.ui.set_notice("".into());
                t.ui.set_unfinished(Default::default());
            };
            300 => |t| {
                t.note("height.alone", t.ui.get_start_height());
                t.picture("alone");
                t.player.show_unfinished(&t.ui);
            };
            300 => |t| t.right_click(100., 100.);
            300 => |t| {
                t.picture("start-menu");
                // Down to the first row, up to the last, round to the first and on to the second.
                for key in ["\u{f701}", "\u{f700}", "\u{f701}", "\u{f701}"] { t.key(key); }
            };
            200 => |t| { t.picture("start-menu-arrows"); t.key("\n"); };
            300 => |t| {
                t.note("arrows", t.ui.get_pinned() && !t.ui.get_context_open());
                t.ui.invoke_run_action(12);
                t.ui.set_dragging_file(true);
                t.picture("dragging");
                t.ui.set_dragging_file(false);
                t.ui.set_settings_open(true);
            };
            300 => |t| {
                t.picture("start-settings");
                t.ui.set_settings_open(false);
                // The gear on the right of the main button. The card makes room for the settings.
                let size = t.ui.window().size().to_logical(t.ui.window().scale_factor());
                t.click(size.width / 2. + 74. + 6. + 22., t.ui.get_start_y() + 32. + 22.);
            };
            80 => |t| t.picture("start-fading");
            400 => |t| {
                t.note("gear", t.ui.get_settings_open());
                t.picture("start-faded");
                t.click(60., 560.);
                t.note("stays", t.ui.get_settings_open());
                t.key("\u{1b}");
            };
            400 => |t| {
                // The button at the end of the first film. Beside it a press would open the film.
                t.hover(t.ui.get_start_x() + 346., t.ui.get_start_y() + t.ui.get_start_height() - 18. - 75.);
            };
            900 => |t| {
                t.picture("aimed");
                t.click(t.ui.get_start_x() + 346., t.ui.get_start_y() + t.ui.get_start_height() - 18. - 75.);
            };
            400 => |t| {
                t.unfinished("taken.out");
                t.picture("taken-out");
                t.click(t.ui.get_message_right() - 30., t.ui.get_message_y() + 22.);
            };
            400 => |t| {
                t.unfinished("put.back");
                t.ui.window().dispatch_event(WindowEvent::PointerExited);
                // The main button, the settings, the first film, then its button.
                for _ in 0..4 { t.key("\t"); }
            };
            300 => |t| { t.picture("reached"); t.key("\n"); };
            400 => |t| {
                t.unfinished("taken.out.again");
                // As before every key that Windows sends.
                t.ui.invoke_release_focus();
                let control = SharedString::from(slint::platform::Key::Control);
                t.ui.window().dispatch_event(WindowEvent::KeyPressed { text: control.clone() });
                t.key("z");
                t.ui.window().dispatch_event(WindowEvent::KeyReleased { text: control });
            };
            400 => |t| {
                t.unfinished("put.back.again");
                // The first film, above the second.
                t.click(t.ui.get_start_x() + 100., t.ui.get_start_y() + t.ui.get_start_height() - 18. - 75.);
            };
            1200 => |t| {
                let path = t.player.path.borrow().clone();
                let memory = t.player.memory.borrow();
                t.note("chosen.path", format!("{path} {:?} {}", memory.film(&path), memory.settings.resume));
                drop(memory);
                t.state("chosen"); t.note("loaded", t.ui.get_loaded() && !t.ui.get_dusk()); t.picture("chosen"); };
            0 => |t| { t.ui.invoke_forget_films(); };
            200 => |t| { use slint::Model; t.note("forgotten", t.ui.get_unfinished().row_count() == 0); };
        };
        advance(test, steps);
        return;
    }
    if std::env::var_os("GLISSADE_TEST_MEDIA").is_some() {
        // Another program presses the media keys meanwhile, and closes the window.
        return;
    }
    if std::env::var_os("GLISSADE_TEST_WHEEL").is_some() {
        let turn = |t: &Test, y: f32, delta_y: f32| {
            let position = LogicalPosition::new(300., y);
            let delta_x = 0.;
            t.ui.window().dispatch_event(WindowEvent::PointerScrolled {
                position,
                delta_x,
                delta_y,
            });
        };
        let steps = steps! {
            300 => move |t| {
                for _ in 0..3 {
                    turn(t, 200., -60.);
                }
                // A touchpad, in small parts.
                for _ in 0..8 {
                    turn(t, 200., -15.);
                }
            };
            200 => move |t| {
                t.note("wheel", t.player.mpv.read("volume"));
                t.picture("wheel");
                turn(t, t.ui.get_panel_y() + 60., 60.);
            };
            200 => move |t| {
                t.note("wheel-bar", t.player.mpv.read("volume"));
                t.ui.set_settings_open(true);
                turn(t, 200., -60.);
            };
            200 => |t| {
                t.note("wheel-settings", t.player.mpv.read("volume"));
                t.ui.set_settings_open(false);
                t.note("awake.playing", crate::awake::held());
                t.key(" ");
            };
            300 => |t| { t.note("awake.paused", crate::awake::held()); t.key(" "); };
            300 => |t| t.note("awake.resumed", crate::awake::held());
        };
        wait_until_loaded(test, steps);
        return;
    }
    if std::env::var_os("GLISSADE_TEST_SINGLE").is_some() {
        let steps = steps! {
            0 => |t| {
                let size = t.ui.window().size();
                t.note("size", format!("{}x{}", size.width, size.height));
                std::fs::write(t.folder.join("ready"), "").unwrap();
            };
            5000 => |t| t.note("name", t.ui.get_name());
        };
        wait_until_loaded(test, steps);
        return;
    }
    if std::env::var_os("GLISSADE_TEST_CHAPTERS").is_some() {
        let steps = steps! {
            0 => |t| t.ui.invoke_seek_to(0.6, true);
            500 => |t| t.ui.set_menu(4);
            200 => |t| t.picture("early");
            2500 => |t| {
                use slint::Model;
                let rows = t.ui.get_chapter_rows();
                // Red in the first half of the film, and green in the second.
                let colors = rows.iter().map(|row| {
                    let pixels = row.picture.to_rgba8().map(|pixels| pixels.as_slice()[0]);
                    pixels.map_or('-', |pixel| if pixel.r > pixel.g { 'r' } else { 'g' })
                });
                t.note("colors", colors.collect::<String>());
                t.note("second", rows.row_data(1).unwrap().name);
                t.picture("list");
                // Another menu, then back.
                t.ui.set_menu(1);
            };
            200 => |t| t.ui.set_menu(4);
            200 => |t| { t.picture("again"); t.ui.set_menu(0); };
            200 => |t| t.picture("closed");
        };
        wait_until_loaded(test, steps);
        return;
    }
    if std::env::var_os("GLISSADE_TEST_DIALOG").is_some() {
        let watch = Rc::new(RefCell::new(None));
        let watched = watch.clone();
        let steps = steps! {
            300 => move |t| {
                watch.replace(Some(watch_dialog()));
                t.ui.invoke_open_video();
            };
            3500 => move |t| {
                let drawn = watched.take().unwrap().join().unwrap();
                t.note("frames", drawn.map_or(-1, |frames| frames as i32));
            };
            500 => |t| t.state("after");
        };
        wait_until_loaded(test, steps);
        return;
    }
    if std::env::var_os("GLISSADE_TEST_KEYBOARD").is_some() {
        wait_until_loaded(test, keyboard_steps());
        return;
    }
    if std::env::var_os("GLISSADE_TEST_NEWS").is_some() {
        wait_until_loaded(test, news_steps());
        return;
    }
    if std::env::var_os("GLISSADE_TEST_KNOWN").is_some() {
        let steps = steps! {
            3500 => |t| {
                let ui = &t.ui;
                let text = (ui.get_update_state(), ui.get_update_words(), ui.get_message(), ui.get_message_action());
                t.note("news", format!("{} [{}] [{}|{}]", text.0, text.1, text.2, text.3));
                t.right_click(400., 60.);
            };
            300 => |t| t.picture("menu");
        };
        wait_until_loaded(test, steps);
        return;
    }
    if std::env::var_os("GLISSADE_TEST_UPDATE").is_some() {
        wait_until_loaded(test, update_steps());
        return;
    }
    if std::env::var_os("GLISSADE_TEST_NAMES").is_some() {
        let steps = steps! {
            0 => |t| t.right_click(400., 150.);
            300 => |t| t.hover_row(2);
            // The first of the two is short, the second is not.
            500 => |t| t.hover(t.ui.get_menu_x() + 100., t.ui.get_menu_y() + 31.);
            600 => |t| {
                use slint::Model;
                let names: Vec<_> = t.ui.get_subtitles().iter().map(|track| track.label).collect();
                t.note("names", names.join("|"));
                t.note("short", t.ui.get_tip_shown());
                t.hover(t.ui.get_menu_x() + 100., t.ui.get_menu_y() + 73.);
            };
            300 => |t| t.note("early", t.ui.get_tip_shown());
            400 => |t| {
                t.note("tip", t.ui.get_tip_text());
                t.note("shown", t.ui.get_tip_shown());
                t.picture("names");
                t.key("\u{1b}");
            };
            600 => |t| t.note("left", !t.ui.get_tip_shown());
        };
        wait_until_loaded(test, steps);
        return;
    }
    if std::env::var_os("GLISSADE_TEST_DUAL").is_some() {
        wait_until_loaded(test, dual_steps());
        return;
    }
    if std::env::var_os("GLISSADE_TEST_LONE").is_some() {
        let steps = steps! {
            900 => |t| {
                use slint::Model;
                let names: Vec<_> = t.ui.get_subtitles().iter().map(|track| track.label).collect();
                t.note("names", names.join(", "));
                t.note("subtitled", t.ui.get_subtitled());
                t.note("external", t.player.mpv.read("current-tracks/sub/external"));
            };
        };
        wait_until_loaded(test, steps);
        return;
    }
    if std::env::var_os("GLISSADE_TEST_FORMATS").is_some() {
        let state = |t: &Test, number: usize| {
            let decoded = t.player.mpv.read("video-codec");
            let text = format!("{} {}", t.ui.get_name(), decoded);
            t.note(&format!("format.{number}"), text);
            t.note(&format!("position.{number}"), t.player.mpv.read("time-pos"));
            t.key("\u{f72d}");
        };
        let steps = steps! {
            800 => move |t| state(t, 0);
            800 => move |t| state(t, 1);
            800 => move |t| state(t, 2);
            800 => move |t| state(t, 3);
            800 => move |t| state(t, 4);
            800 => move |t| state(t, 5);
            800 => move |t| state(t, 6);
        };
        wait_until_loaded(test, steps);
        return;
    }
    if std::env::var_os("GLISSADE_TEST_SERIES").is_some() {
        let around = |t: &Test, name: &str| {
            let ui = &t.ui;
            let found = (ui.get_name(), ui.get_has_previous(), ui.get_has_next());
            t.note(name, format!("{} {} {}", found.0, found.1, found.2));
        };
        let steps = steps! {
            300 => move |t| {
                t.note("maximized", t.ui.get_window_maximized());
                around(t, "first");
                // The next video, beside the play button once that is under the pointer.
                let position = LogicalPosition::new(36., t.ui.get_panel_y() + 42.);
                t.ui.window().dispatch_event(WindowEvent::PointerMoved { position });
            };
            300 => |t| {
                t.picture("transport");
                t.click(132., t.ui.get_panel_y() + 42.);
            };
            700 => move |t| {
                around(t, "second");
                t.ui.invoke_seek_to(0.97, true);
            };
            1500 => move |t| {
                around(t, "third");
                t.ui.invoke_seek_to(0.97, true);
            };
            1200 => move |t| {
                around(t, "last");
                t.note("ended", t.ui.get_ended());
                t.key("\u{f72c}");
            };
            700 => move |t| around(t, "back");
        };
        wait_until_loaded(test, steps);
        return;
    }
    if std::env::var_os("GLISSADE_TEST_QUICK").is_some() {
        let decoder = |t: &Test, name: &str| {
            let read = |property: &str| t.player.mpv.read(property);
            let of = [
                read("hwdec-current"),
                read("gpu-hwdec-interop"),
                read("vid"),
            ];
            t.note(name, of.join(" "));
            t.note(&format!("{name}.position"), t.ui.get_position());
        };
        let beside = |t: &Test, name: &str| {
            let path = PathBuf::from(&*t.player.path.borrow());
            t.player.open(&path.with_file_name(name));
        };
        let steps = steps! {
            300 => move |t| {
                RENDERER.with_borrow(|name| t.note("renderer", name));
                decoder(t, "light");
                t.picture("light");
                beside(t, "uhd60.mkv");
            };
            1800 => move |t| {
                decoder(t, "heavy");
                t.note("heavy.loaded", t.ui.get_loaded());
                t.note("heavy.notice", t.ui.get_notice());
                t.picture("heavy");
                beside(t, "plain.mkv");
            };
            1000 => move |t| {
                decoder(t, "again");
                t.picture("again");
            };
        };
        wait_until_loaded(test, steps);
        return;
    }
    let speed_only = std::env::var_os("GLISSADE_TEST_SPEED").is_some();
    let mut steps = VecDeque::new();
    if !speed_only {
        steps = steps! {
            // The pointer rests on the timeline, at three quarters.
            0 => |t| {
                let ui = &t.ui;
                let x = ui.get_panel_x() + ui.get_panel_width() * 0.75;
                t.note_point("preview-point", x, ui.get_panel_y() - 60.);
                let position = LogicalPosition::new(x, ui.get_panel_y());
                ui.window().dispatch_event(WindowEvent::PointerMoved { position });
            };
            1200 => |t| {
                t.note("previewed", t.ui.get_previewed());
                t.picture("preview");
                t.ui.window().dispatch_event(WindowEvent::PointerExited);
            };
            100 => |t| t.note("preview-left", !t.ui.get_previewed());
            // In a window the controls stay, and so do the subtitles.
            0 => |t| rest(&t.ui);
            600 => |t| {
                t.state("docked");
                t.picture("docked");
                t.note("volume.closed", !t.ui.get_volume_open());
                // The volume button, after the ones for playing.
                let position = LogicalPosition::new(volume(t) - 20., t.ui.get_panel_y() + 42.);
                t.ui.window().dispatch_event(WindowEvent::PointerMoved { position });
            };
            300 => |t| {
                t.note("volume.hovered", t.ui.get_volume_open());
                t.picture("volume");
                // Out along the slider, which must stay open.
                let position = LogicalPosition::new(volume(t) - 100., t.ui.get_panel_y() + 42.);
                t.ui.window().dispatch_event(WindowEvent::PointerMoved { position });
            };
            200 => |t| {
                t.note("volume.on-slider", t.ui.get_volume_open());
                t.ui.window().dispatch_event(WindowEvent::PointerExited);
            };
            200 => |t| { t.note("volume.left", !t.ui.get_volume_open()); t.key("\u{f701}"); };
            200 => |t| {
                t.note("hint.volume", t.ui.get_hint_text());
                t.picture("hint-volume");
                t.key("\u{f700}");
                t.key("\u{f703}");
                t.key("\u{f703}");
            };
            200 => |t| { t.note("hint.forward", t.ui.get_hint_text()); t.note("hint.aside", !t.ui.get_hint_middle()); t.note_point("hint.corner", t.ui.get_hint_x(), t.ui.get_hint_y()); t.picture("hint-forward"); t.key("\u{f702}"); };
            200 => |t| { t.note("hint.back", t.ui.get_hint_text()); t.picture("hint-back"); t.key("\u{f72d}"); };
            200 => |t| { t.note("hint.next", t.ui.get_hint_text()); t.picture("hint-next"); };
            1200 => |t| t.note("hint.left", !t.ui.get_hint_shown());
            // The play button, first in the bar.
            0 => |t| t.click(36., t.ui.get_panel_y() + 42.);
            300 => |t| { t.state("docked-paused"); t.key(" "); };
            200 => |t| t.key(" ");
            200 => |t| { t.picture("hint-pause"); t.key(" "); };
            100 => |t| { t.note("hint.play", t.ui.get_hint_middle() && t.ui.get_hint_shown()); t.picture("hint-play"); };
            0 => |t| {
                t.click(300., 200.);
                t.click(300., 200.);
            };
            600 => |t| {
                t.state("double-click");
                t.note("double-click.fullscreen", t.ui.window().is_fullscreen());
                t.note_point("panel", t.ui.get_panel_x(), t.ui.get_panel_y());
            };
            // The controls leave, and the subtitles go down.
            0 => |t| rest(&t.ui);
            600 => |t| { t.state("hidden"); t.picture("hidden"); };
            100 => |t| t.player.wake();
            // Part of the way up shows that the move is animated.
            90 => |t| t.state("moving");
            600 => |t| {
                t.state("shown");
                t.picture("shown");
                // The times of a long film need the most room.
                t.ui.set_position_text("1:36:05".into());
                t.ui.set_duration_text("2:01:33".into());
                t.picture("long");
                t.ui.set_duration_text("1:00".into());
            };
            // Nothing happens for longer than the controls stay.
            900 => |t| t.state("idle");
            // The same, with the pointer on the controls.
            0 => |t| {
                let scale = f64::from(t.ui.window().scale_factor());
                let (x, y) = (t.ui.get_panel_x() + 30., t.ui.get_panel_y() + 30.);
                t.player.pointer.set(Some((f64::from(x) * scale, f64::from(y) * scale)));
                t.player.wake();
            };
            1700 => |t| { t.state("resting"); t.player.pointer.set(None); };
            // The play button, on the left.
            0 => |t| {
                t.player.wake();
                t.click(44., t.ui.get_panel_y() + 70.);
            };
            1700 => |t| t.state("paused");
            0 => |t| t.key(" ");
            300 => |t| t.state("resumed");
            0 => |t| t.ui.invoke_seek_to(0.5, true);
            500 => |t| {
                t.state("sought");
                t.note("duration", t.ui.get_duration());
                t.ui.set_menu(1);
                t.player.wake();
            };
            300 => |t| {
                t.picture("menu");
                // The buttons of the two rows at the bottom of the menu.
                let ui = &t.ui;
                let (right, bottom) = (ui.get_menu_right(), ui.get_menu_bottom());
                let more = right - 12. - 5. - 17.;
                t.click(more, bottom - 12. - 20.);
                t.click(more, bottom - 12. - 20.);
                t.click(more, bottom - 12. - 64.);
            };
            200 => |t| {
                t.note("menu.delay", t.player.mpv.read("sub-delay"));
                t.note("menu.scale", t.player.mpv.read("sub-scale"));
                t.picture("menu-changed");
            };
            1500 => |t| { t.state("menu"); t.ui.set_menu(0); };
            0 => |t| t.key("\u{1b}");
            600 => |t| {
                t.state("escape");
                t.note("escape.fullscreen", t.ui.window().is_fullscreen());
                t.ui.set_menu(1);
            };
            300 => |t| { t.picture("docked-menu"); t.ui.set_menu(3); };
            300 => |t| { t.picture("speeds"); t.ui.set_menu(0); };
            // The second of three chapters, from a pause.
            0 => |t| {
                use slint::Model;
                t.note("chapters", t.ui.get_chapter_rows().row_count());
                t.player.mpv.set("pause", "yes");
                if t.ui.get_chapter_rows().row_count() > 0 { t.ui.set_menu(4); }
            };
            700 => |t| {
                t.picture("chapters");
                if t.ui.get_menu() == 4 {
                    t.click(t.ui.get_menu_right() - 138., t.ui.get_menu_bottom() - 12. - 59. - 4. - 30.);
                }
            };
            500 => |t| {
                t.state("chapter");
                t.note("chapter.now", t.ui.get_chapter_now());
                t.note("chapter.menu", t.ui.get_menu());
                t.ui.invoke_seek_to(0.58, true);
            };
            // The right-click menu opens at the pointer, or to its other side at an edge. With too
            // little room on both it moves up.
            0 => |t| t.right_click(400., 300.);
            200 => |t| { t.context("moved"); t.key("\u{1b}"); };
            200 => |t| t.right_click(400., 60.);
            300 => |t| {
                t.context("context");
                t.picture("context");
                // Resting on a row opens its list beside the menu.
                t.hover_row(2);
            };
            400 => |t| {
                t.beside("subtitles");
                t.picture("beside");
                use slint::Model;
                let names: Vec<_> = t.ui.get_subtitles().iter().map(|track| track.label).collect();
                t.note("subtitle.names", names.join(", "));
                // On the way to the list the pointer may cross another row.
                t.hover_row(3);
                t.hover(t.ui.get_menu_x() + 100., t.ui.get_menu_y() + 100.);
            };
            400 => |t| { t.beside("crossed"); t.hover_row(1); };
            400 => |t| {
                t.beside("speed");
                // The fifth is 1.5×.
                t.click(t.ui.get_menu_x() + 100., t.ui.get_menu_y() + 12. + 4. * 42. + 19.);
            };
            200 => |t| {
                t.beside("chosen");
                t.note("chosen.speed", t.player.mpv.read("speed"));
                t.ui.invoke_choose_speed(1.);
                t.right_click(400., 150.);
                t.hover_row(0);
            };
            500 => |t| { t.beside("chapters"); t.picture("beside-chapters"); t.key("\u{1b}"); };
            0 => |t| { t.beside("escaped"); t.key("\u{1b}"); };
            100 => |t| {
                t.note("context.closed", !t.ui.get_context_open());
                let size = t.ui.window().size().to_logical(t.ui.window().scale_factor());
                t.right_click(size.width - 20., size.height - 100.);
            };
            300 => |t| {
                t.context("corner");
                t.hover_row(2);
            };
            400 => |t| {
                t.beside("left");
                t.picture("beside-left");
                // The fourth row from the bottom keeps the window on top.
                let ui = &t.ui;
                t.click(ui.get_context_x() + 100., ui.get_context_y() + ui.get_context_height() - 10. - 146.);
            };
            200 => |t| {
                let size = t.ui.window().size().to_logical(t.ui.window().scale_factor());
                t.note("pinned", t.ui.get_pinned() && !t.ui.get_context_open());
                t.key("T");
                t.key("s");
                // Down to the controls, across the subtitles.
                t.right_click(340., size.height - 455.);
            };
            200 => |t| {
                t.picture("low");
                let ui = &t.ui;
                let end = ui.get_context_y() + ui.get_context_height();
                let clear = end <= ui.get_panel_y() && !ui.get_context_solid();
                t.note("low", clear);
                t.key("\u{1b}");
            };
            800 => |t| { t.note("unpinned", !t.ui.get_pinned()); t.picture("toast"); };
            0 => |t| { t.ui.invoke_choose_subtitle(0); t.ui.invoke_set_level(60.); };
            300 => |t| t.note("subtitles-off", !t.ui.get_subtitled());
        };
    }
    if std::env::var_os("GLISSADE_TEST_PREVIEW").is_some() {
        // Up to where the pointer leaves the timeline.
        steps.truncate(3);
        wait_until_loaded(test, steps);
        return;
    }
    steps.extend(steps! {
        0 => |t| {
            t.player.wake();
            if let Some(video) = &*t.video.borrow() { video.take_timing(); }
            t.note("drops-before", t.player.mpv.read("frame-drop-count"));
        };
        4000 => |t| {
            let timing = t.video.borrow().as_ref().map(Video::take_timing).unwrap_or_default();
            t.note("drops-after", t.player.mpv.read("frame-drop-count"));
            t.note("decoder-drops", t.player.mpv.read("decoder-frame-drop-count"));
            t.note("frames", timing.frames);
            t.note("draw-average-ms", timing.total.as_secs_f64() * 1000. / f64::from(timing.frames.max(1)));
            t.note("draw-longest-ms", timing.longest.as_secs_f64() * 1000.);
            t.note("glass-ms", timing.glass.as_secs_f64() * 1000.);
            t.note("hwdec", t.player.mpv.read("hwdec-current"));
            t.picture("end");
        };
        200 => |t| RENDERER.with_borrow(|name| t.note("renderer", name));
    });
    if speed_only {
        let own = test.clone();
        let points = VecDeque::from([0.75, 0.25, 0.9, 0.1, 0.6, 0.4]);
        steps.push_back((0, Box::new(move |_| preview_times(own, points, Vec::new()))));
        steps.push_back((3000, Box::new(|_| ())));
    }
    wait_until_loaded(test, steps);
}

/// Keeps what covers the place of the window until it opens.
pub fn keep_curtain((width, height): (i32, i32), pixels: &[u32]) {
    let Some(folder) = std::env::var_os("GLISSADE_TEST_CANVAS") else {
        return;
    };
    let mut image = format!("P6\n{width} {height}\n255\n").into_bytes();
    for pixel in pixels {
        image.extend([16, 8, 0].map(|shift| (pixel >> shift) as u8));
    }
    std::fs::write(PathBuf::from(folder).join("curtain.ppm"), image).expect("Unable to save it");
}

/// Keeps the first picture of each kind next to the result of `note_launch`.
pub fn keep_canvas(still: bool, (width, height): (i32, i32), pixels: &[u8]) {
    let Some(folder) = std::env::var_os("GLISSADE_TEST_CANVAS") else {
        return;
    };
    let mut image = format!("P6\n{width} {height}\n255\n").into_bytes();
    // OpenGL begins at the bottom.
    for row in pixels.chunks_exact(width as usize * 4).rev() {
        image.extend(row.chunks_exact(4).flat_map(|pixel| &pixel[..3]));
    }
    let name = if still { "still.ppm" } else { "film.ppm" };
    std::fs::write(PathBuf::from(folder).join(name), image).expect("Unable to save the picture");
}

/// How long after the process began the window had its first frame, the video its first picture,
/// and the film began to play. Called after every frame when `GLISSADE_TEST_LAUNCH` names a file.
pub fn note_launch(seen: Seen) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn GetProcessTimes(
            process: *mut std::ffi::c_void,
            created: *mut u64,
            ended: *mut u64,
            kernel: *mut u64,
            user: *mut u64,
        ) -> i32;
        fn GetSystemTimePreciseAsFileTime(now: *mut u64);
    }
    thread_local!(static FIRST: std::cell::Cell<[Option<f64>; 2]> = const { std::cell::Cell::new([None; 2]) });
    let Some(result) = std::env::var_os("GLISSADE_TEST_LAUNCH") else {
        return;
    };
    let (mut created, mut now, mut other) = (0, 0, [0; 3]);
    let [ended, kernel, user] = &mut other;
    // SAFETY: all point to a value of 64 bits, which is what a FILETIME is.
    unsafe {
        GetProcessTimes(GetCurrentProcess(), &mut created, ended, kernel, user);
        GetSystemTimePreciseAsFileTime(&mut now);
    }
    let time = (now - created) as f64 / 10_000.;
    let [window, picture] = FIRST.get();
    let window = window.unwrap_or(time);
    let picture = picture.or((seen != Seen::Nothing).then_some(time));
    FIRST.set([Some(window), picture]);
    if seen == Seen::Film || std::env::args_os().len() < 2 {
        let picture = picture.unwrap_or(time);
        std::fs::write(result, format!("{window:.1} {picture:.1} {time:.1}"))
            .expect("Unable to save the times");
        let _ = slint::quit_event_loop();
    }
}
