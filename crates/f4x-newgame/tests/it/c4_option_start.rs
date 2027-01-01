//! Class 4: what the score options of a mod put into the new world (`docs/game-settings.md` section 5.4).

use std::collections::BTreeSet;

use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::{Plane, Position};
use f4x_core::player::PlayerId;
use f4x_core::rules::BOOK_REALMS;
use f4x_core::world::rng::GameRng;
use f4x_core::world::{Event, World};
use f4x_def::settings::score_option::{FortressGift, Land, MasterRetort};

use f4x_def::settings::score_option::ChosenOptions;
use f4x_def::settings::GameSettings;
use f4x_newgame::setup::{new_game, NewGame};

use crate::c4_score_option::{beside_plain, computers, games, HUMAN};
use crate::support::with_mod;

fn fortress(w: &World, p: PlayerId) -> (Position, hecs::Entity) {
    let at = w.wizard(p).and_then(|w| w.fortress()).expect("a fortress");
    (at, w.economy().city_at(at).expect("its city"))
}

fn has_river(w: &World, at: Position) -> bool {
    let map = w.map().expect("a map");
    map.plane(at.plane).has_river(at.x as i32, at.y as i32)
}

/// The square itself first.
fn near(w: &World, at: Position) -> Vec<Position> {
    let grid = w.map().expect("a map").plane(at.plane);
    let mut out = vec![at];
    for dx in -1..=1 {
        for dy in -1..=1 {
            let y = at.y as i32 + dy;
            if (dx, dy) != (0, 0) && (0..grid.height() as i32).contains(&y) {
                let x = grid.wrap_x(at.x as i32 + dx);
                let y = y as u32;
                out.push(Position { x, y, ..at });
            }
        }
    }
    out
}

fn check_gift(w: &World, p: PlayerId, gift: &FortressGift, of: &str) {
    let (at, city) = fortress(w, p);
    let economy = w.economy();
    let lies = |p: Position| match gift.ground {
        Some(class) => economy.terrain_class_at(p) == Some(class),
        None => economy.volcano_at(p).is_some(),
    };
    if gift.ground.is_some() || gift.volcano {
        if !has_river(w, at) {
            assert!(lies(at), "{of}: the ground of {p:?}");
        } else if p == HUMAN {
            let dry = near(w, at).into_iter().skip(1).filter(|&n| {
                let class = economy.terrain_class_at(n);
                let land = class.is_some_and(|c| c != TerrainClass::Ocean && !c.is_node());
                land && !has_river(w, n)
            });
            for n in dry {
                assert!(lies(n), "{of}: {n:?} beside the river");
            }
        }
    }
    for &b in gift.free_buildings.iter().chain(&gift.buildings) {
        assert!(economy.city_has_building(city, b), "{of}: {b:?}");
    }
    let race = w.city_race(city);
    for &(_, b) in gift.race_buildings.iter().filter(|(r, _)| Some(*r) == race) {
        assert!(economy.city_has_building(city, b), "{of}: {b:?}");
    }
    if let Some(ore) = gift.ore {
        let map = w.map().expect("a map");
        let mineral = |p: Position| map.plane(p.plane).mineral(p.x as i32, p.y as i32);
        let squares = near(w, at);
        let full = squares.iter().all(|&p| {
            let class = economy.terrain_class_at(p);
            mineral(p).is_some() || class.is_none_or(|c| c == TerrainClass::Ocean || c.is_node())
        });
        let there = squares.iter().any(|&p| mineral(p) == Some(ore));
        assert!(there || full, "{of}: the ore of {p:?}");
    }
    for unit in w.units().player_units(p) {
        if w.units().unit_def(unit).is_some_and(|d| d.kind.is_normal()) {
            let quality = w.units().unit_weapon_quality(unit);
            assert!(quality >= gift.weapons, "{of}: {quality}");
            for &a in &gift.armor {
                assert!(w.units().unit_has_ability(unit, a), "{of}: {a:?}");
            }
        }
    }
}

#[test]
fn the_fortresses_have_the_ground_the_buildings_the_ore_and_the_arms_of_the_option() {
    games(
        |r| !r.fortress.is_empty(),
        &[4],
        |w, option, of| {
            for gift in &option.rules.fortress {
                let others = computers(w);
                let owners = if gift.is_for(true) {
                    vec![HUMAN]
                } else {
                    others
                };
                assert!(!owners.is_empty(), "{of}");
                for p in owners {
                    check_gift(w, p, gift, of);
                }
            }
        },
    );
}

#[test]
fn the_free_buildings_cost_nothing_in_the_fortress_and_something_elsewhere() {
    beside_plain(
        |r| r.fortress.iter().any(|g| !g.free_buildings.is_empty()),
        |with, plain, option, of| {
            for gift in &option.rules.fortress {
                let p = if gift.is_for(true) {
                    HUMAN
                } else {
                    computers(with)[0]
                };
                let upkeep = |w: &World| w.economy().city_building_upkeep(fortress(w, p).1);
                assert!(upkeep(with) <= upkeep(plain), "{of}");
                let buildings = &with.content().rules.buildings;
                let price = |b: &_| buildings.get(*b).upkeep_gold;
                let prices: u32 = gift.free_buildings.iter().map(price).sum();
                assert!(prices > 0, "{of}: nothing is given");
            }
        },
    );
}

#[test]
fn the_land_is_scarred_the_more_the_harder_the_game() {
    use std::cell::RefCell;
    let shares: RefCell<Vec<(u8, u32, u32, u32)>> = RefCell::default();
    games(
        |r| r.corrupted_percent_per_level > 0,
        &[3],
        |w, option, _| {
            let (mut land, mut scarred) = (0, 0);
            let (width, height) = {
                let map = w.map().expect("a map");
                (map.width(), map.height())
            };
            for plane in Plane::all() {
                for y in 0..height {
                    for x in 0..width {
                        let at = Position { plane, x, y };
                        let bad = w.is_corrupted(at);
                        scarred += u32::from(bad);
                        land += u32::from(bad || w.check_corrupt(at).is_ok());
                    }
                }
            }
            let each = option.rules.corrupted_percent_per_level;
            let level = w.settings().basic.difficulty;
            shares.borrow_mut().push((level, each, scarred, land));
        },
    );
    for (level, each, scarred, land) in shares.into_inner() {
        let (wanted, is) = (each * (u32::from(level) + 1), scarred * 100 / land);
        assert!(is.abs_diff(wanted) <= 3, "level {level}: {is} of {wanted}");
    }
}

#[test]
fn the_spells_of_the_retorts_are_only_in_a_game_that_opens_them() {
    let optional = |w: &World, p: PlayerId| -> BTreeSet<u16> {
        let w_ = w.wizard(p).expect("a wizard");
        let spells = &w.content().rules.spells;
        let all = w_.known().into_iter().chain(w_.researchable());
        all.map(|s| spells.get(s))
            .filter(|d| d.optional)
            .map(|d| d.num)
            .collect()
    };
    let found = std::cell::Cell::new(0);
    beside_plain(
        |r| r.optional_spells,
        |with, plain, _, of| {
            for p in with.wizards() {
                found.set(found.get() + optional(with, p).len());
                assert!(optional(plain, p).is_empty(), "{of}: {p:?}");
            }
        },
    );
    assert!(found.get() > 0, "no wizard has a spell of its retorts");
}

#[test]
fn nobody_starts_with_a_creature_that_only_a_pact_teaches() {
    beside_plain(
        |r| r.optional_spells,
        |with, plain, _, of| {
            for w in [with, plain] {
                for p in w.wizards() {
                    let wizard = w.wizard(p).expect("a wizard");
                    let mut all = wizard.known().into_iter().chain(wizard.researchable());
                    let by_pact = |s| w.content().rules.spells.get(s).by_pact;
                    assert!(!all.any(by_pact), "{of}: {p:?}");
                }
            }
        },
    );
}

#[test]
fn a_wizard_without_books_of_a_realm_has_one_spell_of_it() {
    games(
        |r| !r.bookless_spells.is_empty(),
        &[4],
        |w, option, of| {
            let outlander = w.content().rules.config.wizard.outlander;
            for p in w.wizards() {
                let wizard = w.wizard(p).expect("a wizard");
                let barred = outlander.is_some_and(|r| wizard.has(r));
                for (realm, spells) in &option.rules.bookless_spells {
                    if wizard.books_in(*realm) == 0 {
                        let has = |s: &&_| wizard.can_research(**s) || wizard.knows(**s);
                        let count = spells.iter().filter(has).count();
                        assert_eq!(count, usize::from(!barred), "{of}: {p:?} {realm:?}");
                    }
                }
            }
        },
    );
}

#[test]
fn the_human_knows_all_it_could_research_but_the_last_spell() {
    beside_plain(
        |r| r.human_knows_spells,
        |with, plain, _, of| {
            let (new, old) = (with.wizard(HUMAN), plain.wizard(HUMAN));
            let (new, old) = (new.expect("the human"), old.expect("the human"));
            let mastery = f4x_core::spell::special::SPELL_OF_MASTERY;
            for spell in old.researchable() {
                let last = with.content().rules.spells.get(spell).has_hook(mastery);
                assert_eq!(new.knows(spell), !last, "{of}: {spell:?}");
            }
        },
    );
}

#[test]
fn a_human_who_knows_its_spells_keeps_them_and_its_books_as_an_outlander() {
    let content = with_mod("warlord");
    let options = &content.settings.score_options;
    let knowing = options.iter().find(|o| o.rules.human_knows_spells);
    let other = options.iter().find(|o| {
        let row = o.changes.get("outlander_human");
        row.is_some()
    });
    let nums = [knowing, other].map(|o| o.expect("such an option").num);
    let play = |nums: &[u8]| {
        let mut spec = NewGame::with_wizards(2);
        spec.seed = 1;
        let mut settings = GameSettings::for_difficulty(&content.settings, 0);
        settings.basic.opponents = 1;
        let chosen = ChosenOptions::from(nums.to_vec());
        spec.settings = content.settings.with_score_options(settings, chosen);
        new_game(&content, &spec).expect("a game").0
    };
    let (master, both) = (play(&nums[..1]), play(&nums));
    let (master, both) = (master.wizard(HUMAN), both.wizard(HUMAN));
    let (master, both) = (master.expect("the human"), both.expect("the human"));
    let outlander = content.rules.config.wizard.outlander.expect("an outlander");
    assert!(both.has(outlander) && !master.has(outlander));
    assert_eq!(both.books(), master.books());
    assert!(master.known().is_subset(&both.known()));
    let technology = |s: &_| content.rules.spells.get(*s).retorts.contains(&outlander);
    assert!(both.researchable().iter().any(technology));
}

#[test]
fn one_computer_wizard_is_the_master_of_all_realms() {
    games(
        |r| r.master_wizard.is_some(),
        &[2, 4],
        |w, option, of| {
            let master = option.rules.master_wizard.as_ref().expect("asked for");
            let is_master = |p: &PlayerId| {
                let wizard = w.wizard(*p).expect("a wizard");
                let books = |r: &_| wizard.books_in(*r) == i32::from(master.books);
                BOOK_REALMS.iter().all(books)
            };
            let found: Vec<_> = computers(w).into_iter().filter(is_master).collect();
            assert_eq!(found.len(), 1, "{of}");
            let wizard = w.wizard(found[0]).expect("a wizard");
            assert!(!master.never.contains(&wizard.personality()), "{of}");
            let held = wizard.retorts();
            let full = held.len() >= master.retorts_up_to;
            for (when, retort) in &master.retorts {
                let fits = match when {
                    MasterRetort::Personality(p) => wizard.personality() == *p,
                    MasterRetort::Objective(o) => wizard.objective() == Some(*o),
                    MasterRetort::Any => true,
                };
                assert!(full || !fits || held.contains(retort), "{of}: {held:?}");
            }
            assert!(!master.drops.iter().any(|r| held.contains(r)), "{of}");
            let library = &w.content().settings.spell_library;
            for (id, def) in w.content().rules.spells.iter() {
                let common = def.retorts.is_empty() && BOOK_REALMS.contains(&def.realm);
                if common && library.is_open(def) {
                    assert!(wizard.knows(id), "{of}: {}", def.id);
                }
            }
        },
    );
}

#[test]
fn distance_sieges_and_the_number_of_cities_cost_nothing_and_lairs_hold_all_at_once() {
    games(
        |r| r.perfect_administration || r.rare_spells_at_once,
        &[2],
        |w, option, of| {
            let rules = &w.content().rules;
            if option.rules.perfect_administration {
                let city = &rules.config.city;
                assert!(city.distance_penalty.is_none(), "{of}");
                assert!(city.siege_squares.is_none(), "{of}");
                assert_eq!(city.settler_cut_per_city_percent, 0, "{of}");
            }
            if option.rules.rare_spells_at_once {
                assert!(rules.lairs.young_game.is_none(), "{of}");
            }
        },
    );
}

#[test]
fn the_last_city_of_a_wizard_gives_a_book_and_spells_to_research() {
    games(
        |r| r.book_prize.is_some(),
        &[2],
        |w, option, of| {
            let rule = option.rules.book_prize.as_ref().expect("asked for");
            let loser = computers(w)[0];
            let books = |w: &World, p| w.wizard(p).map_or(0, |w| w.total_books());
            let (mine, theirs) = (books(w, HUMAN), books(w, loser));
            let (_, city) = fortress(w, loser);
            let events = w.capture_city(city, HUMAN, &mut GameRng::new(3));
            let prize = events.iter().find_map(|e| match e {
                Event::ConquestBook { realm, retort, .. } => Some((*realm, *retort)),
                _ => None,
            });
            if rule.one_in.is_some() && prize.is_none() {
                return;
            }
            if rule.one_in.is_none() && (theirs == 0 || mine >= rule.total_below) {
                assert_eq!(prize, None, "{of}");
                return;
            }
            match prize.unwrap_or_else(|| panic!("{of}: no prize")) {
                (Some(_), None) => {
                    assert_eq!(books(w, HUMAN), mine + 1, "{of}");
                    assert_eq!(books(w, loser), theirs - 1, "{of}");
                }
                (None, Some(r)) => assert!(w.wizard(HUMAN).is_some_and(|w| w.has(r)), "{of}"),
                other => panic!("{of}: {other:?}"),
            }
        },
    );
}

#[test]
fn an_outpost_counts_the_land_as_its_race_likes_it() {
    games(
        |r| !r.outpost_land.is_empty(),
        &[2],
        |w, option, of| {
            let (at, city) = fortress(w, HUMAN);
            let race = w.city_race(city).expect("a race");
            let rows = &option.rules.outpost_land;
            let row = rows.iter().find(|r| r.race == race);
            let row = row.unwrap_or_else(|| panic!("{of}: no row for {race:?}"));
            w.cheat_set_river(at, false);
            for &(land, more) in &row.below {
                let Land::Terrain(class) = land else { continue };
                let terrain = w.content().terrains.first_of_class(class, at.plane);
                w.scenario_set_terrain(at, terrain.expect("such a terrain"));
                assert_eq!(w.economy().outpost_land(city).0, more, "{of}: {class:?}");
            }
        },
    );
}

#[test]
fn the_retorts_of_the_computer_wizards_say_who_is_an_outlander() {
    beside_plain(
        |r| r.outlander_odds.is_some(),
        |with, plain, option, of| {
            let odds = option.rules.outlander_odds.as_ref().expect("asked for");
            let rules = &with.content().rules;
            let outlander = rules.config.wizard.outlander.expect("an Outlander");
            let excludes = &rules.retorts.get(outlander).excludes;
            let magic = |r: &_| excludes.contains(&rules.retorts.get(*r).num);
            let all = computers(with);
            let made: Vec<_> = (all.iter().copied())
                .filter(|&p| with.wizard(p).expect("a wizard").has(outlander))
                .collect();
            assert!(!made.is_empty(), "{of}: nobody");
            assert!(!with.wizard(HUMAN).expect("the human").has(outlander));
            for p in made.iter().copied() {
                let wizard = with.wizard(p).expect("a wizard");
                assert_eq!(wizard.total_books(), 0, "{of}: {p:?}");
                let mut held = wizard.retorts();
                held.remove(&outlander);
                let mut before = plain.wizard(p).expect("a wizard").retorts();
                if made.len() == 1 && all.last() == Some(&p) {
                    before.retain(|r| !magic(r));
                    for &r in &odds.fills {
                        if before.len() < odds.retorts_up_to {
                            before.insert(r);
                        }
                    }
                } else {
                    assert!(!before.iter().any(magic), "{of}: {p:?}");
                    let odd = |r: &_| rules.retorts.get(*r).outlander_odds;
                    let sum: u32 = before.iter().map(odd).sum();
                    assert!(sum >= odds.least, "{of}: {p:?} has {sum}");
                }
                assert_eq!(held, before, "{of}: {p:?}");
            }
        },
    );
}

#[test]
fn sure_odds_take_every_wizard_without_a_barred_retort_and_no_odds_only_the_last() {
    let play = |least: u32, seed: u64| {
        let mut content = with_mod("warlord").copy_to_change();
        let mut options = content.settings.score_options.iter_mut();
        let option = options.find(|o| o.rules.outlander_odds.is_some());
        let option = option.expect("such an option");
        let odds = option.rules.outlander_odds.as_mut().expect("its odds");
        (odds.least, odds.die) = (least, 1);
        let num = option.num;
        let content = std::sync::Arc::new(content);
        let game = |chosen: Vec<u8>| {
            let mut spec = NewGame::with_wizards(5);
            spec.seed = seed;
            let mut settings = GameSettings::for_difficulty(&content.settings, 0);
            settings.basic.opponents = 4;
            let chosen = ChosenOptions::from(chosen);
            spec.settings = content.settings.with_score_options(settings, chosen);
            new_game(&content, &spec).expect("a game").0
        };
        let (with, plain) = (game(vec![num]), game(vec![]));
        let rules = &with.content().rules;
        let outlander = rules.config.wizard.outlander.expect("an Outlander");
        let made: Vec<_> = (computers(&with).into_iter())
            .filter(|&p| with.wizard(p).expect("a wizard").has(outlander))
            .collect();
        let excludes = &rules.retorts.get(outlander).excludes;
        let barred = |r: &_| excludes.contains(&rules.retorts.get(*r).num);
        let free: Vec<_> = (computers(&plain).into_iter())
            .filter(|&p| {
                let held = plain.wizard(p).expect("a wizard").retorts();
                !held.iter().any(barred)
            })
            .collect();
        (made, free, *computers(&with).last().expect("a computer"))
    };
    for seed in 1..7 {
        let (made, free, last) = play(0, seed);
        let expected = if free.is_empty() { vec![last] } else { free };
        assert_eq!(made, expected, "seed {seed}: sure");
        let (made, _, last) = play(u32::MAX, seed);
        assert_eq!(made, [last], "seed {seed}: never");
    }
}

#[test]
fn a_book_drawn_by_lot_goes_over_sometimes_and_only_if_the_loser_has_it() {
    let (won, lost) = (std::cell::Cell::new(0), std::cell::Cell::new(0));
    games(
        |r| r.book_prize.as_ref().is_some_and(|p| p.one_in.is_some()),
        &[2],
        |w, _, _| {
            let loser = computers(w)[0];
            let books = |w: &World, p| w.wizard(p).map_or(0, |w| w.total_books());
            let all = books(w, HUMAN) + books(w, loser);
            let theirs = books(w, loser);
            let (_, city) = fortress(w, loser);
            let _ = w.capture_city(city, HUMAN, &mut GameRng::new(theirs as u64));
            assert_eq!(books(w, HUMAN) + books(w, loser), all);
            let count = if books(w, loser) < theirs {
                &won
            } else {
                &lost
            };
            count.set(count.get() + 1);
        },
    );
    assert!(won.get() + lost.get() > 0);
}

#[test]
fn a_fortress_gives_the_gold_the_power_and_the_skill_of_the_option() {
    beside_plain(
        |r| (r.fortress.iter()).any(|g| g.gold != 0 || g.power != 0 || g.skill != 0),
        |with, plain, option, of| {
            let sum = |human, of: fn(&FortressGift) -> i32| -> i32 {
                let gifts = option.rules.fortress.iter();
                gifts.filter(|g| g.is_for(human)).map(of).sum()
            };
            for p in with.wizards() {
                let human = p == HUMAN;
                let more = |of: &dyn Fn(&World) -> i32| of(with) - of(plain);
                let gold = more(&|w| {
                    let (_, city) = fortress(w, p);
                    w.economy().city_economy(city).expect("a city").gold.floor()
                });
                assert_eq!(gold, sum(human, |g| g.gold), "{of}: gold of {p:?}");
                let power = more(&|w| w.income(p).power_base.floor());
                assert_eq!(power, sum(human, |g| g.power), "{of}: power of {p:?}");
                for skill in [
                    more(&|w| w.overland_building_skill(p)),
                    more(&|w| w.combat_casting_skill(p)),
                ] {
                    assert_eq!(skill, sum(human, |g| g.skill), "{of}: skill of {p:?}");
                }
            }
        },
    );
}

#[test]
fn the_human_starts_with_the_hero_of_its_race_and_nobody_else_does() {
    games(
        |r| !r.human_start_hero.is_empty(),
        &[3],
        |w, option, of| {
            let (at, city) = fortress(w, HUMAN);
            let race = w.city_race(city);
            let wanted = option.rules.human_start_hero.iter();
            let wanted: Vec<_> = (wanted.filter(|(r, _)| Some(*r) == race))
                .map(|(_, u)| u.num())
                .collect();
            let units = w.units();
            let heroes = units.hero_units(HUMAN);
            let have: Vec<_> = (heroes.iter())
                .map(|&h| units.unit_def(h).expect("a hero").num)
                .collect();
            assert_eq!(have, wanted, "{of}");
            for h in heroes {
                assert_eq!(units.unit_position(h), Some(at), "{of}");
            }
            for p in computers(w) {
                assert!(w.units().hero_units(p).is_empty(), "{of}: {p:?}");
            }
        },
    );
}
