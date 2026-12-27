//! Draws mpv's picture into Slint's OpenGL framebuffer, below the controls.
use crate::mpv::{Mpv, Raw};
use slint::GraphicsAPI;
use std::{
    cell::Cell,
    ffi::{CStr, CString, c_char, c_int, c_void},
    ptr,
    rc::Rc,
    time::{Duration, Instant},
};

const API_TYPE: c_int = 1;
const OPENGL_INIT_PARAMS: c_int = 2;
const OPENGL_FBO: c_int = 3;
const FLIP_Y: c_int = 4;
const BLOCK_FOR_TARGET_TIME: c_int = 12;
const GL_FRAMEBUFFER_BINDING: u32 = 0x8CA6;
const GL_FRAMEBUFFER: u32 = 0x8D40;
const GL_READ_FRAMEBUFFER: u32 = 0x8CA8;
const GL_DRAW_FRAMEBUFFER: u32 = 0x8CA9;
const GL_RENDERBUFFER: u32 = 0x8D41;
const GL_COLOR_ATTACHMENT0: u32 = 0x8CE0;
const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_NEAREST: u32 = 0x2600;
const GL_RGBA8: u32 = 0x8058;
const GL_SCISSOR_TEST: u32 = 0x0C11;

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

#[link(name = "opengl32")]
unsafe extern "system" {
    fn glGetIntegerv(name: u32, value: *mut c_int);
    fn glDisable(name: u32);
}

type Lookup<'a> = &'a dyn Fn(&CStr) -> *const c_void;

unsafe extern "C" fn lookup(context: *mut c_void, name: *const c_char) -> *const c_void {
    // SAFETY: `context` points to the lookup that outlives the creation call.
    unsafe { (*context.cast::<Lookup>())(CStr::from_ptr(name)) }
}

macro_rules! functions {
    ($($name:ident($($argument:ty),*);)*) => {
        #[allow(non_snake_case)]
        struct Functions {
            $($name: unsafe extern "system" fn($($argument),*),)*
        }
        #[allow(non_snake_case)]
        impl Functions {
            fn load(find: Lookup) -> Result<Self, String> {
                $(
                    let name = CString::new(stringify!($name)).unwrap();
                    let $name = find(&name);
                    if $name.is_null() {
                        return Err(format!("{} is missing", stringify!($name)));
                    }
                )*
                // SAFETY: the signatures are those of OpenGL 3.0.
                Ok(unsafe { Self { $($name: std::mem::transmute::<*const c_void, unsafe extern "system" fn($($argument),*)>($name),)* } })
            }
        }
    };
}
functions! {
    glGenFramebuffers(c_int, *mut u32);
    glDeleteFramebuffers(c_int, *const u32);
    glBindFramebuffer(u32, u32);
    glGenRenderbuffers(c_int, *mut u32);
    glDeleteRenderbuffers(c_int, *const u32);
    glBindRenderbuffer(u32, u32);
    glRenderbufferStorage(u32, u32, c_int, c_int);
    glFramebufferRenderbuffer(u32, u32, u32, u32);
    glBlitFramebuffer(c_int, c_int, c_int, c_int, c_int, c_int, c_int, c_int, u32, u32);
}

/// A picture of its own for mpv, which can only draw from the bottom left corner of its target.
struct Canvas {
    gl: Functions,
    framebuffer: u32,
    pixels: u32,
    size: Cell<(c_int, c_int)>,
}
impl Canvas {
    fn new(find: Lookup) -> Result<Self, String> {
        let gl = Functions::load(find)?;
        let (mut framebuffer, mut pixels) = (0, 0);
        // SAFETY: Slint's context is current.
        unsafe {
            (gl.glGenFramebuffers)(1, &mut framebuffer);
            (gl.glGenRenderbuffers)(1, &mut pixels);
        }
        Ok(Self {
            gl,
            framebuffer,
            pixels,
            size: Cell::default(),
        })
    }

    fn resize(&self, size: (c_int, c_int)) {
        if self.size.replace(size) == size {
            return;
        }
        // SAFETY: Slint's context is current, and the names are valid.
        unsafe {
            (self.gl.glBindRenderbuffer)(GL_RENDERBUFFER, self.pixels);
            (self.gl.glRenderbufferStorage)(GL_RENDERBUFFER, GL_RGBA8, size.0, size.1);
            (self.gl.glBindRenderbuffer)(GL_RENDERBUFFER, 0);
            (self.gl.glBindFramebuffer)(GL_FRAMEBUFFER, self.framebuffer);
            (self.gl.glFramebufferRenderbuffer)(
                GL_FRAMEBUFFER,
                GL_COLOR_ATTACHMENT0,
                GL_RENDERBUFFER,
                self.pixels,
            );
        }
    }

    fn copy_to(&self, target: c_int, bottom: c_int) {
        let (width, height) = self.size.get();
        let target = target as u32;
        // SAFETY: Slint's context is current, and both framebuffers are complete.
        unsafe {
            glDisable(GL_SCISSOR_TEST);
            (self.gl.glBindFramebuffer)(GL_READ_FRAMEBUFFER, self.framebuffer);
            (self.gl.glBindFramebuffer)(GL_DRAW_FRAMEBUFFER, target);
            (self.gl.glBlitFramebuffer)(
                0,
                0,
                width,
                height,
                0,
                bottom,
                width,
                bottom + height,
                GL_COLOR_BUFFER_BIT,
                GL_NEAREST,
            );
            (self.gl.glBindFramebuffer)(GL_FRAMEBUFFER, target);
        }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: Slint's context is current while it tears rendering down.
        unsafe {
            (self.gl.glDeleteFramebuffers)(1, &self.framebuffer);
            (self.gl.glDeleteRenderbuffers)(1, &self.pixels);
        }
    }
}

/// How long drawing took, for the tests.
#[derive(Clone, Copy, Default)]
pub struct Timing {
    pub frames: u32,
    pub total: Duration,
    pub longest: Duration,
}

pub struct Video {
    mpv: Rc<Mpv>,
    context: Raw,
    canvas: Canvas,
    timing: Cell<Timing>,
}

impl Video {
    pub fn new(
        mpv: Rc<Mpv>,
        graphics: &GraphicsAPI,
        update: unsafe extern "C" fn(*mut c_void),
    ) -> Result<Self, String> {
        let GraphicsAPI::NativeOpenGL { get_proc_address } = graphics else {
            return Err("OpenGL is not in use".into());
        };
        let mut find: Lookup = *get_proc_address;
        let canvas = Canvas::new(find)?;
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
            mpv.check((mpv.api.mpv_render_context_create)(
                &mut context,
                mpv.handle,
                params.as_ptr(),
            ))?;
            (mpv.api.mpv_render_context_set_update_callback)(
                context,
                Some(update),
                ptr::null_mut(),
            );
        }
        Ok(Self {
            mpv,
            context,
            canvas,
            timing: Cell::default(),
        })
    }

    /// Draws between `top` and `bottom`, the heights kept free for the interface.
    pub fn draw(&self, width: u32, height: u32, top: u32, bottom: u32) {
        let start = Instant::now();
        let mut name = 0;
        // SAFETY: Slint's context is current.
        unsafe { glGetIntegerv(GL_FRAMEBUFFER_BINDING, &mut name) };
        let height = height.saturating_sub(top + bottom).max(1) as c_int;
        let width = width.max(1) as c_int;
        let whole = top + bottom == 0;
        if !whole {
            self.canvas.resize((width, height));
        }
        let target = Framebuffer {
            name: if whole {
                name
            } else {
                self.canvas.framebuffer as c_int
            },
            width,
            height,
            format: if whole { 0 } else { GL_RGBA8 as c_int },
        };
        let (flip, block): (c_int, c_int) = (1, 0);
        let params = [
            Param::new(OPENGL_FBO, &target),
            Param::new(FLIP_Y, &flip),
            // Waiting here would hold up the controls.
            Param::new(BLOCK_FOR_TARGET_TIME, &block),
            Param::END,
        ];
        // SAFETY: valid context and parameters that outlive the call.
        unsafe { (self.mpv.api.mpv_render_context_render)(self.context, params.as_ptr()) };
        if !whole {
            self.canvas.copy_to(name, bottom as c_int);
        }
        let took = start.elapsed();
        let mut timing = self.timing.get();
        timing.frames += 1;
        timing.total += took;
        timing.longest = timing.longest.max(took);
        self.timing.set(timing);
    }

    pub fn shown(&self) {
        // SAFETY: valid context.
        unsafe { (self.mpv.api.mpv_render_context_report_swap)(self.context) };
    }

    #[cfg_attr(not(feature = "self-test"), allow(dead_code))]
    pub fn take_timing(&self) -> Timing {
        self.timing.take()
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        // SAFETY: Slint's context is current while it tears rendering down.
        unsafe { (self.mpv.api.mpv_render_context_free)(self.context) };
    }
}
