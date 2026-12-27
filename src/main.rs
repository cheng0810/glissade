#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Glide, a video player. mpv plays, Slint draws the controls over its picture.
mod mpv;
#[cfg(feature = "self-test")]
mod self_test;
mod title_bar;
mod video;

use mpv::{Event, Mpv, Value};
use slint::{
    ComponentHandle, ModelRc, RenderingState, SharedString, Timer, TimerMode, VecModel,
    winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent},
};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    path::Path,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use video::Video;

slint::include_modules!();

const IDLE: Duration = Duration::from_secs(2);
const SPEEDS: [f64; 6] = [1., 1.25, 1.5, 2., 0.5, 0.75];
const SUBTITLES: [&str; 8] = ["srt", "ass", "ssa", "vtt", "sub", "sup", "smi", "idx"];
const VIDEOS: [&str; 12] = [
    "mkv", "mp4", "m4v", "webm", "mov", "avi", "wmv", "flv", "ts", "m2ts", "mpg", "mpeg",
];
const OPTIONS: &[(&str, &str)] = &[
    ("vo", "libmpv"),
    ("hwdec", "auto-safe"),
    ("osd-level", "0"),
    ("keep-open", "yes"),
    // Subtitles named like the video load by themselves.
    ("sub-auto", "fuzzy"),
    ("sub-font", "Microsoft JhengHei UI"),
    ("sub-bold", "yes"),
    // Movable even in styled files. Lines with a position of their own stay there.
    ("sub-ass-override", "scale"),
    ("ytdl", "no"),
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
    speed: Cell<f64>,
    chapters: RefCell<Vec<Chapter>>,
    idle: Timer,
    pointer: Cell<Option<(f64, f64)>>,
}

impl Player {
    /// Shows the controls, and hides them once nothing happened for a while.
    fn wake(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        ui.set_shown(true);
        let weak = self.ui.clone();
        self.idle.start(TimerMode::SingleShot, IDLE, move || {
            if let Some(ui) = weak.upgrade() {
                rest(&ui);
            }
        });
    }

    fn open(&self, path: &Path) {
        let text = path.to_string_lossy();
        if has_extension(path, &SUBTITLES) {
            self.mpv.command(&["sub-add", &text, "select"]);
        } else {
            self.mpv.command(&["loadfile", &text]);
            self.mpv.set("pause", "no");
        }
        self.wake();
    }

    fn read_events(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        while let Some(event) = self.mpv.next_event() {
            match event {
                Event::Loaded => {
                    ui.set_loaded(true);
                    ui.set_notice(SharedString::new());
                    self.wake();
                }
                Event::Failed(reason) => {
                    ui.set_loaded(false);
                    ui.set_notice(slint::format!("無法播放這個檔案：{reason}"));
                }
                Event::Changed(name, value) => self.changed(&ui, &name, &value),
            }
        }
    }

    fn changed(&self, ui: &AppWindow, name: &str, value: &Value) {
        match name {
            "time-pos" => {
                let position = value.number().unwrap_or(0.);
                ui.set_position(position as f32);
                ui.set_position_text(clock(position).into());
            }
            "duration" => {
                let duration = value.number().unwrap_or(0.);
                self.duration.set(duration);
                ui.set_duration(duration as f32);
                ui.set_duration_text(clock(duration).into());
                self.show_chapters(ui);
            }
            "pause" => {
                ui.set_playing(!value.flag());
                self.wake();
            }
            "eof-reached" => {
                ui.set_ended(value.flag());
                self.wake();
            }
            "volume" => ui.set_volume(value.number().unwrap_or(100.) as f32),
            "mute" => ui.set_muted(value.flag()),
            "speed" => {
                let speed = value.number().unwrap_or(1.);
                self.speed.set(speed);
                ui.set_speed_text(slint::format!("{speed}×"));
            }
            "media-title" => ui.set_name(value.text().unwrap_or("").into()),
            "chapter-list" => {
                *self.chapters.borrow_mut() = value
                    .list()
                    .iter()
                    .map(|chapter| Chapter {
                        start: chapter.get("time").number().unwrap_or(0.),
                        title: chapter.get("title").text().unwrap_or("").to_owned(),
                    })
                    .collect();
                self.show_chapters(ui);
            }
            "track-list" => {
                let tracks = |kind: &str| -> Vec<Track> {
                    value
                        .list()
                        .iter()
                        .filter(|track| track.get("type").text() == Some(kind))
                        .map(|track| {
                            let id = track.get("id").number().unwrap_or(0.) as i32;
                            Track {
                                id,
                                label: track_label(track, id).into(),
                                selected: track.get("selected").flag(),
                            }
                        })
                        .collect()
                };
                let subtitles = tracks("sub");
                ui.set_subtitled(subtitles.iter().any(|track| track.selected));
                ui.set_subtitles(ModelRc::new(VecModel::from(subtitles)));
                ui.set_sounds(ModelRc::new(VecModel::from(tracks("audio"))));
            }
            _ => {}
        }
    }

    fn show_chapters(&self, ui: &AppWindow) {
        let duration = self.duration.get();
        let marks: Vec<f32> = self
            .chapters
            .borrow()
            .iter()
            .map(|chapter| chapter.start)
            .filter(|start| *start > 0. && *start < duration)
            .map(|start| (start / duration) as f32)
            .collect();
        ui.set_chapters(ModelRc::new(VecModel::from(marks)));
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

fn rest(ui: &AppWindow) {
    if ui.get_loaded()
        && ui.get_playing()
        && !ui.get_ended()
        && ui.get_menu() == 0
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

fn track_label(track: &Value, id: i32) -> String {
    let language = track.get("lang").text().map(|code| {
        match code.to_ascii_lowercase().as_str() {
            "zh-tw" | "zh-hant" | "cht" | "tc" => "繁體中文",
            "zh-cn" | "zh-hans" | "chs" | "sc" => "簡體中文",
            "zh" | "chi" | "zho" => "中文",
            "en" | "eng" => "English",
            "ja" | "jpn" | "jp" => "日本語",
            "ko" | "kor" => "한국어",
            _ => code,
        }
        .to_owned()
    });
    let title = track.get("title").text().map(str::to_owned);
    match (language, title) {
        (Some(language), Some(title)) if title != language => format!("{language} · {title}"),
        (Some(name), _) | (None, Some(name)) => name,
        (None, None) => format!("軌道 {id}"),
    }
}

fn pick_file(ui: &AppWindow, name: &str, extensions: &[&str]) -> Option<std::path::PathBuf> {
    let dialog = rfd::FileDialog::new()
        .add_filter(name, extensions)
        .add_filter("所有檔案", &["*"]);
    let owned = ui
        .window()
        .with_winit_window(|window| dialog.clone().set_parent(window));
    owned.unwrap_or(dialog).pick_file()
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
    on!(on_seek_to, |player, ui, part, exact| {
        let time = f64::from(part) * player.duration.get();
        let how = if exact {
            "absolute+exact"
        } else {
            "absolute+keyframes"
        };
        player.mpv.command(&["seek", &format!("{time:.3}"), how]);
        player.wake();
    });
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
        player
            .mpv
            .set("volume", &format!("{:.0}", volume.clamp(0., 100.)));
        player.mpv.set("mute", "no");
        player.wake();
    });
    on!(on_toggle_mute, |player, ui| player
        .mpv
        .command(&["cycle", "mute"]));
    on!(on_next_speed, |player, ui| {
        let at = SPEEDS
            .iter()
            .position(|speed| *speed == player.speed.get())
            .unwrap_or(0);
        player
            .mpv
            .set("speed", &SPEEDS[(at + 1) % SPEEDS.len()].to_string());
    });
    on!(on_choose_subtitle, |player, ui, id| {
        player.mpv.set(
            "sid",
            &if id == 0 {
                "no".to_owned()
            } else {
                id.to_string()
            },
        );
    });
    on!(on_choose_sound, |player, ui, id| player
        .mpv
        .set("aid", &id.to_string()));
    on!(on_scale_subtitles, |player, ui, scale| player
        .mpv
        .set("sub-scale", &format!("{scale:.2}")));
    // Called for every step of the animation in `ui/main.slint`.
    on!(on_lift_subtitles, |player, ui, percent| player
        .mpv
        .set("sub-pos", &format!("{:.2}", 100. - percent)));
    on!(on_label_at, |player, ui, part| player.label_at(part).into());
    on!(on_open_video, |player, ui| {
        if let Some(path) = pick_file(&ui, "影片", &VIDEOS) {
            player.open(&path);
        }
    });
    on!(on_open_subtitle, |player, ui| {
        if let Some(path) = pick_file(&ui, "字幕", &SUBTITLES) {
            player.open(&path);
        }
    });
    on!(on_toggle_fullscreen, |player, ui| {
        let full = !ui.window().is_fullscreen();
        ui.window().set_fullscreen(full);
        ui.set_fullscreen(full);
        player.wake();
    });

    let handler = player.clone();
    ui.window().on_winit_window_event(move |window, event| {
        match event {
            // Windows also reports a pointer that did not move.
            WindowEvent::CursorMoved { position, .. } => {
                if handler.pointer.replace(Some((position.x, position.y)))
                    != Some((position.x, position.y))
                {
                    handler.wake();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                handler.pointer.set(None);
                if let Some(ui) = handler.ui.upgrade() {
                    rest(&ui);
                }
            }
            WindowEvent::DroppedFile(path) => handler.open(path),
            WindowEvent::Resized(_) => {
                if let Some(ui) = handler.ui.upgrade() {
                    let maximized = window.with_winit_window(|window| window.is_maximized());
                    ui.set_window_maximized(maximized.unwrap_or(false));
                }
            }
            _ => {}
        }
        EventResult::Propagate
    });
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let executable = std::env::current_exe()?;
    let library = executable.with_file_name("mpv").join("libmpv-2.dll");
    let file = std::env::args_os().nth(1);

    slint::BackendSelector::new()
        .with_winit_window_attributes_hook(|attributes| {
            use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
            attributes.with_undecorated_shadow(true)
        })
        .select()?;
    let ui = AppWindow::new()?;
    title_bar::install(&ui);
    title_bar::animate_after_launch(&ui);

    let mut options = OPTIONS.to_vec();
    if cfg!(feature = "self-test") {
        // Tests stay silent.
        options.push(("ao", "null"));
    }
    let mpv = match Mpv::new(&library, &options, OBSERVED, on_events) {
        Ok(mpv) => Rc::new(mpv),
        Err(error) => {
            rfd::MessageDialog::new()
                .set_title("Glide")
                .set_description(format!("無法載入 mpv：{error}\n{}", library.display()))
                .show();
            return Err(error.into());
        }
    };
    let player = Rc::new(Player {
        ui: ui.as_weak(),
        mpv: mpv.clone(),
        duration: Cell::new(0.),
        speed: Cell::new(1.),
        chapters: RefCell::default(),
        idle: Timer::default(),
        pointer: Cell::new(None),
    });
    install(&ui, &player);
    PLAYER.set(Some(player.clone()));

    let video: Rc<RefCell<Option<Video>>> = Rc::default();
    let (weak, slot, first) = (ui.as_weak(), video.clone(), Cell::new(file));
    ui.window()
        .set_rendering_notifier(move |state, graphics| match state {
            RenderingState::RenderingSetup => {
                match Video::new(mpv.clone(), graphics, on_frame) {
                    Ok(video) => *slot.borrow_mut() = Some(video),
                    Err(error) => {
                        if let Some(ui) = weak.upgrade() {
                            ui.set_notice(slint::format!("無法顯示影片：{error}"));
                        }
                    }
                }
                // mpv plays without a picture when a file is opened before this point.
                if let Some(file) = first.take() {
                    let _ = slint::invoke_from_event_loop(move || {
                        with_player(|player| player.open(Path::new(&file)));
                    });
                }
            }
            RenderingState::BeforeRendering => {
                if let (Some(ui), Some(video)) = (weak.upgrade(), &*slot.borrow()) {
                    let size = ui.window().size();
                    video.draw(size.width, size.height);
                }
            }
            RenderingState::AfterRendering => {
                #[cfg(feature = "self-test")]
                self_test::note_renderer();
                if let Some(video) = &*slot.borrow() {
                    video.shown();
                }
            }
            RenderingState::RenderingTeardown => *slot.borrow_mut() = None,
            _ => {}
        })?;

    #[cfg(feature = "self-test")]
    self_test::start(&ui, &player, &video);
    ui.run()?;
    drop(video);
    PLAYER.set(None);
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
    fn tracks_are_named_by_language_and_title() {
        let track = |entries: &[(&str, &str)]| {
            Value::Map(
                entries
                    .iter()
                    .map(|(key, text)| (key.to_string(), Value::Text(text.to_string())))
                    .collect(),
            )
        };
        assert_eq!(track_label(&track(&[("lang", "zh-TW")]), 1), "繁體中文");
        assert_eq!(
            track_label(&track(&[("lang", "eng"), ("title", "SDH")]), 1),
            "English · SDH"
        );
        assert_eq!(track_label(&track(&[]), 3), "軌道 3");
    }
}
