//! Class 9: what the spells Caster of Magic II brought do, read from the settings of each version that has them.

use f4x_core::rules::{Stat, UnitKind};
use f4x_core::world::Command;
use f4x_def::map::TerrainClass;
use f4x_def::rules::effects::{Condition, Effect};
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::{MovementType, SpellTarget};

use crate::c9_battle::{beside_the_sea, make};
use crate::c9_warlord::two_squares_beside;
use crate::support::mod_worlds;

const VERSIONS: [&str; 2] = ["caster_of_magic_2", "warlord"];

#[test]
fn who_hovers_after_an_enchantment_stays_over_the_sea_until_it_reaches_land() {
    let mut tried = 0;
    for (name, mut w) in VERSIONS.into_iter().flat_map(mod_worlds) {
        let content = w.content().clone();
        let mut spells = content.rules.spells.iter();
        let Some((spell, ability)) = spells.find_map(|(s, d)| Some((s, d.hovers_after?))) else {
            continue;
        };
        let Some((shore, sea)) = beside_the_sea(&w, TerrainClass::Grassland) else {
            continue;
        };
        let walks = |d: &f4x_core::rules::UnitDef| {
            let mut flags =
                (d.abilities.iter()).flat_map(|&a| &content.rules.abilities.get(a).flags);
            d.kind == UnitKind::Normal
                && d.movement == MovementType::Walking
                && !flags.any(|f| [UnitFlag::Flies, UnitFlag::WaterWalking].contains(f))
        };
        let mut kinds = content.rules.units.iter().filter(|(_, d)| walks(d));
        let kind = kinds.next().expect("a walker").0;
        let p = w.wizards()[0];
        let unit = make(&mut w, p, shore, kind);
        let on_land = make(&mut w, p, shore, kind);
        let needs = |w: &f4x_core::world::World, u| w.economy().needs_ship(u, false);
        assert!(needs(&w, unit), "{name}: a walker");

        w.scenario_add_global(p, spell);
        assert!(!needs(&w, unit), "{name}: it carries over the sea");
        let step = |to| Command::MoveStack {
            units: vec![unit],
            to,
        };
        let out = w.apply(step(sea));
        assert_eq!(w.units().unit_position(unit), Some(sea), "{name}: {out:?}");

        w.apply(Command::TurnOffSpell { player: p, spell });
        assert!(!w.has_global(p, spell), "{name}");
        assert!(w.units().unit_abilities(unit).contains(&ability), "{name}");
        assert!(!needs(&w, unit), "{name}: it hovers");
        assert!(needs(&w, on_land), "{name}: who stands on land walks");

        let again = w.snapshot().restore(content.clone()).expect("a save");
        let kept = again.units().units_at(sea);
        assert!(!kept.is_empty(), "{name}: saved over the sea");
        assert!(
            kept.iter().all(|&u| !needs(&again, u)),
            "{name}: saved hovering"
        );

        let back = w.apply(step(shore));
        assert_eq!(
            w.units().unit_position(unit),
            Some(shore),
            "{name}: {back:?}"
        );
        assert!(needs(&w, unit), "{name}: on land it walks again");
        tried += 1;
    }
    assert!(tried > 0, "no world had a shore");
}

#[test]
fn an_enchantment_gives_a_unit_of_a_level_other_things_in_battle_than_on_the_map() {
    let mut tried = 0;
    for (name, mut w) in VERSIONS.into_iter().flat_map(mod_worlds) {
        let content = w.content().clone();
        let rules = &content.rules;
        let of_level = |c: &Condition| match c {
            Condition::All(all) => all.contains(&Condition::CastInBattle),
            _ => false,
        };
        let spells = rules
            .spells
            .iter()
            .filter(|(_, d)| d.target == SpellTarget::OwnUnit);
        for (spell, def) in spells {
            let mut gifts = def.effects.iter().filter(|r| of_level(&r.condition));
            let Some(Effect::GrantAbility(gift)) = gifts.next().map(|r| &r.effect) else {
                continue;
            };
            let fights = |d: &f4x_core::rules::UnitDef| {
                d.kind == UnitKind::Normal && d.is_fighter() && !d.abilities.contains(gift)
            };
            let kind = rules
                .units
                .iter()
                .find(|(_, d)| fights(d))
                .expect("a fighter")
                .0;
            let (p, other) = (w.wizards()[0], w.wizards()[1]);
            let city = w.economy().cities_of(p)[0].0;
            let (first, second) = two_squares_beside(&mut w, city, kind, other);
            let unit = make(&mut w, p, first, kind);
            let foe = make(&mut w, other, second, kind);
            for xp in [0, u32::MAX] {
                w.scenario_set_experience(unit, xp);
                let facts = w.battle_facts(&[unit], &[foe]).expect("facts");
                let mut b = f4x_battle::battle::Battle::from_facts(&facts).battle;
                assert!(!b.units[0].has(*gift), "{name}: {}", def.id);
                b.enchant_unit(0, spell, b.attacker, &[], &[]);
                assert_eq!(b.units[0].has(*gift), xp > 0, "{name}: {}", def.id);
            }
            let moves = w.units().unit_stat(unit, Stat::Moves);
            w.scenario_enchant_unit(unit, spell, p);
            assert!(
                w.units().unit_stat(unit, Stat::Moves) > moves,
                "{name}: {}",
                def.id
            );
            assert!(
                !w.units().unit_abilities(unit).contains(gift),
                "{name}: {}",
                def.id
            );
            tried += 1;
        }
    }
    assert!(tried > 0, "a version has such a spell");
}
