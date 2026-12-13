//! The symbol font: the game's small symbols (the city's food, production, gold, mana and research,
//! the realms) as the glyphs of one BMFont, so text can hold them and rows of them are drawn as a
//! string (`docs/fonts.md`, "The symbol font"). Each glyph is a picture of the original, in its own
//! colours (the font has one colour set, drawn as it is). The characters are those of
//! `f4x_lang::symbol::SYMBOLS` (a test of the client checks that the two agree).

/// One glyph: its character, the picture it is cut from, and how it sits on the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SymbolGlyph {
    pub ch: char,
    pub lbx: &'static str,
    pub entry: usize,
    /// From the top of the line (a negative value reaches above it).
    pub y_offset: i32,
    /// From this glyph's left edge to the next one's: the steps the original draws a row with.
    pub advance: i32,
    pub part: Part,
}

/// What of its picture a glyph is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The whole picture.
    Whole,
    /// What is drawn on the blue tile: the picture without the tile.
    Symbol,
    /// The blank tile itself, put together from every picture on it.
    Tile(Tile),
}

/// The two tiles of `unitview`'s figure pictures: blue, and gold for what a bonus gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    Blue,
    Gold,
}

#[cfg(any(feature = "extract", test))]
/// `unitview` pictures on a tile: these, counted from the first of the tile's colour.
const TILED: [usize; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 14];

#[cfg(any(feature = "extract", test))]
impl Tile {
    /// The `unitview` entry of the first picture on this tile.
    fn first(self) -> usize {
        match self {
            Tile::Blue => 13,
            Tile::Gold => 35,
        }
    }

    /// The colours of the blank tile, the commonest first.
    fn colours(self) -> &'static [[u8; 4]] {
        match self {
            Tile::Blue => &[
                [85, 166, 166, 255],
                [0, 0, 0, 0],
                [0, 125, 255, 178],
                [117, 190, 154, 255],
            ],
            Tile::Gold => &[
                [166, 109, 28, 255],
                [239, 166, 36, 255],
                [121, 85, 36, 255],
                [255, 182, 44, 255],
                [0, 0, 0, 0],
            ],
        }
    }
}

#[cfg(any(feature = "extract", test))]
/// A pixel as the tables compare it: every clear one is the same.
fn pixel(rgba: &[u8]) -> [u8; 4] {
    match rgba {
        &[r, g, b, a] if a > 0 => [r, g, b, a],
        _ => [0; 4],
    }
}

#[cfg(any(feature = "extract", test))]
/// The blank tile under `pictures`: each pixel is the tile colour most of them show there, the
/// first colour where the symbols of all of them cover it.
fn blank_tile(pictures: &[Vec<u8>], colours: &[[u8; 4]], pixels: usize) -> Vec<u8> {
    (0..pixels)
        .flat_map(|i| {
            let shown = |c: [u8; 4]| {
                pictures
                    .iter()
                    .filter(|p| p.get(i * 4..i * 4 + 4).is_some_and(|x| pixel(x) == c))
                    .count()
            };
            let mut best = (0, colours.first().copied().unwrap_or_default());
            for &c in colours {
                let n = shown(c);
                if n > best.0 {
                    best = (n, c);
                }
            }
            best.1
        })
        .collect()
}

#[cfg(any(feature = "extract", test))]
/// `picture` with every pixel that shows the tile cleared.
fn without_tile(picture: &[u8], tile: &[u8]) -> Vec<u8> {
    picture
        .as_chunks::<4>()
        .0
        .iter()
        .zip(tile.as_chunks::<4>().0)
        .flat_map(|(p, t)| {
            if pixel(p) == pixel(t) {
                [0; 4]
            } else {
                pixel(p)
            }
        })
        .collect()
}

/// The height of the line: the small city symbols are 7 pixels and stand on its base.
pub const SYMBOL_BASE: usize = 7;

const fn g(ch: char, lbx: &'static str, entry: usize, y_offset: i32, advance: i32) -> SymbolGlyph {
    SymbolGlyph {
        ch,
        lbx,
        entry,
        y_offset,
        advance,
        part: Part::Whole,
    }
}

/// A glyph of what is drawn on a tile.
const fn cut(
    ch: char,
    lbx: &'static str,
    entry: usize,
    y_offset: i32,
    advance: i32,
) -> SymbolGlyph {
    SymbolGlyph {
        part: Part::Symbol,
        ..g(ch, lbx, entry, y_offset, advance)
    }
}

/// The glyph of a blank tile.
const fn tile(ch: char, tile: Tile) -> SymbolGlyph {
    SymbolGlyph {
        part: Part::Tile(tile),
        ..g(ch, "unitview", 0, 0, 9)
    }
}

/// The glyphs. The small city symbols step 8 pixels and the symbols worth ten 14, their widths
/// (`Draw_Resource_Icons`, which squeezes a long row closer); the 5-pixel realm symbols step 6 and
/// stand on the base (`SpellBook_Draw_Spell`).
pub const SYMBOL_GLYPHS: &[SymbolGlyph] = &[
    g('\u{1F35E}', "backgrnd", 40, 0, 8),  /* food */
    g('\u{26CF}', "backgrnd", 41, 0, 8),   /* production */
    g('\u{1FA99}', "backgrnd", 42, 0, 8),  /* gold */
    g('\u{2728}', "backgrnd", 43, 0, 8),   /* mana */
    g('\u{1F4D5}', "backgrnd", 44, 0, 8),  /* research */
    g('\u{1F956}', "backgrnd", 88, 0, 14), /* food x10 */
    g('\u{1F3ED}', "backgrnd", 89, 0, 14), /* production x10 */
    g('\u{1F4B0}', "backgrnd", 90, 0, 14), /* gold x10 */
    g('\u{1F4A5}', "backgrnd", 91, 0, 14), /* mana x10 */
    g('\u{1F4D6}', "backgrnd", 92, 0, 14), /* research x10 */
    g('\u{26AB}', "backgrnd", 73, 0, 8),   /* gold upkeep */
    g('\u{1F4B8}', "backgrnd", 93, 0, 14), /* gold upkeep x10 */
    g('\u{1F333}', "spells", 4, 2, 6),     /* nature */
    g('\u{1F4A7}', "spells", 5, 2, 6),     /* sorcery */
    g('\u{1F525}', "spells", 6, 2, 6),     /* chaos */
    g('\u{2625}', "spells", 7, 2, 6),      /* life */
    g('\u{1F480}', "spells", 8, 2, 6),     /* death */
    g('\u{25C9}', "spells", 9, 2, 6),      /* arcane */
    // The unit's figure symbols, without the tile they are drawn on (`Draw_Unit_StatFigs`).
    cut('\u{2694}', "unitview", 13, 0, 9),  /* melee */
    cut('\u{1F5E1}', "unitview", 16, 0, 9), /* melee_magic */
    cut('\u{1F52A}', "unitview", 15, 0, 9), /* melee_mithril */
    cut('\u{1FA93}', "unitview", 17, 0, 9), /* melee_adamantium */
    cut('\u{26A1}', "unitview", 14, 0, 9),  /* bolt */
    cut('\u{1F3F9}', "unitview", 18, 0, 9), /* bow */
    cut('\u{1FAA8}', "unitview", 19, 0, 9), /* rock */
    cut('\u{1F409}', "unitview", 20, 0, 9), /* breath */
    cut('\u{1FA83}', "unitview", 21, 0, 9), /* thrown */
    cut('\u{1F6E1}', "unitview", 22, 0, 9), /* armor */
    cut('\u{2764}', "unitview", 23, 0, 9),  /* hits */
    cut('\u{271A}', "unitview", 27, 0, 9),  /* resist */
    g('\u{1F97E}', "unitview", 24, 0, 9),   /* walk */
    g('\u{1FABD}', "unitview", 25, 0, 9),   /* fly */
    g('\u{1F30A}', "unitview", 26, 0, 9),   /* swim */
    // The blank tiles, from all the pictures that stand on one.
    tile('\u{1F7E6}', Tile::Blue),
    tile('\u{1F7E8}', Tile::Gold),
];

/// An atlas: width, height and RGBA bytes.
pub type Atlas = (usize, usize, Vec<u8>);

/// The font's atlas and `.fnt` text from each glyph's picture `(width, height, RGBA)`, in the order
/// of [`SYMBOL_GLYPHS`]: one row, a pixel of gap between glyphs.
pub fn symbol_bmfont(pictures: &[(usize, usize, Vec<u8>)]) -> Result<(Atlas, String), String> {
    if pictures.len() != SYMBOL_GLYPHS.len() {
        return Err(format!(
            "{} pictures for {} symbols",
            pictures.len(),
            SYMBOL_GLYPHS.len()
        ));
    }
    let width: usize = pictures.iter().map(|p| p.0 + 1).sum();
    let height = pictures.iter().map(|p| p.1).max().unwrap_or(0) + 1;
    let mut rgba = vec![0u8; width * height * 4];
    let mut fnt = format!(
        "info face=\"symbols\" size={SYMBOL_BASE}\n\
         common lineHeight={} base={SYMBOL_BASE} scaleW={width} scaleH={height} pages=1 packed=0\n\
         page id=0 file=\"symbols.png\"\nchars count={}\n",
        SYMBOL_BASE + 2,
        SYMBOL_GLYPHS.len()
    );
    let mut x = 0;
    for (glyph, (w, h, px)) in SYMBOL_GLYPHS.iter().zip(pictures) {
        if px.len() != w * h * 4 {
            return Err(format!(
                "the picture of U+{:04X} has the wrong size",
                glyph.ch as u32
            ));
        }
        for row in 0..*h {
            let at = (row * width + x) * 4;
            rgba[at..at + w * 4].copy_from_slice(&px[row * w * 4..(row + 1) * w * 4]);
        }
        fnt.push_str(&format!(
            "char id={} x={x} y=0 width={w} height={h} xoffset=0 yoffset={} xadvance={} page=0 chnl=15\n",
            glyph.ch as u32, glyph.y_offset, glyph.advance
        ));
        x += w + 1;
    }
    Ok(((width, height, rgba), fnt))
}

/// Where the picture of `glyph` is, from `root` (`assets-local`) and without the frame: the place
/// `index.tsv` gives it, else `art/<lbx>/<entry>`.
#[cfg(feature = "extract")]
fn picture_base(index: &str, glyph: &SymbolGlyph) -> String {
    index
        .lines()
        .filter_map(|l| {
            let mut cols = l.split('\t');
            Some((cols.next()?, cols.next()?, cols.next()?))
        })
        .find(|&(lbx, entry, _)| lbx == glyph.lbx && entry == glyph.entry.to_string())
        .map_or_else(
            || format!("art/{}/{:03}", glyph.lbx, glyph.entry),
            |(_, _, place)| place.to_string(),
        )
}

/// The first frame of a glyph's picture under `root`: a loose PNG, or a picture of its folder's
/// sprite pack (`packs.tsv`).
#[cfg(feature = "extract")]
fn read_picture(
    root: &std::path::Path,
    index: &str,
    packs: &std::collections::BTreeMap<String, Vec<String>>,
    glyph: &SymbolGlyph,
) -> Result<(usize, usize, Vec<u8>), String> {
    let file = format!("{}_00.png", picture_base(index, glyph));
    if let Ok(bytes) = std::fs::read(root.join(&file)) {
        return crate::pack_build::decode_png(&bytes).map_err(|e| format!("{file}: {e}"));
    }
    let (folder, name) = file.rsplit_once('/').unwrap_or(("", &file));
    let sheets: Vec<Vec<u8>> = packs
        .get(folder)
        .ok_or_else(|| format!("{file}: not found, loose or packed (run f4x-extract art)"))?
        .iter()
        .map(|f| std::fs::read(root.join(f)).map_err(|e| format!("{f}: {e}")))
        .collect::<Result<_, _>>()?;
    crate::pack_build::pictures_of(&sheets)?
        .into_iter()
        .find(|p| p.name == name)
        .map(|p| (p.w, p.h, p.rgba))
        .ok_or_else(|| format!("{file}: not in the pack of {folder}"))
}

/// Write `art/fonts/bmfont/symbols.fnt` and `.png` under `root` (`assets-local`) from the pictures
/// `f4x-extract art` wrote there. Returns the `.fnt` path. Like the text fonts, this output is only
/// the starting point: the committed copy is `crates/f4x-client/assets/fonts/symbols.*`.
#[cfg(feature = "extract")]
pub fn write_symbol_font(root: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let index = std::fs::read_to_string(root.join("index.tsv")).unwrap_or_default();
    let packs = crate::pack_build::read_table(root);
    let read = |g: &SymbolGlyph| read_picture(root, &index, &packs, g);
    // A tile's size and its blank picture.
    let blank = |tile: Tile| -> Result<(usize, usize, Vec<u8>), String> {
        let pictures = TILED
            .iter()
            .map(|n| read(&g(' ', "unitview", tile.first() + n, 0, 0)))
            .collect::<Result<Vec<_>, _>>()?;
        let (w, h) = pictures.first().map_or((0, 0), |p| (p.0, p.1));
        let rgba: Vec<_> = pictures.into_iter().map(|p| p.2).collect();
        Ok((w, h, blank_tile(&rgba, tile.colours(), w * h)))
    };
    let blue = blank(Tile::Blue)?;
    let pictures = SYMBOL_GLYPHS
        .iter()
        .map(|g| match g.part {
            Part::Whole => read(g),
            Part::Symbol => read(g).map(|(w, h, p)| (w, h, without_tile(&p, &blue.2))),
            Part::Tile(tile) => blank(tile),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let ((w, h, rgba), fnt) = symbol_bmfont(&pictures)?;
    let dir = root.join("art/fonts/bmfont");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    crate::art::write_png(&dir.join("symbols.png"), w, h, &rgba)?;
    let path = dir.join("symbols.fnt");
    std::fs::write(&path, fnt).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_is_what_most_pictures_show_and_a_symbol_is_the_rest() {
        let (tile, red, clear) = ([1, 1, 1, 255], [9, 0, 0, 255], [0; 4]);
        let pictures = [
            [tile, red].concat(),
            [tile, tile].concat(),
            [red, tile].concat(),
        ];
        let blank = blank_tile(&pictures, &[tile, clear], 2);
        assert_eq!(blank, [tile, tile].concat());
        assert_eq!(without_tile(&pictures[0], &blank), [clear, red].concat());
    }

    #[test]
    fn the_glyphs_go_side_by_side_with_their_offsets_and_advances() {
        let pictures: Vec<_> = SYMBOL_GLYPHS
            .iter()
            .enumerate()
            .map(|(i, _)| (2, 3, vec![u8::try_from(i).unwrap_or(0); 2 * 3 * 4]))
            .collect();
        let ((w, h, rgba), fnt) = symbol_bmfont(&pictures).expect("builds");
        assert_eq!((w, h), (3 * SYMBOL_GLYPHS.len(), 4));
        assert_eq!(rgba.len(), w * h * 4);
        // The second glyph starts three pixels in, after the first and its gap.
        assert_eq!(rgba[3 * 4], 1);
        assert!(
            fnt.contains("char id=9935 x=3 y=0 width=2 height=3 xoffset=0 yoffset=0 xadvance=8")
        );
        assert!(fnt
            .contains("char id=129366 x=15 y=0 width=2 height=3 xoffset=0 yoffset=0 xadvance=14"));
        assert!(symbol_bmfont(&pictures[1..]).is_err());
    }

    #[test]
    fn each_character_is_used_once() {
        for (i, a) in SYMBOL_GLYPHS.iter().enumerate() {
            assert!(SYMBOL_GLYPHS[i + 1..].iter().all(|b| b.ch != a.ch), "{a:?}");
        }
    }
}
