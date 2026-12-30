//! The first picture of a film, before the player is ready.
//!
//! Loading what decodes on the graphics card takes longer than one picture takes the processor. So
//! a second mpv decodes that one while the window opens, and leaves at once.
use crate::{
    SUBTITLES,
    curtain::{Curtain, Opened, Place},
    decoder, has_extension,
    memory::Memory,
    mpv::{Event, Value},
    preview::{Engine, Picture, Shared, UPDATE_FRAME, fit},
    view,
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Later than this the film plays anyway.
const LIMIT: Duration = Duration::from_secs(1);
/// A long seek must not compete with playback for the whole launch.
const RESUME_LIMIT: Duration = Duration::from_millis(180);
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
    ("demuxer-readahead-secs", "0"),
    ("demuxer-max-bytes", "8MiB"),
    ("demuxer-max-back-bytes", "0"),
    // The library for Linux is built without scripts, and does not know these.
    #[cfg(windows)]
    ("ytdl", "no"),
    #[cfg(windows)]
    ("load-scripts", "no"),
];

pub struct Still {
    pub picture: Picture,
    /// The size of the film.
    pub size: (f64, f64),
}

pub struct Film {
    path: String,
    position: f64,
}

/// The film, if its first picture is worth decoding.
pub fn wanted(file: &Path, memory: &Memory) -> Option<Film> {
    let settings = &memory.settings;
    let film = std::path::absolute(file).ok()?;
    let film = film.to_string_lossy().into_owned();
    let position = if settings.resume {
        memory.film(&film).0
    } else {
        0.
    };
    // Avoid a second open and seek on a network share.
    if position < 0. || (position > 0. && film.starts_with(r"\\")) {
        return None;
    }
    // The player alone applies these.
    let plain = [settings.brightness, settings.contrast, settings.saturation] == [0; 3];
    let usual = memory.view(&film) == view::usual();
    (plain && usual && !has_extension(file, &SUBTITLES)).then_some(Film {
        path: film,
        position,
    })
}

/// Decodes on a thread of its own.
pub struct Decoding {
    done: Arc<Mutex<Option<Still>>>,
    light: Arc<OnceLock<bool>>,
    opened: Arc<Opened>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Decoding {
    /// `ready` is called on that thread. The picture also shows at `place` until the window opens.
    pub fn start(
        library: PathBuf,
        film: Film,
        place: Option<Place>,
        ready: impl FnOnce() + Send + 'static,
    ) -> Self {
        let done = Arc::<Mutex<Option<Still>>>::default();
        let shared = Arc::<Shared>::default();
        let light = Arc::<OnceLock<bool>>::default();
        let opened = Arc::<Opened>::default();
        let (slot, theirs, weight) = (done.clone(), shared.clone(), light.clone());
        let window = opened.clone();
        let work = move || {
            let mut options = OPTIONS.to_vec();
            let start = format!("{:.1}", film.position);
            let limit = if film.position > 0. {
                // Match the main player's position. A nearby keyframe alone can be seconds off.
                options.extend([
                    ("start", start.as_str()),
                    ("hr-seek", "yes"),
                    ("vd-lavc-threads", "4"),
                ]);
                RESUME_LIMIT
            } else {
                options.push(("vd-lavc-threads", "1"));
                LIMIT
            };
            let until = Instant::now() + limit;
            let Ok(engine) = Engine::new(&library, &theirs, &options) else {
                return;
            };
            if let Some(still) = decode(&engine, &film, &theirs, &weight, until) {
                let curtain = place.and_then(|place| Curtain::show(&still, &place, &window));
                *slot.lock().expect("no panics while locked") = Some(still);
                ready();
                // That takes a while, so the picture goes first.
                drop(engine);
                if let Some(curtain) = curtain {
                    curtain.wait(&window);
                }
            }
        };
        let thread = std::thread::Builder::new().name("still".into());
        Self {
            done,
            light,
            opened,
            shared,
            thread: thread.spawn(work).ok(),
        }
    }

    /// The picture, once, and only before `stop`.
    pub fn take(&self) -> Option<Still> {
        let still = self.done.lock().expect("no panics while locked").take();
        still.filter(|_| !self.shared.closed())
    }

    /// Whether the film is a light one, as far as it is known by now.
    pub fn light(&self) -> bool {
        self.light.get().is_some_and(|light| *light)
    }

    /// The window is on the screen.
    pub fn opened(&self) {
        self.opened.tell();
    }

    /// Does not wait for the thread, which `drop` does.
    pub fn stop(&self) {
        self.opened.tell();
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

/// Stop an expensive resume seek as soon as the demuxer knows the dimensions.
/// Unknown dimensions are still covered by the deadline.
fn large_video(tracks: &Value) -> bool {
    tracks.list().iter().any(|track| {
        track.get("type").text() == Some("video")
            && track.get("demux-w").number().unwrap_or(0.)
                * track.get("demux-h").number().unwrap_or(0.)
                > ROOM.0 * ROOM.1
    })
}

fn decode(
    engine: &Engine,
    film: &Film,
    shared: &Shared,
    light: &OnceLock<bool>,
    until: Instant,
) -> Option<Still> {
    if shared.closed() || Instant::now() >= until {
        return None;
    }
    // Asking mpv would hold up both sides: it may be waiting for its next picture to be taken, and
    // gives up only after 0.2 seconds. So it tells these by itself.
    for name in ["track-list", "video-params", "time-pos"] {
        engine.mpv.observe(name);
    }
    let (mut params, mut position) = (Value::None, None);
    let (mut taken, mut shown) = (false, false);
    engine.mpv.command(&["loadfile", &film.path]);
    while !shared.closed() && Instant::now() < until {
        while let Some(event) = engine.mpv.next_event() {
            match event {
                Event::Failed(_) => return None,
                Event::Changed(name, tracks) if name == "track-list" => {
                    if let Some(known) = decoder::light(&tracks) {
                        let _ = light.set(known);
                    }
                    if film.position > 0. && large_video(&tracks) {
                        return None;
                    }
                }
                Event::Changed(name, value) if name == "video-params" => params = value,
                Event::Changed(name, value) if name == "time-pos" => position = value.number(),
                Event::Restarted => shown = true,
                _ => {}
            }
        }
        if engine.update() & UPDATE_FRAME != 0 {
            // mpv goes on only once its picture is taken. It can be drawn again.
            engine.draw(2, 2)?;
            taken = true;
        }
        // The place where the player goes on may be told a little later than the picture.
        let there = film.position <= 0.
            || position.is_some_and(|at: f64| (at - film.position).abs() <= 0.15);
        let size = params.get("dw").number().zip(params.get("dh").number());
        if let Some(size) = size
            && taken
            && shown
            && there
        {
            // This would show other colors than the player does, or lie on its side.
            let gamma = params.get("gamma").text().unwrap_or("");
            if ["pq", "hlg"].contains(&gamma) || params.get("rotate").number().unwrap_or(0.) != 0. {
                return None;
            }
            let room = (ROOM.0.min(size.0), ROOM.1.min(size.1));
            if let Some((width, height)) = fit(size, room) {
                let picture = engine.draw(width, height)?;
                return (Instant::now() < until).then_some(Still { picture, size });
            }
        }
        if !shared.wait_for_mpv(until) {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_resume_seeks_leave_the_picture_to_the_player() {
        let track = |kind: &str, width, height| {
            Value::Map(
                [
                    ("type".into(), Value::Text(kind.into())),
                    ("demux-w".into(), Value::Number(width)),
                    ("demux-h".into(), Value::Number(height)),
                ]
                .into(),
            )
        };
        assert!(!large_video(&Value::None));
        assert!(!large_video(&Value::List(vec![
            track("audio", 3840., 2160.),
            track("video", 1080., 1920.),
        ])));
        assert!(large_video(&Value::List(vec![
            track("audio", 0., 0.),
            track("video", 3840., 2160.),
        ])));
    }
}
