//! The first picture of a film, before the player is ready.
//!
//! Loading what decodes on the graphics card takes longer than one picture takes the processor. So
//! a second mpv decodes that one while the window opens, and leaves at once.
use crate::{
    SUBTITLES, has_extension,
    memory::Memory,
    mpv::Event,
    preview::{Engine, Picture, Shared, UPDATE_FRAME, fit},
    view,
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Later than this the film plays anyway.
const LIMIT: Duration = Duration::from_secs(1);
/// Larger pictures would take longer to copy than they are seen.
const ROOM: (f64, f64) = (1920., 1200.);
const OPTIONS: &[(&str, &str)] = &[
    ("vo", "libmpv"),
    ("hwdec", "no"),
    ("pause", "yes"),
    ("keep-open", "yes"),
    ("aid", "no"),
    ("sid", "no"),
    ("audio-file-auto", "no"),
    ("sub-auto", "no"),
    ("osd-level", "0"),
    ("keepaspect", "no"),
    ("profile", "sw-fast"),
    // More threads hold up the window, and the first picture gains little from them.
    ("vd-lavc-threads", "1"),
    ("demuxer-readahead-secs", "0"),
    ("demuxer-max-bytes", "8MiB"),
    ("demuxer-max-back-bytes", "0"),
    ("ytdl", "no"),
    ("load-scripts", "no"),
];

pub struct Still {
    pub picture: Picture,
    /// The size of the film.
    pub size: (f64, f64),
}

/// The film, if its first picture is worth decoding.
pub fn wanted(file: &Path, memory: &Memory) -> Option<String> {
    let settings = &memory.settings;
    let film = std::path::absolute(file).ok()?;
    let film = film.to_string_lossy().into_owned();
    // Anywhere else hundreds of pictures may have to be decoded first, which holds up the film.
    let from_start = !settings.resume || memory.film(&film).0 == 0.;
    // The player alone applies these.
    let plain = [settings.brightness, settings.contrast, settings.saturation] == [0; 3];
    let usual = memory.view(&film) == view::usual();
    (from_start && plain && usual && !has_extension(file, &SUBTITLES)).then_some(film)
}

/// Decodes on a thread of its own.
pub struct Decoding {
    done: Arc<Mutex<Option<Still>>>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Decoding {
    /// `ready` is called on that thread.
    pub fn start(library: PathBuf, film: String, ready: impl FnOnce() + Send + 'static) -> Self {
        let done = Arc::<Mutex<Option<Still>>>::default();
        let shared = Arc::<Shared>::default();
        let (slot, theirs) = (done.clone(), shared.clone());
        let work = move || {
            let Ok(engine) = Engine::new(&library, &theirs, OPTIONS) else {
                return;
            };
            if let Some(still) = decode(&engine, &film, &theirs) {
                *slot.lock().expect("no panics while locked") = Some(still);
                ready();
            }
            // The engine ends here. That takes a while, so the picture goes first.
        };
        let thread = std::thread::Builder::new().name("still".into());
        Self {
            done,
            shared,
            thread: thread.spawn(work).ok(),
        }
    }

    /// The picture, once, and only before `stop`.
    pub fn take(&self) -> Option<Still> {
        let still = self.done.lock().expect("no panics while locked").take();
        still.filter(|_| !self.shared.closed())
    }

    /// Does not wait for the thread, which `drop` does.
    pub fn stop(&self) {
        self.shared.close();
    }
}

impl Drop for Decoding {
    fn drop(&mut self) {
        self.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn decode(engine: &Engine, film: &str, shared: &Shared) -> Option<Still> {
    engine.mpv.command(&["loadfile", film]);
    let until = Instant::now() + LIMIT;
    loop {
        while let Some(event) = engine.mpv.next_event() {
            if let Event::Failed(_) = event {
                return None;
            }
        }
        if engine.update() & UPDATE_FRAME != 0 {
            // mpv answers nothing until its picture is taken. It can be drawn again.
            engine.draw(2, 2)?;
            let number = |name: &str| engine.mpv.read(name).parse::<f64>().unwrap_or(0.);
            // This would show other colors than the player does, or lie on its side.
            let gamma = engine.mpv.read("video-params/gamma");
            if ["pq", "hlg"].contains(&gamma.as_str()) || number("video-params/rotate") != 0. {
                return None;
            }
            let size = (number("dwidth"), number("dheight"));
            let room = (ROOM.0.min(size.0), ROOM.1.min(size.1));
            if let Some((width, height)) = fit(size, room) {
                let picture = engine.draw(width, height)?;
                return Some(Still { picture, size });
            }
        }
        if !shared.wait_for_mpv(until) {
            return None;
        }
    }
}
