//! The mods the player turns on: the folders found in `mods/`, the choice kept in
//! `settings/mods.ron` (the active mods' ids in load order) and the screen that edits it
//! (`docs/modding.md` "The mods screen"). The client reads the choice when it starts, so a change
//! applies at the next start.
//!
//! Tests: below.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::font::{Ink, Style};
use crate::font_ramp;
use crate::frame::Layout;
use crate::gfx::clear_background;
use crate::input::Input;
use crate::modal::Modal;
use crate::text::{Args, Texts};
use crate::view::App;
use f4x_def::modding::{untested, ModList, ModManifest, Pair, Part, GAME_VERSION, MANIFEST};
use macroquad::prelude::*;

/// The player's choice, kept beside the other settings.
pub(crate) const FILE: &str = "settings/mods.ron";

/// The folder the mods are looked for in, next to the game's own `crates/`.
pub(crate) const FOLDER: &str = "mods";

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Choice {
    /// The ids of the mods that are on, in load order (the last wins).
    #[serde(default)]
    active: Vec<String>,
    /// The pairs of mods the player accepted to play together.
    #[serde(default)]
    accepted: Vec<Pair>,
}

/// The file as it is; empty when there is none or it cannot be read.
fn choice(path: &Path) -> Choice {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| ron::from_str(&t).ok())
        .unwrap_or_default()
}

/// The ids the player turned on, in order.
pub(crate) fn saved(path: &Path) -> Vec<String> {
    choice(path).active
}

/// The pairs of mods the player accepted to play together.
pub(crate) fn accepted(path: &Path) -> Vec<Pair> {
    choice(path).accepted
}

/// Keep the choice.
pub(crate) fn remember(path: &Path, active: &[String], accepted: &[Pair]) -> std::io::Result<()> {
    let text = ron::ser::to_string_pretty(
        &Choice {
            active: active.to_vec(),
            accepted: accepted.to_vec(),
        },
        ron::ser::PrettyConfig::default(),
    )
    .map_err(std::io::Error::other)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)
}

/// A folder of `mods/` with a manifest, whether the manifest reads or not.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    /// The folder's name, which a good manifest repeats as its id.
    pub id: String,
    pub dir: PathBuf,
    /// The manifest, or what is wrong with reading it.
    pub manifest: Result<ModManifest, String>,
}

impl Found {
    /// The name to show: the manifest's, else the folder's.
    pub fn name(&self) -> &str {
        self.manifest.as_ref().map_or(&self.id, |m| &m.name)
    }
}

/// The mods found under `root`, by folder name.
pub(crate) fn discover(root: &Path) -> Vec<Found> {
    let mut found: Vec<Found> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.path().join(MANIFEST).is_file())
        .filter_map(|e| {
            let dir = e.path();
            let id = e.file_name().into_string().ok()?;
            let manifest = std::fs::read_to_string(dir.join(MANIFEST))
                .map_err(|e| e.to_string())
                .and_then(|t| ron::from_str::<ModManifest>(&t).map_err(|e| e.to_string()));
            Some(Found { id, dir, manifest })
        })
        .collect();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

/// The folders of the ids that are found, in the order of `active`.
pub(crate) fn dirs_of(found: &[Found], active: &[String]) -> Vec<PathBuf> {
    active
        .iter()
        .filter_map(|id| found.iter().find(|f| &f.id == id))
        .map(|f| f.dir.clone())
        .collect()
}

/// What is wrong with turning on `dirs`, and what two of them set to the same thing, as lines of
/// words: the manifests are checked, then the content is loaded with them.
pub(crate) fn report(
    dirs: &[PathBuf],
    content_dir: &Path,
    texts: &Texts,
    assets: Option<(&crate::art::Art, &Path)>,
) -> Vec<String> {
    let line = |r: crate::issue_screen::Row| format!("{}: {}", r.place, r.sentence);
    // Mods that do not say they go together are asked about at OK; here the list is checked for
    // everything else.
    let mods = match ModList::load_accepting(dirs, GAME_VERSION, &untested(dirs)) {
        Ok(m) => m,
        Err(e) => {
            let rows = crate::issue_screen::rows(&e.issues, texts, |f| {
                crate::issue_screen::unloaded_mod_layer(f, texts)
            });
            return rows.into_iter().map(line).collect();
        }
    };
    let layers = mods.layers(Part::Content);
    let content_dirs: Vec<&Path> = layers
        .iter()
        .map(PathBuf::as_path)
        .chain([content_dir])
        .collect();
    match f4x_def::load::load_content_layers(&content_dirs) {
        Err(e) => crate::issue_screen::rows(&e.issues, texts, |f| {
            crate::issue_screen::layer_name(f, &mods, texts)
        })
        .into_iter()
        .map(line)
        .collect(),
        Ok(content) => {
            let who = |path: &str| crate::issue_screen::layer_name(path, &mods, texts);
            let mut lines: Vec<String> = content
                .notes
                .iter()
                .map(|n| {
                    texts.get(
                        "mods.note",
                        &Args::new()
                            .text("file", n.file.clone())
                            .text("at", n.at.clone())
                            .text("earlier", who(&n.earlier))
                            .text("later", who(&n.later)),
                    )
                })
                .collect();
            if let Some((art, audio_dir)) = assets {
                let missing = crate::asset_check::missing_assets(&mods, art, audio_dir);
                lines.extend(
                    crate::issue_screen::rows(&missing, texts, who)
                        .into_iter()
                        .map(line),
                );
            }
            lines
        }
    }
}

impl App {
    /// Whether no version mod is on (`version_of` in a manifest): the game is then the union of the
    /// versions, the sandbox of `docs/mod-versions.md`.
    pub(crate) fn plays_the_sandbox(&self) -> bool {
        !self.active_mods.iter().any(|dir| {
            std::fs::read_to_string(dir.join("mod.ron"))
                .ok()
                .and_then(|text| ron::from_str::<f4x_def::modding::ModManifest>(&text).ok())
                .is_some_and(|m| m.version_of.is_some())
        })
    }

    /// Open the screen of the mods over the start menu.
    pub(crate) fn open_mods_screen(&mut self) {
        let root = self.mods_root.clone();
        let found = discover(&root);
        // The mods the game is played with now (a save loaded with its own mods may differ from the file).
        let on: Vec<String> = self
            .active_mods
            .iter()
            .filter_map(|d| d.file_name().and_then(|n| n.to_str()).map(str::to_string))
            .collect();
        self.modals.open(ModsList::new(found, &on));
        // The folders the game has at hand for a save's own mods (`load_with_saved_mods`).
        for f in discover(&root) {
            if !self.mod_pool.contains(&f.dir) {
                self.mod_pool.push(f.dir);
            }
        }
    }
}

/// The box with the mods: a click switches one on or off, Up and Down move the one chosen in the
/// order, OK keeps the choice and Cancel leaves it.
pub(crate) struct ModsList {
    found: Vec<Found>,
    /// The ids in the order shown: the mods that are on first, in load order, then the others.
    order: Vec<String>,
    on: HashSet<String>,
    selected: usize,
    /// What is wrong with the list as it is now (`report`); worked out again after each change.
    problems: Vec<String>,
    checked: bool,
    /// OK was pressed on mods that do not say they go together: the pairs asked about.
    asking: Vec<Pair>,
}

impl ModsList {
    fn new(found: Vec<Found>, on: &[String]) -> Self {
        let on: Vec<String> = on
            .iter()
            .filter(|id| found.iter().any(|f| &f.id == *id))
            .cloned()
            .collect();
        let mut order = on.clone();
        order.extend(
            found
                .iter()
                .filter(|f| !on.contains(&f.id))
                .map(|f| f.id.clone()),
        );
        ModsList {
            found,
            order,
            on: on.into_iter().collect(),
            selected: 0,
            problems: Vec::new(),
            checked: false,
            asking: Vec::new(),
        }
    }

    /// The ids that are on, in load order.
    fn active(&self) -> Vec<String> {
        self.order
            .iter()
            .filter(|id| self.on.contains(*id))
            .cloned()
            .collect()
    }

    fn toggle(&mut self) {
        if let Some(id) = self.order.get(self.selected).cloned() {
            if !self.on.remove(&id) {
                // A game is one version of the original: turning one on turns the other off.
                if self.is_version(&id) {
                    let others: Vec<String> = self
                        .on
                        .iter()
                        .filter(|o| self.is_version(o))
                        .cloned()
                        .collect();
                    for other in others {
                        self.on.remove(&other);
                    }
                }
                self.on.insert(id);
            }
            self.checked = false;
        }
    }

    fn move_by(&mut self, step: isize) {
        let to = self.selected as isize + step;
        if (0..self.order.len() as isize).contains(&to) {
            self.order.swap(self.selected, to as usize);
            self.selected = to as usize;
            self.checked = false;
        }
    }

    /// Whether the mod is a version of the original game (`version_of` of its manifest).
    fn is_version(&self, id: &str) -> bool {
        self.found(id)
            .and_then(|f| f.manifest.as_ref().ok())
            .is_some_and(|m| m.version_of.is_some())
    }

    fn found(&self, id: &str) -> Option<&Found> {
        self.found.iter().find(|f| f.id == id)
    }

    /// Play with the mods as listed and close; what does not load stays on the screen.
    fn apply(mut self: Box<Self>, app: &mut App) -> Option<Box<dyn Modal>> {
        let ids = self.active();
        let dirs = app.mod_dirs_for(&ids);
        if dirs != app.active_mods {
            if let Err(why) = app.apply_mods(dirs) {
                // What is playing stays as it is; the list says why it did not load.
                self.problems = vec![why];
                self.checked = true;
                return Some(self);
            }
        }
        let file = app.player_dir.join(FILE);
        if let Err(e) = remember(&file, &ids, &app.accepted_mods) {
            eprintln!("could not remember the mods: {e}");
        }
        None
    }

    /// The question about mods that do not say they go together.
    fn ask(
        mut self: Box<Self>,
        app: &mut App,
        lay: &Layout,
        input: &Input,
    ) -> Option<Box<dyn Modal>> {
        let name = |id: &str| self.found(id).map_or(id, Found::name).to_string();
        let list: Vec<String> = (self.asking.iter())
            .map(|(a, b)| format!("{} + {}", name(a), name(b)))
            .collect();
        let text = app.text_with("mods.untested", &Args::new().text("mods", list.join(", ")));
        match app.confirmation_box(lay, &text, input) {
            Some(true) => {
                let asked = std::mem::take(&mut self.asking);
                app.accepted_mods.extend(asked);
                self.apply(app)
            }
            Some(false) => {
                self.asking.clear();
                Some(self)
            }
            None => Some(self),
        }
    }
}

impl Modal for ModsList {
    fn kind(&self) -> &'static str {
        "mods"
    }

    fn covers_screen(&self) -> bool {
        true
    }

    fn frame(mut self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        if !self.checked {
            let dirs = dirs_of(&self.found, &self.active());
            self.problems = report(
                &dirs,
                &app.content_dir,
                &app.texts,
                Some((&app.art, &app.audio_dir)),
            );
            self.checked = true;
        }
        clear_background(BLACK);
        let lay = Layout::new();
        if !self.asking.is_empty() {
            return self.ask(app, &lay, input);
        }
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let line = app.art.text_height(4) + 3.0;
        let width = 300.0;
        let say = |app: &mut App, ink, text: &str, y: f32| {
            app.draw_styled(
                view,
                &Style::inked(4, Ink::Set(ink)).shadow(),
                text,
                10.0,
                y,
            );
        };
        let title = app.text("mods.title");
        say(app, font_ramp::MENU_WORD_HOVER, &title, 6.0);
        if self.order.is_empty() {
            let none = app.text("mods.none");
            say(app, font_ramp::NOTIFY_TEXT, &none, 6.0 + 2.0 * line);
        }
        if input.key_pressed(KeyCode::Down) && self.selected + 1 < self.order.len() {
            self.selected += 1;
        }
        if input.key_pressed(KeyCode::Up) && self.selected > 0 {
            self.selected -= 1;
        }
        if input.key_pressed(KeyCode::Space) {
            self.toggle();
        }
        let rows_shown = 8;
        let first = (self.selected + 1).saturating_sub(rows_shown);
        let mut clicked = None;
        for (n, id) in self.order.iter().enumerate().skip(first).take(rows_shown) {
            let y = 6.0 + line * (2 + n - first) as f32;
            let hit = crate::ui::hit(lay.rect((10.0, y, width, line)), true, input);
            let on = self.on.contains(id);
            let lit = hit.hovered() || n == self.selected;
            let ink = if lit {
                font_ramp::MENU_WORD_HOVER
            } else {
                font_ramp::NOTIFY_TEXT
            };
            let name = self.found(id).map_or(id.as_str(), Found::name).to_string();
            let version = self
                .found(id)
                .and_then(|f| f.manifest.as_ref().ok())
                .map(|m| m.version.clone())
                .unwrap_or_default();
            let mark = app.text(if on { "mods.on" } else { "mods.off" });
            say(app, ink, &format!("{mark}  {name} {version}"), y);
            if hit.clicked() {
                clicked = Some(n);
            }
        }
        if let Some(n) = clicked {
            if n == self.selected {
                self.toggle();
            }
            self.selected = n;
        }
        // What the mod chosen says about itself, and what is wrong with the list.
        let mut y = 6.0 + line * (3 + rows_shown) as f32;
        let text_lines = |app: &App, text: &str| {
            crate::console_screen::wrap_by(text, |t| app.art.text_width(4, t) <= width)
        };
        let mut about = Vec::new();
        if let Some(f) = self.order.get(self.selected).and_then(|id| self.found(id)) {
            match &f.manifest {
                Ok(m) => {
                    about.push(m.description.clone());
                    if !m.author.is_empty() {
                        about
                            .push(app.text_with("mods.by", &Args::new().text("author", &m.author)));
                    }
                }
                Err(why) => about.push(why.clone()),
            }
        }
        for text in about {
            for l in text_lines(app, &text) {
                say(app, font_ramp::NOTIFY_TEXT, &l, y);
                y += line;
            }
        }
        for text in self.problems.clone() {
            for l in text_lines(app, &text) {
                if y > 168.0 {
                    break;
                }
                say(app, crate::font_ramp::MENU_WORD_HOVER, &l, y);
                y += line;
            }
        }
        let hint = app.text("mods.restart");
        say(app, font_ramp::NOTIFY_TEXT, &hint, 170.0);
        let up = app.plank_button(&lay, (10.0, 184.0), 38, "mods.up", self.selected > 0, input);
        let down = app.plank_button(
            &lay,
            (52.0, 184.0),
            38,
            "mods.down",
            self.selected + 1 < self.order.len(),
            input,
        );
        let switch = app.plank_button(&lay, (94.0, 184.0), 48, "mods.switch", true, input);
        let cancel = app.slab_button(
            &lay,
            (crate::action_button_art::Slab::No, "ui.button_cancel"),
            (190.0, 182.0),
            input,
        );
        let ok = app.slab_button(
            &lay,
            (crate::action_button_art::Slab::Yes, "ui.button_ok"),
            (250.0, 182.0),
            input,
        );
        if up {
            self.move_by(-1);
        }
        if down {
            self.move_by(1);
        }
        if switch {
            self.toggle();
        }
        if ok.clicked() {
            let mut unknown = untested(&app.mod_dirs_for(&self.active()));
            unknown.retain(|p| !app.accepted_mods.contains(p));
            if unknown.is_empty() {
                return self.apply(app);
            }
            self.asking = unknown;
            return Some(self);
        }
        if cancel.clicked() || input.key_pressed(KeyCode::Escape) {
            return None;
        }
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::{TestDir, TestResult};

    fn make(root: &TestDir, id: &str, extra: &str) -> TestResult {
        let dir = root.join(id);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            dir.join(MANIFEST),
            format!(
                "(id: \"{id}\", name: \"Mod {id}\", version: \"1.0.0\", game: \">=0.0.1\"{extra})"
            ),
        )?;
        Ok(())
    }

    #[test]
    fn turning_on_a_version_of_the_game_turns_the_other_one_off() -> TestResult {
        let root = TestDir::new("mods_versions");
        make(&root, "v_a", ", version_of: Some(\"A\")")?;
        make(&root, "v_b", ", version_of: Some(\"B\")")?;
        make(&root, "plain", "")?;
        let mut list = ModsList::new(discover(root.as_ref()), &["v_a".into(), "plain".into()]);
        let at =
            |list: &ModsList, id: &str| list.order.iter().position(|o| o == id).expect("listed");
        list.selected = at(&list, "v_b");
        list.toggle();
        assert!(list.active().contains(&"v_b".to_string()));
        assert!(!list.active().contains(&"v_a".to_string()));
        assert!(
            list.active().contains(&"plain".to_string()),
            "other mods stay"
        );
        // Turning the version off again leaves none.
        list.selected = at(&list, "v_b");
        list.toggle();
        assert_eq!(list.active(), ["plain"]);
        Ok(())
    }

    #[test]
    fn the_choice_is_kept_in_order_and_a_missing_file_is_no_mods() -> TestResult {
        let dir = TestDir::new("mods_choice");
        let file = dir.join("settings/mods.ron");
        assert!(saved(&file).is_empty());
        let pairs = [("a".to_string(), "b".to_string())];
        remember(&file, &["b".into(), "a".into()], &pairs)?;
        assert_eq!(saved(&file), ["b", "a"]);
        assert_eq!(accepted(&file), pairs);
        std::fs::write(&file, "nonsense")?;
        assert!(saved(&file).is_empty(), "a file that does not read is none");
        Ok(())
    }

    #[test]
    fn the_folders_with_a_manifest_are_found_by_name_and_a_bad_manifest_is_still_listed(
    ) -> TestResult {
        let root = TestDir::new("mods_found");
        make(&root, "zeta", "")?;
        make(&root, "alpha", "")?;
        std::fs::create_dir_all(root.join("broken"))?;
        std::fs::write(root.join("broken").join(MANIFEST), "(id:")?;
        std::fs::create_dir_all(root.join("nothing"))?;
        let found = discover(root.as_ref());
        let ids: Vec<_> = found.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(ids, ["alpha", "broken", "zeta"]);
        assert_eq!(found[0].name(), "Mod alpha");
        assert!(found[1].manifest.is_err());
        assert_eq!(found[1].name(), "broken");
        let dirs = dirs_of(&found, &["zeta".into(), "gone".into(), "alpha".into()]);
        assert_eq!(dirs, [found[2].dir.clone(), found[0].dir.clone()]);
        Ok(())
    }

    #[test]
    fn the_sandbox_is_the_game_with_no_version_mod_on() -> TestResult {
        let root = TestDir::new("mods_sandbox");
        make(&root, "v_a", ", version_of: Some(\"A\")")?;
        make(&root, "plain", "")?;
        let mut app = App::for_test();
        app.active_mods.clear();
        assert!(app.plays_the_sandbox());
        app.active_mods = vec![root.join("plain")];
        assert!(app.plays_the_sandbox());
        app.active_mods = vec![root.join("plain"), root.join("v_a")];
        assert!(!app.plays_the_sandbox());
        app.open_main_menu();
        assert!(!app.menu.sandbox);
        Ok(())
    }

    #[test]
    fn the_list_puts_the_active_mods_first_and_moves_and_switches_them() -> TestResult {
        let root = TestDir::new("mods_list");
        for id in ["a", "b", "c"] {
            make(&root, id, "")?;
        }
        let mut list = ModsList::new(discover(root.as_ref()), &["c".into(), "gone".into()]);
        assert_eq!(list.order, ["c", "a", "b"]);
        assert_eq!(list.active(), ["c"]);
        list.selected = 1;
        list.toggle();
        assert_eq!(list.active(), ["c", "a"]);
        list.move_by(-1);
        assert_eq!((list.order[0].as_str(), list.selected), ("a", 0));
        assert_eq!(list.active(), ["a", "c"], "the order is the load order");
        list.move_by(-1);
        assert_eq!(list.selected, 0, "the top stays");
        Ok(())
    }

    #[test]
    fn the_report_names_what_two_mods_set_to_the_same_field_and_what_a_mod_gets_wrong() {
        let texts = crate::test_app::shipped::texts();
        let content = std::path::PathBuf::from(crate::test_app::CONTENT);
        let found = discover(Path::new(crate::test_app::MODS));
        // The versions of the original game set what the small mods set too, and the report says so.
        let ids: Vec<String> = found
            .iter()
            .filter(|f| f.manifest.as_ref().is_ok_and(|m| m.version_of.is_none()))
            .map(|f| f.id.clone())
            .collect();
        let dirs = dirs_of(&found, &ids);
        assert!(untested(&dirs).is_empty(), "they say they go together");
        let all = report(&dirs, &content, texts, None);
        let none = report(&[], &content, texts, None);
        assert!(none.is_empty(), "the game alone is fine: {none:?}");
        // The small shipped mods are made to go together (`docs/modding.md`).
        assert!(all.is_empty(), "{all:?}");
        let root = TestDir::new("mods_report");
        make(&root, "x", ", requires: [(\"missing\", \">=1.0.0\")]").expect("made");
        let bad = report(&[root.join("x")], &content, texts, None);
        assert!(!bad.is_empty());
    }
}
