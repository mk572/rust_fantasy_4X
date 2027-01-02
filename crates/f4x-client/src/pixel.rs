//! Slanted shapes made of whole pixels of the 320 x 200 screen, in steps like the original's pictures: the library's
//! own lines and triangles are smooth at any size.

use crate::gfx::{draw_rectangle, draw_texture_ex, Texture2D};
use macroquad::prelude::*;

/// A place on the real screen and how many of its pixels one of the game has.
pub(crate) type At = (f32, f32, f32);

/// The pixels of a line from one pixel to another, both of them included.
pub(crate) fn points(from: (i32, i32), to: (i32, i32)) -> impl Iterator<Item = (i32, i32)> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let steps = dx.abs().max(dy.abs());
    (0..=steps).map(move |n| {
        let part = |d: i32| (d as f32 * n as f32 / steps.max(1) as f32).round() as i32;
        (from.0 + part(dx), from.1 + part(dy))
    })
}

/// The same line as bars: left, top, width and height.
fn bars(from: (i32, i32), to: (i32, i32)) -> Vec<(i32, i32, i32, i32)> {
    let (from, to) = (from.min(to), from.max(to));
    let flat = to.0 - from.0 >= (to.1 - from.1).abs();
    let mut out: Vec<(i32, i32, i32, i32)> = Vec::new();
    for (x, y) in points(from, to) {
        match out.last_mut() {
            Some(bar) if flat && bar.1 == y => bar.2 += 1,
            Some(bar) if !flat && bar.0 == x => {
                bar.1 = bar.1.min(y);
                bar.3 += 1;
            }
            _ => out.push((x, y, 1, 1)),
        }
    }
    out
}

/// A line between two pixels, so many pixels wide.
pub(crate) fn line((ox, oy, k): At, from: (f32, f32), to: (f32, f32), wide: f32, ink: Color) {
    let whole = |p: (f32, f32)| (p.0.round() as i32, p.1.round() as i32);
    for (x, y, w, h) in bars(whole(from), whole(to)) {
        let (w, h) = (w as f32 + wide - 1.0, h as f32);
        draw_rectangle(ox + x as f32 * k, oy + y as f32 * k, w * k, h * k, ink);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    Up,
    Down,
    Left,
    Right,
}

/// An arrow head that fills `r`, a place on the real screen.
pub(crate) fn arrow(r: Rect, k: f32, way: Way, ink: Color) {
    let upright = matches!(way, Way::Up | Way::Down);
    let (long, base) = if upright { (r.h, r.w) } else { (r.w, r.h) };
    let rows = (long / k).round().max(1.0) as i32;
    for (row, width) in arrow_rows(rows, (base / k).round() as i32).enumerate() {
        let from_tip = row as f32 * k;
        let across = (base - width as f32 * k) / 2.0;
        let (w, last) = (width as f32 * k, long - k - from_tip);
        match way {
            Way::Up => draw_rectangle(r.x + across, r.y + from_tip, w, k, ink),
            Way::Down => draw_rectangle(r.x + across, r.y + last, w, k, ink),
            Way::Left => draw_rectangle(r.x + from_tip, r.y + across, k, w, ink),
            Way::Right => draw_rectangle(r.x + last, r.y + across, k, w, ink),
        }
    }
}

/// How wide each row of an arrow head is, from its tip: odd or even as its base is, so that it stays in the middle.
fn arrow_rows(rows: i32, base: i32) -> impl Iterator<Item = i32> {
    (1..=rows)
        .map(move |row| {
            let width = (base * row + rows - 1) / rows;
            width - (base - width) % 2
        })
        .map(|width| width.max(1))
}

const CELL: (u16, u16) = (32, 16);

/// The columns of a row of the battlefield's square: those inside, which fill the field with no gap and no overlap,
/// and the two pairs of its edge, which it shares with the squares beside it.
fn cell_row(row: u16) -> (std::ops::Range<u16>, [std::ops::Range<u16>; 2]) {
    let (w, h) = CELL;
    let middle = w / 2;
    let n = row.min(h - 1 - row);
    let inside = middle - (2 * n + 1)..middle + (2 * n + 1);
    let edge = [
        middle - (2 * n + 2)..middle - 2 * n,
        middle + 2 * n..middle + 2 * n + 2,
    ];
    (inside, edge)
}

fn cell_picture(fill: bool) -> Texture2D {
    let (w, h) = CELL;
    let mut image = Image::gen_image_color(w, h, BLANK);
    for y in 0..h {
        let (inside, edge) = cell_row(y);
        for x in 0..w {
            let on = if fill {
                inside.contains(&x)
            } else {
                edge.iter().any(|e| e.contains(&x))
            };
            if on {
                image.set_pixel(x.into(), y.into(), WHITE);
            }
        }
    }
    let picture = Texture2D::from_image(&image);
    picture.set_filter(FilterMode::Nearest);
    picture
}

/// A square of the battlefield, filled or its edge alone.
pub(crate) fn cell((x, y, k): At, ink: Color, fill: bool) {
    thread_local! {
        static PICTURES: [Texture2D; 2] = [cell_picture(false), cell_picture(true)];
    }
    let params = DrawTextureParams {
        dest_size: Some(vec2(f32::from(CELL.0) * k, f32::from(CELL.1) * k)),
        ..Default::default()
    };
    PICTURES.with(|p| draw_texture_ex(&p[usize::from(fill)], x, y, ink, params));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn a_line_has_no_gap_and_its_bars_cover_each_pixel_once() {
        for to in [
            (9, 0),
            (0, 9),
            (9, 4),
            (4, 9),
            (-9, 4),
            (-4, -9),
            (7, -7),
            (0, 0),
        ] {
            let all: Vec<_> = points((0, 0), to).collect();
            assert_eq!((all[0], all[all.len() - 1]), ((0, 0), to));
            for pair in all.windows(2) {
                let (dx, dy) = (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1);
                assert_eq!(dx.abs().max(dy.abs()), 1, "{to:?}: {pair:?}");
            }
            let covered: Vec<(i32, i32)> = (bars((0, 0), to).into_iter())
                .flat_map(|(x, y, w, h)| {
                    (x..x + w).flat_map(move |x| (y..y + h).map(move |y| (x, y)))
                })
                .collect();
            let once: BTreeSet<_> = covered.iter().copied().collect();
            assert_eq!(once.len(), covered.len(), "{to:?}: a pixel twice");
            assert_eq!(once.len(), all.len(), "{to:?}");
            assert!(once.contains(&(0, 0)) && once.contains(&to), "{to:?}");
        }
    }

    #[test]
    fn the_squares_of_a_field_fill_it_without_a_gap_or_an_overlap() {
        let (w, h) = (i32::from(CELL.0), i32::from(CELL.1));
        let mut seen = std::collections::BTreeMap::new();
        for a in -4..=4 {
            for b in -4..=4 {
                let (left, top) = ((a - b) * w / 2, (a + b) * h / 2);
                for y in 0..CELL.1 {
                    for x in cell_row(y).0 {
                        *seen
                            .entry((left + i32::from(x), top + i32::from(y)))
                            .or_insert(0) += 1;
                    }
                }
            }
        }
        for x in 0..w {
            for y in 0..h {
                assert_eq!(seen.get(&(x, y)), Some(&1), "{x}, {y}");
            }
        }
    }

    #[test]
    fn an_arrow_head_widens_from_its_tip_to_its_base_and_stays_in_the_middle() {
        for (rows, base) in [(4, 6), (6, 8), (9, 16), (5, 7)] {
            let all: Vec<i32> = arrow_rows(rows, base).collect();
            assert_eq!(all.last(), Some(&base));
            assert!(all.is_sorted(), "{all:?}");
            assert!(all.iter().all(|w| (base - w) % 2 == 0 && *w > 0), "{all:?}");
        }
    }
}
