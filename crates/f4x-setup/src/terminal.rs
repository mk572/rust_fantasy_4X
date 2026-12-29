//! The setup in a terminal.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use f4x_extract::paths::Roots;
use f4x_lang::text::Args;
use f4x_setup::flow::{self, Job, MusicChoice, Stopped, Ui};
use f4x_setup::roms;
use f4x_setup::say::Say;

use crate::net::Http;

/// The double quote is written as a code so the text test, which pairs source quotes, is not confused.
const QUOTES: [char; 2] = ['\'', '\u{22}'];

struct Terminal<'a> {
    say: &'a Say,
}

impl Terminal<'_> {
    fn line(&self, prompt: String) -> Option<String> {
        print!("{prompt}");
        io::stdout().flush().ok()?;
        let mut line = String::new();
        io::stdin().lock().read_line(&mut line).ok()?;
        Some(line.trim().trim_matches(QUOTES).replace("\\ ", " "))
    }
}

impl Ui for Terminal<'_> {
    fn welcome(&mut self, _folder: &Path) -> bool {
        true
    }

    fn choose_folder(&mut self, _start: Option<&Path>) -> Option<PathBuf> {
        let text = self.line(self.say.plain("setup.ask_folder"))?;
        (!text.is_empty()).then(|| PathBuf::from(text))
    }

    fn try_again(&mut self, problem: &str) -> bool {
        eprintln!("{problem}");
        false
    }

    fn problem(&mut self, text: &str) {
        eprintln!("{text}");
    }

    fn music(&mut self) -> MusicChoice {
        let args = Args::new()
            .text("size", megabytes(roms::ZIP_BYTES))
            .text("page", roms::SOURCE_PAGE);
        match self.line(self.say.get("setup.ask_music", &args)) {
            Some(answer) if answer.eq_ignore_ascii_case("d") => MusicChoice::Download,
            Some(answer) if !answer.is_empty() => MusicChoice::Folder(PathBuf::from(answer)),
            _ => MusicChoice::Skip,
        }
    }
}

pub fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_000_000.0)
}

pub fn run(say: &Say, roots: &Roots, args: crate::Args_) -> Result<(), String> {
    let mut ui = Terminal { say };
    let folder = match flow::choose_original(&mut ui, say, &roots.data, args.game) {
        Ok(folder) => folder,
        Err(Stopped::Cancelled) => return Err(say.plain("setup.no_folder")),
        Err(Stopped::Declined(_)) => return Err(String::new()),
    };
    println!(
        "{}",
        say.get(
            "setup.found",
            &Args::new().text("path", folder.display().to_string())
        )
    );
    println!("{}", say.plain("setup.complete"));
    if args.check_only {
        return Ok(());
    }
    let windows = flow::choose_windows(say, &folder, args.windows)?;
    let warlord = flow::choose_warlord(say, windows.as_deref(), args.warlord)?;
    let plan = match flow::choose_music(&mut ui, say, &roots.data, args.music) {
        Ok(plan) => plan,
        Err(Stopped::Cancelled) => return Err(say.plain("setup.no_folder")),
        Err(Stopped::Declined(_)) => return Err(String::new()),
    };
    let target = flow::target(&roots.data);
    println!(
        "{}",
        say.get(
            "setup.target",
            &Args::new().text("folder", target.display().to_string())
        )
    );
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let job = Job {
        say,
        original: &folder,
        data: &roots.data,
        game: &roots.game,
        music: plan,
        windows: windows.as_deref(),
        warlord: warlord.as_deref(),
        fetch: &Http,
        exe: &exe,
    };
    let done = flow::run(&job, &mut |sentence| println!("{sentence}"))?;
    println!("{done}");
    Ok(())
}
