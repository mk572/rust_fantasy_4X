//! An `App` for the tests of click flows: the real content and a game, no window and no pictures.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::text::Texts;
use f4x_core::world::setting::SettingsDef;

use crate::spell_art::SpellArt;
use crate::unit_art::UnitArt;
use crate::wizard_art::WizardArt;

use crate::art::Art;
use crate::view::App;

pub(crate) const MODS: &str = "../../mods";
pub(crate) const CONTENT: &str = "../f4x-def/content";
pub(crate) const CLIENT_CONTENT: &str = "content";
pub(crate) const LANG_CONTENT: &str = "../f4x-lang/content";

pub(crate) mod shipped {
    use super::*;

    pub(crate) use f4x_def::testdir::shipped as content;

    fn version_mod() -> PathBuf {
        f4x_def::testdir::shipped_version_dir()
            .parent()
            .map(Path::to_path_buf)
            .expect("the version mod's folder")
    }

    pub(crate) fn texts() -> &'static Texts {
        static CELL: OnceLock<Texts> = OnceLock::new();
        CELL.get_or_init(|| {
            let version = version_mod();
            crate::text::load_texts(&[version.as_path(), Path::new(LANG_CONTENT)], "en")
                .expect("the shipped texts load")
        })
    }

    pub(crate) fn settings() -> &'static SettingsDef {
        static CELL: OnceLock<SettingsDef> = OnceLock::new();
        CELL.get_or_init(|| {
            f4x_def::load::load_settings(&[Path::new(CONTENT)]).expect("the shipped settings load")
        })
    }

    pub(crate) fn version_settings() -> &'static SettingsDef {
        f4x_def::testdir::version_settings()
    }

    pub(crate) fn version_texts() -> &'static Texts {
        static CELL: OnceLock<Texts> = OnceLock::new();
        CELL.get_or_init(|| {
            let mods: Vec<PathBuf> = std::fs::read_dir(MODS)
                .expect("the mods")
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|d| d.join("mod.ron").is_file())
                .collect();
            let mut dirs: Vec<&Path> = mods.iter().map(PathBuf::as_path).collect();
            dirs.push(Path::new(LANG_CONTENT));
            crate::text::load_texts(&dirs, "en").expect("the texts load")
        })
    }

    pub(crate) fn spell_art() -> &'static SpellArt {
        static CELL: OnceLock<SpellArt> = OnceLock::new();
        CELL.get_or_init(|| {
            crate::spell_art::load_spell_art(&[Path::new(CLIENT_CONTENT)])
                .expect("the shipped spell art loads")
        })
    }

    pub(crate) fn wizard_art() -> &'static Vec<WizardArt> {
        static CELL: OnceLock<Vec<WizardArt>> = OnceLock::new();
        CELL.get_or_init(|| {
            crate::wizard_art::load_wizard_art(&[Path::new(CLIENT_CONTENT)])
                .expect("the shipped wizard art loads")
        })
    }

    pub(crate) fn names() -> &'static crate::names::Names {
        static CELL: OnceLock<crate::names::Names> = OnceLock::new();
        CELL.get_or_init(|| {
            let version = version_mod();
            crate::names::Names::load(&[version.as_path(), Path::new(LANG_CONTENT)], "en")
                .expect("the shipped names load")
        })
    }

    pub(crate) fn help() -> &'static f4x_def::help::Help {
        static CELL: OnceLock<f4x_def::help::Help> = OnceLock::new();
        CELL.get_or_init(|| {
            let version = version_mod();
            f4x_def::load::load_help(
                &[
                    version.as_path(),
                    Path::new(LANG_CONTENT),
                    Path::new(CLIENT_CONTENT),
                ],
                "en",
            )
            .map_err(|e| e.to_string())
            .and_then(f4x_lang::symbol::expand_help)
            .expect("the shipped help loads")
        })
    }

    pub(crate) fn icon_art() -> &'static crate::icon_art::IconArt {
        static ART: OnceLock<crate::icon_art::IconArt> = OnceLock::new();
        ART.get_or_init(|| {
            crate::icon_art::load_icon_art(&[Path::new(CLIENT_CONTENT)])
                .expect("the shipped icon art loads")
        })
    }

    pub(crate) fn race_art() -> &'static Vec<crate::race_art::RaceArt> {
        static ART: OnceLock<Vec<crate::race_art::RaceArt>> = OnceLock::new();
        ART.get_or_init(|| {
            crate::race_art::load_race_art(&[Path::new(CLIENT_CONTENT)])
                .expect("the shipped race art")
        })
    }

    pub(crate) fn unit_art() -> &'static Vec<UnitArt> {
        static CELL: OnceLock<Vec<UnitArt>> = OnceLock::new();
        CELL.get_or_init(|| {
            crate::unit_art::load_unit_art(&[Path::new(CLIENT_CONTENT)])
                .expect("the shipped unit art loads")
        })
    }
}

impl App {
    pub(crate) fn for_test() -> App {
        Self::for_test_with(shipped::content().clone())
    }

    pub(crate) fn for_test_with(
        content: impl Into<std::sync::Arc<f4x_def::content::Content>>,
    ) -> App {
        Self::for_test_in(content, PathBuf::from("no-art-in-tests"))
    }

    pub(crate) fn for_test_with_art() -> Option<App> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets-local/art");
        dir.is_dir()
            .then(|| Self::for_test_in(shipped::content().clone(), dir))
    }

    pub(crate) fn for_test_with_art_dir(dir: PathBuf) -> App {
        Self::for_test_in(shipped::content().clone(), dir)
    }

    fn for_test_in(
        content: impl Into<std::sync::Arc<f4x_def::content::Content>>,
        art_dir: PathBuf,
    ) -> App {
        crate::gfx::headless::on();
        let art = Art::load(
            art_dir,
            shipped::spell_art().clone(),
            shipped::unit_art().clone(),
            shipped::wizard_art().clone(),
            shipped::icon_art().clone(),
            shipped::race_art().clone(),
        );
        let mut app = App::new(
            content,
            shipped::names().clone(),
            shipped::texts().clone(),
            art,
            1,
        )
        .expect("a new game starts on the shipped content");
        app.content_dir = PathBuf::from(CONTENT);
        app.mods_root = PathBuf::from(MODS);
        app.client_dir = PathBuf::from(CLIENT_CONTENT);
        app.lang_dir = PathBuf::from(LANG_CONTENT);
        app.autosave = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/saves/autosave.save");
        let dir = f4x_def::testdir::TestDir::new("client-player");
        app.player_dir = dir.to_path_buf();
        app.test_dir = Some(dir);
        app
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Input;
    use crate::view::HUMAN;
    use macroquad::prelude::KeyCode;

    #[test]
    fn the_resign_question_stays_until_a_key_answers_it() {
        let mut app = App::for_test();
        assert!(app.resign_answer(&Input::default()));
        assert!(app.resign_answer(&Input::key(KeyCode::A)));
        for key in [KeyCode::Escape, KeyCode::N, KeyCode::Enter] {
            assert!(!app.resign_answer(&Input::key(key)), "{key:?}");
        }
    }

    #[test]
    fn what_a_city_of_a_player_never_met_does_is_no_news() -> Result<(), Box<dyn std::error::Error>>
    {
        use f4x_core::city::production::ProductionItem;
        use f4x_core::world::Event;
        let mut app = App::for_test();
        let (mine, theirs, other) = {
            let cities = app.game.economy().cities();
            let of = |p| {
                cities
                    .iter()
                    .find(|(_, c, _)| c.owner == p)
                    .map(|&(e, ..)| e)
            };
            let rival = app
                .game
                .player_ids()
                .into_iter()
                .find(|&p| p != HUMAN && app.game.is_wizard(p))
                .ok_or("no rival")?;
            (of(HUMAN), of(rival), rival)
        };
        let (mine, theirs) = (
            mine.ok_or("no city of the human")?,
            theirs.ok_or("no city")?,
        );
        let item = ProductionItem::Housing;
        let news = |app: &App, city| app.concerns_human(&Event::ProductionCompleted { city, item });
        assert!(news(&app, mine), "your own city");
        assert!(!app.game.have_met(HUMAN, other));
        assert!(!news(&app, theirs), "a player never met");
        app.game.make_contact(HUMAN, other);
        assert!(news(&app, theirs), "a player met");
        Ok(())
    }

    #[test]
    fn y_closes_the_resign_question_but_the_rules_refuse_while_the_fortress_stands() {
        let mut app = App::for_test();
        assert!(!app.resign_answer(&Input::key(KeyCode::Y)));
        assert_eq!(app.game.player(HUMAN).and_then(|p| p.defeated_by()), None);
    }
}

#[cfg(test)]
mod spike {
    use super::*;
    #[test]
    fn spike_frame() {
        let mut app = App::for_test();
        app.frame(&crate::input::Input::default());
        let draws = crate::gfx::headless::take_draws();
        eprintln!("{} draws", draws.len());
    }
}
