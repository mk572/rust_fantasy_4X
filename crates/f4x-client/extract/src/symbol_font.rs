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
    // The unit's figure symbols (`Draw_Unit_StatFigs`): `unitview` 13 on, the gold ones 35 on.
    g('\u{2694}', "unitview", 13, 0, 9),  /* melee */
    g('\u{1F5E1}', "unitview", 16, 0, 9), /* melee_magic */
    g('\u{1F52A}', "unitview", 15, 0, 9), /* melee_mithril */
    g('\u{1FA93}', "unitview", 17, 0, 9), /* melee_adamantium */
    g('\u{26A1}', "unitview", 14, 0, 9),  /* bolt */
    g('\u{1F3F9}', "unitview", 18, 0, 9), /* bow */
    g('\u{1FAA8}', "unitview", 19, 0, 9), /* rock */
    g('\u{1F409}', "unitview", 20, 0, 9), /* breath */
    g('\u{1FA83}', "unitview", 21, 0, 9), /* thrown */
    g('\u{1F6E1}', "unitview", 22, 0, 9), /* armor */
    g('\u{2764}', "unitview", 23, 0, 9),  /* hits */
    g('\u{271A}', "unitview", 27, 0, 9),  /* resist */
    g('\u{1F97E}', "unitview", 24, 0, 9), /* walk */
    g('\u{1FABD}', "unitview", 25, 0, 9), /* fly */
    g('\u{1F30A}', "unitview", 26, 0, 9), /* swim */
    g('\u{E000}', "unitview", 35, 0, 9),  /* melee, bonus */
    g('\u{E001}', "unitview", 38, 0, 9),  /* melee_magic, bonus */
    g('\u{E002}', "unitview", 37, 0, 9),  /* melee_mithril, bonus */
    g('\u{E003}', "unitview", 39, 0, 9),  /* melee_adamantium, bonus */
    g('\u{E004}', "unitview", 36, 0, 9),  /* bolt, bonus */
    g('\u{E005}', "unitview", 40, 0, 9),  /* bow, bonus */
    g('\u{E006}', "unitview", 41, 0, 9),  /* rock, bonus */
    g('\u{E007}', "unitview", 42, 0, 9),  /* breath, bonus */
    g('\u{E008}', "unitview", 43, 0, 9),  /* thrown, bonus */
    g('\u{E009}', "unitview", 44, 0, 9),  /* armor, bonus */
    g('\u{E00A}', "unitview", 45, 0, 9),  /* hits, bonus */
    g('\u{E00B}', "unitview", 49, 0, 9),  /* resist, bonus */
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
    let pictures = SYMBOL_GLYPHS
        .iter()
        .map(|g| read_picture(root, &index, &packs, g))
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
