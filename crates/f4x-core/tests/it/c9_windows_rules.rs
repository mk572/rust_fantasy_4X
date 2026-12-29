//! Class 9: rules the Windows program brought, read from the mods that have them.

use f4x_core::map::{Plane, Position};
use f4x_core::rules::exec::Target;
use f4x_core::rules::SpellId;
use f4x_core::world::testutil::Table;
use f4x_core::world::Command;
use f4x_def::rules::Realm;

use crate::support::{mod_worlds, with_mod};

const MODS: [&str; 3] = ["caster_of_magic", "caster_of_magic_2", "warlord"];

fn world(m: &str) -> Table {
    mod_worlds(m).remove(0).1
}

#[test]
fn a_road_costs_what_its_kind_says_also_for_who_flies() {
    for m in MODS {
        let step = with_mod(m).rules.config.step;
        let mut w = world(m);
        let mut walked = 0;
        for p in w.wizards() {
            let home = w.economy().fortress_city(p).expect("a fortress");
            let from = w.city_position(home).expect("a place");
            let unit = w.units().player_units(p)[0];
            let mut traits = w.economy().stack_traits(&[unit]);
            let beside: Vec<Position> = crate::support::around(&w, from)
                .into_iter()
                .filter(|&to| w.economy().step_cost(unit, from, to, traits).is_ok())
                .collect();
            for to in beside {
                w.scenario_set_road(from, true);
                w.scenario_set_road(to, true);
                let along = if from.plane == Plane::Myrror {
                    step.enchanted_road
                } else {
                    step.road
                };
                for flies in [false, true] {
                    traits.flies = flies;
                    let want = match (flies, step.fliers_use_roads) {
                        (false, _) => along,
                        (true, true) => along.min(step.open),
                        (true, false) => step.open,
                    };
                    let cost = w.economy().step_cost(unit, from, to, traits);
                    assert_eq!(cost, Ok(want), "{m}: flies {flies}");
                }
                walked += 1;
            }
        }
        assert!(walked > 0, "{m}: no fortress has land beside it");
    }
}

#[test]
fn books_beyond_the_rules_number_speed_up_research_in_their_realm() {
    for m in MODS {
        let content = with_mod(m);
        let rules = &content.rules;
        let (beyond, percent) = rules.config.wizard.book_research.expect("a rule");
        let mut w = world(m);
        let p = w.wizards()[0];
        for r in w.wizard(p).expect("a wizard").retorts() {
            w.cheat_set_retort(p, r, false);
        }
        let (_, spell) = rules
            .spells
            .iter()
            .find(|(_, d)| d.realm == Realm::Nature)
            .expect("a spell of nature");
        let bonus = |w: &Table| w.wizard(p).expect("a wizard").research_bonus(rules, spell);
        w.cheat_set_books(p, Realm::Nature, 0);
        let none = bonus(&w);
        for books in 0..=(beyond + 2) as u8 {
            if !w.cheat_set_books(p, Realm::Nature, books) {
                continue;
            }
            let more = (i32::from(books) - beyond).max(0) * percent;
            assert_eq!(bonus(&w) - none, more, "{m}: {books} books");
        }
    }
}

#[test]
fn a_power_link_fills_its_pool_and_gives_a_part_of_it_each_turn() {
    for m in ["caster_of_magic_2", "warlord"] {
        let content = with_mod(m);
        let numbers = content.rules.config.spell_effects.power_link;
        let pool = numbers.pool.expect("a pool");
        let named = |id: &str| -> (SpellId, u32) {
            let mut all = content.rules.spells.iter();
            let (num, def) = all.find(|(_, d)| d.id == id).expect("the spell");
            (num, def.cost)
        };
        let (link, _) = named("power_link");
        let (cheap, cost) = named("stream_of_life");
        let mut w = world(m);
        let (caster, keeper) = (w.wizards()[0], w.wizards()[1]);
        w.scenario_add_global(keeper, link);
        let store = |w: &Table| w.wizard(keeper).expect("a wizard").link_store();
        assert_eq!(store(&w), 0);
        let before = w.income(keeper).power_base;
        let home = w.economy().fortress_city(caster).expect("a fortress");
        w.cheat_learn_spell(caster, cheap);
        w.scenario_casting(caster, cheap, 0);
        w.apply(Command::ResolveCast {
            player: caster,
            target: Target::City(home),
        });
        let gain = if cost < numbers.cheap_below {
            cost * numbers.cheap_times
        } else {
            numbers.up_to.saturating_sub(cost)
        };
        let filled = (gain as i32).min(pool.most);
        assert!(filled > 0, "{m}: the spell is too dear for the pool");
        assert_eq!(store(&w), filled, "{m}");
        let given = filled * pool.percent / 100;
        assert_eq!((w.income(keeper).power_base - before).floor(), given, "{m}");
    }
}

#[test]
fn an_enchantment_on_a_unit_resists_a_dispel_with_its_price_on_the_map() {
    for m in MODS {
        let content = with_mod(m);
        let rules = &content.rules;
        let w = world(m);
        let mut dearer = 0;
        for (id, def) in rules.spells.iter().filter(|(_, d)| d.is_on_unit()) {
            let price = def.overland_price(&rules.config);
            let resists = price * def.dispel_percent.unwrap_or(100) / 100;
            assert_eq!(w.dispel_difficulty(id, None), resists, "{m}: {}", def.id);
            dearer += u32::from(price > def.cost);
        }
        assert!(dearer > 0, "{m}: no spell costs more on the map");
    }
}

/// Each bonus to a wizard's dispels comes to the others or multiplies them, as the settings say.
#[test]
fn what_strengthens_a_dispel_adds_up_where_the_settings_say_so() {
    use f4x_core::wizard::magic::Retort;
    use f4x_def::rules::global_effect::GlobalEffect;
    let mut added = 0;
    for m in MODS {
        let rules = &with_mod(m).rules;
        let numbers = &rules.config.spell_effects;
        let mut w = world(m);
        let p = w.wizards()[0];
        let runemaster = Retort::new(14 /* runemaster */);
        w.cheat_set_retort(p, runemaster, false);
        assert_eq!(w.dispel_power_percent(p), 100, "{m}: nothing");
        w.cheat_set_retort(p, runemaster, true);
        let own = w.dispel_power_percent(p);
        assert!(own > 100, "{m}: the retort");
        let mut kept = 0;
        for (effect, percent) in [
            (GlobalEffect::AetherBinding, numbers.aether_dispel_percent),
            (GlobalEffect::PowerLink, numbers.power_link_dispel_percent),
        ] {
            w.scenario_add_global(p, effect.spell_in(rules).expect("the spell"));
            kept += percent;
            let want = if numbers.dispel_bonuses_add {
                own + kept
            } else {
                own * (100 + kept) / 100
            };
            assert_eq!(w.dispel_power_percent(p), want, "{m}: {effect:?}");
        }
        added += usize::from(numbers.dispel_bonuses_add);
    }
    assert!(added > 0);
}
