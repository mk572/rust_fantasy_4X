//! Everything the mods change, read in one step from a list of mod folders (task 1012): the content, the
//! texts, the names, the help, the client's tables, the event sentences, the pictures' and sounds'
//! folders. The start of the client and the mods screen both use it, so a change of mods applies at once;
//! it returns the new state whole or says what failed, and the old state stays until it is installed.

use std::path::{Path, PathBuf};

use crate::asset_check::Tables;
use crate::issue_screen::{self, Row};
use crate::text::Texts;
use crate::view::App;
use f4x_def::content::Content;
use f4x_def::issue::ContentIssue;
use f4x_def::modding::{ModList, Pair, Part, GAME_VERSION};

/// The folders that do not change with the mods.
#[derive(Debug, Clone)]
pub(crate) struct Env {
    /// The client's own tables (`crates/f4x-client/content`).
    pub client: PathBuf,
    /// The language files.
    pub lang: PathBuf,
    /// The game's content.
    pub content: PathBuf,
    /// The sound files of the player's tree.
    pub audio: PathBuf,
    /// The player's own files (`settings/`, `saves/`): the working folder when played.
    pub player: PathBuf,
    /// The mods the player accepted to play together although they do not say they do.
    pub accepted: Vec<Pair>,
}

/// What a load that failed says: the title and intro of the screen and its rows.
pub(crate) struct Failed {
    pub title: &'static str,
    pub intro: &'static str,
    pub rows: Vec<Row>,
}

impl Failed {
    const START: &'static str = "content_issue.title_start_refused";
    const REFUSED: &'static str = "content_issue.intro_refused";

    fn refused(rows: Vec<Row>) -> Self {
        Failed {
            title: Self::START,
            intro: Self::REFUSED,
            rows,
        }
    }

    /// A failure of one step, worded by the message `key` (it has `{why}`).
    fn other(texts: &Texts, key: &str, why: impl std::fmt::Display) -> Self {
        let words = texts.get(
            key,
            &f4x_lang::text::Args::new().text("why", why.to_string()),
        );
        Failed {
            title: "content_issue.title_other",
            intro: Self::REFUSED,
            rows: vec![issue_screen::plain_row(words)],
        }
    }

    /// The rows as one text, for a place that shows a line.
    pub(crate) fn text(&self) -> String {
        self.rows
            .iter()
            .map(|r| {
                if r.place.is_empty() {
                    r.sentence.clone()
                } else {
                    format!("{}: {}", r.place, r.sentence)
                }
            })
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// The state the mods make.
pub(crate) struct Loaded {
    pub mods: ModList,
    pub content: Content,
    pub help: f4x_def::help::Help,
    /// What the game left out and tells the player of (rows the content and the help gave up).
    pub degraded: Vec<ContentIssue>,
    pub texts: Texts,
    /// The folders of the interface's text, the winner first.
    pub lang_dirs: Vec<PathBuf>,
    /// The folders of the client's data, the winner first.
    pub client_dirs: Vec<PathBuf>,
    pub settings: crate::client_settings::ClientSettings,
    pub tables: Tables,
    /// The `assets/art` folders of the mods.
    pub mod_art: Vec<PathBuf>,
    /// The folders sounds are looked for in, the mods' first.
    pub sound_dirs: Vec<PathBuf>,
    pub event_texts: Vec<crate::event_message::EventText>,
}

/// Read everything for `mod_dirs` (in load order, the last wins) over the game's own. `base` words the
/// problems of the mod list itself: the mods' own texts are not known before it loads.
pub(crate) fn load(env: &Env, mod_dirs: &[PathBuf], base: &Texts) -> Result<Loaded, Failed> {
    let mods = ModList::load_accepting(mod_dirs, GAME_VERSION, &env.accepted).map_err(|e| {
        Failed::refused(issue_screen::rows(&e.issues, base, |file| {
            issue_screen::unloaded_mod_layer(file, base)
        }))
    })?;
    let mod_content = mods.layers(Part::Content);
    let content_dirs: Vec<&Path> = mod_content
        .iter()
        .map(PathBuf::as_path)
        .chain([env.content.as_path()])
        .collect();
    let mod_assets = mods.layers(Part::Assets);
    let mod_art: Vec<PathBuf> = mod_assets.iter().map(|d| d.join("art")).collect();
    let client_dirs: Vec<PathBuf> = mods
        .layers(Part::Client)
        .into_iter()
        .chain([env.client.clone()])
        .collect();
    let layers: Vec<&Path> = client_dirs.iter().map(PathBuf::as_path).collect();
    let settings = crate::client_settings::ClientSettings::load(&layers)
        .map_err(|e| Failed::other(base, "content_issue.client_settings_failed", e))?;
    // The text loaders add `text/<language>` to each folder: a mod's is its own folder, which has `text/`.
    let lang_dirs: Vec<PathBuf> = mods
        .layers(Part::Text)
        .into_iter()
        .filter_map(|d| d.parent().map(Path::to_path_buf))
        .chain([env.lang.clone()])
        .collect();
    let lang_layers: Vec<&Path> = lang_dirs.iter().map(PathBuf::as_path).collect();
    let language = crate::language::initial(
        &lang_layers,
        crate::language::saved(&env.player.join(crate::language::FILE)),
        &settings.language,
    );
    let texts = crate::text::load_texts(&lang_layers, &language)
        .map_err(|e| Failed::other(base, "content_issue.mod_texts_failed", e))?;
    let mut content = f4x_def::load::load_content_layers(&content_dirs).map_err(|e| {
        Failed::refused(issue_screen::rows(&e.issues, &texts, |file| {
            issue_screen::layer_name(file, &mods, &texts)
        }))
    })?;
    // A save records the mods the game is played with.
    content.mods = mods.records();
    // A help that cannot be read stops the start, as the content does. A bad topic inside a readable
    // help is left out and reported.
    let (help, help_left_out) =
        f4x_def::load::load_help_checked(&[&lang_layers[..], &layers[..]].concat(), &language)
            .map_err(|e| {
                Failed::refused(issue_screen::rows(&e.issues, &texts, |_| {
                    texts.get("content_issue.layer_shipped", &f4x_lang::text::Args::new())
                }))
            })?;
    let help = f4x_lang::symbol::expand_help(help)
        .map_err(|e| Failed::other(&texts, "content_issue.help_failed", e))?;
    let degraded: Vec<ContentIssue> = content
        .rules
        .degraded
        .iter()
        .chain(&help_left_out)
        .cloned()
        .collect();
    let tables = crate::asset_check::load_tables(&layers, &lang_layers, &content, &language)
        .map_err(|e| Failed::other(&texts, "content_issue.tables_failed", e))?;
    // The event sentences: the mods' over the game's, in the player's language, or in English where
    // no layer has the language's file.
    let event_texts = crate::event_message::load_layers(&lang_layers, &language)
        .map_err(|e| Failed::other(&texts, "content_issue.event_texts_failed", e))?;
    let sound_dirs: Vec<PathBuf> = mod_assets
        .iter()
        .map(|d| d.join("audio"))
        .chain([env.audio.clone()])
        .collect();
    Ok(Loaded {
        mods,
        content,
        help,
        degraded,
        texts,
        lang_dirs,
        client_dirs,
        settings,
        tables,
        mod_art,
        sound_dirs,
        event_texts,
    })
}

impl App {
    /// The folders that do not change with the mods.
    pub(crate) fn startup_env(&self) -> Env {
        Env {
            client: self.client_dir.clone(),
            lang: self.lang_dir.clone(),
            content: self.content_dir.clone(),
            audio: self.audio_dir.clone(),
            player: self.player_dir.clone(),
            accepted: self.accepted_mods.clone(),
        }
    }

    /// The mods `ids` (folder names among those at hand) over the ones given on the command line.
    pub(crate) fn mod_dirs_for(&self, ids: &[String]) -> Vec<PathBuf> {
        let found = crate::mods_screen::discover(&self.mods_root);
        crate::mods_screen::dirs_of(&found, ids)
            .into_iter()
            .chain(self.cli_mods.iter().cloned())
            .collect()
    }

    /// Play with the mods in `dirs` from now on: everything the mods change is read again and replaces
    /// what was there, and a new game is made from the new content. Nothing changes when anything does
    /// not load; the error says what.
    pub(crate) fn apply_mods(&mut self, dirs: Vec<PathBuf>) -> Result<(), String> {
        let loaded =
            load(&self.startup_env(), &dirs, &self.texts).map_err(|failed| failed.text())?;
        let race = Self::first_race(&loaded.content);
        let options = crate::options_screen::OptionsState::from_settings(&loaded.content.settings);
        let default_game = f4x_def::settings::DefaultGame::factory(&loaded.content.settings);
        let world = Self::new_game(
            self.seed,
            &options,
            &loaded.content,
            &loaded.tables.names.bundle(),
            None,
            race,
            true,
        )
        .map_err(|e| e.to_string())?;
        self.install(loaded, dirs, false);
        self.race = race;
        self.options = options;
        self.default_game = default_game;
        self.game = crate::revised::Revised::new(Self::played(world));
        if let Some(rec) = f4x_def::settings::DefaultGame::load(
            &self.player_dir.join(f4x_def::settings::DEFAULT_GAME_FILE),
        ) {
            self.apply_default_game(rec);
        }
        Ok(())
    }

    /// Put the state the mods make in place of the one there is, but for the game.
    pub(crate) fn install(&mut self, loaded: Loaded, dirs: Vec<PathBuf>, fresh: bool) {
        let Loaded {
            texts,
            lang_dirs,
            client_dirs,
            settings,
            tables,
            mod_art,
            sound_dirs,
            event_texts,
            help,
            ..
        } = loaded;
        let layers: Vec<&Path> = client_dirs.iter().map(PathBuf::as_path).collect();
        self.help = help;
        self.event_texts = event_texts;
        self.lang_dirs = lang_dirs;
        // A new `App` holds the pictures' tables, the names and the messages of this load already.
        if !fresh {
            self.texts = texts;
            self.names = tables.names;
            self.art = crate::art::Art::load(
                self.art.dir().to_path_buf(),
                tables.spells,
                tables.units,
                tables.wizards,
                tables.icons,
                tables.races,
            )
            .with_mods(mod_art);
        }
        if self.sound_on {
            self.audio = crate::audio::Audio::scan(&sound_dirs, tables.sounds);
        }
        // The mods' keys are defaults: they come after the game's and before the player's own.
        let own_keys = self.player_dir.join(crate::player_files::FOLDER);
        let key_folders: Vec<&Path> = layers
            .iter()
            .rev()
            .copied()
            .chain([own_keys.as_path()])
            .collect();
        match crate::hotkeys::Hotkeys::load(&key_folders) {
            Ok(keys) => self.hotkeys = keys,
            Err(e) => {
                eprintln!("{e}; the shipped keys are used");
                let line = self.text_with(
                    "log.hotkeys_failed",
                    &crate::text::Args::new().text("why", e),
                );
                self.log.push(line);
            }
        }
        if let Ok(base) = crate::preferences::Preferences::from_defaults(&settings.preferences) {
            self.prefs = crate::preferences::Preferences::load(
                &self.player_dir.join(crate::preferences::FILE),
                base,
            );
        }
        self.active_mods = dirs;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::{example_mod_dir, TestDir, TestResult};

    fn has_unit(app: &App, id: &str) -> bool {
        app.game
            .content()
            .rules
            .units
            .defs()
            .iter()
            .any(|u| u.id == id)
    }

    #[test]
    fn a_change_of_mods_replaces_the_content_the_text_and_the_names_at_once_and_back() -> TestResult
    {
        let mut app = App::for_test();
        let language = app.texts.language().to_string();
        let slingers = |app: &App| {
            let id = app
                .game
                .content()
                .rules
                .units
                .defs()
                .iter()
                .find(|u| u.id == "dwarven_slingers")
                .map(|u| u.num);
            id.map(|n| app.names.unit(n).to_string())
        };
        assert!(!has_unit(&app, "dwarven_slingers") && app.active_mods.is_empty());
        app.apply_mods(vec![example_mod_dir()])?;
        assert!(
            has_unit(&app, "dwarven_slingers"),
            "the mod's unit is in the game"
        );
        assert_eq!(app.game.content().mods.len(), 1, "the game records the mod");
        assert_eq!(app.active_mods, [example_mod_dir()]);
        assert_eq!(
            slingers(&app).as_deref(),
            Some("Dwarven Slingers"),
            "the mod's names are loaded with it"
        );
        // Without the mod everything is the game's again.
        app.apply_mods(Vec::new())?;
        assert!(!has_unit(&app, "dwarven_slingers"));
        assert!(app.game.content().mods.is_empty() && app.active_mods.is_empty());
        assert_eq!(slingers(&app), None);
        assert_eq!(app.texts.language(), language);
        Ok(())
    }

    #[test]
    fn a_list_that_does_not_load_changes_nothing_and_says_which_mod_is_wrong() -> TestResult {
        let mut app = App::for_test();
        app.apply_mods(vec![example_mod_dir()])?;
        let root = TestDir::new("startup_bad_mod");
        let bad = root.join("broken");
        std::fs::create_dir_all(&bad)?;
        std::fs::write(bad.join("mod.ron"), "(id:")?;
        let error = app
            .apply_mods(vec![example_mod_dir(), bad.clone()])
            .expect_err("a manifest that does not read");
        assert!(error.contains("broken"), "{error}");
        assert!(
            has_unit(&app, "dwarven_slingers"),
            "the mods that were on stay on"
        );
        assert_eq!(app.active_mods, [example_mod_dir()]);
        Ok(())
    }
}
