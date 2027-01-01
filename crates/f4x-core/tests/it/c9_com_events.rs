//! Class 9: Caster of Magic's events.

use f4x_core::player::PlayerId;
use f4x_core::rules::{Duration, SpellId, SpellTarget};
use f4x_core::world::testutil::Table;
use f4x_core::world_event::EventKind;
use f4x_def::content::Content;
use f4x_def::half_int::HalfInt;

use crate::support::{mod_worlds, with_mod};

fn caster_of_magic() -> std::sync::Arc<Content> {
    with_mod("caster_of_magic")
}

fn games() -> Vec<(String, Table, PlayerId)> {
    mod_worlds("caster_of_magic")
        .into_iter()
        .map(|(name, mut w)| {
            let p = w.wizards()[0];
            w.set_human(Some(p));
            w.apply_wizard_settings();
            w.scenario_change_settings(|g| g.events.random_events = false);
            (name, w, p)
        })
        .collect()
}

fn costs(w: &Table, p: PlayerId) -> Vec<(SpellId, bool, i32)> {
    let spells = w.content().rules.spells.iter();
    spells
        .filter(|(_, d)| !d.fixed_cost)
        .map(|(id, d)| {
            let own = d.target == SpellTarget::OwnUnit && d.duration == Duration::Permanent;
            (id, own, w.casting_cost(p, id, false))
        })
        .collect()
}

#[test]
fn aether_flux_cheapens_every_spell_and_the_good_moon_the_unit_enchantments() {
    let rules = caster_of_magic().rules.config.events.clone();
    for (event, cut, only_enchantments) in [
        (EventKind::AetherFlux, rules.flux_cost_cut, false),
        (EventKind::GoodMoon, rules.good_moon_enchantment_cut, true),
    ] {
        for (name, mut w, p) in games() {
            let before = costs(&w, p);
            w.scenario_start_event(event);
            for &(spell, own, was) in &before {
                let want = if own || !only_enchantments {
                    was - was * cut / 100
                } else {
                    was
                };
                let is = w.casting_cost(p, spell, false);
                assert_eq!(is, want, "{name}: {event:?} {spell:?}");
            }
            assert!(before.iter().any(|&(_, own, _)| own), "{name}");
        }
    }
}

#[test]
fn a_stroke_of_genius_finishes_every_wizards_research() {
    for (name, mut w, p) in games() {
        let wizards = w.wizards();
        let busy: Vec<PlayerId> = wizards
            .iter()
            .copied()
            .filter(|&q| w.wizard(q).and_then(|m| m.researching()).is_some())
            .collect();
        w.cheat_event(EventKind::StrokeOfGenius, p)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        for q in busy {
            let left = w.wizard(q).map(|m| m.research_remaining());
            assert_eq!(left, Some(0), "{name}: {q:?}");
        }
    }
}

#[test]
fn the_sky_says_what_the_running_events_change_in_a_battle() {
    let content = caster_of_magic();
    let rules = content.rules.config.events.clone();
    for (name, mut w, _) in games() {
        assert_eq!(w.events().sky(&rules), Default::default(), "{name}");
        w.scenario_start_event(EventKind::BadMoon);
        w.scenario_start_event(EventKind::ConjunctionSorcery);
        let sky = w.events().sky(&rules);
        assert_eq!(sky.resistance_loss, rules.bad_moon_resistance, "{name}");
        assert_eq!((sky.creature_bonus, sky.damage_percent), (0, 0), "{name}");
        assert_eq!(
            w.events().skill_times(&rules),
            rules.sorcery_skill_times,
            "{name}"
        );
    }
}

#[test]
fn a_computer_wizards_overland_spells_cost_its_levels_share_and_nothing_else_changes() {
    let content = caster_of_magic();
    let settings = content.settings.clone();
    for (name, mut w) in mod_worlds("caster_of_magic") {
        let p = w.wizards()[0];
        let other = w.wizards()[1];
        w.scenario_change_settings(|g| g.events.random_events = false);
        w.set_human(Some(p));
        w.apply_wizard_settings();
        let as_human = costs(&w, p);
        let in_battle: Vec<(SpellId, i32)> = w
            .content()
            .rules
            .spells
            .iter()
            .map(|(id, _)| (id, w.casting_cost(p, id, true)))
            .collect();
        for level in 0..=settings.last_level() {
            let ai = settings.level(level).expect("the level is listed").ai;
            w.scenario_change_settings(|g| g.ai = ai);
            w.set_human(Some(other));
            w.apply_wizard_settings();
            let as_computer = costs(&w, p);
            assert_eq!(as_human.len(), as_computer.len());
            for ((id, _, human), (_, _, computer)) in as_human.iter().zip(&as_computer) {
                let def = w.content().rules.spells.get(*id);
                let want = if def.ai_cost_exempt {
                    *human
                } else {
                    *human * i32::from(ai.spell_cost_percent) / 100
                };
                assert_eq!(*computer, want, "{name}, level {level}, {}", def.id);
            }
            for (id, human) in &in_battle {
                assert_eq!(
                    w.casting_cost(p, *id, true),
                    *human,
                    "{name}, level {level}"
                );
            }
            w.set_human(Some(p));
            w.apply_wizard_settings();
        }
        assert_eq!(costs(&w, p), as_human, "{name}");
    }
}

fn outpost_tens(bonus: u16) -> Vec<(String, i32, u32)> {
    let mut out = Vec::new();
    for (name, mut w, p) in games() {
        let Some((city, _)) = w.economy().cities_of(p).into_iter().next() else {
            continue;
        };
        w.set_human(None);
        w.scenario_change_settings(|g| g.ai.outpost_growth_percent = bonus);
        w.apply_wizard_settings();
        w.scenario_make_outpost(city, 0);
        let size = w
            .economy()
            .city_economy_with(city, 0)
            .map_or(0, |e| e.max_size as i32);
        w.scenario_grow_outpost(city);
        let pop = w.city_population(city);
        assert_eq!(
            pop.figures, 0,
            "{name}: the outpost became a city in a turn"
        );
        out.push((name, size, pop.tens));
    }
    out
}

#[test]
fn a_computer_wizards_outpost_adds_its_levels_excess_over_a_hundred_to_the_growth_percent() {
    let steady = caster_of_magic()
        .rules
        .config
        .outpost
        .steady
        .expect("the mod has steady outposts");
    let base = outpost_tens(100);
    assert!(
        !base.is_empty(),
        "no world had a city to make an outpost of"
    );
    for more in [10u16, 30, 50] {
        for ((name, size, was), (_, _, got)) in base.iter().zip(outpost_tens(100 + more)) {
            let people = i64::from((size + steady.extra_size) * steady.factor);
            let want = people * i64::from(more) / 1000;
            let moved = i64::from(got) - i64::from(*was);
            assert!(
                (moved - want).abs() <= 1,
                "{name}: bonus +{more}: the tens moved by {moved}, wanted about {want}"
            );
        }
    }
}

const WITH_RUNNING_EVENTS: [&str; 2] = ["caster_of_magic_2", "warlord"];

#[test]
fn a_running_event_does_to_cities_units_and_spells_what_its_row_says() {
    use f4x_core::rules::{Stat, UnitKind};
    let quiet = |m: &str| {
        let mut w = mod_worlds(m).remove(0).1;
        w.scenario_change_settings(|g| g.events.random_events = false);
        w
    };
    for m in WITH_RUNNING_EVENTS {
        let rules = with_mod(m).rules.config.events.clone();
        assert!(!rules.running.is_empty(), "{m}: no event has a row");
        let calm = quiet(m);
        let p = calm.wizards()[0];
        let before = calm.income(p);
        let mut later = quiet(m);
        later.start_player_turn(p, 1);
        for row in &rules.running {
            let name = format!("{m}: {:?}", row.event);
            let mut under = quiet(m);
            under.scenario_start_event(row.event);
            assert_eq!(
                under.dispel_percent(None, Some(p)),
                calm.dispel_percent(None, Some(p)) + row.dispel_resist_percent,
                "{name}"
            );
            let after = under.income(p);
            assert_eq!(
                after.split.research,
                before.split.research * row.research_times.unwrap_or(1),
                "{name}"
            );
            assert_eq!(
                after.split.mana,
                before.split.mana * row.mana_times.unwrap_or(1),
                "{name}"
            );
            let gifts = row.units.as_ref();
            let moves: i32 = gifts
                .iter()
                .flat_map(|u| &u.gives)
                .filter(|(stat, _)| *stat == Stat::Moves)
                .map(|&(_, more)| more)
                .sum();
            let points = |w: &Table| w.wizard(p).expect("a wizard").skill_points();
            let had = points(&under);
            under.start_player_turn(p, 1);
            assert_eq!(
                points(&under) - had,
                (points(&later) - points(&calm)) * row.skill_times.unwrap_or(1),
                "{name}"
            );
            let units = under.units();
            for u in units.player_units(p) {
                let creature = units
                    .unit_def(u)
                    .is_some_and(|d| d.kind == UnitKind::Summoned);
                let meant = gifts.is_some_and(|g| g.creatures == creature);
                assert_eq!(
                    units.unit_moves_left(u),
                    units.unit_max_moves(u) + HalfInt::from_int(if meant { moves } else { 0 }),
                    "{name}"
                );
            }
        }
    }
}

#[test]
fn an_event_ends_by_the_chance_of_its_rules() {
    use f4x_core::world_event::{end_die, flat_end, world_end};
    for m in WITH_RUNNING_EVENTS {
        let rules = with_mod(m).rules.config.events.clone();
        let (after, percent) = rules.end_chance.expect("a chance");
        let die = end_die(&rules);
        for turns in 0..=after + die {
            let ends = (1..=die).filter(|&r| world_end(&rules, r, turns)).count() as u32;
            assert_eq!(ends, (turns.saturating_sub(after) * percent).min(die));
            let flat = (1..=die).filter(|&r| flat_end(&rules, r, turns)).count() as u32;
            assert_eq!(flat, ends);
        }
    }
}

/// Class 8 of the events that bring something: what is on the map after them is what their rules say.
#[test]
fn a_monster_invasion_puts_stacks_of_one_creature_on_free_land_near_the_wizards_cities() {
    use f4x_core::player::MONSTERS;
    let mut came = 0;
    for m in WITH_RUNNING_EVENTS {
        let rules = with_mod(m).rules.config.events.invasion.clone();
        let rules = rules.expect("an invasion");
        let largest = (rules.stacks.iter())
            .map(|s| s.size.base + s.size.rolls * s.size.step)
            .max()
            .expect("a stack");
        for (name, mut w) in mod_worlds(m) {
            for later in [30, 100, 200] {
                let round = rules.turns_less as u32 + later;
                w.set_round(round);
                let before = w.units().all_units();
                let taken: Vec<_> = (before.iter())
                    .filter_map(|&u| w.units().unit_position(u))
                    .collect();
                let p = w.wizards()[0];
                w.cheat_event(EventKind::MonsterInvasion, p)
                    .expect("an invasion");
                let new: Vec<_> = (w.units().all_units().into_iter())
                    .filter(|u| !before.contains(u))
                    .collect();
                came += new.len();
                let most = later as i32 * rules.cost_per_turn;
                let kinds: std::collections::BTreeSet<_> = new
                    .iter()
                    .filter_map(|&u| w.units().unit_kind_id(u))
                    .collect();
                assert!(kinds.len() <= 1, "{name}: {kinds:?}");
                for &u in &new {
                    let at = w.units().unit_position(u).expect("a place");
                    let def = w.units().unit_def(u).expect("a kind");
                    let cost = def.lair_cost.unwrap_or(def.cost) as i32;
                    assert_eq!(w.units().unit_owner(u), Some(MONSTERS), "{name}");
                    assert!(
                        (most / rules.least_part..=most).contains(&cost),
                        "{name}: {cost}"
                    );
                    assert!(!taken.contains(&at), "{name}: {at:?} was not free");
                    assert!(w.units().units_at(at).len() as i32 <= largest, "{name}");
                    assert!(w.economy().feature_entity_at(at).is_none(), "{name}");
                    let near = w.wizards().iter().any(|&p| {
                        w.economy().cities_of(p).iter().any(|(_, c)| {
                            let grid = w.map().expect("a map").plane(at.plane);
                            c.plane == at.plane
                                && grid.chebyshev((at.x, at.y), (c.x, c.y)) <= rules.squares
                        })
                    });
                    assert!(near, "{name}: {at:?} is far from every wizard");
                }
            }
        }
    }
    assert!(came > 0, "no invasion brought anyone");
}

#[test]
fn an_island_rises_from_the_open_sea_with_guarded_sites_that_hold_what_the_rules_say() {
    use f4x_core::map::terrain::TerrainClass;
    let mut rose = 0;
    for m in WITH_RUNNING_EVENTS {
        let rules = with_mod(m)
            .rules
            .config
            .events
            .island
            .clone()
            .expect("an island");
        for (name, mut w) in mod_worlds(m) {
            let p = w.wizards()[0];
            let sea = |w: &Table| -> Vec<_> {
                let map = w.map().expect("a map");
                f4x_core::map::Plane::all()
                    .flat_map(|plane| {
                        let all: Vec<_> = map.plane(plane).size().all().collect();
                        all.into_iter()
                            .map(move |(x, y)| f4x_core::map::Position { plane, x, y })
                    })
                    .filter(|&at| w.economy().terrain_class_at(at) == Some(TerrainClass::Ocean))
                    .collect()
            };
            let before = sea(&w);
            let sites = w.economy().lairs().len();
            if w.cheat_event(EventKind::RaisingIsland, p).is_err() {
                continue;
            }
            rose += 1;
            let after = sea(&w);
            let land: Vec<_> = before.into_iter().filter(|a| !after.contains(a)).collect();
            let side = 2 * rules.land + 1;
            assert_eq!(land.len() as i32, side * side, "{name}");
            let volcanoes = land
                .iter()
                .filter(|&&a| w.economy().volcano_at(a).is_some());
            assert_eq!(volcanoes.count(), 1, "{name}");
            let lairs: Vec<_> = land
                .iter()
                .filter_map(|&a| w.economy().lair_at(a))
                .collect();
            assert_eq!(lairs.len() as u32, rules.sites, "{name}");
            assert_eq!(w.economy().lairs().len() - sites, lairs.len(), "{name}");
            assert!(
                lairs.iter().all(|l| !l.guards.is_empty()),
                "{name}: no guards"
            );
            let first = (lairs.iter()).any(|l| l.special == rules.first_hoard.spell);
            assert!(first, "{name}: no site holds the first hoard");
            for lair in &lairs {
                let holds = std::iter::once(&rules.first_hoard)
                    .chain(&rules.hoards)
                    .any(|h| {
                        h.spell == lair.special
                            && h.items.len() == lair.items.len()
                            && h.mana.is_some() == (lair.mana > 0)
                    });
                assert!(holds && lair.gold == 0, "{name}: {lair:?}");
            }
        }
    }
    assert!(rose > 0, "no world had the sea for an island");
}

#[test]
fn no_event_is_drawn_before_the_first_turn_for_events() {
    for m in WITH_RUNNING_EVENTS {
        let first = with_mod(m).rules.config.events.first_turn;
        assert!(first > 1, "{m}: events have no first turn");
        for (name, mut w) in mod_worlds(m) {
            w.scenario_change_settings(|g| {
                g.events.random_events = true;
                g.world.raiders_enabled = false;
                g.world.monsters_enabled = false;
            });
            let quiet = w.events().last_event();
            let mut drawn = false;
            for round in 1..first * 10 {
                w.set_round(round);
                let before = w.turn_progress() < first;
                let (world, rng) = w.world_and_rng();
                world.advance(|world| world.start_round(rng));
                let now = w.events().last_event();
                assert!(!before || now == quiet, "{name}: an event in round {round}");
                drawn |= now != quiet;
            }
            assert!(drawn, "{name}: no event at all");
        }
    }
}
