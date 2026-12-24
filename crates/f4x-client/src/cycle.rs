//! The original's palette cycling (`Cycle_Palette_Color` in `Fonts.c`): one palette entry, index
//! 198, slides back and forth between two colours, so everything drawn in it pulses at once.

use macroquad::prelude::*;

const CALLS_PER_SECOND: f64 = 20.0;

#[derive(Debug, Clone, Copy)]
pub struct Cycle {
    min: [i32; 3],
    max: [i32; 3],
    step: i32,
}

pub const MAIN: Cycle = Cycle {
    min: [40, 0, 0],
    max: [63, 0, 0],
    step: 3,
};

pub const SMALL_BOOK: Cycle = Cycle {
    min: [41, 33, 29],
    max: [48, 43, 43],
    step: 3,
};

pub const BIG_BOOK: Cycle = Cycle {
    min: [29, 41, 63],
    max: [44, 56, 63],
    step: 2,
};

pub fn for_file(lbx: &str) -> Option<Cycle> {
    match lbx {
        "mainscrn" => Some(MAIN),
        _ => None,
    }
}

impl Cycle {
    pub fn colour(self, time: f64) -> Color {
        let span = |c: usize| (self.max[c] - self.min[c]).abs();
        let primary = (0..3).max_by_key(|&c| span(c)).unwrap_or(0);
        let length = f64::from(span(primary).max(1));
        let travelled = (time * CALLS_PER_SECOND * f64::from(self.step)).rem_euclid(2.0 * length);
        let along = if travelled < length {
            travelled
        } else {
            2.0 * length - travelled
        } / length;
        let channel = |c: usize| {
            let v = f64::from(self.min[c]) + f64::from(self.max[c] - self.min[c]) * along;
            (v / 63.0) as f32
        };
        Color::new(channel(0), channel(1), channel(2), 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_colour_moves_between_the_two_ends_and_back() {
        let start = MAIN.colour(0.0);
        assert!((start.r - 40.0 / 63.0).abs() < 1e-6 && start.g == 0.0);
        let top = MAIN.colour(23.0 / 60.0);
        assert!((top.r - 1.0).abs() < 1e-6);
        let back = MAIN.colour(46.0 / 60.0);
        assert!((back.r - start.r).abs() < 1e-6);
        assert!(MAIN.colour(0.2).r >= start.r);
    }
}
