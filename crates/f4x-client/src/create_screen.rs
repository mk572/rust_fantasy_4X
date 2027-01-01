//! The state of the wizard creation steps and the helpers they share.

use f4x_core::wizard::WizardBuild;
use f4x_def::rules::{Rarity, Realm, SpellId};
use f4x_newgame::setup::HumanChoice;

use crate::view::App;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Wizard,
    Portrait,
    Name,
    Picks,
    Spells(usize),
    Race,
    Banner,
}

pub(crate) struct CreateState {
    /// What the humans before this one chose.
    pub humans: Vec<HumanChoice>,
    pub preset: Option<u16>,
    pub build: WizardBuild,
    pub step: Step,
    pub custom: bool,
    /// The row picked in the list of wizards or of pictures, by the wizard's number.
    pub wizard: Option<u16>,
    pub first_row: usize,
    pub shelf: [u8; 11],
    pub rows: [u8; 11],
    pub warn: Option<String>,
    pub ignore_drag: bool,
    /// The first race that shows in each of the two columns.
    pub first_race: [usize; 2],
    pub race_pick: Option<f4x_core::rules::RaceId>,
}

impl App {
    pub(crate) fn book_realms(&self) -> Vec<Realm> {
        f4x_def::rules::BOOK_REALMS.to_vec()
    }
}
impl App {
    pub(crate) fn in_chosen_game(&self, mut spells: Vec<SpellId>) -> Vec<SpellId> {
        let content = self.game.content().as_loaded();
        let chosen = self.options.settings(&content.settings);
        if !chosen.world.heroes_enabled {
            spells.retain(|&s| !content.rules.spells.get(s).needs_heroes);
        }
        let rules = content.settings.option_rules(&chosen);
        spells.retain(|s| !rules.spells_banned.contains(s));
        spells.retain(|&s| rules.optional_spells || !content.rules.spells.get(s).optional);
        spells
    }
}

impl CreateState {
    pub(crate) fn pick_preset(&mut self, app: &mut App, wizard: Option<u16>) {
        match wizard {
            Some(num) => {
                let chosen = app
                    .options
                    .settings(&app.game.content().as_loaded().settings);
                let defs = app.game.content().as_loaded().rules.wizards.defs();
                let heroes = chosen.world.heroes_enabled;
                if let Some(mut build) = f4x_core::wizard::preset_build_of(defs, num, heroes) {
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
                self.build.preset = false;
                self.preset = None;
            }
        }
        self.build.spells.clear();
        self.refill_spells(app);
    }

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
        let chosen = HumanChoice {
            build,
            preset: self.preset,
            race: Some(app.race.num()),
        };
        let mut humans: Vec<HumanChoice> = self.humans.iter().cloned().chain([chosen]).collect();
        if humans.len() < usize::from(app.options.humans()) {
            *self = Self::empty();
            self.humans = humans;
            self.build.name = self.default_name(app);
            return;
        }
        let here = app.race;
        let first = humans.remove(0);
        app.race = first.race.map_or(here, f4x_core::rules::RaceId::new);
        app.human_build = Some(first.build);
        app.human_preset = first.preset;
        app.more_humans = humans;
        if let Err(why) = app.new_map(app.seed) {
            app.race = here;
            self.warn = Some(why);
        }
    }

    pub(crate) fn confirm_banner(&mut self, app: &mut App) {
        if self.build.banner.is_none() {
            self.warn = Some(app.text("create.pick_banner"));
            return;
        }
        let same = |h: &HumanChoice| h.build.banner == self.build.banner;
        if self.humans.iter().any(same) {
            self.warn = Some(app.text("hotseat.banner_taken"));
            return;
        }
        self.begin_game(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::Screen;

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
        assert_eq!(app.banner_index(app.me.0), 3);
    }

    #[test]
    fn a_game_that_is_refused_says_why_on_the_creation_screen() {
        let mut app = App::for_test();
        let mut state = CreateState::empty();
        let first = app.game.content().rules.wizards.defs()[0].num;
        state.pick_preset(&mut app, Some(first));
        app.screen = Screen::Create;
        state.build.banner = Some(0);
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
