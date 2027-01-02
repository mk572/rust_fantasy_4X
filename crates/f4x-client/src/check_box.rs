//! The check box of the brown stone screens: the original's Settings tile (`load` 13 to 18) in brown, made of whole
//! pixels of the 320 x 200 screen.

use crate::font::rgb;
use crate::frame::Layout;
use crate::gfx::draw_rectangle;
use macroquad::prelude::Color;

pub(crate) const SIZE: f32 = 8.0;

const FACE: Color = rgb(150, 117, 85);
const LIGHT: Color = rgb(196, 160, 120);
const DARK: Color = rgb(82, 57, 41);
const GRAIN: Color = rgb(136, 104, 74);
const TICK: Color = rgb(40, 22, 14);
/// How much of a box shows that cannot be ticked.
const LOCKED: f32 = 0.4;

const GRAINS: [(f32, f32, f32); 7] = [
    (2.0, 1.0, 1.0),
    (5.0, 1.0, 1.0),
    (1.0, 3.0, 2.0),
    (4.0, 3.0, 1.0),
    (3.0, 5.0, 1.0),
    (5.0, 5.0, 2.0),
    (2.0, 6.0, 1.0),
];
/// The rows of the tick: left, top and width.
const TICKS: [(f32, f32, f32); 6] = [
    (6.0, 1.0, 1.0),
    (5.0, 2.0, 2.0),
    (1.0, 3.0, 1.0),
    (4.0, 3.0, 2.0),
    (1.0, 4.0, 4.0),
    (2.0, 5.0, 2.0),
];

pub(crate) fn draw(lay: &Layout, (x, y): (f32, f32), on: bool, open: bool) {
    let part = |(left, top, w, h): (f32, f32, f32, f32), ink: Color| {
        let r = lay.rect((x + left, y + top, w, h));
        let ink = Color {
            a: if open { 1.0 } else { LOCKED },
            ..ink
        };
        draw_rectangle(r.x, r.y, r.w, r.h, ink);
    };
    let edge = SIZE - 1.0;
    part((0.0, 0.0, SIZE, SIZE), FACE);
    for (left, top, w) in GRAINS {
        part((left, top, w, 1.0), GRAIN);
    }
    part((0.0, 0.0, SIZE, 1.0), LIGHT);
    part((0.0, 1.0, 1.0, edge), LIGHT);
    part((edge, 1.0, 1.0, edge), DARK);
    part((1.0, edge, edge, 1.0), DARK);
    if on {
        for (left, top, w) in TICKS {
            part((left, top, w, 1.0), TICK);
        }
    }
}
