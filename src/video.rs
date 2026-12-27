//! Draws mpv's picture into Slint's OpenGL framebuffer, below the controls.
use crate::mpv::{Mpv, Raw};
use slint::GraphicsAPI;
use std::{
    cell::Cell,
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
const GL_FRAMEBUFFER_BINDING: u32 = 0x8CA6;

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
}

type Lookup<'a> = &'a dyn Fn(&CStr) -> *const c_void;

unsafe extern "C" fn lookup(context: *mut c_void, name: *const c_char) -> *const c_void {
    // SAFETY: `context` points to the lookup that outlives the creation call.
    unsafe { (*context.cast::<Lookup>())(CStr::from_ptr(name)) }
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
            timing: Cell::default(),
        })
    }

    pub fn draw(&self, width: u32, height: u32) {
        let start = Instant::now();
        let mut name = 0;
        // SAFETY: Slint's context is current.
        unsafe { glGetIntegerv(GL_FRAMEBUFFER_BINDING, &mut name) };
        let target = Framebuffer {
            name,
            width: width as c_int,
            height: height as c_int,
            format: 0,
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
