//! Drives the real window for `gui_test.py` and writes what happened.
use crate::{AppWindow, Player, Video, rest};
use slint::{
    ComponentHandle, LogicalPosition, SharedString, Timer,
    platform::{PointerEventButton, WindowEvent},
};
use std::{
    cell::RefCell, collections::VecDeque, fmt::Write, path::PathBuf, rc::Rc, time::Duration,
};

#[link(name = "opengl32")]
unsafe extern "system" {
    fn glGetString(name: u32) -> *const std::ffi::c_char;
}
const GL_RENDERER: u32 = 0x1F01;

thread_local! {
    static RENDERER: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Notes the graphics card. Called while the context is current.
pub fn note_renderer() {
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
        self.note(&format!("{name}.shown"), self.ui.get_shown());
        self.note(&format!("{name}.playing"), self.ui.get_playing());
        self.note(&format!("{name}.position"), self.ui.get_position());
        self.note(&format!("{name}.sub-pos"), self.player.mpv.read("sub-pos"));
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

pub fn start(ui: &AppWindow, player: &Rc<Player>, video: &Rc<RefCell<Option<Video>>>) {
    let folder = PathBuf::from(std::env::var_os("GLIDE_TEST_OUTPUT").expect("GLIDE_TEST_OUTPUT"));
    let test = Rc::new(Test {
        ui: ui.clone_strong(),
        player: player.clone(),
        video: video.clone(),
        folder,
        report: RefCell::default(),
    });
    let speed_only = std::env::var_os("GLIDE_TEST_SPEED").is_some();
    let mut steps = VecDeque::new();
    if !speed_only {
        steps = steps! {
            // The controls leave, and the subtitles go down.
            0 => |t| rest(&t.ui);
            600 => |t| { t.state("hidden"); t.picture("hidden"); };
            100 => |t| t.player.wake();
            // Part of the way up shows that the move is animated.
            90 => |t| t.state("moving");
            600 => |t| { t.state("shown"); t.picture("shown"); };
            // Nothing happens for longer than the controls stay.
            2000 => |t| t.state("idle");
            // The play button, in the middle of the panel.
            100 => |t| t.player.wake();
            300 => |t| {
                let size = t.ui.window().size().to_logical(t.ui.window().scale_factor());
                t.click(size.width / 2., size.height - 28. - 104. + 42. + 26.);
            };
            2400 => |t| t.state("paused");
            0 => |t| t.key(" ");
            300 => |t| t.state("resumed");
            0 => |t| t.ui.invoke_seek_to(0.5, true);
            500 => |t| {
                t.state("sought");
                t.note("duration", t.ui.get_duration());
                t.ui.set_menu(1);
                t.player.wake();
            };
            300 => |t| t.picture("menu");
            2200 => |t| { t.state("menu"); t.ui.set_menu(0); };
            0 => |t| t.ui.invoke_choose_subtitle(0);
            300 => |t| {
                t.note("subtitles-off", !t.ui.get_subtitled());
                t.click(300., 200.);
                t.click(300., 200.);
            };
            500 => |t| {
                t.state("double-click");
                t.note("double-click.fullscreen", t.ui.window().is_fullscreen());
                t.key("\u{1b}");
            };
            500 => |t| t.note("escape.fullscreen", t.ui.window().is_fullscreen());
        };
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
            t.note("hwdec", t.player.mpv.read("hwdec-current"));
            t.picture("end");
        };
        200 => |t| RENDERER.with_borrow(|name| t.note("renderer", name));
    });
    wait_until_loaded(test, steps);
}
