#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Glissade, a video player. mpv plays, Slint draws the controls over its picture.
#[cfg_attr(target_os = "linux", path = "linux/awake.rs")]
mod awake;
#[cfg_attr(target_os = "linux", path = "linux/curtain.rs")]
mod curtain;
mod decoder;
#[cfg_attr(target_os = "linux", path = "linux/default_app.rs")]
mod default_app;
#[cfg(target_os = "linux")]
#[path = "linux/desktop.rs"]
mod desktop;
mod folder;
#[cfg_attr(target_os = "linux", path = "linux/fonts.rs")]
mod fonts;
mod gl;
mod glass;
#[cfg(target_os = "linux")]
#[path = "linux/icons.rs"]
mod icons;
mod jump;
mod keys;
mod lang;
#[cfg_attr(target_os = "linux", path = "linux/media_keys.rs")]
mod media_keys;
mod memory;
mod mini;
#[cfg(target_os = "linux")]
#[path = "linux/motion.rs"]
mod motion;
mod mpv;
mod panel;
#[cfg_attr(target_os = "linux", path = "linux/pictures.rs")]
mod pictures;
mod playlist;
mod preview;
mod repeat;
#[cfg(feature = "self-test")]
mod self_test;
mod settings;
#[cfg_attr(target_os = "linux", path = "linux/single.rs")]
mod single;
mod still;
mod subtitles;
mod title_bar;
mod update;
mod video;
mod view;
#[cfg_attr(target_os = "linux", path = "linux/web.rs")]
mod web;
mod window_state;

use awake::Awake;
use glass::{Area, Kind, Pane};
use lang::{say, tr};
use media_keys::{MediaKeys, Press, Shown};
use memory::{Memory, Unfinished, resume_point};
use mpv::{Event, Mpv, Value};
use preview::{Key, Picture, Previews, Request};
use slint::{
    ComponentHandle, Image, Model, ModelRc, RenderingState, SharedString, Timer, TimerMode,
    VecModel,
    winit_030::{
        EventResult, WinitWindowAccessor,
        winit::{
            event::{ElementState, MouseButton, WindowEvent},
            window::WindowLevel,
        },
    },
};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    ffi::c_void,
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use still::{Decoding, Still};
use update::Updates;
use video::{Layout, Video};

slint::include_modules!();

/// The room for a preview, as in `ui/main.slint`.
const PREVIEW_ROOM: (f64, f64) = (192., 108.);
/// Previews along the timeline, about two pixels apart.
const PREVIEW_STEPS: f32 = 480.;
const KEPT_PREVIEWS: usize = 128;
/// The room for the picture of a chapter, as in `ui/chapters.slint`.
const CHAPTER_ROOM: (f64, f64) = (84., 47.);
/// How many films the start screen offers to go on with.
const SHOWN_UNFINISHED: usize = 2;
/// How long after the last move or change of size the window is what it will be.
#[cfg(target_os = "linux")]
const SETTLED: Duration = Duration::from_millis(100);
/// A file that is told of so soon after one has left is still that one.
#[cfg(target_os = "linux")]
const LATE: Duration = Duration::from_millis(300);
/// How often the state is kept while playing, in case Glissade does not end properly.
const SAVE: Duration = Duration::from_secs(30);
const LIBRARY: &str = if cfg!(windows) {
    "libmpv-2.dll"
} else {
    "libmpv.so.2"
};
const MEDIA_KEYS_AFTER: Duration = Duration::from_millis(500);
const SUBTITLES: [&str; 8] = ["srt", "ass", "ssa", "vtt", "sub", "sup", "smi", "idx"];
const VIDEOS: [&str; 19] = [
    "mkv", "mp4", "m4v", "webm", "mov", "avi", "wmv", "flv", "ts", "m2ts", "mpg", "mpeg", "mts",
    "asf", "rmvb", "rm", "3gp", "ogv", "vob",
];
const OPTIONS: &[(&str, &str)] = &[
    ("vo", "libmpv"),
    ("osd-level", "0"),
    ("keep-open", "yes"),
    ("sub-bold", "yes"),
    // The library for Linux is built without scripts, and does not know these.
    #[cfg(windows)]
    ("ytdl", "no"),
    #[cfg(windows)]
    ("load-scripts", "no"),
];
const OBSERVED: &[&str] = &[
    "time-pos",
    "duration",
    "pause",
    "eof-reached",
    "volume",
    "mute",
    "speed",
    "media-title",
    "chapter-list",
    "track-list",
    "dwidth",
    "dheight",
    "video-params/rotate",
    "sub-text",
];

thread_local! {
    static PLAYER: RefCell<Option<Rc<Player>>> = const { RefCell::new(None) };
}
static EVENTS_POSTED: AtomicBool = AtomicBool::new(false);
static FRAME_POSTED: AtomicBool = AtomicBool::new(false);

fn with_player(action: impl FnOnce(&Rc<Player>)) {
    let player = PLAYER.with_borrow(Clone::clone);
    if let Some(player) = player {
        action(&player);
    }
}

// mpv calls these two from its own threads, where its API must not be used.
unsafe extern "C" fn on_events(_: *mut c_void) {
    if !EVENTS_POSTED.swap(true, Ordering::AcqRel) {
        let _ = slint::invoke_from_event_loop(|| {
            EVENTS_POSTED.store(false, Ordering::Release);
            with_player(|player| player.read_events());
        });
    }
}
unsafe extern "C" fn on_frame(_: *mut c_void) {
    if !FRAME_POSTED.swap(true, Ordering::AcqRel) {
        let _ = slint::invoke_from_event_loop(|| {
            FRAME_POSTED.store(false, Ordering::Release);
            with_player(|player| {
                if let Some(ui) = player.ui.upgrade() {
                    ui.window().request_redraw();
                }
            });
        });
    }
}

struct Chapter {
    start: f64,
    title: String,
}

pub struct Player {
    ui: slint::Weak<AppWindow>,
    mpv: Rc<Mpv>,
    duration: Cell<f64>,
    position: Cell<f64>,
    jumps: jump::Jumps,
    /// mpv can draw. It plays without a picture when a file is opened before that.
    connected: Cell<bool>,
    /// mpv draws without what decodes on the graphics card. Unknown until it has connected.
    quick: Cell<Option<bool>>,
    /// The file to open then.
    waiting: RefCell<Option<PathBuf>>,
    /// The file that was asked for is the one that plays.
    ready: Cell<bool>,
    /// Set until a subtitle file is listed that should show if it is the only one.
    show_only_subtitle: Cell<bool>,
    /// The subtitle files that were added, in their order. mpv loads them side by side.
    offered: RefCell<Vec<PathBuf>>,
    memory: RefCell<Memory>,
    delay: Cell<f64>,
    shown: subtitles::Shown,
    /// The part that repeats.
    repeat: Cell<Option<(f64, f64)>>,
    /// When the latest line of subtitles began and ends.
    line: Cell<Option<(f64, f64)>>,
    saver: Timer,
    screenshot: RefCell<String>,
    /// What plays one after another.
    files: RefCell<Vec<PathBuf>>,
    /// The user has arranged them. Otherwise they are the folder as it is.
    own_list: Cell<bool>,
    /// What the list shows of them.
    list_pictures: RefCell<playlist::Pictures>,
    /// Their lengths, as far as they were found with the pictures.
    found_lengths: RefCell<HashMap<PathBuf, f64>>,
    /// Those of the rows that the list shows, or 0.
    list_lengths: RefCell<Vec<f64>>,
    /// The names and labels of the sound devices, once the settings were opened.
    devices: RefCell<Vec<(String, String)>>,
    devices_asked: Cell<bool>,
    /// The speed to return to when the key for going forward is released.
    usual_speed: Cell<f64>,
    /// The file that played when the history was cleared.
    forgotten: Cell<u32>,
    window: window_state::Tracker,
    updates: Updates,
    awake: Awake,
    /// The first picture, until the film plays.
    still: RefCell<Option<Rc<Still>>>,
    decoding: Option<Decoding>,
    media_keys: RefCell<Option<MediaKeys>>,
    chapters: RefCell<Vec<Chapter>>,
    idle: Timer,
    pointer: Cell<Option<(f64, f64)>>,
    path: RefCell<String>,
    /// As it is shown, so after turning.
    size: Cell<(f64, f64)>,
    /// What mpv says, which is before that.
    flat: Cell<(f64, f64)>,
    /// Quarters to the right, of the file and the choice for it together.
    turned: Cell<i32>,
    view: RefCell<View>,
    /// Where the small window is, or was.
    mini: Cell<Option<window_state::Placement>>,
    /// Whether full screen began there.
    #[cfg(target_os = "linux")]
    full_from_mini: Cell<bool>,
    previews: RefCell<Option<Previews>>,
    kept_previews: RefCell<HashMap<i32, Image>>,
    chapter_pictures: RefCell<HashMap<usize, Image>>,
    /// Counts opened files, so that a late preview is not shown for the next one.
    file: Cell<u32>,
    hovered: Cell<Option<i32>>,
}

impl Player {
    /// Shows the controls, and hides them once nothing happened for a while.
    fn wake(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        ui.set_shown(true);
        let weak = self.ui.clone();
        let idle = Duration::from_secs_f32(self.memory.borrow().settings.idle);
        self.idle.start(TimerMode::SingleShot, idle, move || {
            with_player(|player| {
                if let Some(ui) = weak.upgrade()
                    && !player.over_panel(&ui)
                {
                    rest(&ui);
                }
            });
        });
    }

    /// Whether the pointer rests on the controls, which then stay.
    fn over_panel(&self, ui: &AppWindow) -> bool {
        let scale = f64::from(ui.window().scale_factor());
        let within = |at: f64, start: f32, length: f32| {
            (f64::from(start)..f64::from(start + length)).contains(&(at / scale))
        };
        self.pointer.get().is_some_and(|(x, y)| {
            within(x, ui.get_panel_x(), ui.get_panel_width())
                && within(y, ui.get_panel_y(), ui.get_panel_height())
        })
    }

    fn open(&self, path: &Path) {
        if !self.connected.get() {
            self.waiting.replace(Some(path.to_owned()));
            return;
        }
        let text = path.to_string_lossy();
        if has_extension(path, &SUBTITLES) {
            self.mpv.command(&["sub-add", &text, "select"]);
        } else {
            // The choice was taken back since.
            let settings = self.memory.borrow().settings.clone();
            if self.quick.get() == Some(true) && settings.hardware && !settings.quick {
                self.reconnect(path);
                return;
            }
            self.remember();
            let whole = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
            let text = whole.to_string_lossy();
            let (mut position, delay) = self.memory.borrow().film(&text);
            if !self.memory.borrow().settings.resume {
                position = 0.;
            }
            self.ready.set(false);
            self.show_only_subtitle.set(false);
            self.position.set(f64::NAN);
            self.path.replace(text.clone().into_owned());
            self.show_delay(delay);
            self.set_repeat(None);
            self.jumps.forget();
            self.line.set(None);
            if let Some(ui) = self.ui.upgrade() {
                ui.set_framing(false);
            }
            let view = self.memory.borrow().view(&text);
            self.show_view(&view);
            self.file.set(self.file.get() + 1);
            self.kept_previews.borrow_mut().clear();
            self.chapter_pictures.borrow_mut().clear();
            self.want_chapter_pictures(false);
            // That took those of the list off too.
            if let Some(ui) = self.ui.upgrade() {
                self.want_list_pictures(&ui);
            }
            // Starting there is faster than going there afterwards.
            self.expect_subtitles(self.memory.borrow().subtitles(&text));
            let mut options = format!(
                "start={position:.1},sub-delay={delay:.1},secondary-sub-delay={delay:.1},secondary-sid=no"
            );
            for (name, value) in self.view_options(&view) {
                options += &format!(",{name}={value}");
            }
            #[cfg(not(windows))]
            {
                let folders = folder::subtitle_paths(&whole);
                options += &format!(",sub-file-paths={folders}");
            }
            self.mpv
                .command(&["loadfile", &text, "replace", "-1", &options]);
            if position > 0.
                && let Some(ui) = self.ui.upgrade()
            {
                let text = say!("從 {} 繼續", "Continuing from {}", clock(position));
                ui.invoke_announce(text.into(), tr("從頭播放", "Start over").into());
            }
            self.mpv.set("pause", "no");
        }
        self.wake();
    }

    /// Opens the film once mpv can draw what the graphics card decodes.
    fn reconnect(&self, path: &Path) {
        self.waiting.replace(Some(path.to_owned()));
        self.connected.set(false);
        if let Some(ui) = self.ui.upgrade() {
            ui.window().request_redraw();
        }
    }

    /// Connects mpv, with the decoder that suits the first film. A heavier one connects it anew.
    fn connect(&self, video: &Video, graphics: &slint::GraphicsAPI) -> Result<(), String> {
        let settings = self.memory.borrow().settings.clone();
        let light = || self.decoding.as_ref().is_some_and(Decoding::light);
        let quick = self.quick.get().is_none()
            && settings.hardware
            && settings.quick
            && light()
            && decoder::able()
            && video.needs_cuda();
        self.quick.set(Some(quick));
        // Software decoding needs no decoder to share textures with OpenGL.
        video.connect(graphics, on_frame, settings.hardware && !quick)?;
        for (name, value) in settings::options(&settings) {
            if name == "hwdec" {
                self.mpv.set(name, if quick { "no" } else { &value });
            }
        }
        Ok(())
    }

    /// Lists the films to go on with on the start screen.
    fn show_unfinished(&self, ui: &AppWindow) {
        self.list_unfinished(ui, &self.unfinished());
        self.check_unfinished();
    }

    fn unfinished(&self) -> Vec<Unfinished> {
        let memory = self.memory.borrow();
        if memory.settings.resume {
            memory.unfinished()
        } else {
            Vec::new()
        }
    }

    /// Lists only those that are still there.
    fn check_unfinished(&self) {
        let films = self.unfinished();
        // A drive may be slow or gone, so looking for the files does not hold up the window.
        std::thread::spawn(move || {
            let there = films
                .iter()
                .filter(|film| Path::new(&film.0).is_file())
                .take(SHOWN_UNFINISHED);
            let there: Vec<_> = there.cloned().collect();
            let _ = slint::invoke_from_event_loop(move || {
                with_player(|player| {
                    // One may have been taken out meanwhile, which looks again by itself.
                    if player.unfinished() == films
                        && let Some(ui) = player.ui.upgrade()
                    {
                        player.list_unfinished(&ui, &there);
                    }
                });
            });
        });
    }

    fn take_out_unfinished(&self, ui: &AppWindow, path: &str) {
        let mut memory = self.memory.borrow_mut();
        memory.take_out(path);
        memory.save();
        drop(memory);
        // It goes at once. The next one, if any, comes when its file was found.
        let rows = ui.get_unfinished();
        let rows = rows.iter().filter(|film| film.path != path);
        ui.set_unfinished(ModelRc::new(VecModel::from(rows.collect::<Vec<_>>())));
        self.check_unfinished();
        ui.invoke_announce_taken_out(
            tr("已從「繼續看」移除", "Removed from Continue watching").into(),
            tr("復原", "Undo").into(),
        );
    }

    fn put_back_unfinished(&self) {
        let mut memory = self.memory.borrow_mut();
        memory.put_back();
        memory.save();
        drop(memory);
        self.check_unfinished();
    }

    fn list_unfinished(&self, ui: &AppWindow, films: &[Unfinished]) {
        let films = films.iter().take(SHOWN_UNFINISHED);
        let rows = films.map(|(path, position, duration)| {
            let name = Path::new(path).file_name().unwrap_or_default();
            UnfinishedFilm {
                path: path.into(),
                name: name.to_string_lossy().as_ref().into(),
                at: clock(*position).into(),
                part: if *duration > 0. {
                    (position / duration) as f32
                } else {
                    -1.
                },
            }
        });
        ui.set_unfinished(ModelRc::new(VecModel::from(rows.collect::<Vec<_>>())));
    }

    /// Keeps where the film is, the volume and the size of subtitles.
    fn remember(&self) {
        let mut memory = self.memory.borrow_mut();
        // Not before mpv has told where this film is, or its record would be lost.
        let known = self.ready.get() && self.position.get().is_finite();
        if known && self.forgotten.get() != self.file.get() {
            let position = resume_point(self.position.get(), self.duration.get());
            let duration = self.duration.get();
            let view = self.view.borrow().clone();
            memory.keep_film(
                &self.path.borrow(),
                position,
                self.delay.get(),
                duration,
                view,
                &self.shown.pair.borrow(),
                duration > 0. && self.position.get() > duration * 0.95,
            );
        }
        memory.save();
    }

    /// Looks for the videos beside this one on a thread, because a drive may be slow.
    fn look_around(&self) {
        let (path, number) = (PathBuf::from(&*self.path.borrow()), self.file.get());
        let subtitles = self.memory.borrow().settings.load_beside;
        // The one in use may just have been changed.
        let keep = self.own_list.get()
            && folder::place(&self.files.borrow(), &path.to_string_lossy()).is_some();
        std::thread::spawn(move || {
            let files = folder::videos_beside(&path);
            let arranged = playlist::arranged(&path.to_string_lossy());
            let subtitles = if subtitles && files.len() == 1 {
                folder::other_subtitles(&path)
            } else {
                Vec::new()
            };
            let _ = slint::invoke_from_event_loop(move || {
                with_player(|player| {
                    if player.file.get() == number {
                        if !keep {
                            player.own_list.set(arranged.is_some());
                            player.files.replace(arranged.unwrap_or(files));
                        }
                        player.offer_subtitles(&subtitles);
                        player.list_changed();
                    }
                });
            });
        });
    }

    /// Lists subtitles that belong to the only film of a folder. One is shown if there is no
    /// choice to make.
    fn offer_subtitles(&self, files: &[PathBuf]) {
        self.show_only_subtitle.set(files.len() == 1);
        self.offered.replace(files.to_vec());
        for file in files {
            self.mpv
                .command(&["sub-add", &file.to_string_lossy(), "auto"]);
        }
    }

    /// The file some places further in the folder.
    fn neighbor(&self, by: i32) -> Option<PathBuf> {
        let files = self.files.borrow();
        let place = folder::place(&files, &self.path.borrow())?;
        files.get(place.checked_add_signed(by as isize)?).cloned()
    }

    fn show_neighbors(&self) {
        if let Some(ui) = self.ui.upgrade() {
            ui.set_has_previous(self.neighbor(-1).is_some());
            ui.set_has_next(self.neighbor(1).is_some());
            self.tell_windows(&ui);
        }
    }

    /// Keeps the screen on while a film plays, and tells the media keys what they can do.
    fn tell_windows(&self, ui: &AppWindow) {
        let playing = ui.get_loaded() && ui.get_playing() && !ui.get_ended();
        self.awake.keep(playing);
        if let Some(keys) = &mut *self.media_keys.borrow_mut() {
            let shown = Shown {
                title: ui.get_name().into(),
                playing,
                next: ui.get_has_next(),
                previous: ui.get_has_previous(),
            };
            let _ = keys.show(shown);
        }
    }

    /// Takes the media keys once a film plays, so that this holds up neither window nor picture.
    fn take_media_keys(&self) {
        // Tests leave the keys to the user's own player, but for the one about them.
        if self.media_keys.borrow().is_some()
            || cfg!(feature = "self-test") && std::env::var_os("GLISSADE_TEST_MEDIA").is_none()
        {
            return;
        }
        Timer::single_shot(MEDIA_KEYS_AFTER, || {
            with_player(|player| {
                let Some(ui) = player.ui.upgrade() else {
                    return;
                };
                if player.media_keys.borrow().is_some() {
                    return;
                }
                let pressed = |press| {
                    let _ = slint::invoke_from_event_loop(move || {
                        with_player(|player| player.media_key(press));
                    });
                };
                // Glissade works without them.
                let keys = title_bar::handle(&ui).and_then(|w| MediaKeys::new(w, pressed).ok());
                player.media_keys.replace(keys);
                player.tell_windows(&ui);
            });
        });
    }

    fn media_key(&self, press: Press) {
        let Some(ui) = self.ui.upgrade() else { return };
        let playing = ui.get_playing() && !ui.get_ended();
        // The numbers are those of `src/keys.rs`.
        match press {
            Press::Play if !playing => ui.invoke_run_action(0),
            Press::Pause if playing => ui.invoke_run_action(0),
            Press::Previous => ui.invoke_run_action(5),
            Press::Next => ui.invoke_run_action(6),
            _ => {}
        }
    }

    fn step_file(&self, by: i32) {
        if let Some(path) = self.neighbor(by) {
            self.open(&path);
        }
    }

    fn show_delay(&self, delay: f64) {
        self.delay.set(delay);
        if let Some(ui) = self.ui.upgrade() {
            ui.set_subtitle_delay(delay as f32);
            ui.set_subtitle_delay_text(slint::format!("{delay:.1}s"));
        }
    }

    fn show_view(&self, view: &View) {
        self.view.replace(view.clone());
        if let Some(ui) = self.ui.upgrade() {
            ui.set_view(view.clone());
        }
    }

    fn view_options(&self, view: &View) -> [(&'static str, String); 4] {
        let small = self.ui.upgrade().is_some_and(|ui| ui.get_mini());
        // The small window has the shape of the film but for rounding, which would leave a dark line.
        let fill = view.fill || small;
        view::options(&View {
            fill,
            ..view.clone()
        })
    }

    /// Shows this film differently, now and the next time.
    fn adjust_view(&self, view: &View) {
        let view = view::tidy(view);
        let before = self.view_options(&self.view.borrow());
        for (before, (name, value)) in before.iter().zip(self.view_options(&view)) {
            if before.1 != value {
                self.mpv.set(name, &value);
            }
        }
        // Those of the timeline are turned too.
        self.kept_previews.borrow_mut().clear();
        self.chapter_pictures.borrow_mut().clear();
        self.show_view(&view);
    }

    /// The film has another size, or was turned.
    fn resized(&self) {
        let (width, height) = self.flat.get();
        if width > 0. && height > 0. {
            self.size.set(if self.turned.get() % 2 == 0 {
                (width, height)
            } else {
                (height, width)
            });
        }
        // Previews that were on their way have the old one.
        self.kept_previews.borrow_mut().clear();
        Timer::single_shot(Duration::from_millis(50), || {
            with_player(|player| player.refit_mini());
        });
    }

    fn take_picture(&self) {
        let Some(folder) = self.pictures_folder() else {
            return;
        };
        let _ = std::fs::create_dir_all(&folder);
        let path = self.path.borrow();
        let name = Path::new(&*path).file_stem().unwrap_or_default();
        let millis = (self.position.get().max(0.) * 1000.) as u64;
        let time = clock(millis as f64 / 1000.).replace(':', "-");
        let name = format!("{} {time}.{:03}.png", name.to_string_lossy(), millis % 1000);
        let file = folder.join(name).to_string_lossy().into_owned();
        self.mpv.ask(&["screenshot-to-file", &file, "subtitles"]);
        self.screenshot.replace(file);
    }

    fn read_events(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        while let Some(event) = self.mpv.next_event() {
            match event {
                Event::Loaded => {
                    self.ready.set(true);
                    self.find_subtitles();
                    ui.set_loaded(true);
                    ui.set_notice(SharedString::new());
                    self.show_neighbors();
                    self.look_around();
                    self.wake();
                    self.take_media_keys();
                }
                Event::Failed(reason) => {
                    self.end_still(&ui);
                    self.leave_mini(&ui);
                    ui.set_loaded(false);
                    ui.set_notice(
                        say!(
                            "無法播放這個檔案：{reason}",
                            "Unable to play this file: {reason}"
                        )
                        .into(),
                    );
                }
                Event::Restarted => self.end_still(&ui),
                Event::Expanded(times) => self.note_line(&times),
                Event::Measured(size) => self.subtitle_measured(&size),
                Event::Answered(failure) => {
                    let file = PathBuf::from(&*self.screenshot.borrow());
                    let text = match failure {
                        None => {
                            let folder = panel::short(file.parent().unwrap_or(&file));
                            say!("截圖已儲存到 {folder}", "Screenshot saved in {folder}")
                        }
                        Some(reason) => {
                            // mpv only says that it could not. Windows knows why.
                            let reason = why_not_written(&file).unwrap_or(reason);
                            say!(
                                "截圖無法儲存：{reason}",
                                "The screenshot could not be saved: {reason}"
                            )
                        }
                    };
                    ui.invoke_announce(text.into(), SharedString::new());
                }
                Event::Changed(name, value) => self.changed(&ui, &name, &value),
            }
        }
        self.tell_windows(&ui);
    }

    /// Shows the first picture, if it is there by now.
    fn show_still(&self) {
        let still = self.decoding.as_ref().and_then(Decoding::take);
        if let (Some(ui), Some(still)) = (self.ui.upgrade(), still) {
            self.size.set(still.size);
            self.still.replace(Some(Rc::new(still)));
            ui.set_covered(true);
            ui.window().request_redraw();
        }
    }

    fn end_still(&self, ui: &AppWindow) {
        if let Some(decoding) = &self.decoding {
            decoding.stop();
        }
        if self.still.take().is_some() {
            ui.set_covered(false);
            ui.window().request_redraw();
        }
    }

    fn changed(&self, ui: &AppWindow, name: &str, value: &Value) {
        match name {
            "time-pos" => {
                let position = value.number().unwrap_or(0.);
                if self.ready.get() && value.number().is_some() {
                    self.position.set(position);
                }
                ui.set_position(position as f32);
                ui.set_position_text(clock(position).into());
                self.show_time_left(ui, position);
                self.show_chapter(ui);
            }
            "duration" => {
                let duration = value.number().unwrap_or(0.);
                self.duration.set(duration);
                ui.set_duration(duration as f32);
                ui.set_duration_text(clock(duration).into());
                self.show_time_left(ui, f64::from(ui.get_position()));
                self.show_chapters(ui);
                self.show_repeat(ui);
                self.list_length_known(ui);
            }
            "pause" => {
                ui.set_playing(!value.flag());
                self.remember();
                self.wake();
            }
            "eof-reached" => {
                ui.set_ended(value.flag());
                self.wake();
                let go_on = self.memory.borrow().settings.after == 0;
                if value.flag() && go_on && self.ready.get() && !ui.get_seeking() {
                    self.step_file(1);
                }
            }
            "dwidth" => {
                self.flat
                    .set((value.number().unwrap_or(0.), self.flat.get().1));
                self.resized();
            }
            "dheight" => {
                self.flat
                    .set((self.flat.get().0, value.number().unwrap_or(0.)));
                self.resized();
            }
            "video-params/rotate" => {
                // Missing for a moment between two films.
                self.turned
                    .set((value.number().unwrap_or(0.) / 90.).round() as i32 % 4);
                self.resized();
            }
            "volume" => {
                let volume = value.number().unwrap_or(100.);
                self.memory.borrow_mut().volume = volume;
                ui.set_volume(volume as f32);
            }
            "mute" => ui.set_muted(value.flag()),
            "speed" => ui.set_speed(value.number().unwrap_or(1.) as f32),
            "audio-device-list" => self.devices_found(ui, value),
            "media-title" => ui.set_name(value.text().unwrap_or("").into()),
            "chapter-list" => {
                *self.chapters.borrow_mut() = value
                    .list()
                    .iter()
                    .map(|chapter| Chapter {
                        start: chapter.get("time").number().unwrap_or(0.),
                        // What mpv calls a chapter without a name.
                        title: chapter
                            .get("title")
                            .text()
                            .filter(|title| *title != "(unnamed)")
                            .unwrap_or("")
                            .to_owned(),
                    })
                    .collect();
                self.show_chapters(ui);
            }
            "sub-text" => {
                let text = value.text().unwrap_or("");
                if !text.is_empty() {
                    self.ask_line();
                }
                self.subtitle_text(text);
            }
            "track-list" => {
                if self.quick.get() == Some(true)
                    && self.connected.get()
                    && decoder::light(value) == Some(false)
                    && self.memory.borrow().settings.hardware
                {
                    let path = PathBuf::from(&*self.path.borrow());
                    // It has not been played yet, so its place stays as it was kept.
                    self.ready.set(false);
                    self.reconnect(&path);
                }
                let tracks = |kind: &str| -> Vec<&Value> {
                    let offered = self.offered.borrow();
                    let place = |track: &Value| {
                        let file = track.get("external-filename").text().map(Path::new);
                        offered.iter().position(|other| Some(&**other) == file)
                    };
                    let tracks = value.list().iter();
                    let mut tracks: Vec<_> = tracks
                        .filter(|track| track.get("type").text() == Some(kind))
                        .collect();
                    // All others stay first, in mpv's order.
                    tracks.sort_by_key(|track| place(track));
                    tracks
                };
                let subtitles = tracks("sub");
                // The list with the added file also has those in the film.
                if !subtitles.is_empty() && self.show_only_subtitle.take() {
                    let added = value.list().iter().any(|track| {
                        track.get("type").text() == Some("sub") && track.get("external").flag()
                    });
                    if let [only] = &subtitles[..]
                        && added
                    {
                        let id = only.get("id").number().unwrap_or(0.);
                        self.mpv.set("sid", &id.to_string());
                    } else if !added {
                        // The list from before the file was added.
                        self.show_only_subtitle.set(true);
                    }
                }
                self.list_subtitles(ui, &subtitles);
                let sounds = tracks("audio").into_iter().map(|track| {
                    let id = track.get("id").number().unwrap_or(0.) as i32;
                    Track {
                        id,
                        label: subtitles::label(track, id).into(),
                        selected: track.get("selected").flag(),
                        ..Track::default()
                    }
                });
                let sounds: Vec<Track> = sounds.collect();
                ui.set_no_sound(!sounds.iter().any(|sound| sound.selected));
                ui.set_sounds(refill(ui.get_sounds(), sounds));
            }
            _ => {}
        }
    }

    /// In whole seconds like the time beside it, so that both together are the length.
    fn show_time_left(&self, ui: &AppWindow, position: f64) {
        let left = self.duration.get().floor() - position.floor();
        ui.set_left_text(slint::format!("−{}", clock(left)));
    }

    /// Marks the chapter that plays.
    fn show_chapter(&self, ui: &AppWindow) {
        let chapters = self.chapters.borrow();
        let current = chapters
            .iter()
            .rposition(|chapter| chapter.start <= self.position.get());
        ui.set_chapter_now(current.map_or(-1, |index| index as i32));
    }

    fn show_chapters(&self, ui: &AppWindow) {
        let duration = self.duration.get();
        let chapters = self.chapters.borrow();
        let pictures = self.chapter_pictures.borrow();
        let marks: Vec<f32> = chapters
            .iter()
            .map(|chapter| chapter.start)
            .filter(|start| *start > 0. && *start < duration)
            .map(|start| (start / duration) as f32)
            .collect();
        ui.set_chapters(ModelRc::new(VecModel::from(marks)));
        let rows = chapters.iter().enumerate().map(|(index, chapter)| {
            let number = index + 1;
            ChapterRow {
                name: if chapter.title.is_empty() {
                    say!("第 {number} 章", "Chapter {number}").into()
                } else {
                    chapter.title.as_str().into()
                },
                at: clock(chapter.start).into(),
                picture: pictures.get(&index).cloned().unwrap_or_default(),
            }
        });
        ui.set_chapter_rows(refill(ui.get_chapter_rows(), rows.collect()));
        drop((chapters, pictures));
        self.show_chapter(ui);
        if ui.get_menu() == 4 {
            self.want_chapter_pictures(true);
        }
    }

    /// Asks for the missing pictures while the list is open, those near the film's place first.
    fn want_chapter_pictures(&self, wanted: bool) {
        let mut requests = VecDeque::new();
        if let Some(ui) = self.ui.upgrade()
            && wanted
        {
            let (width, height) = self.size.get();
            let scale = f64::from(ui.window().scale_factor());
            let room = (CHAPTER_ROOM.0 * scale, CHAPTER_ROOM.1 * scale);
            // As large as it takes to fill the room.
            let room = (
                room.0.max(room.1 * width / height),
                room.1.max(room.0 * height / width),
            );
            let Some((width, height)) = preview::fit((width, height), room) else {
                return;
            };
            let chapters = self.chapters.borrow();
            let pictures = self.chapter_pictures.borrow();
            let mut missing: Vec<_> = (0..chapters.len())
                .filter(|index| !pictures.contains_key(index))
                .collect();
            let now = ui.get_chapter_now().max(0) as usize;
            missing.sort_by_key(|index| index.abs_diff(now));
            requests.extend(missing.into_iter().map(|index| {
                let start = chapters[index].start;
                let end = chapters
                    .get(index + 1)
                    .map_or(self.duration.get(), |next| next.start);
                Request {
                    path: self.path.borrow().clone(),
                    // Many chapters begin with a dark picture.
                    time: start + ((end - start) / 10.).clamp(0., 2.),
                    width,
                    height,
                    turn: self.turned.get(),
                    exact: true,
                    key: Key::Point(self.file.get(), -(index as i32) - 1),
                }
            }));
        }
        if let Some(previews) = &mut *self.previews.borrow_mut() {
            previews.later(requests);
        }
    }

    /// Plays from the beginning of a chapter, also when the film was paused.
    fn go_to_chapter(&self, index: i32) {
        let chapters = self.chapters.borrow();
        let chapter = usize::try_from(index).ok().and_then(|i| chapters.get(i));
        if let Some(chapter) = chapter {
            self.jump_to(chapter.start);
            self.mpv.set("pause", "no");
        }
    }

    /// Shows the picture at a point of the timeline. A negative one means that the pointer left.
    fn preview_at(&self, ui: &AppWindow, part: f32) {
        let scale = f64::from(ui.window().scale_factor());
        let room = (PREVIEW_ROOM.0 * scale, PREVIEW_ROOM.1 * scale);
        let size = preview::fit(self.size.get(), room);
        let (Some((width, height)), true) = (size, part >= 0.) else {
            self.hovered.set(None);
            ui.set_previewed(false);
            return;
        };
        let step = (part * PREVIEW_STEPS).round() as i32;
        if self.hovered.replace(Some(step)) == Some(step) {
            return;
        }
        if let Some(picture) = self.kept_previews.borrow().get(&step) {
            ui.set_preview(picture.clone());
            ui.set_previewed(true);
            return;
        }
        if let Some(previews) = &mut *self.previews.borrow_mut() {
            previews.request(Request {
                path: self.path.borrow().clone(),
                time: f64::from(step as f32 / PREVIEW_STEPS) * self.duration.get(),
                width,
                height,
                turn: self.turned.get(),
                exact: false,
                key: Key::Point(self.file.get(), step),
            });
        }
    }

    fn preview_ready(&self, key: Key, picture: Picture, length: f64) {
        let Some(ui) = self.ui.upgrade() else { return };
        let (file, step) = match key {
            Key::Point(file, step) => (file, step),
            Key::Film(path) => {
                self.list_picture_ready(path, Image::from_rgba8(picture), length);
                return;
            }
        };
        if file != self.file.get() {
            return;
        }
        let picture = Image::from_rgba8(picture);
        // Steps of the timeline are not negative, so those are chapters.
        if step < 0 {
            let index = -(step + 1) as usize;
            let rows = ui.get_chapter_rows();
            if let Some(mut row) = rows.row_data(index) {
                row.picture = picture.clone();
                rows.set_row_data(index, row);
            }
            self.chapter_pictures.borrow_mut().insert(index, picture);
            return;
        }
        let mut kept = self.kept_previews.borrow_mut();
        if kept.len() >= KEPT_PREVIEWS {
            kept.clear();
        }
        kept.insert(step, picture.clone());
        // A picture for a point just passed is closer than the one before it.
        if self.hovered.get().is_some() {
            ui.set_preview(picture);
            ui.set_previewed(true);
        }
    }

    /// The time at a point of the timeline, with its chapter.
    fn label_at(&self, part: f32) -> String {
        let time = f64::from(part) * self.duration.get();
        let chapters = self.chapters.borrow();
        let chapter = chapters
            .iter()
            .rfind(|chapter| chapter.start <= time && !chapter.title.is_empty());
        match chapter {
            Some(chapter) => format!("{} · {}", clock(time), chapter.title),
            None => clock(time),
        }
    }
}

/// Where the video and the glass go, in pixels.
fn layout(ui: &AppWindow, picture: Option<(f64, f64)>, still: Option<Rc<Still>>) -> Layout {
    let size = ui.window().size();
    let scale = ui.window().scale_factor();
    let pixels = |length: f32| (length * scale).round();
    let panes = ui.get_panes();
    let panes = panes
        .iter()
        .filter(|pane| pane.strength > 0. && pane.width > 0. && pane.height > 0.);
    let panes = panes.map(|pane| Pane {
        area: Area {
            x: pixels(pane.x),
            y: pixels(pane.y),
            width: pixels(pane.width),
            height: pixels(pane.height),
        },
        radius: pane.radius * scale,
        strength: pane.strength,
        kind: match pane.kind {
            1 => Kind::Below,
            2 => Kind::Above,
            3 => Kind::Rising,
            _ => Kind::Panel,
        },
    });
    Layout {
        width: size.width,
        height: size.height,
        top: pixels(ui.get_video_top()) as u32,
        bottom: pixels(ui.get_video_bottom()) as u32,
        scale,
        picture,
        view: ui.get_view(),
        panes: panes.collect(),
        dusk: ui.get_dusk(),
        still,
    }
}

fn rest(ui: &AppWindow) {
    if ui.get_loaded()
        && ui.get_playing()
        && !ui.get_ended()
        && ui.get_menu() == 0
        && !ui.get_context_open()
        && !ui.get_settings_open()
        && !ui.get_list_open()
        && !ui.get_seeking()
    {
        ui.set_shown(false);
    }
}

fn has_extension(path: &Path, known: &[&str]) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| known.iter().any(|k| k.eq_ignore_ascii_case(extension)))
}

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.) as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// The end of a file name that tells files of one film apart, like `.zh-TW.srt`. It stays when
/// the name is too long.
fn name_end(name: &str) -> &str {
    let from = |end: usize| name[..end].rfind('.').filter(|start| *start > 0);
    let Some(extension) = from(name.len()) else {
        return "";
    };
    match from(extension) {
        Some(language) if extension - language <= 12 => &name[language..],
        _ => &name[extension..],
    }
}

fn choose_file(ui: &AppWindow, name: &str, extensions: &[&str]) {
    let dialog = rfd::FileDialog::new()
        .add_filter(name, extensions)
        .add_filter(tr("所有檔案", "All files"), &["*"]);
    choose(ui, dialog, rfd::FileDialog::pick_file, |player, path| {
        player.open(&path)
    });
}

/// Asks on a thread, because a dialog here would keep the video from being drawn.
fn choose<T: Send + 'static>(
    ui: &AppWindow,
    dialog: rfd::FileDialog,
    pick: fn(rfd::FileDialog) -> Option<T>,
    then: fn(&Rc<Player>, T),
) {
    // A second press may come before the first dialog blocks the window.
    static OPEN: AtomicBool = AtomicBool::new(false);
    if OPEN.swap(true, Ordering::Relaxed) {
        return;
    }
    let owned = ui
        .window()
        .with_winit_window(|window| dialog.clone().set_parent(window));
    let dialog = owned.unwrap_or(dialog);
    std::thread::spawn(move || {
        let chosen = pick(dialog);
        OPEN.store(false, Ordering::Relaxed);
        if let Some(chosen) = chosen {
            let _ =
                slint::invoke_from_event_loop(move || with_player(|player| then(player, chosen)));
        }
    });
}

fn install(ui: &AppWindow, player: &Rc<Player>) {
    macro_rules! on {
        ($setter:ident, |$player:ident, $ui:ident $(, $argument:ident)*| $body:expr) => {{
            let $player = player.clone();
            ui.$setter(move |$($argument),*| {
                let Some($ui) = $player.ui.upgrade() else { return Default::default() };
                let _ = &$ui;
                $body
            });
        }};
    }
    on!(on_wake, |player, ui| player.wake());
    on!(on_toggle_play, |player, ui| {
        if ui.get_ended() {
            player.mpv.command(&["seek", "0", "absolute"]);
            player.mpv.set("pause", "no");
        } else {
            player.mpv.command(&["cycle", "pause"]);
        }
    });
    on!(on_seek_to, |player, ui, part, exact| player
        .drag_to(part, exact));
    on!(on_jump_to_tenth, |player, ui, tenth| player
        .jump_to_tenth(tenth));
    on!(on_jump_back, |player, ui| player.jump_back());
    on!(on_seek_by, |player, ui, seconds| {
        player
            .mpv
            .command(&["seek", &seconds.to_string(), "relative+exact"]);
        player.wake();
    });
    on!(on_step_frame, |player, ui, forward| {
        player.mpv.command(&[if forward {
            "frame-step"
        } else {
            "frame-back-step"
        }]);
    });
    on!(on_set_level, |player, ui, volume| {
        let volume = volume.clamp(0., player.memory.borrow().loudest() as f32);
        player.mpv.set("volume", &format!("{volume:.0}"));
        // The next step may come before mpv answers, and starts from here.
        ui.set_volume(volume.round());
        player.mpv.set("mute", "no");
        player.wake();
    });
    on!(on_toggle_mute, |player, ui| player
        .mpv
        .command(&["cycle", "mute"]));
    on!(on_choose_speed, |player, ui, speed| player
        .mpv
        .set("speed", &speed.to_string()));
    on!(on_repeat_part, |player, ui| player.toggle_repeat(&ui));
    on!(on_move_repeat, |player, ui, second, part| player
        .move_repeat(second, part));
    on!(on_step_repeat, |player, ui, second, by| player
        .step_repeat(second, by));
    on!(on_hear_repeat, |player, ui, second| player
        .hear_repeat(second));
    on!(on_pause_for_frames, |player, ui| player
        .mpv
        .set("pause", "yes"));
    on!(on_step_file, |player, ui, by| player.step_file(by));
    on!(on_open_unfinished, |player, ui, path| player
        .open(Path::new(path.as_str())));
    on!(on_take_out_unfinished, |player, ui, path| player
        .take_out_unfinished(&ui, &path));
    on!(on_put_back_unfinished, |player, ui| player
        .put_back_unfinished());
    // After the key that asked for it.
    let window = ui.as_weak();
    ui.on_walk(move |down| {
        let window = window.clone();
        Timer::single_shot(Duration::ZERO, move || {
            if let Some(ui) = window.upgrade() {
                walk(&ui, down);
            }
        });
    });
    on!(on_want_chapter_pictures, |player, ui, wanted| player
        .want_chapter_pictures(wanted));
    on!(on_go_to_chapter, |player, ui, index| player
        .go_to_chapter(index));
    on!(on_restart, |player, ui| player.jump_to(0.));
    on!(on_take_picture, |player, ui| player.take_picture());
    on!(on_toggle_pinned, |player, ui| {
        let pinned = !ui.get_pinned();
        let level = if pinned {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        ui.window()
            .with_winit_window(|window| window.set_window_level(level));
        ui.set_pinned(pinned);
        let text = if pinned {
            tr("視窗已置頂", "The window stays on top")
        } else {
            tr("取消置頂", "The window no longer stays on top")
        };
        ui.invoke_announce(text.into(), SharedString::new());
    });
    on!(on_choose_subtitle, |player, ui, id| player
        .choose_subtitle(&ui, id));
    on!(on_choose_second, |player, ui, id| player
        .choose_second(&ui, id));
    on!(on_choose_sound, |player, ui, id| player
        .mpv
        .set("aid", &id.to_string()));
    on!(on_scale_subtitles, |player, ui, scale| {
        let scale = (f64::from(scale) * 10.).round().clamp(5., 20.) / 10.;
        player.memory.borrow_mut().subtitle_scale = scale;
        ui.set_subtitle_scale(scale as f32);
        player.scale_subtitles(scale);
    });
    on!(on_delay_subtitles, |player, ui, delay| {
        // Adding zero turns a negative zero into a plain one.
        let delay = (f64::from(delay) * 10.).round().clamp(-600., 600.) / 10. + 0.;
        player.show_delay(delay);
        for name in ["sub-delay", "secondary-sub-delay"] {
            player.mpv.set(name, &format!("{delay:.1}"));
        }
    });
    // Called for every step of the animation in `ui/main.slint`.
    on!(on_lift_subtitles, |player, ui, percent| player
        .lift_subtitles(f64::from(percent)));
    on!(on_label_at, |player, ui, part| player.label_at(part).into());
    on!(on_preview_at, |player, ui, part| player
        .preview_at(&ui, part));
    on!(on_open_video, |player, ui| choose_file(
        &ui,
        tr("影片", "Videos"),
        &VIDEOS
    ));
    on!(on_open_subtitle, |player, ui| choose_file(
        &ui,
        tr("字幕", "Subtitles"),
        &SUBTITLES
    ));
    on!(on_adjust_view, |player, ui, view| player.adjust_view(&view));
    on!(on_toggle_mini, |player, ui| player.toggle_mini());
    on!(on_move_window, |player, ui| title_bar::drag(
        &ui,
        |window| window.drag_window()
    ));
    on!(on_toggle_fullscreen, |player, ui| {
        #[cfg(target_os = "linux")]
        let from_mini = player.full_from_mini.replace(ui.get_mini());
        player.leave_mini(&ui);
        let full = !ui.window().is_fullscreen();
        ui.window().set_fullscreen(full);
        ui.set_fullscreen(full);
        // winit goes back to where the small window was.
        #[cfg(target_os = "linux")]
        if !full
            && from_mini
            && let Some(place) = player.window.get()
            && !place.maximized
        {
            ui.window()
                .set_position(slint::PhysicalPosition::new(place.x, place.y));
        }
        player.wake();
    });

    let handler = player.clone();
    #[cfg(target_os = "linux")]
    let settled = slint::Timer::default();
    #[cfg(target_os = "linux")]
    let file_left = Cell::new(None::<std::time::Instant>);
    ui.window().on_winit_window_event(move |_, event| {
        #[cfg(target_os = "linux")]
        match event {
            WindowEvent::MouseInput { .. } => title_bar::button_used(),
            // Under X11 a window has its new size before it counts as maximized or restored.
            WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                let handler = handler.clone();
                settled.start(slint::TimerMode::SingleShot, SETTLED, move || {
                    if let Some(ui) = handler.ui.upgrade() {
                        handler.note_place(&ui);
                        note_maximized(&ui);
                        // Slint read it too early as well, and would not maximize or restore.
                        if !ui.window().is_minimized() {
                            ui.window().set_maximized(ui.get_window_maximized());
                        }
                    }
                });
            }
            _ => {}
        }
        match event {
            // Windows also reports a pointer that did not move.
            WindowEvent::CursorMoved { position, .. } => {
                if handler.pointer.replace(Some((position.x, position.y)))
                    != Some((position.x, position.y))
                {
                    handler.wake();
                }
                // While a file is really held over the window, the pointer belongs to where it
                // came from, so this one was told of too late.
                #[cfg(target_os = "linux")]
                if let Some(ui) = handler.ui.upgrade() {
                    ui.set_dragging_file(false);
                }
            }
            WindowEvent::CursorLeft { .. } => {
                handler.pointer.set(None);
                if let Some(ui) = handler.ui.upgrade() {
                    #[cfg(target_os = "linux")]
                    title_bar::pointer_left(&ui);
                    rest(&ui);
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => {
                // Another one does not end a drag.
                if *button == MouseButton::Left {
                    handler.jumps.press();
                }
                if let Some(ui) = handler.ui.upgrade() {
                    ui.invoke_release_focus();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                // Keys go nowhere once the control that had the focus is gone.
                if let Some(ui) = handler.ui.upgrade() {
                    ui.global::<Keyboard>().set_heard(false);
                    let ui = ui.as_weak();
                    Timer::single_shot(Duration::ZERO, move || {
                        if let Some(ui) = ui.upgrade()
                            && !ui.global::<Keyboard>().get_heard()
                        {
                            ui.invoke_release_focus();
                        }
                    });
                }
            }
            WindowEvent::HoveredFile(_) => {
                if let Some(ui) = handler.ui.upgrade() {
                    // Under X11 the name of a file may come just after the file has left.
                    #[cfg(target_os = "linux")]
                    let here = file_left.get().is_none_or(|at| at.elapsed() > LATE);
                    #[cfg(windows)]
                    let here = true;
                    ui.set_dragging_file(here);
                }
            }
            WindowEvent::HoveredFileCancelled => {
                #[cfg(target_os = "linux")]
                file_left.set(Some(std::time::Instant::now()));
                if let Some(ui) = handler.ui.upgrade() {
                    ui.set_dragging_file(false);
                }
            }
            WindowEvent::DroppedFile(path) => {
                if let Some(ui) = handler.ui.upgrade() {
                    ui.set_dragging_file(false);
                }
                let listed = handler.ui.upgrade().is_some_and(|ui| ui.get_list_open());
                if listed && has_extension(path, &VIDEOS) {
                    handler.add_films(std::slice::from_ref(path));
                } else {
                    handler.open(path);
                }
            }
            // The default player and the animations may have been changed elsewhere meanwhile.
            WindowEvent::Focused(true) => {
                if let Some(ui) = handler.ui.upgrade() {
                    panel::follow_moves(&ui);
                    if ui.get_settings_open() {
                        ui.invoke_check_default_app();
                    }
                }
            }
            // The release of a key goes to the next window.
            WindowEvent::Focused(false) => {
                if let Some(ui) = handler.ui.upgrade() {
                    ui.invoke_stop_hurry();
                }
            }
            #[cfg(windows)]
            WindowEvent::Moved(_) => {
                if let Some(ui) = handler.ui.upgrade() {
                    handler.note_place(&ui);
                }
            }
            #[cfg(windows)]
            WindowEvent::Resized(_) => {
                if let Some(ui) = handler.ui.upgrade() {
                    handler.note_place(&ui);
                    note_maximized(&ui);
                }
            }
            _ => {}
        }
        EventResult::Propagate
    });
}

fn note_maximized(ui: &AppWindow) {
    let window = ui.window();
    let maximized = window.with_winit_window(|window| window.is_maximized());
    ui.set_window_maximized(maximized.unwrap_or(false));
}

/// To the next entry of the open list or the one before, and round at its ends.
fn walk(ui: &AppWindow, down: bool) {
    let press = |text: SharedString| {
        use slint::platform::WindowEvent;
        let press = WindowEvent::KeyPressed { text: text.clone() };
        ui.window().dispatch_event(press);
        ui.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    };
    // Whether that led to another entry.
    let step = |down: bool| {
        let key = if down {
            slint::platform::Key::Tab
        } else {
            slint::platform::Key::Backtab
        };
        press(key.into());
        let keyboard = ui.global::<Keyboard>();
        keyboard.set_listed(false);
        press(keyboard.get_probe());
        ui.global::<Keyboard>().get_listed()
    };
    ui.global::<Keyboard>().set_walking(true);
    if !step(down) {
        // Back in, and on to the other end. No list is nearly this long.
        let mut left = 10_000;
        while left > 0 && step(!down) {
            left -= 1;
        }
        step(down);
    }
    ui.global::<Keyboard>().set_walking(false);
}

/// What Windows says when this file cannot be written.
fn why_not_written(file: &Path) -> Option<String> {
    let tried = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(file);
    match tried {
        Ok(opened) => {
            drop(opened);
            let _ = std::fs::remove_file(file);
            None
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => None,
        Err(error) => Some(error.to_string()),
    }
}

/// Shows other rows. As many as before keep their places, and one of them the keyboard.
fn refill<T: Clone + 'static>(shown: ModelRc<T>, rows: Vec<T>) -> ModelRc<T> {
    if shown.row_count() != rows.len() {
        return ModelRc::new(VecModel::from(rows));
    }
    for (index, row) in rows.into_iter().enumerate() {
        shown.set_row_data(index, row);
    }
    shown
}

fn no_video(ui: &slint::Weak<AppWindow>, error: &str) {
    if let Some(ui) = ui.upgrade() {
        let text = say!("無法顯示影片：{error}", "Unable to show video: {error}");
        ui.set_notice(text.into());
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    // SAFETY: Nothing has started a thread yet.
    #[cfg(target_os = "linux")]
    unsafe {
        fonts::choose_shapes()
    };
    let executable = std::env::current_exe()?;
    let library = executable.with_file_name("mpv").join(LIBRARY);
    let file = std::env::args_os().nth(1);
    let opening = file.is_some();
    let memory = Memory::load();
    if let Some(file) = &file
        && memory.settings.single_window
        && single::hand_over(Path::new(file))
    {
        return Ok(());
    }
    let placement = window_state::saved();
    let place = placement.map(|placement| curtain::Place {
        placement,
        glass: memory.settings.quality != 0,
    });
    // Meanwhile the window opens.
    let decoding = file
        .as_ref()
        .and_then(|file| still::wanted(Path::new(file), &memory))
        .map(|film| {
            Decoding::start(library.clone(), film, place, || {
                let _ = slint::invoke_from_event_loop(|| {
                    with_player(|player| player.show_still());
                });
            })
        });

    let backend = slint::BackendSelector::new();
    #[cfg(windows)]
    let backend = backend.with_winit_window_attributes_hook(|attributes| {
        use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
        attributes.with_undecorated_shadow(true)
    });
    backend.select()?;
    #[cfg(target_os = "linux")]
    icons::install();
    #[cfg(target_os = "linux")]
    let own_fonts = executable.with_file_name("fonts");
    fonts::prefer(
        &mut slint::fontique_011::shared_collection(),
        #[cfg(target_os = "linux")]
        &own_fonts,
    );
    let ui = AppWindow::new()?;
    lang::choose(memory.settings.language);
    panel::follow_moves(&ui);
    let window = window_state::restore(&ui, placement);
    title_bar::install(&ui);
    #[cfg(windows)]
    title_bar::animate_after_launch(&ui);

    ui.set_volume(memory.volume as f32);
    ui.set_subtitle_scale(memory.subtitle_scale as f32);
    let kept = (memory.volume.to_string(), memory.subtitle_scale.to_string());
    let chosen = settings::options(&memory.settings);
    let mut options = OPTIONS.to_vec();
    options.extend(chosen.iter().map(|(name, value)| (*name, value.as_str())));
    let second = subtitles::second_scale(memory.subtitle_scale);
    options.extend([
        ("volume", kept.0.as_str()),
        ("sub-scale", &kept.1),
        ("secondary-sub-scale", &second),
    ]);
    #[cfg(target_os = "linux")]
    let own_fonts = own_fonts.to_string_lossy();
    #[cfg(target_os = "linux")]
    // Glissade measures subtitles as text on the screen.
    options.extend(["sub-fonts-dir", "osd-fonts-dir"].map(|name| (name, &*own_fonts)));
    if cfg!(feature = "self-test") {
        // Tests stay silent.
        options.push(("ao", "null"));
    }
    let mpv = match Mpv::new(
        &library,
        &options,
        OBSERVED,
        on_events,
        std::ptr::null_mut(),
    ) {
        Ok(mpv) => Rc::new(mpv),
        Err(error) => {
            rfd::MessageDialog::new()
                .set_title("Glissade")
                .set_description(say!(
                    "無法載入 mpv：{error}\n{}",
                    "Unable to load mpv: {error}\n{}",
                    library.display()
                ))
                .show();
            return Err(error.into());
        }
    };
    let player = Rc::new(Player {
        ui: ui.as_weak(),
        mpv: mpv.clone(),
        duration: Cell::new(0.),
        position: Cell::default(),
        jumps: jump::Jumps::default(),
        connected: Cell::default(),
        quick: Cell::default(),
        waiting: RefCell::new(file.map(PathBuf::from)),
        ready: Cell::default(),
        show_only_subtitle: Cell::default(),
        offered: RefCell::default(),
        memory: RefCell::new(memory),
        delay: Cell::default(),
        shown: subtitles::Shown::default(),
        saver: Timer::default(),
        screenshot: RefCell::default(),
        files: RefCell::default(),
        own_list: Cell::default(),
        list_pictures: RefCell::default(),
        found_lengths: RefCell::default(),
        list_lengths: RefCell::default(),
        devices: RefCell::default(),
        devices_asked: Cell::default(),
        usual_speed: Cell::new(1.),
        forgotten: Cell::new(u32::MAX),
        window,
        updates: Updates::default(),
        awake: Awake::default(),
        still: RefCell::default(),
        decoding,
        media_keys: RefCell::default(),
        chapters: RefCell::default(),
        repeat: Cell::default(),
        line: Cell::default(),
        idle: Timer::default(),
        pointer: Cell::new(None),
        path: RefCell::default(),
        size: Cell::default(),
        flat: Cell::default(),
        turned: Cell::default(),
        view: RefCell::new(view::usual()),
        mini: Cell::default(),
        #[cfg(target_os = "linux")]
        full_from_mini: Cell::default(),
        previews: RefCell::new(Some(Previews::new(library, |key, picture, length| {
            let _ = slint::invoke_from_event_loop(move || {
                with_player(|player| player.preview_ready(key, picture, length));
            });
        }))),
        kept_previews: RefCell::default(),
        chapter_pictures: RefCell::default(),
        file: Cell::default(),
        hovered: Cell::default(),
    });
    install(&ui, &player);
    panel::install(&ui, &player);
    playlist::install(&ui, &player);
    ui.set_opening(opening);
    player.show_settings(&ui);
    if !opening {
        player.show_unfinished(&ui);
    }
    if player.memory.borrow().settings.device != "auto" {
        player.find_devices();
    }
    single::listen(|video| {
        let _ = slint::invoke_from_event_loop(move || {
            with_player(|player| {
                player.open(Path::new(&video));
                if let Some(ui) = player.ui.upgrade() {
                    ui.window().with_winit_window(|window| {
                        window.set_minimized(false);
                        window.focus_window();
                    });
                }
            });
        });
    });
    PLAYER.set(Some(player.clone()));
    default_app::install_callbacks(&ui);
    update::install_callbacks(&ui, &player);
    player.saver.start(TimerMode::Repeated, SAVE, || {
        with_player(|player| player.remember());
    });

    let video: Rc<RefCell<Option<Video>>> = Rc::default();
    let (weak, slot, shown) = (ui.as_weak(), video.clone(), Cell::new(false));
    ui.window()
        .set_rendering_notifier(move |state, graphics| match state {
            RenderingState::RenderingSetup => match Video::new(mpv.clone(), graphics) {
                Ok(video) => {
                    if let Some(ui) = weak.upgrade() {
                        // The window is there by now, and not shown yet.
                        #[cfg(target_os = "linux")]
                        if placement.is_some_and(|placement| placement.maximized)
                            && let Some(window) = title_bar::handle(&ui)
                        {
                            desktop::open_maximized(window as usize as u32);
                        }
                        ui.global::<Look>().set_able(video.has_glass());
                    }
                    *slot.borrow_mut() = Some(video);
                }
                Err(error) => no_video(&weak, &error),
            },
            RenderingState::BeforeRendering => {
                with_player(|player| player.show_still());
                // The first frame is on the screen by now.
                if shown.get() {
                    with_player(|player| {
                        if player.connected.replace(true) {
                            return;
                        }
                        if let Some(video) = &*slot.borrow()
                            && let Err(error) = player.connect(video, graphics)
                        {
                            no_video(&weak, &error);
                        }
                        player.show_still();
                        // The film itself needs the processor from here on.
                        if let Some(decoding) = &player.decoding {
                            decoding.stop();
                        }
                        if let Some(file) = player.waiting.take() {
                            let _ = slint::invoke_from_event_loop(move || {
                                with_player(|player| player.open(&file));
                            });
                        }
                    });
                }
                if let (Some(ui), Some(video)) = (weak.upgrade(), &*slot.borrow()) {
                    let (mut picture, mut still) = (None, None);
                    with_player(|player| {
                        picture = Some(player.size.get());
                        still = player.still.borrow().clone();
                    });
                    video.draw(&layout(&ui, picture, still));
                }
            }
            RenderingState::AfterRendering => {
                #[cfg(feature = "self-test")]
                {
                    self_test::note_renderer();
                    if let Some(video) = &*slot.borrow() {
                        self_test::note_launch(video.seen.get());
                    }
                }
                if let Some(video) = &*slot.borrow() {
                    video.shown();
                }
                if !shown.replace(true) {
                    let weak = weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        // By now it is not cloaked any more.
                        with_player(|player| {
                            if let Some(decoding) = &player.decoding {
                                decoding.opened();
                            }
                        });
                        if let Some(ui) = weak.upgrade() {
                            ui.window().request_redraw();
                        }
                    });
                }
            }
            RenderingState::RenderingTeardown => *slot.borrow_mut() = None,
            _ => {}
        })?;

    #[cfg(feature = "self-test")]
    self_test::start(&ui, &player, &video);
    ui.run()?;
    player.remember();
    player.window.save();
    player.save_mini();
    player.previews.take();
    drop(video);
    PLAYER.set(None);
    player.install_update();
    Ok(())
}

fn main() {
    if run().is_err() {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_show_hours_only_when_needed() {
        assert_eq!(clock(0.), "0:00");
        assert_eq!(clock(2538.9), "42:18");
        assert_eq!(clock(5765.), "1:36:05");
        assert_eq!(clock(-1.), "0:00");
    }

    #[test]
    fn dropped_files_are_told_apart_by_extension() {
        assert!(has_extension(Path::new("a.SRT"), &SUBTITLES));
        assert!(!has_extension(Path::new("a.mkv"), &SUBTITLES));
        assert!(!has_extension(Path::new("srt"), &SUBTITLES));
    }

    #[test]
    fn long_file_names_keep_their_end() {
        assert_eq!(name_end("film.zh-TW.srt"), ".zh-TW.srt");
        assert_eq!(name_end("film.srt"), ".srt");
        assert_eq!(name_end("S01.a long name of an episode.srt"), ".srt");
        assert_eq!(name_end("片名.繁體.ass"), ".繁體.ass");
        assert_eq!(name_end("film"), "");
    }
}
