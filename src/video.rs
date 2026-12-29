//! Draws mpv's picture into Slint's OpenGL framebuffer, below the controls.
use crate::{
    View,
    gl::{self, Functions, Lookup, Target},
    glass::{self, Area, Glass, Pane},
    mpv::{Mpv, Raw},
    still::Still,
    view,
};
use slint::GraphicsAPI;
use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
    rc::Rc,
    time::{Duration, Instant},
};

const API_TYPE: c_int = 1;
const OPENGL_INIT_PARAMS: c_int = 2;
const OPENGL_FBO: c_int = 3;
const FLIP_Y: c_int = 4;
const BLOCK_FOR_TARGET_TIME: c_int = 12;

#[repr(C)]
pub struct Param {
    kind: c_int,
    data: *mut c_void,
}
impl Param {
    pub fn new<T>(kind: c_int, data: *const T) -> Self {
        Self {
            kind,
            data: data.cast_mut().cast(),
        }
    }
    pub const END: Self = Self {
        kind: 0,
        data: ptr::null_mut(),
    };
}
#[repr(C)]
struct InitParams {
    get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *const c_void,
    context: *mut c_void,
}
#[repr(C)]
struct Framebuffer {
    name: c_int,
    width: c_int,
    height: c_int,
    format: c_int,
}

unsafe extern "C" fn lookup(context: *mut c_void, name: *const c_char) -> *const c_void {
    // SAFETY: `context` points to the lookup that outlives the creation call.
    unsafe { (*context.cast::<Lookup>())(CStr::from_ptr(name)) }
}

fn functions<'a>(graphics: &GraphicsAPI<'a>) -> Result<Lookup<'a>, String> {
    match graphics {
        GraphicsAPI::NativeOpenGL { get_proc_address } => Ok(*get_proc_address),
        _ => Err("OpenGL is not in use".into()),
    }
}

/// Copies mpv's picture to its place. mpv can only draw from the bottom left corner of a target.
fn copy(gl: &Functions, from: &Target, target: u32, bottom: c_int) {
    let (width, height) = from.size.get();
    // SAFETY: Slint's context is current, and both framebuffers are complete.
    unsafe {
        gl::glDisable(gl::SCISSOR_TEST);
        (gl.glBindFramebuffer)(gl::READ_FRAMEBUFFER, from.framebuffer);
        (gl.glBindFramebuffer)(gl::DRAW_FRAMEBUFFER, target);
        (gl.glBlitFramebuffer)(
            0,
            0,
            width,
            height,
            0,
            bottom,
            width,
            bottom + height,
            gl::COLOR_BUFFER_BIT,
            gl::NEAREST,
        );
        (gl.glBindFramebuffer)(gl::FRAMEBUFFER, target);
    }
}

/// What the interface leaves to the video, in pixels, and the glass on it.
pub struct Layout {
    pub width: u32,
    pub height: u32,
    pub top: u32,
    pub bottom: u32,
    pub scale: f32,
    /// The size of the film, which may leave black borders.
    pub picture: Option<(f64, f64)>,
    pub view: View,
    pub panes: Vec<Pane>,
    /// The start screen instead of a video.
    pub dusk: bool,
    /// Covers the film until it plays.
    pub still: Option<Rc<Still>>,
}

/// How long drawing took, for the tests.
#[derive(Clone, Copy, Default)]
pub struct Timing {
    pub frames: u32,
    pub total: Duration,
    pub longest: Duration,
    /// How long the graphics card took for the glass, at most.
    #[cfg_attr(not(feature = "self-test"), allow(dead_code))]
    pub glass: Duration,
}

/// What was on the canvas so far, for the tests.
#[cfg(feature = "self-test")]
#[derive(Clone, Copy, Default, PartialEq, PartialOrd)]
pub enum Seen {
    #[default]
    Nothing,
    Still,
    Film,
}

pub struct Video {
    mpv: Rc<Mpv>,
    /// mpv's renderer. It is missing until `connect`.
    context: Cell<Raw>,
    gl: Rc<Functions>,
    canvas: Target,
    still: RefCell<Option<Target>>,
    glass: Option<Glass>,
    timing: Cell<Timing>,
    #[cfg(feature = "self-test")]
    pub seen: Cell<Seen>,
}

impl Video {
    pub fn new(mpv: Rc<Mpv>, graphics: &GraphicsAPI) -> Result<Self, String> {
        let find = functions(graphics)?;
        let gl = Rc::new(Functions::load(find)?);
        let canvas = Target::new(&gl, gl::RGBA8);
        let glass = Glass::new(gl.clone());
        // The panels are opaque without it, so nobody has to know.
        #[cfg(feature = "self-test")]
        if let Err(error) = &glass {
            eprintln!("{error}");
        }
        Ok(Self {
            mpv,
            context: Cell::new(ptr::null_mut()),
            gl,
            canvas,
            still: RefCell::default(),
            glass: glass.ok(),
            timing: Cell::default(),
            #[cfg(feature = "self-test")]
            seen: Cell::default(),
        })
    }

    /// Whether drawing what the graphics card decodes needs CUDA.
    pub fn needs_cuda(&self) -> bool {
        // SAFETY: Slint's context is current, and the string is static.
        let vendor = unsafe { gl::glGetString(gl::VENDOR) };
        // SAFETY: as above.
        !vendor.is_null()
            && unsafe { CStr::from_ptr(vendor) }
                .to_bytes()
                .starts_with(b"NVIDIA")
    }

    /// Lets mpv draw, now or anew. With `interop` it loads what decodes on the graphics card, which
    /// takes about as long as everything before the first frame, so the window is shown first.
    pub fn connect(
        &self,
        graphics: &GraphicsAPI,
        update: unsafe extern "C" fn(*mut c_void),
        interop: bool,
    ) -> Result<(), String> {
        self.disconnect();
        let interop = if interop { "auto" } else { "no" };
        self.mpv.set_now("gpu-hwdec-interop", interop)?;
        let mut find = functions(graphics)?;
        let init = InitParams {
            get_proc_address: lookup,
            context: (&raw mut find).cast(),
        };
        let params = [
            Param::new(API_TYPE, c"opengl".as_ptr()),
            Param::new(OPENGL_INIT_PARAMS, &init),
            Param::END,
        ];
        let mut context = ptr::null_mut();
        // SAFETY: Slint made its context current, and mpv looks functions up during creation.
        unsafe {
            self.mpv.check((self.mpv.api.mpv_render_context_create)(
                &mut context,
                self.mpv.handle,
                params.as_ptr(),
            ))?;
            (self.mpv.api.mpv_render_context_set_update_callback)(
                context,
                Some(update),
                ptr::null_mut(),
            );
        }
        self.context.set(context);
        Ok(())
    }

    /// Ends mpv's picture, and the decoder of a film that plays.
    fn disconnect(&self) {
        let context = self.context.replace(ptr::null_mut());
        if !context.is_null() {
            // SAFETY: Slint's context is current while it draws and while it tears rendering down.
            unsafe { (self.mpv.api.mpv_render_context_free)(context) };
        }
    }

    /// Whether this computer can draw glass.
    pub fn has_glass(&self) -> bool {
        self.glass.is_some()
    }

    pub fn draw(&self, layout: &Layout) {
        let start = Instant::now();
        let mut name = 0;
        // SAFETY: Slint's context is current.
        unsafe { gl::glGetIntegerv(gl::FRAMEBUFFER_BINDING, &mut name) };
        let bars = layout.top + layout.bottom;
        let height = layout.height.saturating_sub(bars).max(1) as c_int;
        let width = layout.width.max(1) as c_int;
        let glass = self.glass.as_ref().filter(|_| !layout.panes.is_empty());
        // Without anything around or on it, the video needs no copy.
        let dusk = self.glass.as_ref().filter(|_| layout.dusk);
        let whole = bars == 0 && glass.is_none() && dusk.is_none() && layout.still.is_none();
        if !whole {
            self.canvas.resize(&self.gl, (width, height));
        }
        let target = Framebuffer {
            name: if whole {
                name
            } else {
                self.canvas.framebuffer as c_int
            },
            width,
            height,
            format: if whole { 0 } else { gl::RGBA8 as c_int },
        };
        let (flip, block): (c_int, c_int) = (1, 0);
        let params = [
            Param::new(OPENGL_FBO, &target),
            Param::new(FLIP_Y, &flip),
            // Waiting here would hold up the controls.
            Param::new(BLOCK_FOR_TARGET_TIME, &block),
            Param::END,
        ];
        let context = self.context.get();
        // SAFETY: a valid context, and parameters that outlive the call. Slint's is current.
        unsafe {
            if !context.is_null() {
                (self.mpv.api.mpv_render_context_render)(context, params.as_ptr());
            } else if dusk.is_none() {
                (self.gl.glBindFramebuffer)(gl::FRAMEBUFFER, target.name as u32);
                gl::glDisable(gl::SCISSOR_TEST);
                gl::glClearColor(0., 0., 0., 1.);
                gl::glClear(gl::COLOR_BUFFER_BIT);
            }
        }
        self.cover(layout.still.as_deref());
        #[cfg(feature = "self-test")]
        if !whole && std::env::var_os("GLISSADE_TEST_LAUNCH").is_some() {
            self.look(layout.still.is_some());
        }
        if let Some(glass) = dusk {
            glass.paint_dusk(&self.canvas);
        }
        if !whole {
            copy(&self.gl, &self.canvas, name as u32, layout.bottom as c_int);
        }
        let mut timing = self.timing.get();
        if let Some(glass) = glass {
            let place = Area {
                x: 0.,
                y: layout.top as f32,
                width: width as f32,
                height: height as f32,
            };
            let draw = || {
                glass.draw(
                    &self.canvas,
                    name as u32,
                    (layout.width as c_int, layout.height as c_int),
                    place,
                    view::enlarge(&layout.view, place, glass::fit(place, layout.picture)),
                    layout.scale,
                    &layout.panes,
                );
            };
            // Now and then the tests wait for the graphics card, to see what the glass costs.
            #[cfg(feature = "self-test")]
            if timing.frames % 30 == 10 {
                // SAFETY: Slint's context is current.
                unsafe { gl::glFinish() };
                let start = Instant::now();
                draw();
                // SAFETY: as above.
                unsafe { gl::glFinish() };
                timing.glass = timing.glass.max(start.elapsed());
            }
            draw();
        }
        let took = start.elapsed();
        timing.frames += 1;
        timing.total += took;
        timing.longest = timing.longest.max(took);
        self.timing.set(timing);
    }

    /// Paints the still over the canvas, and forgets it once there is none.
    fn cover(&self, still: Option<&Still>) {
        let mut kept = self.still.borrow_mut();
        let Some(still) = still else {
            if let Some(target) = kept.take() {
                target.delete(&self.gl);
            }
            return;
        };
        let from = kept.get_or_insert_with(|| {
            let target = Target::new(&self.gl, gl::RGBA8);
            let size = (
                still.picture.width() as c_int,
                still.picture.height() as c_int,
            );
            target.fill(&self.gl, size, still.picture.as_bytes());
            target
        });
        let (width, height) = self.canvas.size.get();
        let whole = Area {
            x: 0.,
            y: 0.,
            width: width as f32,
            height: height as f32,
        };
        let place = glass::fit(whole, Some(still.size));
        let (left, right) = (place.x.round(), (place.x + place.width).round());
        let (top, bottom) = (place.y.round(), (place.y + place.height).round());
        // SAFETY: Slint's context is current, and both framebuffers are complete.
        unsafe {
            gl::glDisable(gl::SCISSOR_TEST);
            (self.gl.glBindFramebuffer)(gl::FRAMEBUFFER, self.canvas.framebuffer);
            gl::glClearColor(0., 0., 0., 1.);
            gl::glClear(gl::COLOR_BUFFER_BIT);
            (self.gl.glBindFramebuffer)(gl::READ_FRAMEBUFFER, from.framebuffer);
            let (width, height) = from.size.get();
            // The rows of the picture begin at the top, those of the canvas at the bottom.
            (self.gl.glBlitFramebuffer)(
                0,
                0,
                width,
                height,
                left as c_int,
                bottom as c_int,
                right as c_int,
                top as c_int,
                gl::COLOR_BUFFER_BIT,
                gl::LINEAR,
            );
        }
    }

    pub fn shown(&self) {
        let context = self.context.get();
        if !context.is_null() {
            // SAFETY: valid context.
            unsafe { (self.mpv.api.mpv_render_context_report_swap)(context) };
        }
    }

    /// Finds out what the canvas shows, for the tests: the still, or the film.
    #[cfg(feature = "self-test")]
    fn look(&self, still: bool) {
        let seen = if still { Seen::Still } else { Seen::Film };
        if self.seen.get() >= seen {
            return;
        }
        let (width, height) = self.canvas.size.get();
        let mut pixels = vec![0_u8; (width * height * 4) as usize];
        // SAFETY: Slint's context is current, and there is room for all pixels.
        unsafe {
            (self.gl.glBindFramebuffer)(gl::READ_FRAMEBUFFER, self.canvas.framebuffer);
            gl::glReadPixels(
                0,
                0,
                width,
                height,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                pixels.as_mut_ptr().cast(),
            );
        }
        let bright = |pixel: &&[u8]| pixel[..3].iter().any(|part| *part > 90);
        if pixels.chunks_exact(4).filter(bright).count() > pixels.len() / 16 {
            self.seen.set(seen);
            crate::self_test::keep_canvas(still, (width, height), &pixels);
        }
    }

    #[cfg_attr(not(feature = "self-test"), allow(dead_code))]
    pub fn take_timing(&self) -> Timing {
        self.timing.take()
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        self.canvas.delete(&self.gl);
        self.cover(None);
        self.disconnect();
    }
}
