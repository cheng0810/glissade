//! The OpenGL functions used here. Those of version 1.1 come from the system library, and the
//! others are looked up in the current context.
use std::ffi::{CStr, CString, c_char, c_int, c_void};

pub const FRAMEBUFFER_BINDING: u32 = 0x8CA6;
pub const FRAMEBUFFER: u32 = 0x8D40;
pub const READ_FRAMEBUFFER: u32 = 0x8CA8;
pub const DRAW_FRAMEBUFFER: u32 = 0x8CA9;
pub const COLOR_ATTACHMENT0: u32 = 0x8CE0;
pub const COLOR_BUFFER_BIT: u32 = 0x4000;
pub const NEAREST: u32 = 0x2600;
pub const LINEAR: u32 = 0x2601;
pub const RGBA: u32 = 0x1908;
pub const RGBA8: u32 = 0x8058;
pub const RGB10_A2: u32 = 0x8059;
pub const UNSIGNED_BYTE: u32 = 0x1401;
pub const UNSIGNED_INT_2_10_10_10_REV: u32 = 0x8368;
pub const VENDOR: u32 = 0x1F00;
pub const VERSION: u32 = 0x1F02;
pub const TEXTURE_2D: u32 = 0x0DE1;
pub const TEXTURE0: u32 = 0x84C0;
pub const TEXTURE_MAG_FILTER: u32 = 0x2800;
pub const TEXTURE_MIN_FILTER: u32 = 0x2801;
pub const TEXTURE_WRAP_S: u32 = 0x2802;
pub const TEXTURE_WRAP_T: u32 = 0x2803;
pub const MIRRORED_REPEAT: u32 = 0x8370;
pub const SCISSOR_TEST: u32 = 0x0C11;
pub const DEPTH_TEST: u32 = 0x0B71;
pub const STENCIL_TEST: u32 = 0x0B90;
pub const CULL_FACE: u32 = 0x0B44;
pub const BLEND: u32 = 0x0BE2;
pub const SRC_ALPHA: u32 = 0x0302;
pub const ONE_MINUS_SRC_ALPHA: u32 = 0x0303;
pub const TRIANGLE_STRIP: u32 = 0x0005;
pub const FRAGMENT_SHADER: u32 = 0x8B30;
pub const VERTEX_SHADER: u32 = 0x8B31;
pub const COMPILE_STATUS: u32 = 0x8B81;
pub const LINK_STATUS: u32 = 0x8B82;

// On Linux `build.rs` names the library.
#[cfg_attr(windows, link(name = "opengl32"))]
unsafe extern "system" {
    pub fn glGetIntegerv(name: u32, value: *mut c_int);
    pub fn glGetString(name: u32) -> *const c_char;
    pub fn glEnable(name: u32);
    pub fn glDisable(name: u32);
    pub fn glBlendFunc(source: u32, target: u32);
    pub fn glColorMask(red: u8, green: u8, blue: u8, alpha: u8);
    pub fn glViewport(x: c_int, y: c_int, width: c_int, height: c_int);
    pub fn glDrawArrays(mode: u32, first: c_int, count: c_int);
    pub fn glGenTextures(count: c_int, names: *mut u32);
    pub fn glDeleteTextures(count: c_int, names: *const u32);
    pub fn glBindTexture(target: u32, name: u32);
    pub fn glTexParameteri(target: u32, name: u32, value: c_int);
    pub fn glTexImage2D(
        target: u32,
        level: c_int,
        internal: c_int,
        width: c_int,
        height: c_int,
        border: c_int,
        format: u32,
        kind: u32,
        pixels: *const c_void,
    );
    #[cfg(feature = "self-test")]
    pub fn glFinish();
    #[cfg(feature = "self-test")]
    pub fn glReadPixels(
        x: c_int,
        y: c_int,
        width: c_int,
        height: c_int,
        format: u32,
        kind: u32,
        pixels: *mut c_void,
    );
    pub fn glTexSubImage2D(
        target: u32,
        level: c_int,
        x: c_int,
        y: c_int,
        width: c_int,
        height: c_int,
        format: u32,
        kind: u32,
        pixels: *const c_void,
    );
    pub fn glClearColor(red: f32, green: f32, blue: f32, alpha: f32);
    pub fn glClear(mask: u32);
}

pub type Lookup<'a> = &'a dyn Fn(&CStr) -> *const c_void;

macro_rules! functions {
    ($($name:ident($($argument:ty),*) $(-> $result:ty)?;)*) => {
        #[allow(non_snake_case)]
        pub struct Functions {
            $(pub $name: unsafe extern "system" fn($($argument),*) $(-> $result)?,)*
        }
        #[allow(non_snake_case)]
        impl Functions {
            pub fn load(find: Lookup) -> Result<Self, String> {
                $(
                    let name = CString::new(stringify!($name)).unwrap();
                    let $name = find(&name);
                    if $name.is_null() {
                        return Err(format!("{} is missing", stringify!($name)));
                    }
                )*
                // SAFETY: the signatures are those of OpenGL 3.0.
                Ok(unsafe { Self { $($name: std::mem::transmute::<*const c_void, unsafe extern "system" fn($($argument),*) $(-> $result)?>($name),)* } })
            }
        }
    };
}
functions! {
    glGenFramebuffers(c_int, *mut u32);
    glDeleteFramebuffers(c_int, *const u32);
    glBindFramebuffer(u32, u32);
    glFramebufferTexture2D(u32, u32, u32, u32, c_int);
    glBlitFramebuffer(c_int, c_int, c_int, c_int, c_int, c_int, c_int, c_int, u32, u32);
    glGenVertexArrays(c_int, *mut u32);
    glDeleteVertexArrays(c_int, *const u32);
    glBindVertexArray(u32);
    glActiveTexture(u32);
    glCreateShader(u32) -> u32;
    glShaderSource(u32, c_int, *const *const c_char, *const c_int);
    glCompileShader(u32);
    glGetShaderiv(u32, u32, *mut c_int);
    glGetShaderInfoLog(u32, c_int, *mut c_int, *mut c_char);
    glDeleteShader(u32);
    glCreateProgram() -> u32;
    glAttachShader(u32, u32);
    glLinkProgram(u32);
    glGetProgramiv(u32, u32, *mut c_int);
    glDeleteProgram(u32);
    glUseProgram(u32);
    glGetUniformLocation(u32, *const c_char) -> c_int;
    glUniform2f(c_int, f32, f32);
    glUniform4f(c_int, f32, f32, f32, f32);
}

/// A texture that can be drawn into.
pub struct Target {
    pub framebuffer: u32,
    pub texture: u32,
    pub size: std::cell::Cell<(c_int, c_int)>,
    format: u32,
}
impl Target {
    /// Slint's context must be current for all of these.
    pub fn new(gl: &Functions, format: u32) -> Self {
        let (mut framebuffer, mut texture) = (0, 0);
        // SAFETY: the context is current.
        unsafe {
            (gl.glGenFramebuffers)(1, &mut framebuffer);
            glGenTextures(1, &mut texture);
        }
        Self {
            framebuffer,
            texture,
            size: Default::default(),
            format,
        }
    }

    /// A picture of 8 bits a color, as large as given.
    pub fn fill(&self, gl: &Functions, size: (c_int, c_int), pixels: &[u8]) {
        assert_eq!(pixels.len(), size.0 as usize * size.1 as usize * 4);
        self.resize(gl, size);
        // SAFETY: the context is current, and `pixels` has as many as are read.
        unsafe {
            glBindTexture(TEXTURE_2D, self.texture);
            glTexSubImage2D(
                TEXTURE_2D,
                0,
                0,
                0,
                size.0,
                size.1,
                RGBA,
                UNSIGNED_BYTE,
                pixels.as_ptr().cast(),
            );
            glBindTexture(TEXTURE_2D, 0);
        }
    }

    pub fn resize(&self, gl: &Functions, size: (c_int, c_int)) {
        if self.size.replace(size) == size {
            return;
        }
        // SAFETY: the context is current, the names are valid, and no pixels are passed.
        unsafe {
            glBindTexture(TEXTURE_2D, self.texture);
            for (name, value) in [
                (TEXTURE_MIN_FILTER, LINEAR),
                (TEXTURE_MAG_FILTER, LINEAR),
                (TEXTURE_WRAP_S, MIRRORED_REPEAT),
                (TEXTURE_WRAP_T, MIRRORED_REPEAT),
            ] {
                glTexParameteri(TEXTURE_2D, name, value as c_int);
            }
            glTexImage2D(
                TEXTURE_2D,
                0,
                self.format as c_int,
                size.0,
                size.1,
                0,
                RGBA,
                // OpenGL ES takes only the kind that matches.
                if self.format == RGB10_A2 {
                    UNSIGNED_INT_2_10_10_10_REV
                } else {
                    UNSIGNED_BYTE
                },
                std::ptr::null(),
            );
            glBindTexture(TEXTURE_2D, 0);
            (gl.glBindFramebuffer)(FRAMEBUFFER, self.framebuffer);
            (gl.glFramebufferTexture2D)(
                FRAMEBUFFER,
                COLOR_ATTACHMENT0,
                TEXTURE_2D,
                self.texture,
                0,
            );
        }
    }

    pub fn delete(&self, gl: &Functions) {
        // SAFETY: the context is current, and the names are valid.
        unsafe {
            (gl.glDeleteFramebuffers)(1, &self.framebuffer);
            glDeleteTextures(1, &self.texture);
        }
    }
}
