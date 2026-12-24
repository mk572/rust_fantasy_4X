# Fonts

The original's fonts (`extract-art.md` section 5) cover ASCII only. Other languages, or a release without the
original's art, need free fonts.

## Installing
`python3 scripts/install_fonts.py` downloads the fonts of `scripts/fonts.json` into `reference/fonts/`
(gitignored; `--list`, `--only`, `--pin`). Downloads are pinned by sha256, and only licences with no usage
restriction (OFL, CC0, public domain, MIT, BSD, Apache) are accepted; include the licence file.

## Tools (`f4x-tools`)

| Command | What |
|---|---|
| `font-chars [dir]` | distinct characters of the text files |
| `font-coverage <font> [--chars FILE]` | missing glyphs (Latin and the given characters) |
| `font-bmfont <font> [<px>] [--out DIR] [--name N] [--chars FILE] [--smooth]` | rasterises into an AngelCode BMFont (TTF, OTF, BDF; white glyphs, 1-bit unless `--smooth`) |

Use pixel fonts at their design size. The licence goes with generated files that are committed.

## Stand-ins for the original

No free font matches the original (`scripts/font_match.py`; best overlap 0.62). Closest: Micro 5 (style 0),
Silkscreen (1), Jersey 20 (2 and 3), Jacquard 12 and 24 (blackletter 4 and 5, poor match). Widths differ, so a
switch needs text fitting. `F4X_BMFONT=1` (or `=DIR`) draws screens with BMFonts through
`macroquad_bitmap_font_engine`; with the extracted fonts it is pixel-identical.

## The symbol font

`crates/f4x-client/assets/fonts/symbols.fnt`/`.png` (committed) holds the resource, upkeep, realm and unit-stat
symbols, one colour set, drawn as is or tinted.

- Each symbol is a fitting Unicode character named in `f4x_lang::symbol::SYMBOLS` (`Realm::symbol`,
  `Resource::symbol`); figure symbols are `symbol::stat` (`{@melee}`, `{@armor}`, ...), tiles `{@tile}` and
  `{@tile_bonus}`. Messages may hold the character or `{@name}`; an unknown name stops the load. These
  characters are always drawn as pictures.
- `f4x_extract::symbol_font::SYMBOL_GLYPHS` maps character to picture; `f4x-extract symbol-font` regenerates
  from extracted art. Copy over the committed files only on purpose; a test checks they agree.
- `App::draw_styled` draws mixed lines in runs; `App::draw_symbols` draws rows of symbols.
