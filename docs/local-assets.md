# Local-only original assets, and references

The repository is CC0: nothing protected (the original's art, music, sound, prose or code) may be committed or
shared. The rules data (names, costs, stats, effects) is committed in `crates/f4x-def/content/`, kept by hand
and checked with `cargo run -p f4x-tools -- validate content`. The game runs without any local file (flat
colours, silence, our own help).

## Where the originals live (`reference/`, gitignored)

- `mom-classic/`: the author's copy of the game (Steam "Master of Magic Classic", app 1146370), files in
  `Master of Magic Official Release/`; and the DOS Caster of Magic DLC (app 1250690).
- `CoMWin1511/` (Caster of Magic for Windows), `CoM2ModWarlord1.5.12.9.1/` and the Warlord manual.
- `wiki/` (single pages, `scripts/fetch_wiki.sh`, which drives Safari), `com_wiki/`, `mom_wiki/`
  (`scripts/fetch_fandom_wiki.py`).
- `CREDITS.md` for art and music from elsewhere; `content-local-archive/` (the retired text import).

The ReMoM clone is `~/projects/ReMoM` (private mirror `ReMoM-reference` on GitHub).

## Art: `assets-local/art/`

`f4x-extract art` (see `extract-art.md`) decodes every picture and packs it into **sprite sheets** (a uniform
grid, names in the PNG's `f4x-sheet` chunk, listed in `packs.tsv`; `--loose` skips packing). The client reads a
loose file if no sheet has the picture. `f4x-extract pack [--keep] [--only FOLDER]` and `unpack` convert;
scripts that change pictures work on loose files, so unpack, run, pack. Unit sheets are per unit under their
race, spell sheets per spell under their realm.

## Sound: `assets-local/audio/`

`cargo run --release -p f4x-extract -- audio "<original folder>"` writes effects as OGG, music as XMI (rendered
to OGG by `tools/xmi-play`), timbre banks and `index.tsv`. `sound.ron` maps spells and units to entries
(`scripts/sound_table.py`). `f4x-extract windows-audio "<Windows folder>"` writes the Windows version's recordings to
`assets-local/audio-windows/` (`sound.md`). Client options: `--audio DIR`, `--mute`, `--hear soundfx:2`.

A mod can list its own pictures in `import.tsv` in its folder (use, folder and number, as in
`crates/f4x-client/extract/tables/mod_art.tsv`): `f4x-extract mod-art --mod mods/<mod> FOLDER` writes them into that mod's
`assets-local/` and nowhere else.

## Mac app

`scripts/make_app.sh [--dist] [--link-assets] [--mod-art] [--open]` builds `Fantasy4X.app` and the setup program; it
carries nothing of the original. Data and saves live in `~/Library/Application Support/Fantasy4X/`
(`--data DIR`). A mod's own pictures are in it only with `--mod-art`, for play on this machine. See `installer-design.md`.

## Exceptions committed at the owner's choice

The original's art committed despite the rule, all embedded in the client: the battlefield river pictures
(`assets/rivers/`), the wizard gem diamonds (`assets/gem/`), the bookshelves of the custom wizard
(`assets/new_game/picks_shelves.png`) and the city grid tiles (`assets/combat/city_grid.sheet.png`).

## Reference projects

Used to find out what the original does; no code or text is copied. Order of trust: the game's files, ReMoM,
then patch notes. Cite the source (`File.c:function`) in the doc or test that relies on it.

| Project | Use |
|---|---|
| ReMoM (jbalcomb) <https://github.com/jbalcomb/ReMoM> | main reference |
| openmom (Jakz) <https://github.com/Jakz/openmom> | second opinion, `~/projects/openmom` |
| master-of-magic (kazzmir) <https://github.com/kazzmir/master-of-magic> | cross-check |
| mt32-rs <https://github.com/CopperlineHQ/mt32-rs> | MT-32 emulator, submodule in `third_party/` |
| cnc-formats <https://github.com/iron-curtain-engine/cnc-formats> | XMI reading |
