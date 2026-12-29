//! The pictures of a wizard that a mod draws (`wizard` in `tables/mod_art.tsv`). The mod has no picture for some of the
//! scenes; those are composed of its face and figure in the shape of an original wizard's.

use std::path::Path;

use crate::mod_picture::{Picture, Pixel};

/// The wizard whose pictures give the shape: the mod's stands in its place.
const SHAPE_OF: &str = "horus";
/// How bright the wizard is in the Spell of Mastery parade, in percent of the lit figure.
const PARADE_SHADE: u32 = 60;
/// Our scenes of a wizard's fall have five frames; the mod turns its one picture.
const FALL_FRAMES: usize = 5;

/// Our name of a picture, and what stands before and after the wizard's number in the mod's.
const SINGLE: [(&str, &str); 5] = [
    ("portrait", "Wizard"),
    ("face", "wizsp"),
    ("lab", "wizlabwiz"),
    ("summon", "SummonWizard"),
    ("stand", "bawi"),
];
/// The same of moving pictures, with the number of frames.
const MOVING: [(&str, &str, &str, usize); 4] = [
    ("mirror", "Moodwiz", "_", 3),
    ("talk", "Diptalk", "x_", 25),
    ("win", "WinWiz", "x_", 25),
    ("appear", "Dipfade", "_", 5),
];

type Kind = (&'static str, Vec<Picture>);

/// The frames `<kind>_NN.png` of an original wizard.
fn frames(folder: &Path, kind: &str) -> Result<Vec<Picture>, String> {
    let mut found = Vec::new();
    loop {
        let file = folder.join(format!("{kind}_{:02}.png", found.len()));
        if !file.is_file() {
            break;
        }
        found.push(Picture::read(&file)?);
    }
    if found.is_empty() {
        return Err(format!("no pictures {kind} in {}", folder.display()));
    }
    Ok(found)
}

/// For each pixel what most of the pictures (of one size) have there, and how many: what the wizards stand before.
fn common(pictures: &[&Picture]) -> Vec<(Pixel, usize)> {
    let size = pictures.first().map_or(0, |p| p.pixels.len());
    (0..size)
        .map(|i| {
            let here: Vec<Pixel> = pictures
                .iter()
                .filter_map(|p| p.pixels.get(i))
                .copied()
                .collect();
            let count = |p: &Pixel| here.iter().filter(|q| *q == p).count();
            let mut best = ([0; 4], 0);
            for p in &here {
                let n = count(p);
                if n > best.1 {
                    best = (*p, n);
                }
            }
            best
        })
        .collect()
}

/// `shape` with `face` in the place of what differs from wizard to wizard.
fn with_face(all: &[&Picture], shape: &Picture, face: &Picture) -> Picture {
    let usual = common(all);
    let own = |i: usize, p: Pixel| {
        usual
            .get(i)
            .is_some_and(|&(value, count)| p[3] > 0 && (p != value || count * 2 <= all.len()))
    };
    let Some((left, top, width, height)) = shape.bounds(own) else {
        return shape.clone();
    };
    let scaled = face.stretched(width, height);
    let mut out = shape.clone();
    for (i, pixel) in out.pixels.iter_mut().enumerate() {
        if own(i, *pixel) {
            let [r, g, b, _] = scaled.at(i % shape.width - left, i / shape.width - top);
            *pixel = [r, g, b, 255];
        }
    }
    out
}

/// Where `part` was cut from `whole`.
fn find_in(part: &Picture, whole: &Picture) -> (usize, usize) {
    let mut best = ((0, 0), 0);
    for top in 0..=whole.height.saturating_sub(part.height) {
        for left in 0..=whole.width.saturating_sub(part.width) {
            let same = (0..part.pixels.len())
                .filter(|i| {
                    let (x, y) = (i % part.width, i / part.width);
                    let pixel = part.at(x, y);
                    pixel[3] > 0 && whole.at(left + x, top + y) == pixel
                })
                .count();
            if same > best.1 {
                best = ((left, top), same);
            }
        }
    }
    best.0
}

/// The wizard pulled apart in the lab: the figure, ever taller, before the wall every wizard stands before.
fn pulled_apart(all: &[&Picture], frame: &Picture, body: &Picture) -> Picture {
    let mut wall = Picture::new(frame.width, frame.height);
    for (pixel, (usual, _)) in wall.pixels.iter_mut().zip(common(all)) {
        *pixel = usual;
    }
    let moved = frame.bounds(|i, p| wall.pixels.get(i) != Some(&p));
    if let Some((left, top, width, height)) = moved {
        let stretched = body.stretched(body.width.min(width), height);
        let at = (2 * left + width - stretched.width) / 2;
        wall.lay_over(&stretched, at, top);
    }
    wall
}

/// All pictures of the wizard `number`. `find` gives a file of the mod by its name, `originals` is the extracted `art/wizards`.
pub(crate) fn pictures(
    number: u16,
    find: &dyn Fn(&str) -> Result<Picture, String>,
    originals: &Path,
) -> Result<Vec<Kind>, String> {
    let mut made: Vec<Kind> = Vec::new();
    for (kind, name) in SINGLE {
        made.push((kind, vec![find(&format!("{name}{number}.png"))?]));
    }
    for (kind, name, after, count) in MOVING {
        let files = (0..count).map(|n| find(&format!("{name}{number}{after}{n}.png")));
        made.push((kind, files.collect::<Result<_, _>>()?));
    }
    let portrait = find(&format!("Wizard{number}.png"))?;
    let stand = find(&format!("bawi{number}.png"))?;
    let figure = find(&format!("wizlose{number}.png"))?;
    for kind in ["lose", "sphere_figure"] {
        made.push((kind, vec![figure.clone(); FALL_FRAMES]));
    }
    made.push(("parade", vec![figure.darkened(PARADE_SHADE); FALL_FRAMES]));

    let shape = originals.join(SHAPE_OF);
    let first = |kind: &str| frames(&shape, kind).map(|mut f| f.swap_remove(0));
    let hall = first("hall")?;
    made.push(("hall", vec![portrait.shrunk(hall.width, hall.height)]));
    // The hand that reaches out of the picture of the wizard's back.
    let hand = first("seize")?;
    let (left, top) = find_in(&hand, &first("stand")?);
    made.push((
        "seize",
        vec![stand.crop(left, top, hand.width, hand.height)],
    ));

    let mut others: Vec<_> = std::fs::read_dir(originals)
        .map_err(|e| format!("{}: {e}", originals.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    others.sort();
    let whole = figure.bounds(|_, p| p[3] > 0);
    let (left, top, width, height) = whole.unwrap_or((0, 0, figure.width, figure.height));
    let body = figure.crop(left, top, width, height);
    for kind in ["sphere", "parade_rival", "pieces"] {
        let columns: Vec<Vec<Picture>> = others
            .iter()
            .map(|o| frames(o, kind))
            .collect::<Result<_, _>>()?;
        let shapes = frames(&shape, kind)?;
        let scene = shapes.iter().enumerate().map(|(n, frame)| {
            let all: Vec<&Picture> = columns.iter().filter_map(|c| c.get(n)).collect();
            if kind == "pieces" {
                pulled_apart(&all, frame, &body)
            } else {
                with_face(&all, frame, &portrait)
            }
        });
        made.push((kind, scene.collect()));
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WALL: Pixel = [9, 9, 9, 255];

    /// Five by five pixels of wall, with one coloured spot of two by two at `(1, 2)`.
    fn wizard(colour: u8) -> Picture {
        let mut picture = Picture::new(5, 5);
        picture.pixels.fill(WALL);
        for i in [11, 12, 16, 17] {
            picture.pixels[i] = [colour, 0, 0, 255];
        }
        picture
    }

    fn flat(colour: u8) -> Picture {
        Picture {
            width: 1,
            height: 1,
            pixels: vec![[0, colour, 0, 255]],
        }
    }

    #[test]
    fn what_differs_between_the_wizards_is_replaced_and_the_rest_stays() {
        let all: Vec<Picture> = (1..=4).map(|n| wizard(n * 10)).collect();
        let all: Vec<&Picture> = all.iter().collect();
        let made = with_face(&all, all[2], &flat(77));
        assert_eq!(made.at(1, 2), [0, 77, 0, 255]);
        assert_eq!(made.at(2, 3), [0, 77, 0, 255]);
        assert_eq!(made.pixels.iter().filter(|p| **p == WALL).count(), 21);
        // The most frequent there, the first of equals, is the wall behind the figure.
        let pulled = pulled_apart(&all, all[3], &flat(5));
        assert_eq!(pulled.pixels.iter().filter(|p| p[1] == 5).count(), 2);
    }

    #[test]
    fn a_part_is_found_where_it_was_cut_out() {
        let whole = wizard(50);
        assert_eq!(find_in(&whole.crop(1, 1, 3, 3), &whole), (1, 1));
    }
}
