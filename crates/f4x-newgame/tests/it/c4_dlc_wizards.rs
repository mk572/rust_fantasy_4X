//! Class 4: how computer wizards are made on Caster of Magic's levels (`WizardWay`).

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

fn levels_of(content: &Content, way: WizardWay) -> Vec<u8> {
    (0..=content.settings.last_level())
        .filter(|&l| settings_of(content, l).ai.wizards.way == way)
        .collect()
}

fn game(content: &std::sync::Arc<Content>, level: u8, seed: u64, all_ai: bool) -> World {
    let mut spec = NewGame::with_wizards(WIZARDS);
    spec.seed = seed;
    spec.all_ai = all_ai;
    spec.settings = settings_of(content, level);
    spec.settings.basic.opponents = WIZARDS - 1;
    new_game(content, &spec)
        .unwrap_or_else(|e| panic!("level {level}, seed {seed}: {e}"))
        .0
}

/// The mods that plan their treasure over the world.
const WITH_A_PLAN: [&str; 2] = ["caster_of_magic_2", "warlord"];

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

#[test]
fn a_wizard_starts_with_the_number_of_spells_its_books_give() {
    use f4x_core::rules::Rarity;
    use f4x_core::world::setting::SpellLibraryDef;
    let content = with_mod("warlord");
    let library = &content.settings.spell_library;
    let rules = &content.rules;
    let mut sure = 0;
    for level in 0..=content.settings.last_level() {
        for seed in SEEDS {
            let w = game(&content, level, seed, true);
            for p in (0..WIZARDS).map(PlayerId) {
                let sheet = w.wizard(p).expect("a wizard");
                let given: Vec<_> = library
                    .always_known
                    .iter()
                    .chain(library.retort_known.values().flatten())
                    .copied()
                    .collect();
                let (known, open, offer) =
                    (sheet.known(), sheet.researchable(), sheet.candidates());
                for (&realm, &n) in &sheet.books() {
                    let at = format!("level {level}, seed {seed}, {p:?}: {n} books of {realm:?}");
                    let of = |s: &&f4x_core::rules::SpellId, rarity| {
                        let def = rules.spells.get(**s);
                        def.realm == realm
                            && def.rarity == rarity
                            && library.is_open(def)
                            && !given.contains(s)
                    };
                    let start = SpellLibraryDef::row(&library.known, n);
                    let all = SpellLibraryDef::row(&library.researchable, n);
                    let picks = SpellLibraryDef::row(&library.chosen, n);
                    for (rarity, start, all, picks) in [
                        (Rarity::Common, start.common, all.common, picks.common),
                        (
                            Rarity::Uncommon,
                            start.uncommon,
                            all.uncommon,
                            picks.uncommon,
                        ),
                        (Rarity::Rare, start.rare, all.rare, picks.rare),
                        (
                            Rarity::VeryRare,
                            start.very_rare,
                            all.very_rare,
                            picks.very_rare,
                        ),
                    ] {
                        let pool = (rules.spells.iter())
                            .filter(|(s, _)| {
                                of(&s, rarity)
                                    || given.contains(s) && {
                                        let def = rules.spells.get(*s);
                                        def.realm == realm && def.rarity == rarity
                                    }
                            })
                            .count();
                        let gifts = (known.iter().chain(&open))
                            .filter(|s| {
                                let def = rules.spells.get(**s);
                                given.contains(s) && def.realm == realm && def.rarity == rarity
                            })
                            .count();
                        let knows = known.iter().filter(|s| of(s, rarity)).count();
                        let has = knows + open.iter().filter(|s| of(s, rarity)).count();
                        let (start, all) =
                            (usize::from(start).min(pool), usize::from(all).min(pool));
                        assert!(
                            (start.saturating_sub(gifts)..=start).contains(&knows),
                            "{at}: knows {knows} {rarity:?}, not {start}"
                        );
                        assert!(
                            (all.saturating_sub(gifts)..=all).contains(&has),
                            "{at}: {has} {rarity:?} in all, not {all}"
                        );
                        let from = (library.offer_chosen_from.iter()).find(|o| o.0 == rarity);
                        if from.is_some_and(|&(_, from)| n >= from) {
                            let first = offer.iter().filter(|s| of(s, rarity)).count();
                            assert!(
                                first >= usize::from(picks).saturating_sub(start).min(pool),
                                "{at}: {first} {rarity:?} on offer, {picks} chosen"
                            );
                            sure += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(sure > 0, "no wizard had the books for a sure offer");
}

#[test]
fn every_wizard_starts_with_weak_lairs_around_its_city() {
    for name in WITH_A_PLAN {
        weak_lairs_around_every_city(name);
    }
}

fn weak_lairs_around_every_city(name: &str) {
    let content = with_mod(name);
    let rules = &content.rules;
    let rule = rules.lairs.start_lairs.expect("the mod places lairs");
    let most = rule.budget.base + rule.budget.rolls * rule.budget.step;
    let worth = |guards: &[(f4x_core::rules::UnitId, u32)]| {
        (guards.iter())
            .map(|&(u, n)| {
                let def = rules.units.get(u);
                def.lair_cost.unwrap_or(def.cost) as i32 * n as i32
            })
            .sum::<i32>()
    };
    let (mut found, mut asked) = (0, 0);
    for level in 0..=content.settings.last_level() {
        let settings = settings_of(&content, level);
        let most = most * i32::from(settings.world.lair_guard_percent) / 100;
        for seed in SEEDS {
            let w = game(&content, level, seed, true);
            let map = w.map().expect("a map");
            for p in w.wizards() {
                let home = w.wizard(p).and_then(|s| s.fortress()).expect("a fortress");
                let weak = (w.economy().lairs().into_iter())
                    .filter(|l| l.pos.plane == home.plane)
                    .filter(|l| {
                        map.plane(home.plane)
                            .chebyshev((l.pos.x, l.pos.y), (home.x, home.y))
                            <= rule.near
                    })
                    .filter(|l| worth(&l.guards) <= most)
                    .count() as u32;
                found += weak.min(rule.count);
                asked += rule.count;
            }
        }
    }
    // A small island may have no room for all of them.
    assert!(found * 10 >= asked * 9, "{found} of {asked} weak lairs");
}

#[test]
fn treasure_is_handed_out_over_the_world_as_the_plan_says() {
    for name in WITH_A_PLAN {
        treasure_is_as_the_plan_says(name);
    }
}

fn treasure_is_as_the_plan_says(name: &str) {
    let content = with_mod(name);
    use f4x_core::feature::def::FeatureKind;
    use f4x_core::rules::lair::{Count, Treasure};
    let rules = &content.rules.lairs;
    let plan = rules.treasure_plan.as_ref().expect("the mod has a plan");
    let mut given = std::collections::BTreeMap::new();
    for level in 0..=content.settings.last_level() {
        for seed in SEEDS {
            let w = game(&content, level, seed, true);
            let others = w.wizards().len() as i32 - 1;
            let most = |c: &Count| {
                let rolls = c.rolls + others * c.rolls_per_wizard_percent / 100;
                c.flat + others * c.per_wizard_percent / 100 + rolls + c.chances.len() as i32
            };
            // A pick is a very rare spell as well.
            let most_picks: i32 = (plan.picks.iter().flatten())
                .map(|c| {
                    let top = |b: f4x_core::rules::lair::ByWizards| {
                        b.0 + (b.1.max(0) + b.2.max(0)) * others
                    };
                    c.flat + (c.base + top(c.rolls)) * top(c.times)
                })
                .sum();
            let (mut spells, mut prisoners, mut picks, mut vials) = ([0; 5], 0, 0, 0);
            for lair in w.economy().lairs() {
                let what = format!("level {level}, seed {seed}: {lair:?}");
                let tower = w.economy().feature_kind_at(lair.pos) == Some(FeatureKind::Tower);
                let over = i32::from(lair.special) - rules.spell_total;
                let spell = if over > 0 { lair.spell } else { lair.special };
                assert!(!tower || (spell >= plan.tower_spell && over <= 0), "{what}");
                assert!(lair.items.len() <= rules.max_items, "{what}");
                if !tower {
                    spells[usize::from(spell)] += 1;
                }
                picks += over.max(0);
                prisoners += i32::from(lair.prisoner);
                assert!(!(tower && lair.vial), "{what}");
                vials += i32::from(lair.vial);
            }
            for handout in &plan.handouts {
                let (found, name) = match handout.what {
                    Treasure::Spell(rarity) => (spells[usize::from(rarity)], "spells"),
                    Treasure::Prisoner => (prisoners, "prisoners"),
                    _ => continue,
                };
                assert!(
                    found <= most(&handout.count),
                    "{name}: {found} of {handout:?}"
                );
                *given.entry(format!("{:?}", handout.what)).or_insert(0) += found;
            }
            let rarest = plan.handouts.iter().any(|h| h.what == Treasure::Spell(4));
            assert!(rarest || picks + spells[4] <= most_picks, "{picks} picks");
            *given.entry("picks".to_string()).or_insert(0) += picks + spells[4];
            if let Some(v) = plan.vials {
                let most = 2 * v.flat + most_picks * v.per_pick_percent / 100;
                assert!(vials <= most, "{vials} vials of {most}");
                *given.entry("vials".to_string()).or_insert(0) += vials;
            }
        }
    }
    assert!(given.values().all(|&n| n > 0), "{given:?}");
}
