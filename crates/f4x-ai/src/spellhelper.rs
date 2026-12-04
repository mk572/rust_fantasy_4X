//! The spell helper (task 488): the AI decides what it wants to spend mana on, an intent (the
//! `Kind` of spell: an army, a buff, a blow at an enemy city), and the helper rates the spells the
//! wizard knows for that intent and returns them best first. The rating uses the mana cost, the
//! upkeep, what the spell brings (the strength of the creatures it summons) and how much the
//! wizard's books favour its realm. The AI never names a spell itself. The weights are numbers
//! in one place, so a run can tune them (`AIS_RATE_*`) and a later fit can learn them.

use crate::lever::Levered;
use crate::military::average_strength;
use crate::view::{fighting_strength, is_fighter};
use f4x_core::map::Plane;
use f4x_core::player::view::PlayerView;
use f4x_def::rules::effects::Effect;
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::{CastContext, SpellDef, SpellId};

use crate::wizardry::Kind;

/// What a spell costs the wizard over its life, in mana: the casting cost and the upkeep it brings
/// for `upkeep_turns` turns: its own, that of the creatures it summons (both as the wizard pays
/// them, `PlayerView::spell_facts`) and `more` a turn (what a hero it brings is paid; gold, food
/// and mana weigh the same).
pub(crate) fn lifetime_mana(view: &PlayerView, spell: SpellId, more: f32) -> f32 {
    let upkeep = view.spell_facts(spell).map_or(0.0, |f| {
        f.upkeep.map_or(0.0, |u| u.as_f32()) + f.creature_upkeep.map_or(0.0, |u| u.as_f32())
    });
    (view.casting_cost(spell).max(1) as f32
        + (upkeep + more) * view.content().rules.config.upkeep_turns as f32)
        .max(1.0)
}

/// What a hero a spell brings is worth and what it is paid a turn: the mean over the heroes the
/// spell draws from (the whole class, as a human reads it in the spell's description, not who is
/// free), the worth at the level a hero comes at, times `hero_prospect` (a hero gains experience
/// and carries items). `None` for a spell that brings no hero.
fn summoned_hero(view: &PlayerView, def: &SpellDef) -> Option<(f32, f32)> {
    use f4x_core::hero::kind::{unit_of, CHAMPIONS, HEROES};
    use f4x_core::spell::hero::{torin, HeroSummon};
    let rules = &view.content().rules;
    let kinds: Vec<usize> = match HeroSummon::of(def)? {
        HeroSummon::Hero => (0..HEROES).collect(),
        HeroSummon::Champion => (HEROES..HEROES + CHAMPIONS).collect(),
        HeroSummon::Torin => vec![torin(rules)],
        HeroSummon::Resurrection => return None,
    };
    let units: Vec<&f4x_def::rules::UnitDef> = kinds
        .into_iter()
        .filter_map(|k| unit_of(rules, k))
        .map(|u| rules.units.get(u))
        .collect();
    if units.is_empty() {
        return None;
    }
    let n = units.len() as f32;
    let worth = units.iter().map(|d| rules.unit_worth(d, 0)).sum::<f32>() / n;
    let upkeep = units
        .iter()
        .map(|d| d.upkeep.gold.as_f32() + d.upkeep.food.as_f32() + d.upkeep.mana as f32)
        .sum::<f32>()
        / n;
    Some((worth * view.levers().magic.hero_prospect, upkeep))
}

/// What the creatures a spell summons are worth in battle, in the AI's own measure.
fn summoned_strength(view: &PlayerView, def: &SpellDef) -> f32 {
    def.effects
        .iter()
        .filter_map(|r| match r.effect {
            Effect::Summon { unit, count } => Some((unit, count)),
            _ => None,
        })
        .map(|(unit, count)| {
            view.content()
                .rules
                .unit_worth(view.content().rules.units.get(unit), 0)
                * f32::from(count)
        })
        .sum()
}

/// The unit a lasting spell on one unit does most for, with what it is worth: the strength it adds
/// to that unit (`PlayerView::unit_power_with_spell`) for each point of mana it costs, the casting
/// cost and the upkeep weighed as for a summon. Only a fighter that does not carry the spell yet
/// and that the game lets it be cast on counts, and a spell that adds nothing to any of them
/// (an ability the units have, a stat it does not read) is worth nothing and has no unit.
pub(crate) fn best_buff(view: &PlayerView, spell: SpellId) -> Option<(hecs::Entity, f32)> {
    let mana = lifetime_mana(view, spell, 0.0);
    let mut units: Vec<hecs::Entity> = view
        .my_units()
        .into_iter()
        .filter(|&u| is_fighter(view, u) && !view.unit_enchantments(u).contains(&spell))
        .collect();
    view.sort_by_serial(&mut units);
    let mut rated: Vec<(f32, hecs::Entity)> = units
        .into_iter()
        .map(|u| (view.unit_power_with_spell(u, spell) - view.unit_power(u), u))
        .filter(|&(gain, _)| gain > 0.0)
        .collect();
    // The first of equals in serial order wins: the sort is stable.
    rated.sort_by(|a, b| b.0.total_cmp(&a.0));
    rated
        .into_iter()
        .find(|&(_, u)| view.can_aim(spell, Some(f4x_core::rules::exec::Target::Unit(u))))
        .map(|(gain, u)| (u, gain / mana))
}

/// How good the spell is for its intent: higher is better. A spell that adds to the army is rated
/// by the strength it adds for each point of mana it costs over its life ([`lifetime_mana`]): a
/// summon by the creatures it brings, a hero summoning by the hero ([`summoned_hero`]), a lasting
/// spell on a unit by what it adds to the unit it does most for ([`best_buff`]). Every other spell
/// by its cost, a dear spell being the stronger, less its upkeep (task 705 rates them by effect).
pub fn rate(view: &PlayerView, spell: SpellId, kind: Kind) -> f32 {
    let def = view.spell(spell);
    let cost = view.casting_cost(spell).max(1) as f32;
    let upkeep = def.upkeep as f32;
    let base = match kind {
        Kind::Summon => summoned_strength(view, def) / lifetime_mana(view, spell, 0.0),
        Kind::SummonHero => summoned_hero(view, def).map_or(0.0, |(worth, paid)| {
            worth / lifetime_mana(view, spell, paid)
        }),
        // The strength the werewolf adds over the unit it replaces for the spell's mana and the
        // unit given up, one for one: a summon of the same strength and cost is better, as it
        // costs no unit.
        Kind::Lycanthropy => crate::wizardry::lycanthropy_target(view, spell).map_or(0.0, |t| t.2),
        Kind::UnitBuff => best_buff(view, spell).map_or(0.0, |b| b.1),
        // The cheapest spell that takes a walker over the sea (its cost and the upkeep as for a
        // summon): the one on the cheapest terms goes first.
        Kind::Cross => view.levers().magic.cross_rate / lifetime_mana(view, spell, 0.0),
        _ => cost / (1.0 + upkeep),
    };
    let affinity = view.wizard().map_or(1.0, |w| {
        let total = w.total_books().max(1) as f32;
        let books = w.books_in(def.realm) as f32 / total;
        1.0 + view.levers().magic.rate_affinity * books
    });
    base * affinity
}

// The mana a wizard's spells add to a fight, in soldiers (task 502): a tower's guards are worth
// about 9 to 37 spearmen, nine soldiers alone do not beat them, but the battle spells the pool can pay for
// do the work of more soldiers.

/// Does the wizard know a spell it can cast in a battle?
fn has_battle_spell(view: &PlayerView) -> bool {
    view.wizard().is_some_and(|w| {
        w.known()
            .iter()
            .any(|&s| view.spell(s).contexts.contains(&CastContext::Battle))
    })
}

/// The mana a fight can use: the pool, up to the casting skill (a wizard casts only so much in
/// one battle).
fn usable_mana(view: &PlayerView) -> f32 {
    let Some(w) = view.wizard() else {
        return 0.0;
    };
    let skill = w.casting_skill(&view.content().rules).max(0) as f32;
    (view.treasury().mana.floor().max(0) as f32).min(skill * view.levers().magic.usable_skill)
}

/// The strength the wizard's spells add to a party in a site fight: nothing without a battle
/// spell, else the soldiers the usable mana is worth, at most `most_soldiers`.
pub(crate) fn spell_power(view: &PlayerView) -> f32 {
    if !has_battle_spell(view) {
        return 0.0;
    }
    let levers = view.levers().magic;
    (usable_mana(view) / levers.mana_per_soldier).min(levers.most_soldiers) * average_strength(view)
}

/// The share (0 to 1) of `units` units the wizard can give magical weapons before a fight: it
/// knows a spell for the battle that does it (a unit's lasting spell that grants `magical_weapon`,
/// 41, one cast for each unit as far as the usable mana goes, or the battlefield spell Metal Fires,
/// one cast for all of them).
pub(crate) fn arming_share(view: &PlayerView, units: usize) -> f32 {
    let Some(w) = view.wizard() else {
        return 0.0;
    };
    let mana = usable_mana(view);
    let mut best = 0.0f32;
    for &s in w.known().iter() {
        let def = view.spell(s);
        if !def.contexts.contains(&CastContext::Battle) {
            continue;
        }
        // The cost in a battle, not the overland one (`overland_x5`).
        let cost = def.cost.max(1) as f32;
        let grants = def.effects.iter().any(|r| {
            matches!(&r.effect, f4x_core::rules::effects::Effect::GrantAbility(a)
                if view.content().rules.abilities.get(*a).flags.contains(&UnitFlag::MagicalWeapon))
        });
        let field = def.effects.iter().any(|r| {
            matches!(&r.effect, f4x_core::rules::effects::Effect::Custom { name, args }
                if name == "battlefield" && args.first().is_some_and(|a| a == "metal_fires"))
        });
        if field && cost <= mana {
            return 1.0;
        }
        if grants && units > 0 {
            best = best.max(((mana / cost).floor() / units as f32).min(1.0));
        }
    }
    best
}

/// The mana the wizard wants in the pool for the hardest intact tower in reach that its nine best
/// soldiers cannot take alone, but soldiers and spells together could (0 when there is none, or
/// when the wizard has no battle spell).
pub(crate) fn mana_goal(view: &PlayerView, blocked: &[Plane], round: u32) -> i32 {
    if !has_battle_spell(view) || crate::phase::phase(view, round) == crate::phase::Phase::Build {
        return 0;
    }
    let fighters: Vec<_> = view
        .my_units()
        .into_iter()
        .filter(|&u| is_fighter(view, u) && !crate::recover::needs_rest(view, u))
        .collect();
    let best_nine = fighting_strength(view, &fighters);
    let each = average_strength(view).max(crate::military::LEAST_STRENGTH);
    let levers = view.levers().magic;
    let reachable = best_nine + levers.most_soldiers * each;
    let Some(start) = view.my_cities().first().map(|&(_, p)| p) else {
        return 0;
    };
    view.towers()
        .into_iter()
        .filter(|&(p, intact)| {
            intact
                && !blocked.contains(&p.plane)
                && p.plane == start.plane
                && crate::view::distance(view, start, p).is_some()
        })
        .map(|(p, _)| crate::site::expected(view, p) * view.levers().attack.attack_force)
        .filter(|&need| need > best_nine && need <= reachable)
        .map(|need| ((need - best_nine) / each * levers.mana_per_soldier).ceil() as i32)
        .min()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    type TestResult = Result<(), Box<dyn std::error::Error>>;
    use crate::testworld::{
        at, fresh_game, game, game_rival_across, learn_a_battle_spell, set_mana, spawn, COAST_CITY,
        P0, P1,
    };
    use crate::wizardry::kind;

    /// The spells of a kind in the shipped rules.
    fn of_kind(view: &PlayerView, k: Kind) -> Vec<SpellId> {
        let rules = &view.content().rules;
        rules
            .spells
            .iter()
            .filter(|(_, d)| kind(rules, d) == k)
            .map(|(id, _)| id)
            .collect()
    }

    /// A summon is charged the upkeep of what it brings: one whose creatures cost upkeep costs
    /// more over its life than its casting cost.
    #[test]
    fn the_upkeep_of_a_summoned_creature_counts_in_the_cost_of_its_summon() -> TestResult {
        let w = fresh_game()?;
        let view = PlayerView::new(&w, P1);
        let mut kept = 0;
        for spell in of_kind(&view, Kind::Summon) {
            let facts = view.spell_facts(spell).ok_or("a wizard")?;
            let cast = view.casting_cost(spell) as f32;
            let life = lifetime_mana(&view, spell, 0.0);
            let name = &view.spell(spell).id;
            if facts.creature_upkeep.is_some() {
                kept += 1;
                assert!(life > cast, "{name}: {life} against {cast}");
            }
            assert!(rate(&view, spell, Kind::Summon) > 0.0, "{name}");
        }
        assert!(kept > 0, "the rules have creatures with upkeep");
        Ok(())
    }

    /// A hero summoning is rated as a summon is, by the hero it brings over the mana and the
    /// hero's pay; the hero is worth more than its rating when it comes, for what it grows into.
    #[test]
    fn a_hero_summoning_is_rated_by_the_hero_it_brings_for_its_cost() -> TestResult {
        let w = fresh_game()?;
        let view = PlayerView::new(&w, P1);
        let rules = &view.content().rules;
        let spells = of_kind(&view, Kind::SummonHero);
        assert!(!spells.is_empty(), "the rules have hero summonings");
        let prospect = view.levers().magic.hero_prospect;
        for spell in spells {
            let name = &view.spell(spell).id;
            let (worth, paid) = summoned_hero(&view, view.spell(spell)).ok_or("a hero")?;
            assert!(worth > 0.0 && paid > 0.0, "{name}: {worth}, {paid}");
            let least = rules
                .units
                .iter()
                .filter(|(_, d)| d.kind == f4x_def::rules::UnitKind::Hero)
                .map(|(_, d)| rules.unit_worth(d, 0))
                .fold(f32::INFINITY, f32::min);
            assert!(worth >= least * prospect, "{name}: {worth}");
            assert!(
                lifetime_mana(&view, spell, paid) > lifetime_mana(&view, spell, 0.0),
                "{name}: the hero's pay counts"
            );
            assert!(rate(&view, spell, Kind::SummonHero) > 0.0, "{name}");
        }
        Ok(())
    }

    #[test]
    fn a_summon_is_rated_by_the_strength_it_brings_for_its_mana(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let w = fresh_game()?;
        let view = PlayerView::new(&w, P1);
        let mut rated: Vec<(f32, i32, String)> = view
            .content()
            .rules
            .spells
            .iter()
            .filter(|(_, d)| kind(&view.content().rules, d) == Kind::Summon)
            .map(|(id, d)| {
                (
                    rate(&view, id, Kind::Summon),
                    view.casting_cost(id),
                    d.id.clone(),
                )
            })
            .collect();
        assert!(rated.len() >= 5, "the rules have summons");
        rated.sort_by(|a, b| b.0.total_cmp(&a.0));
        // The ranking is not the ranking by cost: a cheap strong summon beats a dear weak one.
        let by_cost = {
            let mut c = rated.clone();
            c.sort_by_key(|r| std::cmp::Reverse(r.1));
            c
        };
        assert_ne!(
            rated.iter().map(|r| &r.2).collect::<Vec<_>>(),
            by_cost.iter().map(|r| &r.2).collect::<Vec<_>>()
        );
        assert!(rated.iter().all(|r| r.0 > 0.0), "{rated:?}");
        Ok(())
    }

    #[test]
    fn spells_add_strength_only_with_a_battle_spell_and_mana_to_cast_it() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, at(5, 5), 113 /* high_men_paladins */, 3);
        set_mana(&mut w, 200)?;
        assert_eq!(spell_power(&PlayerView::new(&w, P0)), 0.0, "no spell known");
        learn_a_battle_spell(&mut w)?;
        let rich = spell_power(&PlayerView::new(&w, P0));
        assert!(rich > 0.0);
        set_mana(&mut w, 0)?;
        assert_eq!(spell_power(&PlayerView::new(&w, P0)), 0.0, "no mana");
        Ok(())
    }

    #[test]
    fn a_tower_the_soldiers_cannot_take_alone_is_a_goal_for_mana() -> TestResult {
        let mut w = game_rival_across(COAST_CITY, 8 /* high_men */);
        w.set_round(400); // the end of the game: not a build-up
        let one = spawn(&mut w, P0, at(10, 6), 113 /* high_men_paladins */, 1);
        // Guards that look two and a half soldiers strong.
        let looks = (2.5 * crate::view::stack_strength(&PlayerView::new(&w, P0), &one)) as u32;
        crate::testworld::spawn_tower_looking(&mut w, at(33, 9), true, Some(looks))?;
        w.reveal_map(P0);
        assert_eq!(
            mana_goal(&PlayerView::new(&w, P0), &[], w.round()),
            0,
            "no battle spell"
        );
        learn_a_battle_spell(&mut w)?;
        let goal = mana_goal(&PlayerView::new(&w, P0), &[], w.round());
        assert!(
            goal > 0,
            "one soldier is short of a tower's guess of guards"
        );
        // The goal is spells for the shortfall only: a tenth soldier more and it shrinks.
        spawn(&mut w, P0, at(10, 6), 113 /* high_men_paladins */, 4);
        assert!(mana_goal(&PlayerView::new(&w, P0), &[], w.round()) < goal);
        Ok(())
    }

    #[test]
    fn a_party_with_mana_for_spells_is_enough_for_a_tower_it_could_not_take_without() -> TestResult
    {
        let mut w = game_rival_across(COAST_CITY, 8 /* high_men */);
        let paladins = spawn(&mut w, P0, at(10, 6), 113 /* high_men_paladins */, 1);
        // Guards that look twice as strong as the soldier.
        let looks = (2.0 * crate::view::stack_strength(&PlayerView::new(&w, P0), &paladins)) as u32;
        crate::testworld::spawn_tower_looking(&mut w, at(33, 9), true, Some(looks))?;
        w.reveal_map(P0);
        learn_a_battle_spell(&mut w)?;
        set_mana(&mut w, 200)?;
        let view = PlayerView::new(&w, P0);
        let soldiers = crate::view::stack_strength(&view, &paladins);
        let with = soldiers + spell_power(&view);
        let needed =
            crate::site::expected_vs(&view, at(33, 9), 0.0) * w.levers().attack.attack_force;
        assert!(soldiers < needed);
        assert!(with >= needed);
        Ok(())
    }
}
