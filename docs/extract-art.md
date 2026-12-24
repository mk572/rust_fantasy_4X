# Extracting and using the original's art

Code: `crates/f4x-client/extract/` (`f4x-extract`), `crates/f4x-client/src/{art,frame}.rs`. Screens:
`screen_list.md`; the IP rule: `local-assets.md`.

**The original's art is protected.** Everything under `assets-local/` is gitignored; never commit a picture,
atlas or table reproducing one (exceptions in `local-assets.md`). The game must run without it.

## 1. Running it

```
cargo run --release -p f4x-extract -- art "reference/mom-classic/Master of Magic Official Release"
```

Writes `assets-local/art/`, safe to run again. Needs `FONTS.LBX` for the palette.

## 2. Input format

- **`.lbx`:** `u16` count, magic `0xFEAD`, offsets. Entries are pictures, text, data or sound; those that do
  not decode are skipped.
- **Picture:** 16-byte header (size, frames, palette offset), optional palette, frame offsets, column-wise
  RLE of 8-bit palette indexes (0 transparent; frame type 0 is a delta on the previous frame).

## 3. Output

```
assets-local/
  index.tsv            where each picture was filed
  art/manifest.tsv     lbx, entry, frames, size
  art/<lbx>/NNN_FF.png       shared pictures
  art/units/<id>/            picture, figure_D (with _banner masks), portrait
  art/spells/<folder>/       by spell_art.ron (_shared, _book)
  art/wizards/, art/items/, art/fonts/, art/cursors/, art/battle/tiles/
  art/map/                   tiles/, locations/, overlays/, catalog.tsv, banners.tsv
  screens/<screen>/          pictures belonging to one screen (screens.tsv)
```

Entry numbers are the original's, so ReMoM's `LBX_Load(file, n)` is `<file>/n`. Positions are not stored.
The client finds pictures through `Art::picture`, `Art::figure`, `spell_picture` and `shared_picture`.
`f4x-extract refile` moves already extracted files to the current layout. Unit art is filed by unit id from
`units.ron`, so run it from the project directory.

## 4. Palettes

The wrong palette shows as noise or speckles.
- Base: `FONTS.LBX` entry 2 (6-bit RGB). A picture's own colours overlay the loaded palette; a screen's
  background supplies colours to the buttons drawn on it (`screen_palette_entry`).
- `Load_Palette(n)` is entry `n + 2` (1 load screen, 2 start menu, 3 conquest, 4 Mastery, 5 win, 6 lose);
  `palette_entry_for` in `art.rs`.
- From index 232 on, base-palette pictures without a palette are **glass tints** (translucent); pictures
  drawn under a loaded palette use them as colours (`scene_palette_is_raw`).
- **Cycling:** index 198 pixels get a `_cycle` mask that the client tints over time.
- Special cases: node box colour slide, summon realm colourings, notify box frames.

If a picture looks wrong: find the load in ReMoM, look for a preceding palette load, add it to
`palette_entry_for`, re-extract, add a test.

## 5. Fonts

`FONTS.LBX` entry 0 holds eight styles (heights 6, 6, 9, 9, 10, 16, 5, 10) of ASCII 32 to 127, coloured
through 16 colour sets. Output: `fonts/style*.png`, `metrics.tsv`, BMFonts in `fonts/bmfont/` (with accented
European letters drawn by the extractor, styles 0 to 5) and `colour_sets.ron`.

- **The shipped fonts are the committed `crates/f4x-client/assets/fonts/style*`**, hand-fixed; never copy the
  extractor's output over them. `font_colour_sets.ron` is a committed copy of the table.
- Use `App::draw_styled` with a `Style` (`Style::nearest`, `set`, `flat`, `outlined`; `.shadow()`,
  `.center()`, `.right()`). Style numbers are ReMoM's `Set_Font_Style`.
- The original's runtime text colours are ramps (`font_colour_ramps.ron`, `scripts/font_ramps.py`,
  `font_ramp_sets.py`), added as sets 16 and up.
- Symbol font: `fonts.md`.

## 6. Banner colours

Cities and towers are written once per banner (indexes 214 to 218 swapped); combat figures keep a `_banner`
mask painted at load; unit backgrounds come coloured. The neutral banner is greyed by `scripts/grey_neutral.py`.

## 7. Terrain

`TERRAIN.LBX` gives 20 x 18 tiles and `types.tsv` (762 types per plane; animated types use four tiles);
`TERRTYPE.LBX` gives `autotile.tsv` (five tables indexed by an 8-neighbour mask), applied by
`terrain_pick.rs`. Rivers are drawn as the river piece's water over any ground.

## 8. Map sprites

`MAPBACK.LBX` sprites are named in `map/catalog.tsv` (`map_art.rs`): roads (45 to 62), node auras, towers,
sites, corruption, minerals. Cities by banner and size. The client draws them in `map_draw.rs`.

## 9. Attaching a picture

1. Find the load and `FLIC_Draw` position in ReMoM (`LOADER.c` for shared pictures).
2. Draw on the 320 x 200 layout with `App::draw_pic(&lay, lbx, entry, frame, x, y)`; it returns `None`
   when missing, so give a fallback.
3. Units name `art: Some(("units1", n))` in `units.ron`; nothing else in the rules names art.

Where the screens load from: `main` (overland frame), `mapback`, `figures*`, `units1/2`, `backgrnd` and
`cityscap` (city), `compix`, `cmb*` (battle), `mainscrn` and `vortex` (menu), `wizards`, `moodwiz`,
`diplomac` (diplomacy), `spellscr`, `wizlab` (research, summoning), `resource`, `events`, `unitview`,
`items`, `itemisc`, `newgame`.

## 10. Data, sound and other files

- Audio: `f4x-extract audio` (`local-assets.md`, `sound.md`). The intro is played from extracted pictures; the
  ending is not wired.
- Rules tables (`SPELLDAT`, `BUILDDAT`, `ITEMDATA`, `TERRSTAT` with costs and unrest) were read once; the
  content is now kept by hand.
- Prose (`HELP`, `HLPENTRY`, `EVENTMSG`, `DIPLOMSG`, `MESSAGE`, `DESC`, `BUILDESC`, `LISTDAT`, `CITYNAME`)
  is not used; the game has its own. `NAMES` was imported once into the hero names.
- `HERODATA`, `ITEMPOW`, `SNDDRV`, `CONFIG.MOM` are not read. The unit, race and preset tables are in the
  program (ReMoM `UNITTYPE.c`, `NewGame.c`).

## 11. Adding to the extractor
A new data kind gets its own pass writing its own folder and a TSV; a new palette goes in section 4; a
recoloured sprite in `map_art.rs`. Tests use hand-made inputs, never original data.

## 12. Known gaps
No fades; some files are used under several palettes but extracted once; undecodable entries are skipped
silently; animation timing lives in the original's code.

Pictures the game no longer draws (lettering baked in, replaced, or unused) are listed in
`extract/unused.tsv` and written to `assets-unused/`; `scripts/unused_art.py` finds candidates from a trace
(`F4X_TRACE_ART=FILE`).
