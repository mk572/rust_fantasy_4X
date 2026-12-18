//! Class 4, the way the computer wizards are made on Caster of Magic's levels (`WizardWay`,
//! `docs/game-settings.md` 4.8): the levels the content lists say which way each is, and the
//! chances come from the content (`scratch_wizards` of `rules.ron`).

use f4x_core::map::Position;
use f4x_core::player::PlayerId;
use f4x_core::wizard::{retort_cost, retort_excluded};
use f4x_core::world::setting::{GameSettings, WizardWay};
use f4x_core::world::World;
use f4x_def::content::Content;
use f4x_newgame::setup::{new_game, NewGame};

use crate::support::with_mod;

const WIZARDS: u8 = 4;
const SEEDS: std::ops::Range<u64> = 1..9;

fn settings_of(content: &Content, level: u8) -> GameSettings {
    GameSettings::for_difficulty(&content.settings, level)
}

/// The levels of the content whose computer wizards are made the way given.
fn levels_of(content: &Content, way: WizardWay) -> Vec<u8> {
    (0..=content.settings.last_level())
        .filter(|&l| settings_of(content, l).ai.wizards.way == way)
        .collect()
}

fn game(content: &Content, level: u8, seed: u64, all_ai: bool) -> World {
    let mut spec = NewGame::with_wizards(WIZARDS);
    spec.seed = seed;
    spec.all_ai = all_ai;
    spec.settings = settings_of(content, level);
    spec.settings.basic.opponents = WIZARDS - 1;
    new_game(content, &spec)
        .unwrap_or_else(|e| panic!("level {level}, seed {seed}: {e}"))
        .0
}

#[test]
fn the_mod_makes_its_wizards_both_ways() {
    let content = with_mod("caster_of_magic");
    assert!(!levels_of(&content, WizardWay::Ready).is_empty());
    assert!(!levels_of(&content, WizardWay::Scratch).is_empty());
}

#[test]
fn a_wizard_made_from_nothing_spends_its_levels_picks_and_breaks_no_rule_of_its_retorts() {
    let content = with_mod("caster_of_magic");
    let rules = &content.rules;
    let sw = &rules.config.scratch_wizards;
    for level in levels_of(&content, WizardWay::Scratch) {
        let settings = settings_of(&content, level);
        let (picks, cap) = (
            settings.wizards.picks.ai,
            settings.wizards.max_books_per_realm,
        );
        let limit = sw.myrran.iter().find(|m| m.wizards == WIZARDS);
        for seed in SEEDS {
            let w = game(&content, level, seed, true);
            let mut portraits = Vec::new();
            let mut myrrans = 0u8;
            for p in (0..WIZARDS).map(PlayerId) {
                let sheet = w.wizard(p).expect("a wizard");
                let (books, retorts) = (sheet.books(), sheet.retorts());
                let at = format!("level {level}, seed {seed}, {p:?}");
                let spent = books.values().sum::<u8>()
                    + retorts.iter().map(|&r| retort_cost(rules, r)).sum::<u8>();
                assert_eq!(spent, picks, "{at}: {books:?} {retorts:?}");
                assert!(books.values().all(|&n| n <= cap), "{at}: {books:?}");
                assert!(
                    !(settings.rules.ban_life_and_death
                        && books.contains_key(&f4x_core::rules::Realm::Life)
                        && books.contains_key(&f4x_core::rules::Realm::Death)),
                    "{at}: {books:?}"
                );
                for &r in &retorts {
                    assert!(
                        !retort_excluded(rules, r, &retorts),
                        "{at}: {r:?} with {retorts:?}"
                    );
                }
                myrrans += u8::from(retorts.contains(&rules.config.targets.myrran_retort));
                portraits.push(sheet.portrait());
            }
            if let Some(m) = limit {
                assert!(
                    (m.human_not.0..=m.human_not.1).contains(&myrrans),
                    "level {level}, seed {seed}: {myrrans} Myrran wizards"
                );
            }
            portraits.sort_unstable();
            portraits.dedup();
            assert_eq!(
                portraits.len(),
                usize::from(WIZARDS),
                "level {level}, seed {seed}: a portrait twice"
            );
        }
    }
}

#[test]
fn the_ready_levels_give_the_ready_made_wizards_as_they_are() {
    let content = with_mod("caster_of_magic");
    let presets = content.rules.wizards.defs();
    for level in levels_of(&content, WizardWay::Ready) {
        let heroes = settings_of(&content, level).world.heroes_enabled;
        for seed in SEEDS {
            let w = game(&content, level, seed, true);
            for p in (0..WIZARDS).map(PlayerId) {
                let sheet = w.wizard(p).expect("a wizard");
                let def = presets
                    .iter()
                    .find(|d| f4x_core::wizard::entity::portrait_of(d.num) == sheet.portrait())
                    .expect("the portrait of a ready-made wizard");
                let (books, retorts) = def.loadout(heroes);
                assert_eq!(
                    sheet.books(),
                    books.iter().copied().collect(),
                    "level {level}, seed {seed}, {p:?}"
                );
                assert_eq!(
                    sheet.retorts(),
                    retorts.iter().copied().collect(),
                    "level {level}, seed {seed}, {p:?}"
                );
            }
        }
    }
}

#[test]
fn a_higher_level_gives_the_lead_retort_more_often() {
    let content = with_mod("caster_of_magic");
    let sw = &content.rules.config.scratch_wizards;
    let lead = sw.focused.lead.as_ref().expect("the mod has a lead").retort;
    let scratch = levels_of(&content, WizardWay::Scratch);
    let (lowest, highest) = (*scratch.first().unwrap(), *scratch.last().unwrap());
    let rank = |l: u8| content.settings.rank(l);
    assert!(
        sw.rank_steps
            .iter()
            .any(|s| rank(highest) > s.over && rank(lowest) <= s.over),
        "the levels differ in a step"
    );
    let share = |level: u8| -> usize {
        (1..60)
            .map(|seed| {
                let w = game(&content, level, seed, true);
                (0..WIZARDS)
                    .filter(|&p| {
                        w.wizard(PlayerId(p))
                            .is_some_and(|s| s.retorts().contains(&lead))
                    })
                    .count()
            })
            .sum()
    };
    assert!(
        share(highest) > share(lowest),
        "{} of the highest level against {} of the lowest",
        share(highest),
        share(lowest)
    );
}

/// How many units of `num` stand on `at`.
fn standing(w: &World, p: PlayerId, num: u16, at: Position) -> usize {
    let units = w.units();
    units
        .player_units(p)
        .into_iter()
        .filter(|&u| {
            units.unit_def(u).is_some_and(|d| d.num == num) && units.unit_position(u) == Some(at)
        })
        .count()
}

#[test]
fn a_computer_capital_has_the_levels_extra_defenders_and_the_humans_has_none() {
    let content = with_mod("caster_of_magic");
    let mut some_extra = false;
    for level in 0..=content.settings.last_level() {
        let extra = usize::from(settings_of(&content, level).ai.extra_defenders);
        some_extra |= extra > 0;
        for seed in 1..4 {
            let w = game(&content, level, seed, false);
            for p in (0..WIZARDS).map(PlayerId) {
                let sheet = w.wizard(p).expect("a wizard");
                let at = sheet.fortress().expect("a fortress");
                let race = content
                    .rules
                    .races
                    .by_num(sheet.capital_race().expect("a race").num())
                    .expect("the race");
                let first = *race.start_army.first().expect("a start army");
                let base = race.start_army.iter().filter(|&&u| u == first).count();
                let want = base + if w.human() == Some(p) { 0 } else { extra };
                assert_eq!(
                    standing(&w, p, first.num(), at),
                    want,
                    "level {level}, seed {seed}, {p:?}"
                );
            }
        }
    }
    assert!(some_extra, "the mod gives some level extra defenders");
}

#[test]
fn a_capital_starts_with_the_buildings_its_versions_content_tags() {
    let com = with_mod("caster_of_magic");
    let old = with_mod("original_1_3");
    let tagged = |c: &Content| {
        c.rules
            .buildings_tagged(f4x_def::rules::BuildingTag::CapitalStart)
    };
    assert_ne!(
        tagged(&com),
        tagged(&old),
        "the program's capital starts with other buildings than the Official Release's"
    );
    let want = tagged(&com);
    assert!(!want.is_empty());
    let w = game(&com, 1, 1, false);
    for p in (0..WIZARDS).map(PlayerId) {
        let city = w.economy().fortress_city(p).expect("a capital");
        let mut held = w.city_buildings(city);
        held.sort();
        let mut want = want.clone();
        want.sort();
        assert_eq!(held, want, "{p:?}");
    }
}
