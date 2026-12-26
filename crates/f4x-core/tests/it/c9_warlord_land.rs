//! Class 9: what a city's land, size and wizard give it by the settings of Warlord.

use f4x_core::city::economy::{Supposed, TENS_PER_FIGURE};
use f4x_core::map::Position;
use f4x_core::player::PlayerId;
use f4x_core::rules::effects::Effect;
use f4x_core::rules::{SpellId, Stat};
use f4x_core::world::rng::GameRng;
use f4x_core::world::testutil::Table;
use f4x_core::world::World;
use f4x_def::half_int::HalfInt;
use f4x_def::rules::{CityCount, Realm, SpellDef, SpellTarget};

use crate::support::mod_worlds;

const FARMERS: u32 = 12;

fn games() -> Vec<(String, Table, PlayerId, hecs::Entity)> {
    mod_worlds("warlord")
        .into_iter()
        .map(|(name, w)| {
            let p = w.wizards()[0];
            let city = w.economy().cities_of(p)[0].0;
            (name, w, p, city)
        })
        .collect()
}

fn spells(w: &World, keep: impl Fn(&SpellDef) -> bool) -> Vec<SpellId> {
    let all = w.content().rules.spells.iter();
    all.filter(|(_, d)| keep(d)).map(|(s, _)| s).collect()
}

/// What the spell adds to the stat of a city it is on or whose wizard keeps it.
fn adds(w: &World, spell: SpellId, stat: Stat) -> i32 {
    let rows = &w.content().rules.spells.get(spell).effects;
    rows.iter()
        .map(|r| match r.effect {
            Effect::Modify { stat: s, value, .. } if s == stat => value.floor(),
            _ => 0,
        })
        .sum()
}

#[test]
fn a_building_a_spell_keeps_up_costs_nothing_and_the_ai_sees_it_coming() {
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        for spell in spells(&w, |d| d.keeps_up.is_some()) {
            let def = w.content().rules.spells.get(spell).clone();
            let kept = def.keeps_up.expect("a building");
            assert_eq!(def.builds, Some(kept), "{name}: {spell:?}");
            w.scenario_set_building(city, kept, false);
            let bare = w.economy().city_economy(city).expect("an economy");
            let foreseen = w
                .economy()
                .with_supposed(Supposed::City(city, spell, p))
                .city_economy(city)
                .expect("an economy");
            w.scenario_set_building(city, kept, true);
            let paid = w.economy().city_economy(city).expect("an economy");
            w.scenario_enchant_city(city, spell, p);
            let free = w.economy().city_economy(city).expect("an economy");
            assert!(paid.gold_upkeep > free.gold_upkeep, "{name}: {spell:?}");
            assert_eq!(free.gold_upkeep, bare.gold_upkeep, "{name}: {spell:?}");
            assert_eq!(foreseen, free, "{name}: {spell:?}");
            checked += 1;
        }
    }
    assert!(checked > 0, "no spell keeps a building up");
}

/// Food that the city's buildings give whatever its land.
fn flat_food(w: &World, city: hecs::Entity) -> i32 {
    let rules = &w.content().rules;
    w.city_buildings(city)
        .iter()
        .flat_map(|&b| &rules.buildings.get(b).effects)
        .map(|r| match r.effect {
            Effect::Modify {
                stat: Stat::CityFoodFlat,
                value,
                ..
            } => value.ceil(),
            _ => 0,
        })
        .sum()
}

#[test]
fn a_percent_of_the_land_or_of_all_food_is_taken_from_the_food() {
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let foe = w.wizards()[1];
        w.set_human(Some(p));
        w.scenario_change_settings(|g| g.human = Default::default());
        w.apply_wizard_settings();
        w.scenario_set_citizens(city, FARMERS);
        let curses = spells(&w, |d| {
            d.target == SpellTarget::EnemyCity
                && d.effects.iter().any(|r| {
                    matches!(
                        r.effect,
                        Effect::Modify {
                            stat: Stat::CityFoodLandPercent,
                            ..
                        }
                    )
                })
        });
        for spell in curses {
            let percent = adds(&w, spell, Stat::CityFoodLandPercent);
            let before = w
                .economy()
                .city_economy_with(city, FARMERS)
                .expect("an economy");
            let foreseen = w
                .economy()
                .with_supposed(Supposed::City(city, spell, foe))
                .city_economy_with(city, FARMERS)
                .expect("an economy");
            // The city has less room too, so at least the percent of its fields is gone.
            let lost = before.food - foreseen.food;
            let fields = before.food - HalfInt::from_int(flat_food(&w, city));
            assert!(
                lost + HalfInt::from_int(1) >= fields.percent(-percent) && lost > HalfInt::ZERO,
                "{name}: {spell:?}: {lost:?} of {:?}",
                before.food
            );
            checked += 1;
        }
    }
    assert!(checked > 0, "no curse takes food of the land");
}

#[test]
fn a_global_that_starves_the_others_counts_once_and_spares_its_keepers() {
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        // All of them farmers, before and after: a hungry city would only send more to the fields.
        w.scenario_set_citizens(city, FARMERS);
        let foes: Vec<PlayerId> = w.wizards().into_iter().filter(|&q| q != p).collect();
        for spell in spells(&w, |d| {
            d.enemy_scaled
                .iter()
                .any(|s| s.stat == Stat::CityFoodTotalPercent && s.per == CityCount::City)
        }) {
            let food = |w: &World| {
                w.economy()
                    .city_economy_with(city, FARMERS)
                    .expect("an economy")
                    .food
            };
            let own = food(&w);
            w.scenario_add_global(foes[0], spell);
            let hungry = food(&w);
            assert!(hungry < own, "{name}: {spell:?}");
            for &q in &foes[1..] {
                w.scenario_add_global(q, spell);
            }
            assert_eq!(food(&w), hungry, "{name}: {spell:?}: once for all of them");
            w.scenario_add_global(p, spell);
            assert_eq!(food(&w), own, "{name}: {spell:?}: a keeper is spared");
            checked += 1;
        }
    }
    assert!(checked > 0, "no such spell");
}

#[test]
fn a_spell_that_sets_a_least_size_sets_it_for_the_whole_city() {
    let mut checked = 0;
    for (name, mut w, p, _) in games() {
        let least = |d: &SpellDef| {
            d.effects.iter().find_map(|r| match r.effect {
                Effect::Modify {
                    stat: Stat::CityMaxSize,
                    op: f4x_def::rules::ModOp::Min,
                    value,
                    ..
                } => Some(value.floor()),
                _ => None,
            })
        };
        let cities: Vec<_> = w
            .wizards()
            .iter()
            .flat_map(|&q| w.economy().cities_of(q))
            .collect();
        for spell in spells(&w, |d| least(d).is_some()) {
            let least = least(w.content().rules.spells.get(spell)).expect("a least");
            let more = adds(&w, spell, Stat::CityMaxSize) - least;
            for &(city, _) in &cities {
                let size =
                    |w: &World| w.economy().city_economy(city).expect("an economy").max_size as i32;
                let before = size(&w);
                w.scenario_enchant_city(city, spell, p);
                let after = size(&w);
                let most = w.economy().max_city_size() as i32;
                assert!(after >= least.min(most), "{name}: {after} of {least}");
                assert!(
                    after >= (before + more).min(most),
                    "{name}: {before} {after}"
                );
                assert!(
                    after <= (before + more).max(least + before).min(most),
                    "{name}: {before} {after}"
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 0, "no spell sets a least size");
}

#[test]
fn a_wizard_starts_with_the_skill_of_its_books_and_loses_some_on_the_map() {
    let mut checked = 0;
    for (name, mut w, p, _) in games() {
        let rules = w.content().rules.config.wizard.clone();
        let per = rules.books_per_overland_skill_lost.expect("the setting");
        for books in [0, 1, per as u8, 2 * per as u8 + 1] {
            for realm in Realm::ALL {
                w.cheat_set_books(p, realm, 0);
            }
            w.cheat_set_books(p, Realm::Life, books);
            let total = w.wizard(p).expect("a wizard").total_books();
            assert_eq!(
                w.overland_skill_lost(p),
                total / per,
                "{name}: {books} books"
            );
            checked += 1;
        }
    }
    assert!(checked > 0);
}

#[test]
fn an_outpost_grows_by_the_people_a_spell_gives_it() {
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        w.set_human(Some(p));
        let outpost = w.content().rules.config.outpost.clone();
        let steady = outpost.steady.expect("steady outposts");
        let tens = |w: &World| {
            let c = w.city_population(city);
            c.figures * TENS_PER_FIGURE + c.tens
        };
        for (spell, people) in outpost.spell_people {
            // Over many turns an outpost with the spell has more people than one without.
            let grown = |w: &mut World| {
                let mut sum = 0;
                let mut rng = GameRng::new(7);
                for turn in 0..40 {
                    w.scenario_make_outpost(city, turn % steady.shrink_tens);
                    let was = tens(w);
                    w.scenario_grow_outpost(city, &mut rng);
                    sum += tens(w) as i32 - was as i32;
                }
                sum
            };
            let plain = grown(&mut w);
            w.scenario_enchant_city(city, spell, p);
            let more = grown(&mut w);
            assert!(more > plain, "{name}: {spell:?} {people}: {plain} {more}");
            checked += 1;
        }
    }
    assert!(checked > 0, "no spell gives an outpost people");
}

#[test]
fn a_shared_square_counts_half_for_what_goes_by_the_land() {
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let at = w.city_position(city).expect("a place");
        let race = w.economy().city_race(city);
        let ore = {
            let all = w.content().features.iter();
            let mut ores = all
                .filter(|(_, f)| f.city.outpost_growth > 0)
                .map(|(o, _)| o);
            ores.next().expect("an ore")
        };
        for (q, _) in w.economy().city_area(at) {
            w.cheat_set_feature(q, Some(ore));
        }
        let shared = |w: &World| w.economy().city_area(at).iter().filter(|(_, s)| *s).count();
        let ores: Vec<_> = {
            let map = w.map().expect("a map");
            let found = w.economy().city_area(at);
            let mut ores: Vec<_> = found
                .iter()
                .filter_map(|(q, _)| map.plane(q.plane).mineral(q.x as i32, q.y as i32))
                .collect();
            ores.sort_unstable();
            ores.dedup();
            ores
        };
        let halves = |w: &World, own: usize| -> Vec<(i32, i32)> {
            ores.iter()
                .map(|&o| (w.economy().city_ore_halves(city, o), own as i32))
                .collect()
        };
        let before = halves(&w, 0);
        let had = shared(&w);
        let near: Option<Position> = w
            .economy()
            .city_area(at)
            .into_iter()
            .map(|(q, _)| q)
            .find(|&q| q != at && w.economy().city_at(q).is_none());
        let Some(near) = near else { continue };
        w.scenario_found_city(p, near, "Beside", race, 2);
        assert!(shared(&w) > had, "{name}");
        for (i, (now, _)) in halves(&w, 0).into_iter().enumerate() {
            let was = before[i].0;
            assert!(now <= was && now * 2 >= was, "{name}: {now} of {was}");
            checked += 1;
        }
    }
    assert!(checked > 0, "no city has ore");
}
