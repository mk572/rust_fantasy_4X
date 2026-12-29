//! `f4x-extract`: read the original game's files and write the client's local assets.

// `docs/rust_coding_rules.md`, "Safe coding". Tests may.
#![cfg_attr(
    not(test),
    warn(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::let_underscore_must_use,
        clippy::unused_result_ok
    )
)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use f4x_extract::{
    art, audio, font_tool, mod_art, pack_build, paths, refile, screens, spell_art, symbol_font,
    unit_art, windows_sound, wizard_art,
};

type TableSet = (
    Vec<unit_art::UnitArt>,
    spell_art::SpellArt,
    Vec<wizard_art::WizardArt>,
);

const USAGE: &str = "usage:
  f4x-extract art <game-dir> [out-dir] [--loose]
                                          decode the original game's pictures, into sprite packs (--loose:
                                          leave them as PNG files; default out: assets-local/art)
  f4x-extract audio <game-dir> [out-dir]  the original's effects as OGG, its music
                                          as XMI (default out: assets-local/audio)
  f4x-extract windows-audio <game-dir> [out-dir]
                                          the songs and effects of Caster of Magic for Windows as OGG,
                                          under the original's names (default out: assets-local/audio-windows)
  f4x-extract mod-art <folder>...  (Caster of Magic for Windows, Warlord, the Caster of Magic DLC, or folders with them)
                                          the pictures of spells of Caster of Magic for Windows and of the
                                          Warlord mod, into the assets-local folder of each mod (default
                                          mods-dir: mods)
  f4x-extract pack [root] [--keep] [--only FOLDER]
                                          put the loose pictures under root (default: assets-local) into
                                          sprite packs, one per folder (units by race), and write packs.tsv;
                                          --keep leaves the loose files
  f4x-extract unpack [root]               the reverse: every pack back to loose PNG files, for the scripts
                                          that make or change pictures (pack again afterwards)
  f4x-extract symbol-font [root]          the symbol font (city resources, realms) from the extracted
                                          pictures, as art/fonts/bmfont/symbols.fnt and .png (default
                                          root: assets-local; docs/fonts.md)
  f4x-extract refile [out-dir]            move already extracted pictures to where `art` would put them
                                          now (default: assets-local/art)
  f4x-extract font-chars | font-coverage | font-bmfont
                                          the characters the text uses, what a font lacks, a TrueType font
                                          as a BMFont (run one without arguments for its usage; docs/fonts.md)
Which element each picture belongs to is read from the extractor's own tables (crates/f4x-client/extract/tables/).";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = |i: usize, default: &str| {
        args.get(i)
            .map_or_else(|| PathBuf::from(default), PathBuf::from)
    };
    let result = match args.first().map(String::as_str) {
        Some("art") => match args.get(1) {
            Some(game) => tables().and_then(|(units, spells, wizards)| {
                let out = dir(2, "assets-local/art");
                art::extract(&PathBuf::from(game), &out, &units, &spells, &wizards)?;
                if args.iter().any(|a| a == "--loose") {
                    return Ok(());
                }
                let root = out.parent().unwrap_or(Path::new("."));
                let r = pack_build::pack_tree(
                    root,
                    &paths::game_file("crates/f4x-def/content"),
                    false,
                )?;
                println!("{} sprite packs ({} pictures)", r.packs, r.pictures);
                let fnt = symbol_font::write_symbol_font(root)?;
                println!("symbol font: {}", fnt.display());
                Ok(())
            }),
            None => Err(USAGE.to_string()),
        },
        Some("symbol-font") => {
            let root = dir(1, "assets-local");
            symbol_font::write_symbol_font(&root).map(|fnt| println!("{}", fnt.display()))
        }
        Some("audio") => match args.get(1) {
            Some(game) => audio::extract(&PathBuf::from(game), &dir(2, "assets-local/audio")),
            None => Err(USAGE.to_string()),
        },
        Some("windows-audio") => match args.get(1) {
            Some(game) => {
                let out = dir(2, "assets-local/audio-windows");
                let game = PathBuf::from(game);
                let folder = windows_sound::find(&game).unwrap_or(game);
                windows_sound::extract(&folder, &out, &mut |_, _| {})
                    .map(|n| println!("{n} songs and effects -> {}", out.display()))
            }
            None => Err(USAGE.to_string()),
        },
        Some("mod-art") if args.len() > 1 => {
            let given: Vec<PathBuf> = args.iter().skip(1).map(PathBuf::from).collect();
            let first =
                |find: &dyn Fn(&Path) -> Option<PathBuf>| given.iter().find_map(|g| find(g));
            let copies = mod_art::Copies {
                windows: first(&windows_sound::find),
                warlord: first(&mod_art::find_warlord),
                dlc: first(&mod_art::find_dlc),
            };
            let home = |of_mod: &str| Path::new("mods").join(of_mod).join("assets-local");
            mod_art::import(&copies, None, Path::new("assets-local/.mods.new"), &home)
                .map(|n| println!("{n} pictures and songs -> mods"))
        }
        Some("pack") => {
            let at = args.iter().position(|a| a == "--only");
            let only = at.and_then(|i| args.get(i + 1)).map(String::as_str);
            let root = args
                .iter()
                .enumerate()
                .skip(1)
                .find(|&(i, a)| !a.starts_with("--") && at.is_none_or(|at| i != at + 1))
                .map_or_else(|| PathBuf::from("assets-local"), |(_, a)| PathBuf::from(a));
            let keep = args.iter().any(|a| a == "--keep");
            pack_build::pack_folder(
                &root,
                &paths::game_file("crates/f4x-def/content"),
                keep,
                only,
            )
            .map(|r| {
                println!(
                    "{} packs, {} pictures, {} KB of PNG files became {} KB",
                    r.packs,
                    r.pictures,
                    r.bytes_before / 1024,
                    r.bytes_after / 1024
                );
            })
        }
        Some("unpack") => {
            let root = dir(1, "assets-local");
            pack_build::unpack_tree(&root).map(|n| println!("{n} pictures written as files"))
        }
        Some("refile") => tables().and_then(|(units, spells, wizards)| {
            let placer = screens::Placer::new(screens::rules()?, &units, &spells, &wizards);
            let moved = refile::refile(&dir(1, "assets-local/art"), &placer)?;
            println!("moved {moved} pictures");
            Ok(())
        }),
        Some(command @ ("font-chars" | "font-coverage" | "font-bmfont")) => {
            font_tool::run(command, &args[1..])
        }
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::FAILURE
        }
    }
}

fn tables() -> Result<TableSet, String> {
    Ok((
        unit_art::shipped()?,
        spell_art::shipped()?,
        wizard_art::shipped()?,
    ))
}
