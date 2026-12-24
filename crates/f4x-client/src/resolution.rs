//! The size of the picture the game is laid out in, and the scale of the art drawn into it.

use std::sync::atomic::{AtomicU8, Ordering};

use crate::gfx::Texture2D;
use macroquad::prelude::*;

pub const DESIGN_W: f32 = 320.0;
pub const DESIGN_H: f32 = 200.0;
pub const SCREEN: (f32, f32, f32, f32) = (0.0, 0.0, DESIGN_W, DESIGN_H);

pub const ART_SCALES: &[u8] = &[1, 2, 4];

static ART_SCALE: AtomicU8 = AtomicU8::new(1);

pub fn art_scale() -> u8 {
    ART_SCALE.load(Ordering::Relaxed)
}

pub fn set_art_scale(scale: u8) -> u8 {
    let scale = if ART_SCALES.contains(&scale) {
        scale
    } else {
        1
    };
    ART_SCALE.store(scale, Ordering::Relaxed);
    scale
}

pub fn logical_size(tex: &Texture2D) -> Vec2 {
    tex.size() / f32::from(art_scale())
}

pub fn logical_w(tex: &Texture2D) -> f32 {
    logical_size(tex).x
}

pub fn logical_h(tex: &Texture2D) -> f32 {
    logical_size(tex).y
}

pub fn pixel_rect(rect: Rect) -> Rect {
    let k = f32::from(art_scale());
    Rect::new(rect.x * k, rect.y * k, rect.w * k, rect.h * k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_known_scales_are_taken() {
        assert_eq!(set_art_scale(2), 2);
        assert_eq!(art_scale(), 2);
        assert_eq!(set_art_scale(3), 1);
        assert_eq!(set_art_scale(4), 4);
        assert_eq!(set_art_scale(0), 1);
        assert_eq!(art_scale(), 1);
    }

    #[test]
    fn a_part_of_a_picture_is_given_in_texture_pixels() {
        set_art_scale(2);
        assert_eq!(
            pixel_rect(Rect::new(1.0, 2.0, 3.0, 4.0)),
            Rect::new(2.0, 4.0, 6.0, 8.0)
        );
        set_art_scale(1);
    }
}
