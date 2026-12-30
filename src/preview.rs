//! Small pictures for the timeline, from a second mpv that never plays.
//!
//! It starts with the first request, on a thread of its own, and leaves once unused.
use crate::{
    mpv::{Event, Mpv, Raw},
    video::Param,
};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::{
    collections::VecDeque,
    ffi::{c_int, c_void},
    path::PathBuf,
    ptr,
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread::JoinHandle,
    time::{Duration, Instant},
};

const API_TYPE: c_int = 1;
const SW_SIZE: c_int = 17;
const SW_FORMAT: c_int = 18;
const SW_STRIDE: c_int = 19;
const SW_POINTER: c_int = 20;
pub const UPDATE_FRAME: u64 = 1;
/// How long the second mpv stays after its last picture.
const UNUSED: Duration = Duration::from_secs(30);
const OPEN_LIMIT: Duration = Duration::from_secs(5);
const SEEK_LIMIT: Duration = Duration::from_secs(2);
/// For a frame that arrives just after mpv reports the end of a seek.
const FRAME_LIMIT: Duration = Duration::from_millis(200);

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
    // The size asked for has the right proportions but for rounding, which would leave a dark edge.
    ("keepaspect", "no"),
    ("hr-seek", "no"),
    ("profile", "sw-fast"),
    ("vd-lavc-skiploopfilter", "all"),
    // One picture is needed, not what follows it.
    ("demuxer-readahead-secs", "0"),
    ("demuxer-max-bytes", "8MiB"),
    ("demuxer-max-back-bytes", "0"),
    // The library for Linux is built without scripts, and does not know these.
    #[cfg(windows)]
    ("ytdl", "no"),
    #[cfg(windows)]
    ("load-scripts", "no"),
];

pub type Picture = SharedPixelBuffer<Rgba8Pixel>;

#[derive(Clone)]
pub struct Request {
    pub path: String,
    pub time: f64,
    pub width: u32,
    pub height: u32,
    /// Quarters to the right that the picture is turned afterwards. The size is the one after that.
    pub turn: i32,
    /// Not only the nearest frame that can be shown at once.
    pub exact: bool,
    /// Comes back with the picture.
    pub key: Key,
}

#[derive(Clone)]
pub enum Key {
    /// The number of the file and a point in it.
    Point(u32, i32),
    /// One that may never have played. It covers the room that was asked for, and its length
    /// comes with it.
    Film(PathBuf),
}

type Deliver = fn(Key, Picture, f64);

#[derive(Default)]
struct State {
    request: Option<Request>,
    /// Made when there is no request.
    later: VecDeque<Request>,
    closed: bool,
    signalled: bool,
}

#[derive(Default)]
pub struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("no panics while locked")
    }
    fn update(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.lock());
        self.changed.notify_all();
    }
    pub fn close(&self) {
        self.update(|state| state.closed = true);
    }
    pub fn closed(&self) -> bool {
        self.lock().closed
    }
    /// Waits for mpv. False once the time is up or the thread should end.
    pub fn wait_for_mpv(&self, until: Instant) -> bool {
        let left = until.saturating_duration_since(Instant::now());
        let (mut state, _) = self
            .changed
            .wait_timeout_while(self.lock(), left, |state| !state.signalled && !state.closed)
            .expect("no panics while locked");
        std::mem::take(&mut state.signalled) && !state.closed
    }
}

// mpv calls this from its own threads, where its API must not be used.
unsafe extern "C" fn signal(shared: *mut c_void) {
    // SAFETY: the thread's `Arc` outlives its mpv.
    unsafe { &*shared.cast::<Shared>() }.update(|state| state.signalled = true);
}

pub struct Previews {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    library: PathBuf,
    deliver: Deliver,
}

impl Previews {
    pub fn new(library: PathBuf, deliver: Deliver) -> Self {
        Self {
            shared: Arc::default(),
            thread: None,
            library,
            deliver,
        }
    }

    /// Replaces a request that has not started.
    pub fn request(&mut self, request: Request) {
        self.shared.update(|state| state.request = Some(request));
        self.start();
    }

    /// Replaces all that wait for a moment without requests.
    pub fn later(&mut self, requests: VecDeque<Request>) {
        let any = !requests.is_empty();
        self.shared.update(|state| state.later = requests);
        if any {
            self.start();
        }
    }

    /// How many wait for a moment without requests.
    #[cfg(feature = "self-test")]
    pub fn waiting(&self) -> usize {
        self.shared.lock().later.len()
    }

    fn start(&mut self) {
        if self.thread.is_none() {
            let (shared, library, deliver) =
                (self.shared.clone(), self.library.clone(), self.deliver);
            self.thread = std::thread::Builder::new()
                .name("previews".into())
                .spawn(move || work(&shared, &library, deliver))
                .ok();
        }
    }
}

impl Drop for Previews {
    fn drop(&mut self) {
        self.shared.close();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn work(shared: &Arc<Shared>, library: &std::path::Path, deliver: Deliver) {
    let mut engine: Option<Engine> = None;
    loop {
        let limit = if engine.is_some() {
            UNUSED
        } else {
            Duration::MAX
        };
        let request = {
            let waiting = |state: &mut State| {
                state.request.is_none() && state.later.is_empty() && !state.closed
            };
            let state = shared.lock();
            let mut state = if limit == Duration::MAX {
                shared.changed.wait_while(state, waiting)
            } else {
                shared
                    .changed
                    .wait_timeout_while(state, limit, waiting)
                    .map(|(state, _)| state)
                    .map_err(|error| std::sync::PoisonError::new(error.into_inner().0))
            }
            .expect("no panics while locked");
            if state.closed {
                return;
            }
            state.request.take().or_else(|| state.later.pop_front())
        };
        let Some(request) = request else {
            engine = None;
            continue;
        };
        if engine.is_none() {
            engine = Engine::new(library, shared, OPTIONS)
                .inspect_err(|error| eprintln!("No timeline previews: {error}"))
                .ok();
        }
        let Some(engine) = &mut engine else { continue };
        if let Key::Film(_) = request.key {
            // Without a picture it is not asked for again.
            let (picture, length) = engine
                .portrait(&request)
                .unwrap_or_else(|| (Picture::new(1, 1), 0.));
            deliver(request.key, picture, length);
        } else if let Some(picture) = engine.picture(&request) {
            deliver(request.key, turned(picture, request.turn), 0.);
        }
    }
}

pub struct Engine {
    pub mpv: Mpv,
    context: Raw,
    shared: Arc<Shared>,
    path: String,
}

impl Engine {
    pub fn new(
        library: &std::path::Path,
        shared: &Arc<Shared>,
        options: &[(&str, &str)],
    ) -> Result<Self, String> {
        let target = Arc::as_ptr(shared).cast_mut().cast();
        let mpv = Mpv::new(library, options, &[], signal, target)?;
        let params = [Param::new(API_TYPE, c"sw".as_ptr()), Param::END];
        let mut context = ptr::null_mut();
        // SAFETY: valid handle, and `shared` outlives the context.
        unsafe {
            mpv.check((mpv.api.mpv_render_context_create)(
                &mut context,
                mpv.handle,
                params.as_ptr(),
            ))?;
            (mpv.api.mpv_render_context_set_update_callback)(context, Some(signal), target);
        }
        Ok(Self {
            mpv,
            context,
            shared: shared.clone(),
            path: String::new(),
        })
    }

    fn picture(&mut self, request: &Request) -> Option<Picture> {
        if self.path != request.path {
            self.path.clear();
            self.mpv.command(&["loadfile", &request.path]);
            self.settle(request, OPEN_LIMIT)?;
            self.path.clone_from(&request.path);
        }
        self.mpv.command(&[
            "seek",
            &format!("{:.3}", request.time),
            if request.exact {
                "absolute+exact"
            } else {
                "absolute+keyframes"
            },
        ]);
        self.settle(request, SEEK_LIMIT)
    }

    /// What a film looks like after a tenth, and how long it is.
    fn portrait(&mut self, request: &Request) -> Option<(Picture, f64)> {
        self.path.clear();
        self.mpv.command(&["loadfile", &request.path]);
        self.settle(request, OPEN_LIMIT)?;
        self.path.clone_from(&request.path);
        // mpv answers now that its picture was taken.
        let number = |name: &str| self.mpv.read(name).parse::<f64>().unwrap_or(0.);
        let quarters = (number("video-params/rotate") / 90.).round() as i32 % 4;
        let (width, height) = (number("dwidth"), number("dheight"));
        if width < 1. || height < 1. {
            return None;
        }
        let mut room = (f64::from(request.width), f64::from(request.height));
        if quarters % 2 != 0 {
            room = (room.1, room.0);
        }
        let factor = (room.0 / width).max(room.1 / height);
        let side = |length: f64| (length * factor).round().max(2.) as u32;
        let request = Request {
            width: side(width),
            height: side(height),
            ..request.clone()
        };
        let length = number("duration");
        self.mpv
            .command(&["seek", "10", "absolute-percent+keyframes"]);
        let picture = self.settle(&request, SEEK_LIMIT)?;
        Some((turned(picture, quarters), length))
    }

    /// Draws what arrives until mpv has finished a seek. mpv waits for each frame to be drawn.
    fn settle(&self, request: &Request, limit: Duration) -> Option<Picture> {
        let mut until = Instant::now() + limit;
        let mut picture = None;
        let mut settled = false;
        loop {
            while let Some(event) = self.mpv.next_event() {
                match event {
                    Event::Restarted => {
                        settled = true;
                        until = Instant::now() + FRAME_LIMIT;
                    }
                    Event::Failed(_) => return None,
                    _ => {}
                }
            }
            if self.update() & UPDATE_FRAME != 0 {
                let (width, height) = (request.width, request.height);
                picture = if request.turn % 2 == 0 {
                    self.draw(width, height)
                } else {
                    self.draw(height, width)
                };
            }
            if settled && picture.is_some() {
                return picture;
            }
            if !self.shared.wait_for_mpv(until) {
                return if settled { picture } else { None };
            }
        }
    }

    /// What mpv wants after a signal.
    pub fn update(&self) -> u64 {
        // SAFETY: valid context, used by this thread only.
        unsafe { (self.mpv.api.mpv_render_context_update)(self.context) }
    }

    pub fn draw(&self, width: u32, height: u32) -> Option<Picture> {
        // Rows of a multiple of 64 bytes are faster to write.
        let stride = (width as usize * 4).next_multiple_of(64);
        let mut rows = vec![0u8; stride * height as usize + 64];
        let offset = rows.as_ptr().align_offset(64);
        let size = [width as c_int, height as c_int];
        let params = [
            Param::new(SW_SIZE, size.as_ptr()),
            Param::new(SW_FORMAT, c"rgb0".as_ptr()),
            Param::new(SW_STRIDE, &stride),
            // SAFETY: the buffer has 64 bytes to spare for the offset.
            Param::new(SW_POINTER, unsafe { rows.as_mut_ptr().add(offset) }),
            Param::END,
        ];
        // SAFETY: the target holds `height` rows of `stride` bytes and outlives the call.
        let code =
            unsafe { (self.mpv.api.mpv_render_context_render)(self.context, params.as_ptr()) };
        self.mpv.check(code).ok()?;
        let mut picture = Picture::new(width, height);
        let lines = rows[offset..].chunks_exact(stride);
        for (line, row) in picture
            .make_mut_slice()
            .chunks_exact_mut(width as usize)
            .zip(lines)
        {
            for (pixel, bytes) in line.iter_mut().zip(row.chunks_exact(4)) {
                *pixel = Rgba8Pixel::new(bytes[0], bytes[1], bytes[2], 255);
            }
        }
        Some(picture)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: freed once, before mpv itself.
        unsafe { (self.mpv.api.mpv_render_context_free)(self.context) };
    }
}

/// Turns a picture to the right by quarters.
fn turned(picture: Picture, quarters: i32) -> Picture {
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    let from = picture.as_slice();
    let mut result = match quarters {
        0 => return picture,
        2 => Picture::new(width as u32, height as u32),
        _ => Picture::new(height as u32, width as u32),
    };
    let across = result.width() as usize;
    for (index, pixel) in result.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (index % across, index / across);
        let (x, y) = match quarters {
            1 => (y, height - 1 - x),
            2 => (width - 1 - x, height - 1 - y),
            _ => (width - 1 - y, x),
        };
        *pixel = from[y * width + x];
    }
    result
}

/// The largest size with the video's proportions inside `room`.
pub fn fit(video: (f64, f64), room: (f64, f64)) -> Option<(u32, u32)> {
    if video.0 < 1. || video.1 < 1. {
        return None;
    }
    let scale = (room.0 / video.0).min(room.1 / video.1);
    let side = |length: f64| (length * scale).round().max(2.) as u32;
    Some((side(video.0), side(video.1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_turned_to_the_right() {
        let mut picture = Picture::new(3, 2);
        for (index, pixel) in picture.make_mut_slice().iter_mut().enumerate() {
            pixel.r = index as u8;
        }
        let reds = |quarters| {
            let picture = turned(picture.clone(), quarters);
            let reds: Vec<_> = picture.as_slice().iter().map(|pixel| pixel.r).collect();
            (picture.width(), reds)
        };
        assert_eq!(reds(1), (2, vec![3, 0, 4, 1, 5, 2]));
        assert_eq!(reds(2), (3, vec![5, 4, 3, 2, 1, 0]));
        assert_eq!(reds(3), (2, vec![2, 5, 1, 4, 0, 3]));
    }

    #[test]
    fn pictures_keep_the_proportions_of_the_video() {
        assert_eq!(fit((1920., 1080.), (240., 135.)), Some((240, 135)));
        assert_eq!(fit((3840., 1600.), (240., 135.)), Some((240, 100)));
        assert_eq!(fit((1080., 1920.), (240., 135.)), Some((76, 135)));
        assert_eq!(fit((0., 0.), (240., 135.)), None);
    }
}
