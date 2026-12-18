//! Class 9, Caster of Magic's events (`mods/caster_of_magic`): AEther Flux and Stroke of Genius,
//! and what the moons and conjunctions add. The numbers are read from the mod.

use f4x_core::player::PlayerId;
use f4x_core::rules::{Duration, SpellId, SpellTarget};
use f4x_core::world::testutil::Table;
use f4x_core::world_event::EventKind;
use f4x_def::content::Content;

use crate::support::{mod_worlds, with_mod};

fn caster_of_magic() -> Content {
    with_mod("caster_of_magic")
}

/// The worlds of the tests, playing Caster of Magic with random events off, and a wizard each.
fn games() -> Vec<(String, Table, PlayerId)> {
    mod_worlds("caster_of_magic")
        .into_iter()
        .map(|(name, mut w)| {
            let p = w.wizards()[0];
            w.set_human(Some(p));
            // A human wizard has no computer level's shares.
            w.apply_wizard_settings();
            w.scenario_change_settings(|g| g.events.random_events = false);
            (name, w, p)
        })
        .collect()
}

/// The costs of the spells a fixed price does not cover, and which of them enchant a unit.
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
    let content = std::sync::Arc::new(caster_of_magic());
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
            // The same wizard, now one the computer plays.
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
            // In a battle the price is the same for the computer wizard.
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
        // The human wizard never gets it, whatever the level.
        assert_eq!(costs(&w, p), as_human, "{name}");
    }
}

/// One turn of growth of the first outpost-to-be of each world's first wizard, played by the
/// computer with a bonus of `bonus` percent, from an empty outpost and the same draws every time:
/// for each world its name, the largest size of the city, and the tens it grew.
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
            // The level's excess over 100 adds that many points to the percent of the people
            // the outpost grows by: that share of them, in tens, to within a ten's rounding.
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
