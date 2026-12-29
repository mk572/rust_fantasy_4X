//! `f4x-setup`: the setup program, in windows or with `--cli` in the terminal
//! (`docs/installer-design.md`).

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

mod gui;
mod net;
mod terminal;

use std::path::PathBuf;
use std::process::ExitCode;

use f4x_extract::mod_art::Copies;
use f4x_extract::paths;
use f4x_lang::text::Args;
use f4x_setup::flow::MusicChoice;
use f4x_setup::say::Say;

#[derive(Debug)]
struct Args_ {
    cli: bool,
    game: Option<PathBuf>,
    data: Option<PathBuf>,
    check_only: bool,
    music: Option<MusicChoice>,
    copies: Copies,
}

#[derive(Debug)]
enum CommandLine {
    Help,
    Unknown(String),
    NeedsFolder(String),
}

fn parse(args: impl Iterator<Item = String>) -> Result<Args_, CommandLine> {
    let mut parsed = Args_ {
        cli: false,
        game: None,
        data: None,
        check_only: false,
        music: None,
        copies: Copies::default(),
    };
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--cli" => parsed.cli = true,
            "--check" => parsed.check_only = true,
            "--no-music" => parsed.music = Some(MusicChoice::Skip),
            "--download-roms" => parsed.music = Some(MusicChoice::Download),
            "--game" | "--data" | "--roms" | "--windows" | "--warlord" | "--dlc" => {
                let folder = args.next().ok_or(CommandLine::NeedsFolder(arg.clone()))?;
                match arg.as_str() {
                    "--game" => parsed.game = Some(folder.into()),
                    "--data" => parsed.data = Some(folder.into()),
                    "--windows" => parsed.copies.windows = Some(folder.into()),
                    "--warlord" => parsed.copies.warlord = Some(folder.into()),
                    "--dlc" => parsed.copies.dlc = Some(folder.into()),
                    _ => parsed.music = Some(MusicChoice::Folder(folder.into())),
                }
            }
            "-h" | "--help" => return Err(CommandLine::Help),
            _ => return Err(CommandLine::Unknown(arg)),
        }
    }
    Ok(parsed)
}

fn roots(data: Option<&std::path::Path>) -> Result<paths::Roots, String> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let env = |name: &str| std::env::var(name).ok();
    let mut roots = paths::locate(&paths::Inputs {
        os: paths::Os::current(),
        cwd: &cwd,
        exe: &exe,
        env: &env,
        data_override: data,
    })?;
    roots.game = std::fs::canonicalize(&roots.game).unwrap_or(roots.game);
    Ok(roots)
}

fn run() -> Result<(), String> {
    let parsed = parse(std::env::args().skip(1));
    // The messages come from the game's own files, so the folders come first.
    let roots_result = roots(parsed.as_ref().ok().and_then(|a| a.data.as_deref()));
    let roots = roots_result?;
    let say = Say::load(&roots.game)?;
    let args = match parsed {
        Ok(args) => args,
        Err(CommandLine::Help) => return Err(say.plain("setup.usage")),
        Err(CommandLine::Unknown(option)) => {
            let sentence = say.get("setup.err_option", &Args::new().text("option", option));
            return Err(format!("{sentence}\n\n{}", say.plain("setup.usage")));
        }
        Err(CommandLine::NeedsFolder(option)) => {
            let sentence = say.get("setup.err_value", &Args::new().text("option", option));
            return Err(format!("{sentence}\n\n{}", say.plain("setup.usage")));
        }
    };
    if args.cli || args.game.is_some() || args.check_only {
        terminal::run(&say, &roots, args)
    } else {
        gui::run(say, roots, args.copies)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            // An empty message: the problem was already shown.
            if !message.is_empty() {
                eprintln!("{message}");
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<Args_, CommandLine> {
        parse(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn no_option_asks_for_the_windows() {
        let a = parsed(&[]).expect("no option is fine");
        assert!(!a.cli && !a.check_only);
        assert!(a.game.is_none() && a.data.is_none() && a.music.is_none());
    }

    #[test]
    fn each_switch_sets_only_its_own_field() {
        let a = parsed(&["--cli"]).expect("--cli");
        assert!(a.cli && !a.check_only && a.music.is_none());
        let a = parsed(&["--check"]).expect("--check");
        assert!(a.check_only && !a.cli && a.music.is_none());
        let a = parsed(&["--no-music"]).expect("--no-music");
        assert_eq!(a.music, Some(MusicChoice::Skip));
        assert!(!a.cli && !a.check_only);
        let a = parsed(&["--download-roms"]).expect("--download-roms");
        assert_eq!(a.music, Some(MusicChoice::Download));
    }

    #[test]
    fn a_folder_option_takes_the_next_word_into_its_own_field() {
        let a = parsed(&["--game", "g"]).expect("--game");
        assert_eq!(a.game, Some(PathBuf::from("g")));
        assert!(a.data.is_none() && a.music.is_none());
        let a = parsed(&["--data", "d"]).expect("--data");
        assert_eq!(a.data, Some(PathBuf::from("d")));
        assert!(a.game.is_none() && a.music.is_none());
        let a = parsed(&["--roms", "r"]).expect("--roms");
        assert_eq!(a.music, Some(MusicChoice::Folder(PathBuf::from("r"))));
        assert!(a.game.is_none() && a.data.is_none() && a.copies.windows.is_none());
        let a = parsed(&["--windows", "w"]).expect("--windows");
        assert_eq!(a.copies.windows, Some(PathBuf::from("w")));
        assert!(a.game.is_none() && a.data.is_none() && a.music.is_none());
    }

    #[test]
    fn options_combine_and_the_last_music_answer_wins() {
        let a = parsed(&["--cli", "--game", "g", "--no-music", "--download-roms"]).expect("a mix");
        assert!(a.cli);
        assert_eq!(a.game, Some(PathBuf::from("g")));
        assert_eq!(a.music, Some(MusicChoice::Download));
    }

    #[test]
    fn a_folder_option_without_its_folder_is_named() {
        for option in [
            "--game",
            "--data",
            "--roms",
            "--windows",
            "--warlord",
            "--dlc",
        ] {
            match parsed(&[option]) {
                Err(CommandLine::NeedsFolder(o)) => assert_eq!(o, option),
                _ => panic!("{option} with no folder must name the option"),
            }
        }
    }

    #[test]
    fn help_and_unknown_options_stop_the_parse() {
        for option in ["-h", "--help"] {
            assert!(matches!(parsed(&["--cli", option]), Err(CommandLine::Help)));
        }
        match parsed(&["--bogus"]) {
            Err(CommandLine::Unknown(o)) => assert_eq!(o, "--bogus"),
            _ => panic!("an unknown option is named"),
        }
    }
}
