//! The spells that pay only in a narrow situation (`docs/ai-design.md` section 18): Transmute,
//! Dark Rituals, Spell Lock and Planar Seal. `wizardry.rs` decides when each is cast.
//!
//! Tests: at the end of this file, on the shipped rules.

use crate::rank::Rank;
use f4x_core::city::economy::{area_offsets, works};
use f4x_core::map::{Plane, Position};
use f4x_core::player::view::PlayerView;
use f4x_core::rules::exec::Target;
use f4x_core::spell::city::CityEffect;
use f4x_core::spell::unit_effect::UnitEffect;
use f4x_core::unit::WEAPON_MAGIC;
use f4x_def::rules::effects::Effect;
use f4x_def::rules::{Duration, SpellId, SpellTarget, Stat};

use crate::lever::Levered;
use crate::phase::{Goal, Phase};
use crate::view::{is_fighter, unit_strength};

/// The silver ore to make mithril of, for an own city whose recruits would be armed with it: the
/// city has the means to work the ore (an alchemists guild, or Alchemy where the setting says so)
/// and has no ore better than plain magic weapons yet. The most productive such city comes first.
/// A square a rival's city works is left, as it would arm the rival too.
pub(crate) fn transmute_target(view: &PlayerView, spell: SpellId) -> Option<Target> {
    let mithril = view.content().features.id_numbered(12)?; // mithril_ore
    let rivals: Vec<Position> = view
        .known_cities()
        .into_iter()
        .filter(|&(_, owner, _)| view.is_diplomat(owner))
        .map(|(_, _, p)| p)
        .collect();
    let mut cities: Vec<(hecs::Entity, Position)> = view
        .my_cities()
        .into_iter()
        .filter(|&(c, _)| view.city_ore_weapons(c) == Some(WEAPON_MAGIC))
        .collect();
    cities.sort_by_key(|&(c, _)| {
        (
            std::cmp::Reverse(view.city_economy(c).map(|e| e.production)),
            view.serial_of(c),
        )
    });
    let (width, _) = view.map_size()?;
    cities.into_iter().find_map(|(_, at)| {
        area_offsets()
            .filter_map(|(dx, dy)| view.shift(at, dx, dy))
            .filter(|&p| view.transmute_result(p) == Some(mithril) && !view.is_corrupted(p))
            .filter(|&p| {
                !rivals
                    .iter()
                    .any(|&r| r.plane == p.plane && works(width, r, p))
            })
            .map(Target::Tile)
            .find(|&t| view.can_aim(spell, Some(t)))
    })
}

/// The mana the religious buildings of an own city give (what Dark Rituals gives again), none
/// while Evil Presence lies on it.
fn religious_mana(view: &PlayerView, city: hecs::Entity) -> i32 {
    if view
        .city_curses(city)
        .into_iter()
        .any(|s| CityEffect::EvilPresence.is_in(view.spell(s)))
    {
        return 0;
    }
    let rules = &view.content().rules;
    view.city_buildings(city)
        .into_iter()
        .map(|b| rules.buildings.get(b))
        .filter(|b| {
            rules
                .config
                .spell_effects
                .religious_buildings
                .contains(&f4x_def::rules::BuildingId::new(b.num))
        })
        .flat_map(|b| &b.effects)
        .map(|r| match &r.effect {
            Effect::Modify {
                stat: Stat::CityMana,
                value,
                ..
            } => value.floor(),
            _ => 0,
        })
        .sum()
}

/// The city for Dark Rituals: one that has all but stopped growing, is calm, and whose religious
/// buildings give much mana (`rituals_*`); the one that gives the most.
pub(crate) fn rituals_target(view: &PlayerView, spell: SpellId) -> Option<Target> {
    let magic = view.levers().magic;
    view.my_cities()
        .into_iter()
        .filter(|&(c, _)| !view.city_enchantments(c).contains(&spell))
        .filter_map(|(c, _)| {
            let e = view.city_economy(c)?;
            let limit = e.max_size.min(view.max_city_size());
            let full = e.figures > 0 && e.figures + magic.rituals_room >= limit;
            let calm = e.rebels * 100 <= e.figures * magic.rituals_rebels_percent;
            let mana = religious_mana(view, c);
            (full && calm && mana >= magic.rituals_power).then_some((mana, e.rebels, c))
        })
        .min_by_key(|&(mana, rebels, c)| (std::cmp::Reverse(mana), rebels, view.serial_of(c)))
        .map(|(.., c)| Target::City(c))
        .filter(|&t| view.can_aim(spell, Some(t)))
}

/// The lasting spells on a unit that its owner cast to make it better (what Spell Lock keeps).
pub(crate) fn kept_spells(view: &PlayerView, unit: hecs::Entity) -> Vec<SpellId> {
    view.unit_enchantments(unit)
        .into_iter()
        .filter(|&s| {
            let def = view.spell(s);
            def.target == SpellTarget::OwnUnit
                && def.duration == Duration::Permanent
                && UnitEffect::of(def) != Some(UnitEffect::SpellLock)
        })
        .collect()
}

/// The unit for Spell Lock: a fighter far stronger than the average one (`lock_edge`) that
/// carries many lasting spells (`lock_enchantments`); the one whose spells cost the most.
pub(crate) fn lock_target(view: &PlayerView, spell: SpellId) -> Option<Target> {
    let magic = view.levers().magic;
    let mut fighters: Vec<hecs::Entity> = view
        .my_units()
        .into_iter()
        .filter(|&u| is_fighter(view, u))
        .collect();
    view.sort_by_serial(&mut fighters);
    let strengths: Vec<f32> = fighters.iter().map(|&u| unit_strength(view, u)).collect();
    let average = strengths.iter().sum::<f32>() / fighters.len().max(1) as f32;
    fighters
        .into_iter()
        .zip(strengths)
        .filter(|&(u, strength)| {
            strength >= average * magic.lock_edge && !view.unit_enchantments(u).contains(&spell)
        })
        .filter_map(|(u, strength)| {
            let kept = kept_spells(view, u);
            let cost: i32 = kept.iter().map(|&s| view.casting_cost(s)).sum();
            (kept.len() >= magic.lock_enchantments && view.can_aim(spell, Some(Target::Unit(u))))
                .then_some((cost, strength, u))
        })
        .max_by(|a, b| a.0.cmp(&b.0).then(a.1.rank_cmp(&b.1)))
        .map(|(.., u)| Target::Unit(u))
}

/// Whether keeping the planes apart pays, seen from the wizard's own plane (the fortress's):
///
/// - a wizard at war has cities on both planes and cannot send help across;
/// - a wizard at war lives on the other plane alone, and is shut out while this one still has a
///   use for the time (not in the last phase, unless that is spent on the Spell of Mastery);
/// - on Myrror with no rival's city known there, the same: the plane is kept to itself.
pub(crate) fn seal_pays(view: &PlayerView, round: u32) -> bool {
    let Some(home) = view.fortress().map(|f| f.plane) else {
        return false;
    };
    let rivals: Vec<(f4x_core::player::PlayerId, Plane)> = view
        .known_cities()
        .into_iter()
        .filter(|&(_, owner, _)| view.is_diplomat(owner))
        .map(|(_, owner, p)| (owner, p.plane))
        .collect();
    let shelter =
        crate::phase::phase(view, round) != Phase::Win || crate::phase::goal(view) == Goal::Mastery;
    let war = view.foes_at_war().into_iter().any(|r| {
        let here = rivals.iter().any(|&(o, p)| o == r && p == home);
        let there = rivals.iter().any(|&(o, p)| o == r && p != home);
        there && (here || shelter)
    });
    let alone = home == Plane::Myrror && rivals.iter().all(|&(_, p)| p != home);
    war || (alone && shelter)
}

/// Whether to cast Planar Seal now: it pays, and nothing of the wizard's own needs to cross:
/// every city and unit is on the fortress's plane, and so is the campaign's target.
pub(crate) fn seal_wanted(view: &PlayerView, campaign: Option<Position>, round: u32) -> bool {
    let Some(home) = view.fortress().map(|f| f.plane) else {
        return false;
    };
    let at_home = view.my_cities().into_iter().all(|(_, p)| p.plane == home)
        && view
            .my_units()
            .into_iter()
            .all(|u| view.own_position(u).is_none_or(|p| p.plane == home));
    at_home && campaign.is_none_or(|c| c.plane == home) && seal_pays(view, round)
}

#[cfg(test)]
#[allow(clippy::disallowed_types)] // a test builds the world, then plays through a seat (task 906)
mod tests {
    use super::*;
    use crate::testworld::{
        at, build, game, game_rival_across, shipped, spawn, COAST_CITY, ENEMY_CITY, P0, P1,
    };
    use f4x_core::diplomacy::DiplomacyCommand;
    use f4x_core::map::terrain::TerrainClass;
    use f4x_core::wizard::fortress::Fortress;
    use f4x_core::world::Command;
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn spell(id: u16) -> Result<SpellId, String> {
        shipped()
            .rules
            .spells
            .id_numbered(id)
            .ok_or_else(|| format!("no spell {id}"))
    }

    /// The test world with a known spell and the home city, which holds the fortress.
    fn home(mut w: Game, number: u16) -> Result<(Game, SpellId, hecs::Entity), String> {
        let id = spell(number)?;
        w.cheat_learn_spell(P0, id);
        w.reveal_map(P0);
        let square = at(COAST_CITY.0, COAST_CITY.1);
        w.wizard_mut(P0)
            .ok_or("player 0 is a wizard")?
            .put(Some(Fortress(square)));
        let city = w.economy().city_at(square).ok_or("the home city")?;
        Ok((w, id, city))
    }

    fn war(w: &mut Game) {
        w.make_contact(P0, P1);
        w.command(Command::Diplomacy(DiplomacyCommand::DeclareWar {
            player: P0,
            on: P1,
        }));
    }

    #[test]
    fn transmute_makes_mithril_of_the_silver_of_a_city_with_an_alchemists_guild() -> TestResult {
        let (mut w, transmute, _) =
            home(game(COAST_CITY, 8 /* high_men */), 18 /* transmute */)?;
        let features = &shipped().features;
        let silver = features.id_numbered(19); // silver_ore
        let mithril = features.id_numbered(12); // mithril_ore
        let lay = |w: &mut Game, dx: u32, ore| -> TestResult {
            let square = at(COAST_CITY.0 - dx, COAST_CITY.1);
            let hills = w
                .content()
                .terrains
                .first_of_class(TerrainClass::Hills, square.plane)
                .ok_or("hills are shipped")?;
            w.scenario_set_terrain(square, hills);
            assert!(w.cheat_set_feature(square, ore));
            Ok(())
        };
        lay(&mut w, 1, silver)?;
        let aim = |w: &Game| transmute_target(&PlayerView::new(w, P0), transmute);
        assert_eq!(aim(&w), None, "no guild: the ore would arm nobody");
        build(
            &mut w,
            at(COAST_CITY.0, COAST_CITY.1),
            &[19 /* alchemists_guild */],
        );
        assert_eq!(
            aim(&w),
            Some(Target::Tile(at(COAST_CITY.0 - 1, COAST_CITY.1)))
        );
        lay(&mut w, 2, mithril)?;
        assert_eq!(aim(&w), None, "the city has mithril already");
        Ok(())
    }

    #[test]
    fn dark_rituals_waits_for_a_full_city_with_many_religious_buildings() -> TestResult {
        let (mut w, rituals, city) = home(
            game(COAST_CITY, 8 /* high_men */),
            163, /* dark_rituals */
        )?;
        let square = at(COAST_CITY.0, COAST_CITY.1);
        let aim = |w: &Game| rituals_target(&PlayerView::new(w, P0), rituals);
        let fill = |w: &mut Game| -> TestResult {
            let view = PlayerView::new(w, P0);
            let full = view.city_economy(city).ok_or("an economy")?.max_size;
            let full = full.min(view.max_city_size());
            w.scenario_set_citizens(city, full);
            Ok(())
        };
        build(&mut w, square, &[22 /* shrine */, 23 /* temple */]);
        fill(&mut w)?;
        assert_eq!(aim(&w), None, "too little mana to gain");
        build(&mut w, square, &[24 /* parthenon */, 25 /* cathedral */]);
        fill(&mut w)?;
        assert_eq!(aim(&w), Some(Target::City(city)));
        w.scenario_set_citizens(city, 4);
        assert_eq!(aim(&w), None, "the city is still growing");
        fill(&mut w)?;
        w.scenario_enchant_city(city, rituals, P0);
        assert_eq!(aim(&w), None, "it has the spell");
        Ok(())
    }

    #[test]
    fn spell_lock_guards_a_champion_that_carries_many_spells() -> TestResult {
        let (mut w, lock, _) = home(game(COAST_CITY, 8 /* high_men */), 54 /* spell_lock */)?;
        let square = at(COAST_CITY.0 - 1, COAST_CITY.1);
        spawn(&mut w, P0, square, 104 /* high_men_spearmen */, 6);
        let champion = spawn(&mut w, P0, square, 164 /* great_drake */, 1)[0];
        let aim = |w: &Game| lock_target(&PlayerView::new(w, P0), lock);
        for number in [4 /* giant_strength */, 24 /* iron_skin */] {
            w.scenario_enchant_unit(champion, spell(number)?, P0);
        }
        assert_eq!(aim(&w), None, "two spells are soon cast again");
        w.scenario_enchant_unit(champion, spell(21 /* elemental_armor */)?, P0);
        assert_eq!(aim(&w), Some(Target::Unit(champion)));
        w.scenario_enchant_unit(champion, lock, P0);
        assert_eq!(aim(&w), None, "it is locked");
        Ok(())
    }

    #[test]
    fn the_planes_are_sealed_against_an_enemy_on_the_other_one_until_it_stops_paying() -> TestResult
    {
        let (mut w, _, _) = home(
            game_rival_across(COAST_CITY, 8 /* high_men */),
            135, /* planar_seal */
        )?;
        let far = Position {
            plane: Plane::Myrror,
            ..at(ENEMY_CITY.0, ENEMY_CITY.1)
        };
        let early = 1;
        let late = shipped().rules.ai_strategy.planning.late_turn;
        let view = PlayerView::new(&w, P0);
        assert!(!seal_wanted(&view, None, early), "a neighbour at peace");
        war(&mut w);
        let view = PlayerView::new(&w, P0);
        assert!(seal_wanted(&view, None, early));
        assert!(
            !seal_wanted(&view, Some(far), early),
            "the army is bound across"
        );
        assert!(!seal_pays(&view, late), "in the last phase it attacks");
        spawn(&mut w, P0, far, 104 /* high_men_spearmen */, 1);
        let view = PlayerView::new(&w, P0);
        assert!(!seal_wanted(&view, None, early), "a unit would be cut off");
        assert!(seal_pays(&view, early), "a seal that stands is kept");
        Ok(())
    }
}
