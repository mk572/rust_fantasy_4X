//! The first start: a player who has no pictures yet is offered the setup program
//! (`docs/installer-design.md` 6.7, step 9).

use std::path::{Path, PathBuf};
use std::process::Command;

use f4x_extract::paths::Os;
use f4x_lang::text::{Args, Texts};

const DECLINED: &str = ".setup-declined";
const ART: &str = "assets-local/art";
const SETUP_APP: &str = "Fantasy 4X Setup.app";
const SETUP_PROGRAM: &str = "f4x-setup";

pub struct Facts<'a> {
    pub game: &'a Path,
    pub data: &'a Path,
    pub automated: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Nothing,
    Offer,
}

pub fn decide(facts: &Facts) -> Decision {
    let installed = facts.game != facts.data;
    let has_art = facts.data.join(ART).is_dir();
    let declined = facts.data.join(DECLINED).exists();
    if installed && !has_art && !declined && !facts.automated {
        Decision::Offer
    } else {
        Decision::Nothing
    }
}

pub fn find_setup(exe: &Path, os: Os, applications: &Path) -> Option<PathBuf> {
    let candidates: Vec<PathBuf> = match os {
        Os::Mac => {
            let beside = exe.ancestors().nth(4).map(|dir| dir.join(SETUP_APP));
            beside
                .into_iter()
                .chain([applications.join(SETUP_APP)])
                .collect()
        }
        Os::Windows | Os::Linux => exe
            .parent()
            .map(|dir| dir.join(SETUP_PROGRAM))
            .into_iter()
            .collect(),
    };
    candidates.into_iter().find(|p| p.exists())
}

#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Setup,
    Later,
    Never,
}

pub fn parse_answer(output: &str, texts: &Texts) -> Answer {
    let button = output.trim().rsplit(':').next().unwrap_or("").trim();
    if button == texts.get("first_run.setup", &Args::new()) {
        Answer::Setup
    } else if button == texts.get("first_run.never", &Args::new()) {
        Answer::Never
    } else {
        Answer::Later
    }
}

fn script_string(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

pub fn dialog_script(texts: &Texts) -> String {
    let get = |key: &str| script_string(&texts.get(key, &Args::new()));
    format!(
        "display dialog \"{}\" with title \"{}\" buttons {{\"{}\", \"{}\", \"{}\"}} default button \"{}\"",
        get("first_run.ask"),
        get("first_run.title"),
        get("first_run.never"),
        get("first_run.later"),
        get("first_run.setup"),
        get("first_run.setup"),
    )
}

pub fn offer(facts: &Facts, exe: &Path, os: Os, texts: &Texts) -> bool {
    if decide(facts) != Decision::Offer {
        return false;
    }
    let applications = Path::new("/Applications");
    let Some(setup) = find_setup(exe, os, applications) else {
        eprintln!("{}", texts.get("first_run.no_setup", &Args::new()));
        return false;
    };
    let Some(answer) = ask(os, texts) else {
        eprintln!("{}", texts.get("first_run.hint", &Args::new()));
        return false;
    };
    match answer {
        Answer::Later => false,
        Answer::Never => {
            if let Err(e) = std::fs::write(facts.data.join(DECLINED), b"") {
                let why = Args::new().text("why", e.to_string());
                eprintln!("{}", texts.get("first_run.err_never", &why));
            }
            false
        }
        Answer::Setup => match launch(os, &setup) {
            Ok(()) => true,
            Err(e) => {
                let why = e.to_string();
                eprintln!(
                    "{}",
                    texts.get("first_run.err_start", &Args::new().text("why", why))
                );
                false
            }
        },
    }
}

fn launch(os: Os, setup: &Path) -> std::io::Result<()> {
    match os {
        Os::Mac => Command::new("open").arg(setup).spawn().map(|_| ()),
        Os::Windows | Os::Linux => Command::new(setup).spawn().map(|_| ()),
    }
}

fn ask(os: Os, texts: &Texts) -> Option<Answer> {
    let get = |key: &str| texts.get(key, &Args::new());
    match os {
        Os::Mac => {
            let out = Command::new("osascript")
                .arg("-e")
                .arg(dialog_script(texts))
                .output();
            Some(match out {
                Ok(out) if out.status.success() => {
                    parse_answer(&String::from_utf8_lossy(&out.stdout), texts)
                }
                _ => Answer::Later,
            })
        }
        Os::Linux => {
            let out = Command::new("zenity")
                .args(["--question", "--no-markup", "--title"])
                .arg(get("first_run.title"))
                .arg("--text")
                .arg(get("first_run.ask"))
                .arg("--ok-label")
                .arg(get("first_run.setup"))
                .arg("--cancel-label")
                .arg(get("first_run.later"))
                .arg("--extra-button")
                .arg(get("first_run.never"))
                .output()
                .ok()?;
            Some(zenity_answer(
                out.status.success(),
                &String::from_utf8_lossy(&out.stdout),
                texts,
            ))
        }
        Os::Windows => None,
    }
}

pub fn zenity_answer(ok: bool, printed: &str, texts: &Texts) -> Answer {
    if ok {
        Answer::Setup
    } else if printed.trim() == texts.get("first_run.never", &Args::new()) {
        Answer::Never
    } else {
        Answer::Later
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_lang::text::load_texts;
    use std::fs;

    fn texts() -> Texts {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../f4x-lang/content");
        load_texts(&[dir.as_path()], "en").expect("the shipped messages load")
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("f4x_first_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_an_installed_game_without_pictures_asks() {
        let (game, data) = (temp("game"), temp("data"));
        let ask = |g: &Path, automated| {
            decide(&Facts {
                game: g,
                data: &data,
                automated,
            })
        };
        assert_eq!(ask(&game, false), Decision::Offer);
        assert_eq!(ask(&data, false), Decision::Nothing);
        assert_eq!(ask(&game, true), Decision::Nothing);
        fs::create_dir_all(data.join(ART)).unwrap();
        assert_eq!(ask(&game, false), Decision::Nothing);
        fs::remove_dir_all(data.join("assets-local")).unwrap();
        fs::write(data.join(DECLINED), b"").unwrap();
        assert_eq!(ask(&game, false), Decision::Nothing);
    }

    #[test]
    fn the_setup_is_found_beside_the_game_app_or_in_applications() {
        let dir = temp("find");
        let exe = dir.join("Fantasy4X.app/Contents/MacOS/f4x-client");
        let apps = dir.join("Applications");
        assert_eq!(find_setup(&exe, Os::Mac, &apps), None);
        fs::create_dir_all(apps.join(SETUP_APP)).unwrap();
        assert_eq!(find_setup(&exe, Os::Mac, &apps), Some(apps.join(SETUP_APP)));
        fs::create_dir_all(dir.join(SETUP_APP)).unwrap();
        assert_eq!(find_setup(&exe, Os::Mac, &apps), Some(dir.join(SETUP_APP)));
        let program = dir.join("f4x-client");
        assert_eq!(find_setup(&program, Os::Linux, &apps), None);
        fs::write(dir.join(SETUP_PROGRAM), b"").unwrap();
        assert_eq!(
            find_setup(&program, Os::Linux, &apps),
            Some(dir.join(SETUP_PROGRAM))
        );
    }

    #[test]
    fn the_answers_are_read_from_the_buttons() {
        let t = texts();
        assert_eq!(
            parse_answer("button returned:Set up now\n", &t),
            Answer::Setup
        );
        assert_eq!(parse_answer("button returned:Not now", &t), Answer::Later);
        assert_eq!(
            parse_answer("button returned:Don't ask again", &t),
            Answer::Never
        );
        assert_eq!(parse_answer("", &t), Answer::Later);
    }

    #[test]
    fn zenity_answers_are_read_from_the_exit_and_the_printed_label() {
        let t = texts();
        assert_eq!(zenity_answer(true, "", &t), Answer::Setup);
        assert_eq!(zenity_answer(false, "Don't ask again\n", &t), Answer::Never);
        assert_eq!(zenity_answer(false, "", &t), Answer::Later);
    }

    #[test]
    fn the_dialog_script_has_the_confirming_button_last_and_escapes_text() {
        let script = dialog_script(&texts());
        assert!(
            script.contains("buttons {\"Don't ask again\", \"Not now\", \"Set up now\"}"),
            "{script}"
        );
        assert!(script.contains("default button \"Set up now\""));
        assert!(!script.contains('\n'), "newlines are written as \\n");
        assert_eq!(script_string("a \"b\" \\ c\nd"), "a \\\"b\\\" \\\\ c\\nd");
    }
}
