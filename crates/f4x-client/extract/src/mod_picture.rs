//! A picture of the mods' own files (`mod_art.rs`), and what is done to it on the way.

use std::fs;
use std::path::Path;

use crate::pack_build::{decode_png, encode_png};

/// The player colour's greens in the Windows programs' pictures, in the order of a banner's five shades.
const SHADES: [[u8; 3]; 5] = [
    [172, 252, 168],
    [116, 228, 112],
    [0, 188, 0],
    [0, 164, 0],
    [0, 124, 0],
];

pub(crate) type Pixel = [u8; 4];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Pixel>,
}

impl Picture {
    pub fn new(width: usize, height: usize) -> Picture {
        Picture {
            width,
            height,
            pixels: vec![[0; 4]; width * height],
        }
    }

    pub fn read(file: &Path) -> Result<Picture, String> {
        let problem = |e: String| format!("{}: {e}", file.display());
        let bytes = fs::read(file).map_err(|e| problem(e.to_string()))?;
        let (width, height, rgba) = decode_png(&bytes).map_err(problem)?;
        Ok(Picture {
            width,
            height,
            pixels: rgba.as_chunks::<4>().0.to_vec(),
        })
    }

    pub fn write(&self, file: &Path) -> Result<(), String> {
        let bytes = encode_png(self.width, self.height, self.pixels.as_flattened(), None)?;
        fs::write(file, bytes).map_err(|e| format!("{}: {e}", file.display()))
    }

    pub fn at(&self, x: usize, y: usize) -> Pixel {
        if x >= self.width {
            return [0; 4];
        }
        self.pixels
            .get(y * self.width + x)
            .copied()
            .unwrap_or_default()
    }

    fn put(&mut self, x: usize, y: usize, pixel: Pixel) {
        if let Some(p) = self.pixels.get_mut(y * self.width + x) {
            *p = pixel;
        }
    }

    /// Takes away what lies outside the oval that touches the edges: black corners would hide the mirror's frame.
    pub fn cut_to_oval(&mut self) {
        let (w, h) = (self.width as f32 / 2.0, self.height as f32 / 2.0);
        for (i, pixel) in self.pixels.iter_mut().enumerate() {
            let x = ((i % self.width) as f32 + 0.5 - w) / w;
            let y = ((i / self.width) as f32 + 0.5 - h) / h;
            if x * x + y * y > 1.0 {
                *pixel = [0; 4];
            }
        }
    }

    /// Takes away a background that is not clear: what touches the edges in the colour of the corner.
    pub fn cut_out(&mut self) {
        let corner = self.at(0, 0);
        if corner[3] == 0 {
            return;
        }
        let (w, h) = (self.width, self.height);
        let mut open: Vec<usize> = (0..w * h)
            .filter(|i| i % w == 0 || i % w == w - 1 || i / w == 0 || i / w == h - 1)
            .collect();
        while let Some(i) = open.pop() {
            match self.pixels.get_mut(i) {
                Some(pixel) if *pixel == corner => *pixel = [0; 4],
                _ => continue,
            }
            let (x, y) = (i % w, i / w);
            open.extend((x > 0).then(|| i - 1));
            open.extend((x + 1 < w).then_some(i + 1));
            open.extend((y > 0).then(|| i - w));
            open.extend((y + 1 < h).then_some(i + w));
        }
    }

    /// The mask that says which pixels take the player's colour, and in which shade (from 1).
    pub fn banner(&self) -> Picture {
        let shade = |p: &Pixel| {
            let n = SHADES.iter().position(|s| p[..3] == *s && p[3] == 255)?;
            Some([n as u8 + 1, 0, 0, 255])
        };
        Picture {
            pixels: self
                .pixels
                .iter()
                .map(|p| shade(p).unwrap_or_default())
                .collect(),
            ..*self
        }
    }

    pub fn crop(&self, left: usize, top: usize, width: usize, height: usize) -> Picture {
        let mut out = Picture::new(width, height);
        for y in 0..height {
            for x in 0..width {
                out.put(x, y, self.at(left + x, top + y));
            }
        }
        out
    }

    /// Only the pixels that differ from `other`.
    pub fn without(&self, other: &Picture) -> Picture {
        let mut out = self.clone();
        for (p, o) in out.pixels.iter_mut().zip(&other.pixels) {
            if p == o {
                *p = [0; 4];
            }
        }
        out
    }

    /// The smallest box (left, top, width, height) around the pixels that `counts` picks.
    pub fn bounds(
        &self,
        counts: impl Fn(usize, Pixel) -> bool,
    ) -> Option<(usize, usize, usize, usize)> {
        let mut found: Option<(usize, usize, usize, usize)> = None;
        for (i, &p) in self.pixels.iter().enumerate() {
            if counts(i, p) {
                let (x, y) = (i % self.width, i / self.width);
                let (l, t, r, b) = found.unwrap_or((x, y, x, y));
                found = Some((l.min(x), t.min(y), r.max(x), b.max(y)));
            }
        }
        found.map(|(l, t, r, b)| (l, t, r + 1 - l, b + 1 - t))
    }

    /// Resized without new colours.
    pub fn stretched(&self, width: usize, height: usize) -> Picture {
        let mut out = Picture::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let from = |n: usize, had: usize, has: usize| (2 * n + 1) * had / (2 * has);
                let pixel = self.at(from(x, self.width, width), from(y, self.height, height));
                out.put(x, y, pixel);
            }
        }
        out
    }

    /// Made smaller: every pixel is the mean of those it stands for.
    pub fn shrunk(&self, width: usize, height: usize) -> Picture {
        let mut out = Picture::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let span = |n: usize, had: usize, has: usize| {
                    let first = n * had / has;
                    first..((n + 1) * had).div_ceil(has).max(first + 1)
                };
                let (mut sum, mut weight, mut count) = ([0u32; 3], 0, 0);
                for v in span(y, self.height, height) {
                    for u in span(x, self.width, width) {
                        let [r, g, b, a] = self.at(u, v).map(u32::from);
                        for (s, c) in sum.iter_mut().zip([r, g, b]) {
                            *s += c * a;
                        }
                        weight += a;
                        count += 1;
                    }
                }
                let [r, g, b] = sum.map(|s| (s / weight.max(1)) as u8);
                out.put(x, y, [r, g, b, (weight / count) as u8]);
            }
        }
        out
    }

    pub fn darkened(&self, percent: u32) -> Picture {
        let mut out = self.clone();
        for pixel in &mut out.pixels {
            for c in &mut pixel[..3] {
                *c = (u32::from(*c) * percent / 100) as u8;
            }
        }
        out
    }

    /// Lays `other` over this picture, which has no clear pixels.
    pub fn lay_over(&mut self, other: &Picture, left: usize, top: usize) {
        for y in 0..other.height {
            for x in 0..other.width {
                let over = other.at(x, y);
                let (under, a) = (self.at(left + x, top + y), u32::from(over[3]));
                let mut mixed = under;
                for (m, o) in mixed.iter_mut().zip(over).take(3) {
                    *m = ((u32::from(o) * a + u32::from(*m) * (255 - a)) / 255) as u8;
                }
                if left + x < self.width {
                    self.put(left + x, top + y, mixed);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Pixel = [200, 0, 0, 255];
    const BLUE: Pixel = [0, 0, 100, 255];

    fn two() -> Picture {
        Picture {
            width: 2,
            height: 1,
            pixels: vec![RED, BLUE],
        }
    }

    #[test]
    fn a_picture_is_resized_cut_and_laid_over_another() {
        let big = two().stretched(4, 2);
        assert_eq!(big.pixels[..4], [RED, RED, BLUE, BLUE]);
        assert_eq!(big.shrunk(2, 1), two());
        assert_eq!(two().shrunk(1, 1).pixels, [[100, 0, 50, 255]]);
        assert_eq!(big.crop(1, 0, 2, 1), two());
        let mut wall = Picture {
            pixels: vec![BLUE; 8],
            ..big
        };
        let mut half = two();
        half.pixels[1] = [0; 4];
        wall.lay_over(&half, 2, 1);
        assert_eq!(wall.at(2, 1), RED);
        assert_eq!(wall.at(3, 1), BLUE);
        assert_eq!(wall.bounds(|_, p| p == RED), Some((2, 1, 1, 1)));
        assert_eq!(two().darkened(50).pixels[0], [100, 0, 0, 255]);
        assert_eq!(two().without(&half).pixels, [[0; 4], BLUE]);
    }

    #[test]
    fn the_banner_mask_numbers_the_five_greens() {
        let mut row = Picture::new(SHADES.len() + 1, 1);
        for (pixel, [r, g, b]) in row.pixels.iter_mut().zip(SHADES) {
            *pixel = [r, g, b, 255];
        }
        let shades: Vec<u8> = row.banner().pixels.iter().map(|p| p[0]).collect();
        assert_eq!(shades, [1, 2, 3, 4, 5, 0]);
    }
}
