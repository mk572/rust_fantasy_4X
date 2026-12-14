# Local-only original assets and data

Nothing protected by IP may be committed or shared (the repo is CC0): the original's art, music
and sound, help text and other prose, and code. The game's rules data (names, costs, stats,
effects and numbers) is not in that class and is committed in `crates/f4x-def/content/`. The two outputs below
are the local-only ones; both are gitignored and the game runs without them (flat colours, and the help of `crates/f4x-lang/content/text/en/help/help.ron` only).

## Where the originals live

`reference/` in the project directory (gitignored) holds the inputs:
- `reference/mom-classic/` the author's own copy of the original game (Steam "Master of Magic
  Classic", app 1146370, downloaded with steamcmd); the files are in
  `reference/mom-classic/Master of Magic Official Release/`;
  The DOS Caster of Magic DLC (app 1250690; `steamcmd` fetches it only when logged in as an
  account that owns it) is in `reference/mom-classic/Master of Magic Caster of Magic DLC/`: a
  complete game with its own `.LBX` and `.EXE` files (many differ from the Official Release, among
  them the unit, spell, item and help data), `CASTEROFMAGIC.HTML` (also `.ODT`),
  `Manuals/caster of magic manual.pdf` and `Patches/`;
- `reference/CoMWin1511/` Caster of Magic for Windows and `reference/CoM2ModWarlord1.5.12.9.1/` the Warlord
  mod of it, with `reference/Warlord_Manual v1.5.12.8.pdf` (`docs/warlord.md`);
- `reference/wiki/` single Master of Magic wiki pages (`scripts/fetch_wiki.sh`);
- `reference/com_wiki/` and `reference/mom_wiki/` the Caster of Magic and Master of Magic wikis, stripped, with local links and only the images it shows
  (`scripts/fetch_fandom_wiki.py`; open `index.html`);

The ReMoM clone is outside the project, in `~/projects/ReMoM` (a clone of jbalcomb/ReMoM, a
reverse-engineering of the original code), used for the unit, race and spell tables and as a
behaviour reference. A private full-history mirror is on GitHub as `ReMoM-reference`. All the
reference projects are listed in [`references.md`](references.md).

The scripts default to these paths. Nothing in `reference/`, `assets-local/` or
`content-local/` is committed (`content-local/` itself is retired; its last files are in `reference/content-local-archive/`).

## Art: `assets-local/art/`

```
cargo run --release -p f4x-extract -- art "reference/mom-classic/Master of Magic Official Release"
```

Decodes every picture in the original `.lbx` files to PNG (`<lbx>/<entry>_<frame>.png`,
index 0 transparent; the ones that belong to a single screen go to `assets-local/screens/<screen>/`
unit art to `assets-local/art/units/<unit id>/` and a spell's pictures to `assets-local/art/spells/<spell id>/`; see `extract-art.md` section 3) plus `manifest.tsv`, and the terrain tiles (`map/tiles/<plane>/<kind>/tile_NNNN.png`,
`map/tiles/types.tsv` mapping terrain type -> tile, `map/tiles/sheet.png` overview).
Format code: `crates/f4x-tools/src/{lbx,image,art}.rs`. Palettes, fonts, banner recolouring and where each file is used: [`extract-art.md`](extract-art.md).

### Sprite packs

`f4x-extract art` ends by packing the pictures under `art/` (`--loose` leaves them as PNG files). A pack
is a plain PNG sheet that any image tool opens, with the pictures on a **uniform grid**: every cell is the
size of the largest picture on the sheet, so picture number `i` is at `(i % cols * cell_w, i / cols * cell_h)`.
The PNG's text chunk `f4x-sheet` holds the cell size and each picture's name and real size, in grid order
(`crates/f4x-client/extract/src/pack.rs`). A folder whose pictures differ much in size gets more sheets
(`.sheet2.png`...), so no grid is mostly empty. Where they go:

- a unit folder `art/units/<unit>/` becomes `art/units/<race>/<unit>.sheet.png`, so
  `art/units/high_elf/high_elf_spearmen.sheet.png` holds every picture of the High Elf Spearmen. The race is
  the unit's race in `units.ron`; a unit without one goes to `hero/`, `ship/` (trireme, galley, warship) or
  `fantastic/` (summoned creatures, the catapult);
- a spell folder `art/spells/<spell>/` becomes `art/spells/<realm>/<spell>.sheet.png` (`art/spells/chaos/fire_bolt.sheet.png`; the realm is the spell's in `spells.ron`). `_shared` (pictures used by several spells: Dispel Magic, Warp Node, Disenchant True share `specfx` 13) and `_book` stay in `art/spells/`;
- any other folder `art/<folder>/` goes to `art/<folder>.sheet.png` beside it (`art/spells/fire_bolt.sheet.png`,
  `art/map/tiles/arcanus/shore.sheet.png`);
- `packs.tsv` in `assets-local/` lists each folder and its sheets. The client reads it at start and opens a
  folder's sheets when a picture of it is first asked for; a picture no sheet has is read from the loose file,
  so a mixed tree works. The names the game asks for do not change.

- the city screen's buildings, `screens/city_screen/cityscape/` (350 pictures), become `cityscape.sheet.png` and its further sheets; the citizens, farmer, worker and rebel of each race (`backgrnd` 45, 59 and 74 plus the race number, filed by `screens.tsv`), become `screens/city_screen/citizens/<race>.sheet.png`, one for each of the 14 races.

Not packed: the other `screens/` (each picture is large already), `art/fonts/`, and `neutral/`, `shots/`
(working files of scripts and the author, never read by the client).

```
f4x-extract pack [assets-local] [--keep] [--only FOLDER]   pack every loose folder (a loose file replaces the same name on its sheets); with --only just that folder, relative to the root
f4x-extract unpack [assets-local]          every sheet back to PNG files, for the scripts below
```

Scripts that make or change pictures (`make_banner_colours.py`, `make_banner_flags.py`,
`grey_neutral.py`) and `f4x-extract refile` work on loose files: `unpack`, run the script,
`pack` again. Every sheet is read back and compared pixel for pixel before a loose file is deleted. Measured
on 13 November 2026: `art/` went from 19,414 files (108 MB on disk) to 455 files (23 MB); the sheets hold
21,723 pictures in 14 MB of PNG. `screens/` is still 3,815 loose files (35 MB).

## Sound and music: `assets-local/audio/`

```
cargo run --release -p f4x-extract -- audio "reference/mom-classic/Master of Magic Official Release"
```

Nothing else is needed: the OGG files are encoded in the program (libvorbis through `vorbis_rs`, no `oggenc` or `ffmpeg`). Writes the 154 effects of `SOUNDFX`, `CMBTSND`, `NEWSOUND` and `INTROSFX` as OGG
(`<archive>/<entry>_<name>.ogg`), the 118 songs of `MUSIC` and `INTROSND` unchanged as XMI (`music/NNN_name.xmi`; they
are not yet audio, task 363), the MT-32 timbre banks in `timbres/`, and `index.tsv`. What plays when: [`sound.md`](sound.md).
Format code: `crates/f4x-client/extract/src/audio.rs` and `ogg.rs`. A player's setup (`f4x-setup`, `installer-design.md`) makes only what the game plays: `soundfx`, `cmbtsnd`, `newsound` and the rendered `music/*.ogg`; the songs are rendered by `tools/xmi-play`'s `f4x-music` (23 seconds on 8 cores).
The client plays them (`crates/f4x-client/src/audio.rs`, macroquad's audio): `--audio DIR` names another folder, `--mute`
plays nothing, `--hear soundfx:2` plays one sound and quits (a check that a file decodes). Without the folder the
game is silent. Which entry a spell or unit plays is `crates/f4x-client/content/sound.ron` (`scripts/sound_table.py`).

## Rules data: `crates/f4x-def/content/` (committed)

The game's rules (races, units, buildings, abilities, spells, items, realms, level paths,
`rules.ron`, terrain, features) are hand-kept names and numbers, committed in
`crates/f4x-def/content/`. No script writes them. Check them with:

```
cargo run -p f4x-tools -- validate content
```

The client reads the rules from there and its own tables, texts and settings from
`crates/f4x-client/content/`, and nothing overrides them (modding comes later). The only files read
from outside the repository are the pictures and sounds (`assets-local/art`, `assets-local/audio`,
`--assets` and `--audio`) and the player's own `settings/hotkeys.ron`. `f4x-tools` reads the rules from
`crates/f4x-def/content/` and takes `--dir` or `--content` for another folder.

The data loader's tests read `crates/f4x-def/content/` alone; there is no separate test rule set, so a
test cannot pass on data the game no longer has.

## Local Mac app

`scripts/make_app.sh [--dist] [--link-assets] [--open]` builds `target/Fantasy4X.app` and `target/Fantasy 4X Setup.app` (the setup program; it extracts the pictures into the data folder from the player's copy) for Apple silicon: the
release client, the shipped `crates/*/content` folders (in `Contents/Resources`), the icon and an
Info.plist, signed ad hoc. It carries **nothing of the original**. The game finds `assets-local/` (the
extracted art and sound) and writes its saves in `~/Library/Application Support/Fantasy4X/`
(`f4x_extract::paths`; `--data DIR` overrides it). On this machine,
`scripts/make_app.sh --link-assets` links this repository's `assets-local/` there. `--dist` also makes
`target/Fantasy4X-<version>-macos-arm64.dmg` and `.zip` for distribution. Design and decisions:
[`installer-design.md`](installer-design.md).

`content-local/` is retired: the game reads no text of the original, and the old import script is gone.
The last files are in `reference/content-local-archive/` (gitignored).

## Exception: the battlefield river pictures

The six river pictures of a battlefield (`cmbtcity` 103 to 108, five frames each) are committed as
`crates/f4x-client/assets/rivers/river_<shape>_<frame>.png` and embedded in the client
(`river_art.rs`), so rivers show without the local art. Myrror's set
(`river_myrror_<shape>_<frame>.png`) was generated once from Arcanus's, by repainting the water
in the colour of Myrror's ocean and the banks in that of its ground, and kept as files. They are the original's art, kept in the
repository at the project owner's choice (17 October 2026); everything else stays local-only.

## Exception: the wizards' gem diamonds

The five empty diamonds of the wizards' gems (`magic` 1 to 5, 41 x 43, no portrait in them) are committed as one sprite
sheet, `crates/f4x-client/assets/gem/frame.sheet.png` (`scripts/make_gem_frames.py`), and embedded in the client
(`gem.rs`), which turns the hue for the five newer colours and puts a wizard's portrait on the diamond. They are
the original's art, kept in the repository at the project owner's choice (17 November 2026). The portraits
(`art/wizards/<id>/face`) stay local-only, like every other wizard picture.

## Exception: the custom wizard's bookshelves

The five bookshelves of the picks picture (`newgame` 41) without the realm names, widened to stand inside the
portrait frame, are committed as `crates/f4x-client/assets/new_game/picks_shelves.png`, 116 x 124
(`scripts/picks_shelves_text_free.py`), and embedded in the client (`newgame_picks.rs`), which draws the names as
text. They are the original's art, kept in the repository like the other text-free screen pictures.

## Exception: the city grid's tiles

The road lattice under a city in a battle (`cmbtcity` 0, 126 x 64: 4 x 4 squares) is committed as one sprite sheet of
its 16 squares, `crates/f4x-client/assets/combat/city_grid.sheet.png` (`scripts/make_city_grid_tiles.py`; each tile is
32 x 17 pixels, `grid_<column>_<row>`), the start of the tile pack of task 734 (a grid of random tiles, as large as
the city's ring). They are the original's art, kept in the repository at the project owner's choice (20 November 2026).
