//! Glass: the video, blurred, below the panels that lie on it and in the bars around it.
//! The picture is made small first, so the blur costs little even for a large one.
use crate::gl::{self, Functions, Target};
use std::{ffi::CStr, rc::Rc};

/// Where a pane is, in pixels from the upper left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Lies on the video.
    Panel,
    /// Begins gradually and ends at the lower edge of the screen.
    Rising,
    /// The bar above or below the video, which takes the colors next to it.
    Above,
    Below,
}

#[derive(Clone, Copy)]
pub struct Pane {
    pub area: Area,
    pub radius: f32,
    pub strength: f32,
    pub kind: Kind,
}

const VERTEX: &str = "
uniform vec4 corners;
void main() {
    vec2 part = vec2(gl_VertexID & 1, gl_VertexID >> 1);
    gl_Position = vec4(mix(corners.xy, corners.zw, part), 0.0, 1.0);
}";
/// The mean of 4 by 4 pixels, so that small bright things do not flicker.
const SHRINK: &str = "
uniform sampler2D image; uniform vec2 target; uniform vec2 texel; out vec4 color;
void main() {
    vec2 at = gl_FragCoord.xy / target;
    color = (texture(image, at + texel * vec2(-1, -1)) + texture(image, at + texel * vec2(1, -1))
        + texture(image, at + texel * vec2(-1, 1)) + texture(image, at + texel * vec2(1, 1))) / 4.0;
}";
/// The two halves of a dual Kawase blur.
const DOWN: &str = "
uniform sampler2D image; uniform vec2 target; uniform vec2 texel; out vec4 color;
void main() {
    vec2 at = gl_FragCoord.xy / target;
    color = (texture(image, at) * 4.0
        + texture(image, at + texel * vec2(-1, -1)) + texture(image, at + texel * vec2(1, -1))
        + texture(image, at + texel * vec2(-1, 1)) + texture(image, at + texel * vec2(1, 1))) / 8.0;
}";
const UP: &str = "
uniform sampler2D image; uniform vec2 target; uniform vec2 texel; out vec4 color;
void main() {
    vec2 at = gl_FragCoord.xy / target;
    color = (texture(image, at + texel * vec2(-1, 0)) + texture(image, at + texel * vec2(1, 0))
        + texture(image, at + texel * vec2(0, -1)) + texture(image, at + texel * vec2(0, 1))
        + 2.0 * (texture(image, at + texel * vec2(-0.5, -0.5)) + texture(image, at + texel * vec2(0.5, -0.5))
        + texture(image, at + texel * vec2(-0.5, 0.5)) + texture(image, at + texel * vec2(0.5, 0.5)))) / 12.0;
}";
const PANE: &str = "
uniform sampler2D image; uniform vec2 target; uniform vec4 area; uniform vec4 look; uniform vec4 map; out vec4 color;
void main() {
    vec2 at = vec2(gl_FragCoord.x, target.y - gl_FragCoord.y);
    vec3 light = texture(image, map.xy + map.zw * at).rgb;
    float bright = dot(light, vec3(0.2126, 0.7152, 0.0722));
    light = max(mix(vec3(bright), light, 1.3), 0.0);
    // White becomes a middle gray, for white text to stay readable, and dark colors hardly change.
    light *= look.w / (1.0 + 1.8 * bright);
    // Hides the steps of a dark, smooth gradient.
    light += (fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715)))) - 0.5) / 255.0;
    vec2 middle = area.zw / 2.0;
    vec2 away = abs(at - area.xy - middle) - middle + look.x;
    float outside = length(max(away, 0.0)) + min(max(away.x, away.y), 0.0) - look.x;
    float cover = clamp(0.5 - outside, 0.0, 1.0);
    if (look.z > 0.0) { cover = smoothstep(0.0, look.z, at.y - area.y); }
    color = vec4(light, cover * look.y);
}";

/// The first line of a shader. Slint may have got either kind of OpenGL.
fn header() -> &'static str {
    // SAFETY: the context is current, and the string is static.
    let version = unsafe { gl::glGetString(gl::VERSION) };
    // SAFETY: as above.
    let embedded = !version.is_null()
        && unsafe { CStr::from_ptr(version) }
            .to_bytes()
            .starts_with(b"OpenGL ES");
    if embedded {
        "#version 300 es\nprecision highp float;\nprecision highp int;\n"
    } else {
        "#version 130\n"
    }
}

struct Program {
    name: u32,
    places: [i32; 6],
}
const UNIFORMS: [&CStr; 6] = [c"corners", c"target", c"texel", c"area", c"look", c"map"];

impl Program {
    fn new(gl: &Functions, fragment: &str) -> Result<Self, String> {
        // SAFETY: the context is current, and the sources are given with their lengths.
        unsafe {
            let name = (gl.glCreateProgram)();
            for (kind, source) in [(gl::VERTEX_SHADER, VERTEX), (gl::FRAGMENT_SHADER, fragment)] {
                let shader = (gl.glCreateShader)(kind);
                let texts = [header(), source];
                let starts = texts.map(|text| text.as_ptr().cast());
                let lengths = texts.map(|text| text.len() as i32);
                (gl.glShaderSource)(shader, 2, starts.as_ptr(), lengths.as_ptr());
                (gl.glCompileShader)(shader);
                let mut good = 0;
                (gl.glGetShaderiv)(shader, gl::COMPILE_STATUS, &mut good);
                (gl.glAttachShader)(name, shader);
                let mut log = [0_u8; 400];
                (gl.glGetShaderInfoLog)(
                    shader,
                    log.len() as i32,
                    std::ptr::null_mut(),
                    log.as_mut_ptr().cast(),
                );
                // Stays until the program goes.
                (gl.glDeleteShader)(shader);
                if good == 0 {
                    (gl.glDeleteProgram)(name);
                    let log = CStr::from_bytes_until_nul(&log).unwrap_or_default();
                    return Err(format!("Unable to compile: {}", log.to_string_lossy()));
                }
            }
            (gl.glLinkProgram)(name);
            let mut good = 0;
            (gl.glGetProgramiv)(name, gl::LINK_STATUS, &mut good);
            if good == 0 {
                (gl.glDeleteProgram)(name);
                return Err("The glass cannot be linked".into());
            }
            let places = UNIFORMS.map(|uniform| (gl.glGetUniformLocation)(name, uniform.as_ptr()));
            Ok(Self { name, places })
        }
    }
}

/// Sizes 1/4, 1/8, 1/16 and so on of the video.
const LEVELS: usize = 5;

pub struct Glass {
    gl: Rc<Functions>,
    shrink: Program,
    down: Program,
    up: Program,
    pane: Program,
    levels: [Target; LEVELS],
    vertices: u32,
}

impl Glass {
    pub fn new(gl: Rc<Functions>) -> Result<Self, String> {
        let shrink = Program::new(&gl, SHRINK)?;
        let down = Program::new(&gl, DOWN)?;
        let up = Program::new(&gl, UP)?;
        let pane = Program::new(&gl, PANE)?;
        let mut vertices = 0;
        // SAFETY: the context is current.
        unsafe { (gl.glGenVertexArrays)(1, &mut vertices) };
        Ok(Self {
            shrink,
            down,
            up,
            pane,
            levels: std::array::from_fn(|_| Target::new(&gl, gl::RGB10_A2)),
            vertices,
            gl,
        })
    }

    /// Draws the panes into `target`, which has `size`. The video is at `place` in it, and its
    /// picture, without black borders, at `picture`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        video: &Target,
        target: u32,
        size: (i32, i32),
        place: Area,
        picture: Area,
        scale: f32,
        panes: &[Pane],
    ) {
        let gl = &*self.gl;
        // A denser display needs a wider blur for the same look.
        let depth = if scale < 1.75 { LEVELS - 1 } else { LEVELS };
        let (width, height) = video.size.get();
        for (index, level) in self.levels[..depth].iter().enumerate() {
            let part = 4 << index;
            level.resize(gl, ((width + part - 1) / part, (height + part - 1) / part));
        }
        // SAFETY: the context is current, and all names are valid. What is changed here is set
        // back to OpenGL's defaults, which mpv expects; Slint sets what it needs by itself.
        unsafe {
            for test in [
                gl::SCISSOR_TEST,
                gl::DEPTH_TEST,
                gl::STENCIL_TEST,
                gl::CULL_FACE,
                gl::BLEND,
            ] {
                gl::glDisable(test);
            }
            (gl.glBindVertexArray)(self.vertices);
            (gl.glActiveTexture)(gl::TEXTURE0);
            self.pass(&self.shrink, video, &self.levels[0]);
            for index in 1..depth {
                self.pass(&self.down, &self.levels[index - 1], &self.levels[index]);
            }
            for index in (1..depth - 1).rev() {
                self.pass(&self.up, &self.levels[index + 1], &self.levels[index]);
            }

            (gl.glBindFramebuffer)(gl::FRAMEBUFFER, target);
            gl::glViewport(0, 0, size.0, size.1);
            gl::glEnable(gl::BLEND);
            gl::glBlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
            gl::glColorMask(1, 1, 1, 0);
            (gl.glUseProgram)(self.pane.name);
            gl::glBindTexture(gl::TEXTURE_2D, self.levels[1].texture);
            let (wide, high) = (size.0 as f32, size.1 as f32);
            let [corners, window, _, area, look, map] = self.pane.places;
            (gl.glUniform2f)(window, wide, high);
            for pane in panes {
                let a = pane.area;
                (gl.glUniform4f)(
                    corners,
                    a.x / wide * 2. - 1.,
                    1. - a.y / high * 2.,
                    (a.x + a.width) / wide * 2. - 1.,
                    1. - (a.y + a.height) / high * 2.,
                );
                (gl.glUniform4f)(area, a.x, a.y, a.width, a.height);
                let (rise, light) = match pane.kind {
                    Kind::Panel => (0., 1.15),
                    Kind::Rising => (44. * scale, 0.85),
                    Kind::Above | Kind::Below => (0., 0.75),
                };
                (gl.glUniform4f)(look, pane.radius, pane.strength, rise, light);
                let [x, y, dx, dy] = sample(pane, place, picture, wide, scale);
                (gl.glUniform4f)(map, x, y, dx, dy);
                gl::glDrawArrays(gl::TRIANGLE_STRIP, 0, 4);
            }
            gl::glColorMask(1, 1, 1, 1);
            gl::glDisable(gl::BLEND);
            gl::glBindTexture(gl::TEXTURE_2D, 0);
            (gl.glUseProgram)(0);
            (gl.glBindVertexArray)(0);
        }
    }

    /// # Safety
    /// The context must be current.
    unsafe fn pass(&self, program: &Program, from: &Target, to: &Target) {
        let gl = &*self.gl;
        let ((width, height), source) = (to.size.get(), from.size.get());
        let [corners, target, texel, ..] = program.places;
        // SAFETY: as the caller promises.
        unsafe {
            (gl.glBindFramebuffer)(gl::FRAMEBUFFER, to.framebuffer);
            gl::glViewport(0, 0, width, height);
            (gl.glUseProgram)(program.name);
            gl::glBindTexture(gl::TEXTURE_2D, from.texture);
            (gl.glUniform4f)(corners, -1., -1., 1., 1.);
            (gl.glUniform2f)(target, width as f32, height as f32);
            (gl.glUniform2f)(texel, 1. / source.0 as f32, 1. / source.1 as f32);
            gl::glDrawArrays(gl::TRIANGLE_STRIP, 0, 4);
        }
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        for level in &self.levels {
            level.delete(&self.gl);
        }
        // SAFETY: Slint's context is current while it tears rendering down.
        unsafe {
            for program in [&self.shrink, &self.down, &self.up, &self.pane] {
                (self.gl.glDeleteProgram)(program.name);
            }
            (self.gl.glDeleteVertexArrays)(1, &self.vertices);
        }
    }
}

/// Where a pane takes its colors: a point of the video's texture is `x + dx * at`, for a point
/// `at` of the window. The texture's rows count from the bottom.
fn sample(pane: &Pane, place: Area, picture: Area, window: f32, scale: f32) -> [f32; 4] {
    // The bars mirror the picture at its edge, a little inside, where black borders do not reach.
    let inside = (24. * scale).min(picture.height / 4.);
    let across = picture.width / window;
    let (left, dx, top, dy) = match pane.kind {
        Kind::Panel | Kind::Rising => (0., 1., 0., 1.),
        Kind::Below => (
            picture.x,
            across,
            picture.y + picture.height - inside + pane.area.y,
            -1.,
        ),
        Kind::Above => (
            picture.x,
            across,
            picture.y + inside + pane.area.y + pane.area.height,
            -1.,
        ),
    };
    [
        (left - place.x) / place.width,
        1. - (top - place.y) / place.height,
        dx / place.width,
        -dy / place.height,
    ]
}

/// The part of `place` that a picture of this size fills.
pub fn fit(place: Area, picture: Option<(f64, f64)>) -> Area {
    let Some((width, height)) = picture.filter(|size| size.0 > 0. && size.1 > 0.) else {
        return place;
    };
    let factor = (place.width / width as f32).min(place.height / height as f32);
    let (width, height) = (width as f32 * factor, height as f32 * factor);
    Area {
        x: place.x + (place.width - width) / 2.,
        y: place.y + (place.height - height) / 2.,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: Area = Area {
        x: 0.,
        y: 32.,
        width: 1000.,
        height: 600.,
    };

    /// The row of the window whose color appears at `y`.
    fn row(kind: Kind, area: Area, picture: Area, y: f32) -> f32 {
        let pane = Pane {
            area,
            radius: 0.,
            strength: 1.,
            kind,
        };
        let [_, start, _, step] = sample(&pane, PLACE, picture, 1000., 1.);
        PLACE.y + (1. - (start + step * y)) * PLACE.height
    }

    #[test]
    fn a_wide_film_leaves_borders_above_and_below() {
        let picture = fit(PLACE, Some((2000., 800.)));
        assert_eq!((picture.y, picture.height), (132., 400.));
        assert_eq!(fit(PLACE, None), PLACE);
    }

    #[test]
    fn panels_show_what_is_behind_them_and_bars_the_nearest_picture() {
        let picture = fit(PLACE, Some((2000., 800.)));
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.01, "{a} is not {b}");
        let panel = Area {
            x: 600.,
            y: 50.,
            width: 300.,
            height: 200.,
        };
        near(row(Kind::Panel, panel, picture, 100.), 100.);
        let below = Area {
            x: 0.,
            y: 632.,
            width: 1000.,
            height: 76.,
        };
        near(row(Kind::Below, below, picture, 632.), 508.);
        near(row(Kind::Below, below, picture, 700.), 440.);
        let above = Area {
            x: 0.,
            y: 0.,
            width: 1000.,
            height: 32.,
        };
        near(row(Kind::Above, above, picture, 32.), 156.);
        near(row(Kind::Above, above, picture, 0.), 188.);
    }
}
