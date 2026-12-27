//! The client's one door to macroquad's window: drawing, the clock, the window's size, textures and
//! the bitmap fonts (`docs/f4x-client-test-design.md`).

#![allow(clippy::disallowed_methods)]

use std::cell::RefCell;
use std::rc::Rc;

use macroquad::prelude as mq;
use macroquad::prelude::{Color, DrawTextureParams, FilterMode, Image, ImageFormat, Vec2};
use macroquad_bitmap_font_engine as bm;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Draw {
    Rect {
        rect: (f32, f32, f32, f32),
        color: Color,
        outline: bool,
    },
    Triangle(Color),
    Line {
        from: (f32, f32),
        to: (f32, f32),
        color: Color,
    },
    Circle {
        at: (f32, f32),
        radius: f32,
        color: Color,
    },
    Texture {
        at: (f32, f32),
        size: (f32, f32),
    },
    Text {
        text: String,
        at: (f32, f32),
        span: (f32, f32),
    },
    Clear(Color),
    Clip(Option<(i32, i32, i32, i32)>),
}

struct State {
    draws: Vec<Draw>,
    time: f64,
    screen: (f32, f32),
}

thread_local! {
    static HEADLESS: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn is_headless() -> bool {
    HEADLESS.with(|h| h.borrow().is_some())
}

fn with<T>(other: impl FnOnce() -> T, f: impl FnOnce(&mut State) -> T) -> T {
    HEADLESS.with(|h| match h.borrow_mut().as_mut() {
        Some(state) => f(state),
        None => other(),
    })
}

fn record(draw: Draw) {
    HEADLESS.with(|h| {
        if let Some(state) = h.borrow_mut().as_mut() {
            state.draws.push(draw);
        }
    });
}

#[cfg(test)]
const TEST_WINDOW: (f32, f32) = (1280.0, 720.0);

pub(crate) fn get_time() -> f64 {
    with(mq::get_time, |s| s.time)
}

pub(crate) fn get_frame_time() -> f32 {
    with(mq::get_frame_time, |_| 1.0 / 60.0)
}

pub(crate) fn screen_width() -> f32 {
    #[cfg(test)]
    if !headless_on() {
        return TEST_WINDOW.0;
    }
    with(mq::screen_width, |s| s.screen.0)
}

pub(crate) fn screen_height() -> f32 {
    #[cfg(test)]
    if !headless_on() {
        return TEST_WINDOW.1;
    }
    with(mq::screen_height, |s| s.screen.1)
}

#[cfg(test)]
fn headless_on() -> bool {
    HEADLESS.with(|h| h.borrow().is_some())
}

pub(crate) fn screen_dpi_scale() -> f32 {
    with(mq::screen_dpi_scale, |_| 1.0)
}

pub(crate) fn mouse_wheel() -> (f32, f32) {
    with(mq::mouse_wheel, |_| (0.0, 0.0))
}

pub(crate) fn show_mouse(shown: bool) {
    with(|| mq::show_mouse(shown), |_| ());
}

pub(crate) fn get_screen_data() -> Image {
    with(mq::get_screen_data, |s| {
        mq::Image::gen_image_color(s.screen.0 as u16, s.screen.1 as u16, mq::BLANK)
    })
}

pub(crate) fn clear_background(color: Color) {
    if is_headless() {
        record(Draw::Clear(color));
    } else {
        mq::clear_background(color);
    }
}

pub(crate) fn draw_rectangle(x: f32, y: f32, w: f32, h: f32, color: Color) {
    if is_headless() {
        record(Draw::Rect {
            rect: (x, y, w, h),
            color,
            outline: false,
        });
    } else {
        mq::draw_rectangle(x, y, w, h, color);
    }
}

pub(crate) fn draw_rectangle_lines(x: f32, y: f32, w: f32, h: f32, thickness: f32, color: Color) {
    if is_headless() {
        record(Draw::Rect {
            rect: (x, y, w, h),
            color,
            outline: true,
        });
    } else {
        mq::draw_rectangle_lines(x, y, w, h, thickness, color);
    }
}

pub(crate) fn draw_triangle(v1: Vec2, v2: Vec2, v3: Vec2, color: Color) {
    if is_headless() {
        record(Draw::Triangle(color));
    } else {
        mq::draw_triangle(v1, v2, v3, color);
    }
}

pub(crate) fn draw_line(x1: f32, y1: f32, x2: f32, y2: f32, thickness: f32, color: Color) {
    if is_headless() {
        record(Draw::Line {
            from: (x1, y1),
            to: (x2, y2),
            color,
        });
    } else {
        mq::draw_line(x1, y1, x2, y2, thickness, color);
    }
}

pub(crate) fn draw_circle(x: f32, y: f32, r: f32, color: Color) {
    if is_headless() {
        record(Draw::Circle {
            at: (x, y),
            radius: r,
            color,
        });
    } else {
        mq::draw_circle(x, y, r, color);
    }
}

pub(crate) fn draw_texture_ex(
    texture: &Texture2D,
    x: f32,
    y: f32,
    color: Color,
    params: DrawTextureParams,
) {
    match &texture.0 {
        Tex::Real(real) => {
            mq::draw_texture_ex(real, x, y, color, params);
        }
        Tex::Null(image) => {
            let size = match (params.dest_size, params.source) {
                (Some(size), _) => (size.x, size.y),
                (None, Some(source)) => (source.w, source.h),
                (None, None) => (image.width() as f32, image.height() as f32),
            };
            record(Draw::Texture { at: (x, y), size });
        }
    }
}

const GLOW_VERTEX: &str = "#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
    uv = texcoord;
}";

const GLOW_FRAGMENT: &str = "#version 100
varying lowp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
void main() {
    gl_FragColor = texture2D(Texture, uv) * color;
}";

/// How much of its own light a picture gets on top when it is lit up.
const GLOW: Color = Color::new(1.0, 0.92, 0.7, 0.4);

/// Drawing with this adds to what is there. Without it nothing lights up, and the game plays on.
fn glow_material() -> Option<mq::Material> {
    use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation};
    thread_local! {
        static MATERIAL: Option<mq::Material> = mq::load_material(
            mq::ShaderSource::Glsl { vertex: GLOW_VERTEX, fragment: GLOW_FRAGMENT },
            mq::MaterialParams {
                pipeline_params: mq::PipelineParams {
                    color_blend: Some(BlendState::new(
                        Equation::Add,
                        BlendFactor::Value(BlendValue::SourceAlpha),
                        BlendFactor::One,
                    )),
                    ..Default::default()
                },
                ..Default::default()
            },
        )
        .inspect_err(|why| eprintln!("buttons do not light up: {why}"))
        .ok();
    }
    MATERIAL.with(Clone::clone)
}

/// Lights up a picture that was just drawn at the same place: its own colours once more on top.
pub(crate) fn draw_glow(texture: &Texture2D, x: f32, y: f32, params: DrawTextureParams) {
    if is_headless() {
        draw_texture_ex(texture, x, y, GLOW, params);
    } else if let Some(material) = glow_material() {
        mq::gl_use_material(&material);
        draw_texture_ex(texture, x, y, GLOW, params);
        mq::gl_use_default_material();
    }
}

pub(crate) fn clip(rect: Option<(i32, i32, i32, i32)>) {
    if is_headless() {
        record(Draw::Clip(rect));
    } else {
        let mut gl = unsafe { mq::get_internal_gl() };
        gl.flush();
        gl.quad_gl.scissor(rect);
    }
}

#[derive(Clone)]
pub(crate) struct RenderTarget {
    pub texture: Texture2D,
    real: Option<mq::RenderTarget>,
}

pub(crate) fn render_target(width: u32, height: u32) -> RenderTarget {
    if is_headless() {
        let image = Image::gen_image_color(width as u16, height as u16, mq::BLANK);
        RenderTarget {
            texture: Texture2D(Tex::Null(Rc::new(image))),
            real: None,
        }
    } else {
        let real = mq::render_target(width, height);
        RenderTarget {
            texture: Texture2D(Tex::Real(real.texture.clone())),
            real: Some(real),
        }
    }
}

pub(crate) fn set_camera(zoom: Vec2, at: Vec2, target: &RenderTarget) {
    if is_headless() {
        return;
    }
    mq::set_camera(&mq::Camera2D {
        zoom,
        target: at,
        render_target: target.real.clone(),
        ..Default::default()
    });
}

pub(crate) fn set_default_camera() {
    if !is_headless() {
        mq::set_default_camera();
    }
}

#[derive(Clone)]
enum Tex {
    Real(mq::Texture2D),
    Null(Rc<Image>),
}

#[derive(Clone)]
pub(crate) struct Texture2D(Tex);

impl std::fmt::Debug for Texture2D {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Texture2D({}x{})", self.width(), self.height())
    }
}

impl Texture2D {
    #[expect(clippy::expect_used, reason = "only without a window, in the tests")]
    pub(crate) fn from_file_with_format(bytes: &[u8], format: Option<ImageFormat>) -> Self {
        if is_headless() {
            let image = Image::from_file_with_format(bytes, format).expect("a picture decodes");
            Self(Tex::Null(Rc::new(image)))
        } else {
            Self(Tex::Real(mq::Texture2D::from_file_with_format(
                bytes, format,
            )))
        }
    }

    pub(crate) fn from_image(image: &Image) -> Self {
        if is_headless() {
            Self(Tex::Null(Rc::new(image.clone())))
        } else {
            Self(Tex::Real(mq::Texture2D::from_image(image)))
        }
    }

    pub(crate) fn from_rgba8(width: u16, height: u16, bytes: &[u8]) -> Self {
        if is_headless() {
            Self(Tex::Null(Rc::new(Image {
                bytes: bytes.to_vec(),
                width,
                height,
            })))
        } else {
            Self(Tex::Real(mq::Texture2D::from_rgba8(width, height, bytes)))
        }
    }

    pub(crate) fn width(&self) -> f32 {
        match &self.0 {
            Tex::Real(t) => t.width(),
            Tex::Null(i) => i.width() as f32,
        }
    }

    pub(crate) fn height(&self) -> f32 {
        match &self.0 {
            Tex::Real(t) => t.height(),
            Tex::Null(i) => i.height() as f32,
        }
    }

    pub(crate) fn size(&self) -> Vec2 {
        Vec2::new(self.width(), self.height())
    }

    pub(crate) fn set_filter(&self, filter: FilterMode) {
        if let Tex::Real(t) = &self.0 {
            t.set_filter(filter);
        }
    }

    pub(crate) fn get_texture_data(&self) -> Image {
        match &self.0 {
            Tex::Real(t) => t.get_texture_data(),
            Tex::Null(i) => (**i).clone(),
        }
    }

    #[expect(
        clippy::panic,
        reason = "only with a window; there every texture is real"
    )]
    fn real(&self) -> mq::Texture2D {
        match &self.0 {
            Tex::Real(t) => t.clone(),
            Tex::Null(_) => panic!("a headless texture has no graphics-card texture"),
        }
    }
}

pub(crate) struct BmFont {
    pub line_height: f32,
    pub base: f32,
    face: Face,
}

enum Face {
    Real(bm::BmFont),
    Null { data: bm::FontData, sets: usize },
}

impl BmFont {
    pub(crate) fn from_bytes(fnt_text: &str, atlas_png: &[u8]) -> Result<Self, bm::FontError> {
        Ok(Self::from_data(
            bm::FontData::parse(fnt_text)?,
            Texture2D::from_file_with_format(atlas_png, Some(ImageFormat::Png)),
        ))
    }

    pub(crate) fn from_data(data: bm::FontData, texture: Texture2D) -> Self {
        match &texture.0 {
            Tex::Real(_) => {
                let font = bm::BmFont::from_data(data, texture.real());
                Self {
                    line_height: font.line_height,
                    base: font.base,
                    face: Face::Real(font),
                }
            }
            Tex::Null(image) => {
                let ratio = if data.scale_w > 0 {
                    (image.width() as f32 / data.scale_w as f32).max(1.0)
                } else {
                    1.0
                };
                let sets = if data.scale_h > 0 {
                    (image.height() as f32 / (data.scale_h as f32 * ratio))
                        .round()
                        .max(1.0) as usize
                } else {
                    1
                };
                Self {
                    line_height: data.line_height,
                    base: data.base,
                    face: Face::Null { data, sets },
                }
            }
        }
    }

    pub(crate) fn colour_sets(&self) -> usize {
        match &self.face {
            Face::Real(f) => f.colour_sets(),
            Face::Null { sets, .. } => *sets,
        }
    }

    pub(crate) fn measure_text(&self, text: &str, scale: f32) -> bm::TextSize {
        match &self.face {
            Face::Real(f) => f.measure_text(text, scale),
            Face::Null { data, .. } => {
                if scale <= 0.0 || text.is_empty() {
                    return bm::TextSize {
                        width: 0.0,
                        height: 0.0,
                    };
                }
                let layout = data.layout(text);
                bm::TextSize {
                    width: layout.width() * scale,
                    height: self.line_height * layout.line_widths.len() as f32 * scale,
                }
            }
        }
    }

    pub(crate) fn draw_text_ex(
        &self,
        text: &str,
        x: f32,
        baseline_y: f32,
        params: &bm::TextParams,
    ) {
        match &self.face {
            Face::Real(f) => f.draw_text_ex(text, x, baseline_y, params),
            Face::Null { .. } => {
                let width = self.measure_text(text, params.scale).width;
                let left = match params.align {
                    bm::Align::Left => x,
                    bm::Align::Center => x - width / 2.0,
                    bm::Align::Right => x - width,
                };
                record(Draw::Text {
                    text: text.to_string(),
                    at: (x, baseline_y),
                    span: (left, left + width),
                });
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod headless {
    use super::*;

    pub(crate) fn on() {
        HEADLESS.with(|h| {
            *h.borrow_mut() = Some(State {
                draws: Vec::new(),
                time: 0.0,
                screen: TEST_WINDOW,
            });
        });
    }

    pub(crate) fn take_draws() -> Vec<Draw> {
        with(Vec::new, |s| std::mem::take(&mut s.draws))
    }

    pub(crate) fn set_time(seconds: f64) {
        with(|| (), |s| s.time = seconds);
    }

    pub(crate) fn set_screen(width: f32, height: f32) {
        with(|| (), |s| s.screen = (width, height));
    }
}
