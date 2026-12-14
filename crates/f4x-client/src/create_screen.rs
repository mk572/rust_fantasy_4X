//! The state of the wizard creation steps and the helpers they share. The steps themselves are
//! `newgame_flow.rs` (wizard, picture, name, race, banner) and `newgame_picks.rs` (picks and
//! spells); a ready-made wizard skips the picture, picks and spells.

use f4x_core::wizard::WizardBuild;
use f4x_def::rules::{Rarity, Realm, SpellId};

use crate::view::App;

/// Where the creation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Select Wizard: the fourteen ready-made ones, or Custom.
    Wizard,
    /// Select Picture (a custom wizard).
    Portrait,
    /// The wizard's name.
    Name,
    /// The books and retorts (a custom wizard).
    Picks,
    /// The starting spells of the realm at this place of `REALM_ORDER` (a custom wizard).
    Spells(usize),
    Race,
    Banner,
}

/// What the player has set up so far.
pub(crate) struct CreateState {
    /// Index into the rules' ready-made wizards; `None` once edited or for "Custom".
    pub preset: Option<u16>,
    pub build: WizardBuild,
    pub step: Step,
    /// A custom wizard goes through the picture, picks and spells steps.
    pub custom: bool,
    /// The wizard under the mouse on the lists (14 and up: "Custom").
    pub hover: usize,
    /// How tall each book on the shelf and in the rows is drawn (`Randomize_Book_Heights`).
    pub shelf: [u8; 11],
    pub rows: [u8; 11],
    /// A message in the warning box, which takes the input until it is closed.
    pub warn: Option<String>,
    /// A book drag whose refusal was just closed goes on being ignored until the button is let go
    /// (or the same refusal would come up again every frame).
    pub ignore_drag: bool,
    /// The race picked on the race step (an index into the rules' races), until OK is clicked.
    pub race_pick: Option<f4x_core::rules::RaceId>,
}

impl App {
    /// Realm ids that hold spell books, in the rules' order (arcane has none).
    pub(crate) fn book_realms(&self) -> Vec<Realm> {
        f4x_def::rules::BOOK_REALMS.to_vec()
    }
}
impl App {
    /// The spells of a list that are in a game with the chosen settings: without heroes and
    /// items, not those that need them.
    pub(crate) fn in_chosen_game(&self, mut spells: Vec<SpellId>) -> Vec<SpellId> {
        let content = self.game.content().as_loaded();
        let chosen = self.options.settings(&content.settings);
        if !chosen.world.heroes_enabled {
            spells.retain(|&s| !content.rules.spells.get(s).needs_heroes);
        }
        spells
    }
}

impl CreateState {
    pub(crate) fn pick_preset(&mut self, app: &mut App, wizard: Option<u16>) {
        match wizard {
            Some(num) => {
                // The wizard as the chosen settings have it: the game that exists meanwhile
                // may have others.
                let chosen = app
                    .options
                    .settings(&app.game.content().as_loaded().settings);
                let defs = app.game.content().as_loaded().rules.wizards.defs();
                let heroes = chosen.world.heroes_enabled;
                if let Some(mut build) = f4x_core::wizard::preset_build_of(defs, num, heroes) {
                    // More books in a realm than the game allows: the surplus is taken off and
                    // the retorts the books no longer allow with it; the picks it frees are
                    // the player's to spend.
                    let most = chosen.wizards.max_books_per_realm;
                    if build.trim_books(most) {
                        let books = build.books.clone();
                        let rules = &app.game.content().as_loaded().rules;
                        build
                            .retorts
                            .retain(|&r| f4x_core::wizard::retort_available(rules, r, &books));
                    }
                    self.build = build;
                    self.preset = Some(num);
                }
            }
            None => {
                // "Custom" keeps what is there but under the full pick rules.
                self.build.preset = false;
                self.preset = None;
            }
        }
        self.build.spells.clear();
        self.refill_spells(app);
    }

    /// Keep the chosen starting spells within what the books allow, filling any gaps with
    /// the realm's defaults so the list always shows what the wizard would start with.
    fn refill_spells(&mut self, app: &mut App) {
        let realms = app.book_realms();
        let mut spells: Vec<SpellId> = Vec::new();
        for realm in &realms {
            for rarity in [Rarity::Common, Rarity::Uncommon, Rarity::Rare] {
                let want = self.build.spell_choices_of(
                    &app.game.content().as_loaded().settings.spell_library,
                    *realm,
                    rarity,
                );
                let mut chosen: Vec<SpellId> = self
                    .build
                    .spells
                    .iter()
                    .copied()
                    .filter(|&s| {
                        let d = app.game.content().as_loaded().rules.spells.get(s);
                        d.realm == (*realm) && d.rarity == rarity
                    })
                    .collect();
                chosen.truncate(want);
                let defaults = f4x_core::wizard::magic::default_spells(
                    app.game.content().as_loaded(),
                    *realm,
                    rarity,
                );
                let all = f4x_core::wizard::magic::spells_of(
                    app.game.content().as_loaded(),
                    *realm,
                    rarity,
                );
                for s in app.in_chosen_game(defaults.into_iter().chain(all).collect()) {
                    if chosen.len() >= want {
                        break;
                    }
                    if !chosen.contains(&s) {
                        chosen.push(s);
                    }
                }
                spells.extend(chosen);
            }
        }
        self.build.spells = spells;
    }

    /// The name a wizard has when none is typed: the name of the portrait picked, else the text
    /// `create.default_name`.
    pub(crate) fn default_name(&self, app: &App) -> String {
        self.build
            .portrait
            .and_then(|p| {
                app.game
                    .content()
                    .as_loaded()
                    .rules
                    .wizards
                    .defs()
                    .iter()
                    .find(|w| f4x_core::wizard::entity::portrait_of(w.num) == p)
            })
            .map_or_else(
                || app.text("create.default_name"),
                |w| app.names.wizard(w.num).to_string(),
            )
    }

    pub(crate) fn begin_game(&mut self, app: &mut App) {
        let mut build = self.build.clone();
        build.name = if build.name.trim().is_empty() {
            self.default_name(app)
        } else {
            build.name.trim().to_string()
        };
        app.human_build = Some(build);
        app.human_preset = self.preset;
        // The log is not on the creation screen, so a refusal is told in the warning box.
        if let Err(why) = app.new_map(app.seed) {
            self.warn = Some(why);
        }
    }

    /// OK on the banner step: start the game with the banner picked.
    pub(crate) fn confirm_banner(&mut self, app: &mut App) {
        if self.build.banner.is_none() {
            self.warn = Some(app.text("create.pick_banner"));
            return;
        }
        self.begin_game(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{Screen, HUMAN};

    #[test]
    fn the_five_realms_of_magic_hold_books_and_arcane_does_not() {
        let app = App::for_test();
        let mut realms = app.book_realms();
        realms.sort_by_key(|&r| app.realm_alias(r));
        let names: Vec<String> = realms.iter().map(|&r| app.realm_alias(r)).collect();
        assert_eq!(names, ["chaos", "death", "life", "nature", "sorcery"]);
    }

    #[test]
    fn a_ready_made_wizard_brings_its_books_and_spells_and_custom_keeps_them_under_the_full_rules()
    {
        let mut app = App::for_test();
        let mut state = CreateState::empty();
        let first = app.game.content().rules.wizards.defs()[0].num;
        state.pick_preset(&mut app, Some(first));
        assert_eq!(state.preset, Some(first));
        assert!(state.build.preset);
        let realms = app.book_realms();
        assert!(!state.build.spells.is_empty());
        for &s in &state.build.spells {
            let realm = app.game.content().rules.spells.get(s).realm;
            assert!(realms.contains(&realm), "{realm:?} holds no books");
        }
        let spells = state.build.spells.clone();
        state.pick_preset(&mut app, None);
        assert_eq!(state.preset, None);
        assert!(!state.build.preset);
        assert_eq!(
            state.build.spells, spells,
            "the same books call for the same spells"
        );
    }

    #[test]
    fn ok_on_the_banner_step_needs_a_banner_and_then_starts_the_game_with_it() {
        let mut app = App::for_test();
        let mut state = CreateState::empty();
        let first = app.game.content().rules.wizards.defs()[0].num;
        state.pick_preset(&mut app, Some(first));
        app.screen = Screen::Create;
        state.confirm_banner(&mut app);
        assert_eq!(state.warn, Some(app.text("create.pick_banner")));
        assert!(matches!(app.screen, Screen::Create));
        state.warn = None;
        state.build.banner = Some(3);
        let race = app.game.content().rules.races.defs();
        let arcanian = race.iter().find(|r| !r.myrror).expect("an Arcanus race");
        app.race = f4x_core::rules::RaceId::new(arcanian.num);
        state.confirm_banner(&mut app);
        assert_eq!(state.warn, None);
        assert!(matches!(app.screen, Screen::Map));
        assert_eq!(app.banner_index(HUMAN.0), 3);
    }

    #[test]
    fn a_game_that_is_refused_says_why_on_the_creation_screen() {
        let mut app = App::for_test();
        let mut state = CreateState::empty();
        let first = app.game.content().rules.wizards.defs()[0].num;
        state.pick_preset(&mut app, Some(first));
        app.screen = Screen::Create;
        state.build.banner = Some(0);
        // A race of the other plane than the wizard's.
        let race = app.game.content().rules.races.defs();
        let myrran = race.iter().find(|r| r.myrror).expect("a Myrror race");
        app.race = f4x_core::rules::RaceId::new(myrran.num);
        state.confirm_banner(&mut app);
        assert!(state.warn.is_some());
        assert!(matches!(app.screen, Screen::Create));
    }

    #[test]
    fn a_wizard_without_a_name_gets_the_default_one() {
        let mut app = App::for_test();
        let mut state = CreateState::empty();
        state.build.name = "   ".into();
        state.begin_game(&mut app);
        let default = app.text("create.default_name");
        assert_eq!(
            app.human_build.as_ref().map(|b| b.name.as_str()),
            Some(default.as_str())
        );
        state.build.portrait = Some(f4x_core::wizard::entity::portrait_of(
            app.game.content().rules.wizards.defs()[0].num,
        ));
        state.build.name = "   ".into();
        state.begin_game(&mut app);
        let first = app
            .names
            .wizard(app.game.content().rules.wizards.defs()[0].num)
            .to_string();
        assert_eq!(
            app.human_build.as_ref().map(|b| b.name.as_str()),
            Some(first.as_str()),
            "the portrait's name stands in for a blank one"
        );
        state.build.name = "  Merlin ".into();
        state.begin_game(&mut app);
        assert_eq!(
            app.human_build.as_ref().map(|b| b.name.as_str()),
            Some("Merlin")
        );
    }
}
