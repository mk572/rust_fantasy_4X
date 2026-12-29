# Installers

Players download a **prebuilt game** plus a **setup program, `f4x-setup`**, which imports from their own copy of
the original. No compiling, Python, `oggenc` or ReMoM on the player's machine; the game reads no text of the
original. Platforms: macOS Apple silicon and Linux x86_64 (player steps: `install-mac.md`,
`install-linux.md`). Intel Mac maybe later; Windows has never been built.

## 3. Constraints

### 3.1 Nothing original is distributed
The setup runs on the player's machine and uploads nothing. Accepted exceptions are embedded in the binary
(section 10).

### 3.2 The MT-32 ROMs
Roland's copyrighted firmware, never shipped. The setup downloads them from the Internet Archive item named in
the README only after an interactive confirmation that names files, source, size and the player's
responsibility; the two files (new revision) are checked against pinned SHA-256. "I have them" is an equal
path; music is optional. `--yes` never accepts the download.

### 3.3 Licences
The game and setup are CC0. `mt32-rs` is LGPL, so the renderer is a separate program, `f4x-music`
(`tools/xmi-play`), started as a child process and shipped with its licence and source note; nothing else links
it.

### 3.4 Encoding
`vorbis_rs` (libvorbis) in the extractor and renderer.

### 3.5 Where the game finds its files

| OS | Data folder (saves, imported art and audio, ROMs) | Shipped files |
|---|---|---|
| macOS | `~/Library/Application Support/Fantasy4X/` | inside the `.app` |
| Linux | `$XDG_DATA_HOME/fantasy4x/` | beside the binary |

`f4x_extract::paths` does this; `--data DIR` overrides; a checkout uses the working directory.

## 6. Design

### 6.1 Parts
`f4x-client` (the game), `f4x-extract` (reading the original), `crates/f4x-setup` (the setup), `f4x-music`.
The client does not link the import code.

### 6.2 What the setup does
1. Find the original (a folder, or one level below, with the 101 `.LBX` files by name and header). Any store's
   copy that passes is accepted; only Steam is verified.
2. Extract pictures and audio in staging folders that replace the old ones only when finished; refuse to write
   through a symlink.
3. Music (optional): ROMs from `data/roms` or a download, then `f4x-music`.
4. The sounds of Caster of Magic for Windows (optional): from `--windows DIR`, else from a folder that lies beside the
   original's (as Steam puts them), without a question. A failure is reported and stops nothing.
5. The pictures and music of the two Casters of Magic and of Warlord (optional), into `<data>/assets-local/mods/<mod>/`, a
   folder for each mod, so that a later run without the copies keeps them. They come from the folder of step 4, from
   Warlord's (`--warlord DIR`, else a folder inside the Windows version's) and from the Caster of Magic DLC for DOS (`--dlc DIR`,
   else a folder beside the original or the Windows version, known by its `CASTEROFMAGIC.HTML`). Which file is which picture
   or song is in `f4x-client/extract/tables/mod_art.tsv` and, for the DLC, `dlc_art.tsv`. The scenes Warlord has no picture
   of its wizard for are composed in the shape of an original wizard's (`mod_wizard.rs`). In a checkout
   `f4x-extract mod-art FOLDER...` writes the same into `mods/<mod>/assets-local/`.
6. Report what was done and what failed.

### 6.4 Command line
`f4x-setup [--cli] [--game DIR] [--data DIR] [--check] [--roms DIR] [--download-roms] [--no-music] [--windows DIR] [--warlord DIR] [--dlc DIR]`

### 6.5 Packaging
| Platform | Script | Artifact |
|---|---|---|
| macOS arm64 | `scripts/make_app.sh --dist` | unsigned `Fantasy4X.app` and `Fantasy 4X Setup.app` in a dmg and zip |
| Linux x86_64 | `scripts/make_linux.sh` | `tar.gz` |

`.github/workflows/release.yml` runs on a tag `vX.Y.Z`: checks the tag against `Cargo.toml`, tests, builds,
publishes a GitHub release with checksums (pre-release while 0.x). No developer account or signing.

### 6.7 First start
An installed game with no art, started by a person, offers *Set up now*, *Not now* or *Don't ask again*
(macOS dialog; `zenity` on Linux).

## 10. What the binary and package carry

Embedded (our choice, in the repository): fonts, text-free buttons, battlefield river pictures, gem diamonds,
bookshelves, city grid tiles, neutral-race and summon art. Shipped as files: the `content/` folders of def, lang
and client, and the mods without their local pictures. Written locally by the setup, never shipped:
`assets-local/` (without unused pictures, XMI sources, reports) and `roms/`.

The console cheats and `--shot` flags stay in the game. Not shipped: scripts, docs, tests, tools, the learning
crates, `f4x-ai-ref`, `reference/`.
