//! Decoder for the picture/animation entries inside `.lbx` files.

pub struct Frame {
    pub pixels: Vec<u8>,
}

pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub frames: Vec<Frame>,
    pub palette: Option<(usize, Vec<u8>)>,
}

fn u16_at(d: &[u8], i: usize) -> Option<usize> {
    d.get(i..i + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
}

fn u32_at(d: &[u8], i: usize) -> Option<usize> {
    d.get(i..i + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

fn draw_frame(data: &[u8], width: usize, height: usize, buf: &mut [u8]) -> Option<()> {
    let mut p = 0;
    for x in 0..width {
        let op = *data.get(p)?;
        p += 1;
        if op == 0xFF {
            continue;
        }
        let mut packet = *data.get(p)? as i32;
        p += 1;
        let rle = match op {
            0x80 => true,
            0x00 => false,
            _ => return None,
        };
        let mut y = 0usize;
        loop {
            let seq = *data.get(p)? as usize;
            let skip = *data.get(p + 1)? as usize;
            p += 2;
            y += skip;
            packet -= seq as i32 + 2;
            let mut left = seq as i32;
            while left > 0 {
                let b = *data.get(p)?;
                p += 1;
                left -= 1;
                if rle && b >= 224 {
                    let n = (b - 224) as usize + 1;
                    let v = *data.get(p)?;
                    p += 1;
                    left -= 1;
                    for _ in 0..n {
                        if y >= height {
                            return None;
                        }
                        buf[y * width + x] = v;
                        y += 1;
                    }
                } else {
                    if y >= height {
                        return None;
                    }
                    buf[y * width + x] = b;
                    y += 1;
                }
            }
            if packet < 1 {
                break;
            }
        }
    }
    Some(())
}

pub fn decode(entry: &[u8]) -> Option<Picture> {
    let width = u16_at(entry, 0)?;
    let height = u16_at(entry, 2)?;
    let count = u16_at(entry, 6)?;
    let pal_off = u16_at(entry, 14)?;
    if !(1..=640).contains(&width) || !(1..=480).contains(&height) || !(1..=256).contains(&count) {
        return None;
    }
    let frame_type = *entry.get(16)?;
    let table = 18;
    let offs: Vec<usize> = (0..count)
        .map(|i| u32_at(entry, table + 4 * i))
        .collect::<Option<_>>()?;
    if offs.iter().any(|&o| o + 1 >= entry.len()) || offs.windows(2).any(|w| w[0] >= w[1]) {
        return None;
    }
    let palette = if pal_off != 0 {
        let data_off = u16_at(entry, pal_off)?;
        let start = u16_at(entry, pal_off + 2)?;
        let n = u16_at(entry, pal_off + 4)?;
        if start + n > 256 {
            return None;
        }
        Some((start, entry.get(data_off..data_off + 3 * n)?.to_vec()))
    } else {
        None
    };
    let mut frames = Vec::with_capacity(count);
    let mut buf = vec![0u8; width * height];
    for &o in &offs {
        if frame_type != 0 {
            buf.iter_mut().for_each(|b| *b = 0);
        }
        draw_frame(&entry[o + 1..], width, height, &mut buf)?;
        frames.push(Frame {
            pixels: buf.clone(),
        });
    }
    Some(Picture {
        width,
        height,
        frames,
        palette,
    })
}

pub fn vga_to_rgb8(v: u8) -> u8 {
    let v = v & 0x3F;
    (v << 2) | (v >> 4)
}

pub fn to_rgba(pixels: &[u8], palette: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len() * 4);
    for &i in pixels {
        if i == 0 {
            out.extend([0, 0, 0, 0]);
        } else {
            let c = i as usize * 3;
            out.extend([
                vga_to_rgb8(palette[c]),
                vga_to_rgb8(palette[c + 1]),
                vga_to_rgb8(palette[c + 2]),
                255,
            ]);
        }
    }
    out
}

pub const GLASS_FIRST: u8 = 232;

pub fn to_rgba_glass(pixels: &[u8], palette: &[u8], glass: &[[u8; 4]]) -> Vec<u8> {
    let mut out = to_rgba(pixels, palette);
    for (k, &i) in pixels.iter().enumerate().filter(|(_, &i)| i >= GLASS_FIRST) {
        let Some(&[r, g, b, percent]) = glass.get(usize::from(i - GLASS_FIRST)) else {
            continue;
        };
        out[k * 4..k * 4 + 4].copy_from_slice(&[
            vga_to_rgb8(r),
            vga_to_rgb8(g),
            vga_to_rgb8(b),
            (u32::from(percent.min(100)) * 255 / 100) as u8,
        ]);
    }
    out
}

pub fn stone_glass_colour(index: u8) -> [u8; 3] {
    match index {
        233 => [10, 8, 17],
        234 | 251 => [15, 12, 31],
        235 | 249 => [23, 19, 42],
        236 | 247 => [32, 27, 55],
        248 => [28, 23, 51],
        250 => [19, 16, 35],
        252 => [30, 26, 40],
        253 => [8, 6, 14],
        241 | 246 => [35, 36, 64],
        242 | 245 => [39, 40, 71],
        244 => [47, 48, 79],
        _ => [36, 30, 64],
    }
}

pub fn to_rgba_stone(pixels: &[u8], palette: &[u8]) -> Vec<u8> {
    let mut out = to_rgba(pixels, palette);
    for (k, &i) in pixels.iter().enumerate().filter(|(_, &i)| i >= GLASS_FIRST) {
        let [r, g, b] = stone_glass_colour(i);
        out[k * 4..k * 4 + 4].copy_from_slice(&[r, g, b, 255]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> Vec<u8> {
        let mut e = vec![0u8; 18 + 4];
        e[0..2].copy_from_slice(&2u16.to_le_bytes());
        e[2..4].copy_from_slice(&2u16.to_le_bytes());
        e[6..8].copy_from_slice(&1u16.to_le_bytes());
        e[16] = 1; // full-store frames
        let frame_at = (18 + 4) as u32;
        e[18..22].copy_from_slice(&frame_at.to_le_bytes());
        e.push(1); // frame lead byte
        e.extend([0x00, 4, 2, 0, 1, 2]);
        e.extend([0x00, 3, 1, 1, 3]);
        e
    }

    #[test]
    fn glass_pixels_are_translucent_colours() {
        let rgba = to_rgba_glass(&[0, 232, 233], &[0; 768], &[[0, 0, 0, 50], [63, 0, 0, 100]]);
        assert_eq!(&rgba[4..8], &[0, 0, 0, 127]);
        assert_eq!(&rgba[8..12], &[255, 0, 0, 255]);
    }

    #[test]
    fn decodes_copy_packets() {
        let pic = decode(&tiny()).expect("valid picture");
        assert_eq!((pic.width, pic.height, pic.frames.len()), (2, 2, 1));
        assert_eq!(pic.frames[0].pixels, vec![1, 0, 2, 3]);
        assert!(pic.palette.is_none());
    }

    #[test]
    fn decodes_run_length_packets() {
        let mut e = tiny();
        let at = 22 + 1;
        e.truncate(at);
        e.extend([0x80, 4, 2, 0, 225, 9]);
        e.extend([0xFF]);
        let pic = decode(&e).expect("valid picture");
        assert_eq!(pic.frames[0].pixels, vec![9, 0, 9, 0]);
    }

    #[test]
    fn rejects_non_pictures() {
        assert!(decode(b"Some text entry, not a picture at all.").is_none());
        assert!(decode(&[0; 64]).is_none());
        let mut bad = tiny();
        bad.truncate(bad.len() - 3);
        assert!(decode(&bad).is_none());
    }

    #[test]
    fn colour_conversion() {
        assert_eq!(vga_to_rgb8(0), 0);
        assert_eq!(vga_to_rgb8(63), 255);
        let rgba = to_rgba(&[0, 1], &[0, 0, 0, 63, 0, 32]);
        assert_eq!(&rgba[..4], &[0, 0, 0, 0]);
        assert_eq!(&rgba[4..], &[255, 0, 130, 255]);
    }

    #[test]
    fn the_selection_boxs_glass_is_opaque_indigo() {
        let pal = vec![0u8; 768];
        let rgba = to_rgba_stone(&[0, 250, 235], &pal);
        assert_eq!(&rgba[..4], &[0, 0, 0, 0], "index 0 stays transparent");
        assert_eq!(&rgba[4..8], &[19, 16, 35, 255]);
        assert_eq!(&rgba[8..12], &[23, 19, 42, 255]);
    }
}
