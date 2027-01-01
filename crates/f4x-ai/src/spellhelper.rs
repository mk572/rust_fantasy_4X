//! Rates known spells for an intent.

use crate::city_value::{city_worth, made, per_output};
use crate::lever::Levered;
use crate::military::average_strength;
use crate::rank::Rank;
use crate::view::{fighting_strength, is_fighter};
use f4x_core::map::{Plane, Position};
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::rules::exec::Target;
use f4x_def::rules::effects::Effect;
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::{CastContext, Duration, SpellDef, SpellId, SpellTarget, UnitId};

use crate::wizardry::Kind;

pub(crate) fn lifetime_mana(view: &PlayerView, spell: SpellId, more: f32) -> f32 {
    let upkeep = view.spell_facts(spell).map_or(0.0, |f| {
        f.upkeep.map_or(0.0, |u| u.as_f32()) + f.creature_upkeep.map_or(0.0, |u| u.as_f32())
    });
    (view.casting_cost(spell).max(1) as f32
        + (upkeep + more) * view.content().rules.config.upkeep_turns as f32)
        .max(1.0)
}

fn summoned_hero(view: &PlayerView, def: &SpellDef) -> Option<(f32, f32)> {
    use f4x_core::hero::kind::{kinds_of, unit_of, Class};
    use f4x_core::spell::hero::{torin, HeroSummon};
    let rules = &view.content().rules;
    let kinds: Vec<usize> = match HeroSummon::of(def)? {
        HeroSummon::Hero => kinds_of(rules, Class::Hero),
        HeroSummon::Champion => kinds_of(rules, Class::Champion),
        HeroSummon::Torin => torin(rules).into_iter().collect(),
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

fn buff_gain(view: &PlayerView, spell: SpellId, u: hecs::Entity) -> f32 {
    view.unit_power_with_spell(u, spell) - view.unit_power(u)
}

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
        .map(|u| (buff_gain(view, spell, u), u))
        .filter(|&(gain, _)| gain > 0.0)
        .collect();
    rated.sort_by(|a, b| b.0.rank_cmp(&a.0));
    rated
        .into_iter()
        .find(|&(_, u)| view.can_aim(spell, Some(f4x_core::rules::exec::Target::Unit(u))))
        .map(|(gain, u)| (u, gain / mana))
}

fn city_change(view: &PlayerView, city: hecs::Entity, spell: SpellId, caster: PlayerId) -> f32 {
    let (Some(now), Some(then)) = (
        view.city_economy(city),
        view.city_economy_under(city, spell, caster),
    ) else {
        return 0.0;
    };
    let per_figure = if now.figures > 0 {
        made(&now) / now.figures as f32
    } else {
        0.0
    };
    city_worth(view, &then, per_figure) - city_worth(view, &now, per_figure)
}

fn city_lift(view: &PlayerView, city: hecs::Entity, spell: SpellId, caster: PlayerId) -> f32 {
    let (Some(now), Some(then)) = (
        view.city_economy(city),
        view.city_economy_without(city, spell, caster),
    ) else {
        return 0.0;
    };
    let per_figure = if then.figures > 0 {
        made(&then) / then.figures as f32
    } else {
        0.0
    };
    city_worth(view, &then, per_figure) - city_worth(view, &now, per_figure)
}

fn defence_worth(view: &PlayerView, city: hecs::Entity, at: Position, spell: SpellId) -> f32 {
    let levers = &view.levers().spell_value;
    let num = view.spell(spell).num;
    let Some(row) = levers.defence_spells.iter().find(|d| d.spell.num() == num) else {
        return 0.0;
    };
    let near = !view
        .foes_near(at, view.levers().shared.near_city_radius)
        .is_empty();
    let calm = if near {
        1.0
    } else if row.threatened_only {
        return 0.0;
    } else {
        levers.calm_defence
    };
    let garrison: f32 = view
        .my_units()
        .into_iter()
        .filter(|&u| view.own_position(u) == Some(at))
        .map(|u| view.unit_power(u))
        .sum();
    let worth = view.city_economy(city).map_or(0.0, |e| {
        let per_figure = if e.figures > 0 {
            made(&e) / e.figures as f32
        } else {
            0.0
        };
        city_worth(view, &e, per_figure)
    });
    row.share * (worth + garrison) * calm
}

fn trained_worth(view: &PlayerView, city: hecs::Entity, spell: SpellId) -> f32 {
    let (Some(now), Some(then), Some(economy)) = (
        view.city_starting_xp(city, None),
        view.city_starting_xp(city, Some(spell)),
        view.city_economy(city),
    ) else {
        return 0.0;
    };
    let army = economy.production.as_f32()
        * view.levers().spell_value.military_share
        * per_output(view.content());
    let gifts = army * gifts_share(view, city, spell);
    if then <= now {
        return gifts;
    }
    let rules = &view.content().rules;
    let strongest = rules
        .units
        .iter()
        .filter(|(_, d)| d.kind.is_normal() && d.level_path.is_some())
        .filter(|&(id, _)| {
            view.can_build(city, f4x_core::city::production::ProductionItem::Unit(id))
                .is_ok()
        })
        .map(|(_, d)| d)
        .max_by(|a, b| {
            rules
                .unit_worth(a, 0)
                .rank_cmp(&rules.unit_worth(b, 0))
                .then(b.num.cmp(&a.num))
        });
    let Some(unit) = strongest else {
        return gifts;
    };
    let rating = |xp| {
        rules
            .combat_rating(unit, rules.xp_level(unit, xp))
            .unwrap_or(0.0)
    };
    let before = rating(now);
    if before <= 0.0 {
        return gifts;
    }
    gifts + army * (rating(then) / before - 1.0)
}

/// How much stronger what the city trains gets by the spell's gifts: each counts as an enchantment.
fn gifts_share(view: &PlayerView, city: hecs::Entity, spell: SpellId) -> f32 {
    let gifts: f32 = view
        .spell(spell)
        .trained
        .iter()
        .map(|gift| gift_chance(view, city, gift))
        .sum();
    let estimate = &view.content().rules.estimate;
    gifts * (estimate.carried_factor(0, 1, 0) - 1.0)
}

/// The share of the soldiers of the city that get the gift. A gift for ships, for the undead or for
/// single units counts as none.
fn gift_chance(view: &PlayerView, city: hecs::Entity, gift: &f4x_def::rules::UnitGift) -> f32 {
    use f4x_def::rules::UnitGift as G;
    let when = |holds: bool, gift: &G| {
        if holds {
            gift_chance(view, city, gift)
        } else {
            0.0
        }
    };
    match gift {
        G::Chance { percent, gift } => {
            gift_chance(view, city, gift) * (*percent as f32 / 100.0).min(1.0)
        }
        G::OneOf(choices) => {
            let of_one = |gifts: &Vec<G>| -> f32 {
                let all = gifts.iter().map(|g| gift_chance(view, city, g));
                all.fold(0.0, f32::max)
            };
            choices.iter().map(of_one).sum::<f32>() / choices.len().max(1) as f32
        }
        G::WithBuilding { building, gift } => {
            when(view.city_buildings(city).contains(building), gift)
        }
        G::WithOres { ores, gift } => {
            when(ores.iter().all(|&o| view.city_ore_veins(city, o) > 0), gift)
        }
        G::Ashore(gift) | G::When { gift, .. } | G::Except { gift, .. } => when(true, gift),
        G::ByOre { per, divide, .. } => {
            let amount: i32 = per
                .iter()
                .map(|&(ore, each)| each * view.city_ore_halves(city, ore))
                .sum();
            if amount >= (*divide).max(1) {
                1.0
            } else {
                0.0
            }
        }
        G::PerCount { per, .. } => f32::from(u8::from(view.count_in_city(city, *per) > 0)),
        G::PerReligiousBuilding { .. } => {
            let religious = view.city_buildings(city).into_iter().any(|b| {
                view.content()
                    .rules
                    .buildings
                    .get(b)
                    .tags
                    .contains(&f4x_def::rules::BuildingTag::Religious)
            });
            f32::from(u8::from(religious))
        }
        G::Afloat(_) | G::IfUndead(_) | G::AtFortress(_) | G::Only { .. } => 0.0,
        G::Revoke(_) | G::Rearm => 0.0,
        _ => 1.0,
    }
}

fn city_spell_worth(view: &PlayerView, c: hecs::Entity, at: Position, spell: SpellId) -> f32 {
    let guard = defence_worth(view, c, at, spell);
    let change = city_change(view, c, spell, view.me()) + trained_worth(view, c, spell);
    change + guard
}

pub(crate) fn best_city(view: &PlayerView, spell: SpellId) -> Option<(hecs::Entity, f32)> {
    let mut cities = view.my_cities();
    cities.sort_by_key(|&(c, _)| view.serial_of(c));
    let mut rated: Vec<(f32, hecs::Entity)> = cities
        .into_iter()
        .filter(|&(c, _)| {
            !view.city_enchantments(c).contains(&spell)
                && view.city_economy(c).is_some_and(|e| e.figures > 0)
        })
        .map(|(c, at)| (city_spell_worth(view, c, at, spell), c))
        .filter(|&(worth, _)| worth > 0.0)
        .collect();
    rated.sort_by(|a, b| b.0.rank_cmp(&a.0));
    rated
        .into_iter()
        .find(|&(_, c)| view.can_aim(spell, Some(f4x_core::rules::exec::Target::City(c))))
        .map(|(worth, c)| (c, worth))
}

fn loss_per_citizen(view: &PlayerView, spell: SpellId, enemy: PlayerId) -> f32 {
    let (mut loss, mut citizens) = (0.0, 0u32);
    for (city, _) in view.my_cities() {
        loss -= city_change(view, city, spell, enemy);
        citizens += view.city_economy(city).map_or(0, |e| e.figures);
    }
    if citizens == 0 {
        0.0
    } else {
        (loss / citizens as f32).max(0.0)
    }
}

fn group_power(
    view: &PlayerView,
    units: &[hecs::Entity],
    scope: crate::setting::strategy::ArmyScope,
) -> f32 {
    use crate::setting::strategy::ArmyScope;
    units
        .iter()
        .filter(|&&u| is_fighter(view, u))
        .filter(|&&u| match scope {
            ArmyScope::ShipsAndFliers => view.unit_is_ship_or_flier(u),
            _ => view.unit_def(u).is_some_and(|d| match scope {
                ArmyScope::All => true,
                ArmyScope::Normal => d.kind.is_normal(),
                ArmyScope::Realm(r) => d.realm == Some(r),
                ArmyScope::ShipsAndFliers => false,
            }),
        })
        .map(|&u| view.unit_power(u))
        .sum()
}

/// What one more enchantment on each of the fighters is worth.
fn enchanted_power(view: &PlayerView, units: &[hecs::Entity], spell: SpellId) -> f32 {
    units
        .iter()
        .filter(|&&u| is_fighter(view, u))
        .map(|&u| view.unit_power_with_spell(u, spell) - view.unit_power(u))
        .sum()
}

/// The power the units win or lose by a global enchantment of the caster, which counts like one more
/// enchantment on each unit it reaches.
fn swayed_power(
    view: &PlayerView,
    units: &[hecs::Entity],
    spell: SpellId,
    caster: PlayerId,
) -> f32 {
    use f4x_def::rules::effects::TargetSel as T;
    let on_units = |t| matches!(t, T::AllOwnUnits | T::AllEnemyUnits | T::AllOtherUnits);
    if !view.spell(spell).effects.iter().any(|r| on_units(r.target)) {
        return 0.0;
    }
    units
        .iter()
        .filter(|&&u| is_fighter(view, u))
        .map(|&u| {
            let share = view.unit_power_with_spell(u, spell) - view.unit_power(u);
            share * view.global_sway(u, spell, caster) as f32
        })
        .sum()
}

fn army_share(view: &PlayerView, spell: SpellId) -> f32 {
    let num = view.spell(spell).num;
    let reach = |units: &[hecs::Entity], scope| group_power(view, units, scope);
    let rows: Vec<_> = view
        .levers()
        .spell_value
        .army_spells
        .iter()
        .filter(|a| a.spell.num() == num)
        .collect();
    if rows.is_empty() {
        let harm = view.levers().spell_value.harm_weight;
        let foes = view.foes_at_war();
        let in_battle = crate::intent::fights_along(view.spell(spell));
        let lost: f32 = foes
            .into_iter()
            .map(|f| {
                let units = view.seen_units_of(f);
                let cursed = if in_battle {
                    enchanted_power(view, &units, spell)
                } else {
                    0.0
                };
                cursed - swayed_power(view, &units, spell, view.me())
            })
            .sum();
        return swayed_power(view, &view.my_units(), spell, view.me()) + harm * lost;
    }
    let mine = view.my_units();
    let foes: Vec<Vec<hecs::Entity>> = view
        .foes_at_war()
        .into_iter()
        .map(|f| view.seen_units_of(f))
        .collect();
    let harm = view.levers().spell_value.harm_weight;
    rows.into_iter()
        .map(|a| {
            let theirs: f32 = foes.iter().map(|units| reach(units, a.units)).sum();
            a.share * reach(&mine, a.units) - harm * a.rivals * theirs
        })
        .sum()
}

fn counter_realms(view: &PlayerView, spell: SpellId) -> Option<(Vec<f4x_def::rules::Realm>, bool)> {
    use f4x_core::spell::global_enchantment::GlobalEffect;
    let def = view.spell(spell);
    let effects = &view.content().rules.config.spell_effects;
    if !def.suppresses.is_empty() {
        Some((def.suppresses.clone(), false))
    } else if GlobalEffect::NaturesWrath.is_in(def) {
        Some((effects.natures_wrath_realms.clone(), false))
    } else if GlobalEffect::EvilOmens.is_in(def) {
        Some((effects.evil_omens_realms.clone(), true))
    } else {
        None
    }
}

fn counter_worth(view: &PlayerView, spell: SpellId) -> f32 {
    let Some((realms, struck_too)) = counter_realms(view, spell) else {
        return 0.0;
    };
    let theirs: f32 = view
        .rivals_at_war()
        .into_iter()
        .map(|p| view.book_share(p, &realms))
        .sum();
    let own = if struck_too {
        view.book_share(view.me(), &realms)
    } else {
        0.0
    };
    view.levers().spell_value.counter_spell * (theirs - own)
}

fn held_spell_cost(view: &PlayerView, caster: PlayerId, held: SpellId) -> f32 {
    let cities: f32 = view
        .my_cities()
        .into_iter()
        .map(|(c, _)| city_lift(view, c, held, caster))
        .sum();
    let num = view.spell(held).num;
    let levers = &view.levers().spell_value;
    let at_war = view.foes_at_war().contains(&caster);
    let mine = view.my_units();
    let theirs = if at_war {
        view.seen_units_of(caster)
    } else {
        Vec::new()
    };
    let army: f32 = levers
        .army_spells
        .iter()
        .filter(|a| a.spell.num() == num)
        .map(|a| {
            -a.rivals * group_power(view, &mine, a.units)
                + levers.harm_weight * a.share * group_power(view, &theirs, a.units)
        })
        .sum();
    let army = if levers.army_spells.iter().any(|a| a.spell.num() == num) {
        army
    } else {
        levers.harm_weight * swayed_power(view, &theirs, held, caster)
            - swayed_power(view, &mine, held, caster)
    };
    let me = view.me();
    let strike = -priced_strike(
        view,
        held,
        &view.strike_preview_by(caster, held, None),
        |owner| if owner == me { -1.0 } else { 0.0 },
    );
    let counter = counter_realms(view, held).map_or(0.0, |(realms, _)| {
        levers.counter_spell * view.book_share(me, &realms)
    });
    cities + army + strike + counter
}

fn disjunction_worth(view: &PlayerView, spell: SpellId, instance: hecs::Entity) -> f32 {
    let Some(caster) = view.global_caster(instance) else {
        return 0.0;
    };
    let Some(held) = view
        .globals_of_enemies()
        .into_iter()
        .find(|&(_, i)| i == instance)
        .map(|(s, _)| s)
    else {
        return 0.0;
    };
    let binding = matches!(
        f4x_core::spell::dispel::CounterEffect::of(view.spell(spell)),
        Some((f4x_core::spell::dispel::CounterEffect::SpellBinding, _))
    );
    let taken = if binding {
        global_worth(view, held)
    } else {
        0.0
    };
    view.dispel_odds(spell, held, caster) * (held_spell_cost(view, caster, held) + taken)
}

fn disenchant_worth(view: &PlayerView, spell: SpellId, at: Position) -> f32 {
    let Some(city) = view
        .my_cities()
        .into_iter()
        .find(|&(_, p)| p == at)
        .map(|(c, _)| c)
    else {
        return 0.0;
    };
    view.city_curses_by(city)
        .into_iter()
        .map(|(curse, caster)| {
            view.dispel_odds(spell, curse, caster) * city_lift(view, city, curse, caster)
        })
        .sum()
}

fn blast_worth(view: &PlayerView, rival: PlayerId) -> f32 {
    let Some(casting) = view.casting_of(rival) else {
        return 0.0;
    };
    let levers = &view.levers().spell_value;
    levers.harm_weight * view.spell(casting).cost as f32
        / levers.resources_per_rating.max(f32::MIN_POSITIVE)
}

fn move_worth(view: &PlayerView, spell: SpellId, kind: Kind, target: Option<Target>) -> f32 {
    let stack = |at: Option<Position>| -> Vec<hecs::Entity> {
        view.my_units()
            .into_iter()
            .filter(|&m| at.is_some() && view.own_position(m) == at)
            .collect()
    };
    let def = view.spell(spell);
    let carried: Vec<hecs::Entity> = match target {
        Some(Target::Unit(u) | Target::UnitAt(u, _)) => {
            let alone = kind == Kind::Cross
                && !crate::wizardry::grants_any(
                    &view.content().rules,
                    def,
                    &[UnitFlag::WindWalking],
                );
            if alone {
                vec![u]
            } else {
                stack(view.own_position(u))
            }
        }
        Some(Target::City(c)) => view
            .my_cities()
            .into_iter()
            .find(|&(m, _)| m == c)
            .map(|(_, at)| {
                view.garrison(at)
                    .into_iter()
                    .filter(|&u| is_fighter(view, u))
                    .collect()
            })
            .unwrap_or_default(),
        Some(Target::Tile(_)) => {
            let waiting = view.tasks().roles.waiting_for_ship();
            waiting
                .into_iter()
                .filter_map(|(s, _)| view.my_unit(s))
                .collect()
        }
        _ => Vec::new(),
    };
    let worth: f32 = carried.iter().map(|&u| view.unit_power(u)).sum();
    view.levers().spell_value.move_share * worth
}

fn wizard_curse_worth(view: &PlayerView, spell: SpellId) -> f32 {
    use f4x_core::spell::wizard::WizardEffect;
    let def = view.spell(spell);
    let levers = &view.levers().spell_value;
    let taken = if WizardEffect::DrainPower.is_in(def) {
        view.expected_drain() / levers.resources_per_rating.max(f32::MIN_POSITIVE)
    } else if WizardEffect::CruelUnminding.is_in(def) {
        view.expected_unminding() * per_output(view.content())
    } else {
        0.0
    };
    levers.harm_weight * taken
}

fn cure_worth(view: &PlayerView, u: hecs::Entity) -> f32 {
    let Some(at) = view.own_position(u) else {
        return 0.0;
    };
    let share = view.levers().spell_value.wound_share;
    view.my_units()
        .into_iter()
        .filter(|&m| view.own_position(m) == Some(at))
        .map(|m| {
            let (hits, max) = view.unit_hits(m);
            let missing = max.saturating_sub(hits) as f32 / max.max(1) as f32;
            missing * view.unit_power(m) * share
        })
        .sum()
}

fn stasis_worth(view: &PlayerView, at: Position) -> f32 {
    let held: f32 = view
        .foes_at_war()
        .into_iter()
        .flat_map(|f| view.seen_units_of(f))
        .filter(|&u| view.seen_position(u) == Some(at))
        .map(|u| view.unit_power(u))
        .sum();
    let levers = &view.levers().spell_value;
    levers.harm_weight * levers.stasis_share * held
}

fn lock_worth(view: &PlayerView, u: hecs::Entity) -> f32 {
    if view.foes_at_war().is_empty() {
        return 0.0;
    }
    let levers = &view.levers().spell_value;
    let cost: i32 = crate::niche::kept_spells(view, u)
        .into_iter()
        .map(|s| view.casting_cost(s))
        .sum();
    levers.spell_lock_share * cost as f32 / levers.resources_per_rating.max(f32::MIN_POSITIVE)
}

fn resurrection_worth(view: &PlayerView, spell: SpellId) -> f32 {
    let rules = &view.content().rules;
    let Some(def) = view
        .resurrection_pick()
        .and_then(|k| f4x_core::hero::kind::unit_of(rules, k))
        .map(|u| rules.units.get(u))
    else {
        return 0.0;
    };
    let upkeep = def.upkeep.gold.as_f32() + def.upkeep.food.as_f32() + def.upkeep.mana as f32;
    rules.unit_worth(def, 0) * view.levers().magic.hero_prospect
        / lifetime_mana(view, spell, upkeep)
}

fn standing_worth(view: &PlayerView, spell: SpellId, cast_before: &[u16]) -> f32 {
    use f4x_core::spell::global_enchantment::GlobalEffect;
    use f4x_core::wizard::objective::Personality;
    let def = view.spell(spell);
    let levers = &view.levers().spell_value;
    let rules = &view.content().rules;
    if GlobalEffect::BuildingTree.is_in(def) {
        return levers.building_tree;
    }
    if GlobalEffect::DetectMagic.is_in(def) {
        let blast = view.wizard().is_some_and(|w| {
            w.known()
                .iter()
                .any(|&s| crate::wizardry::kind(rules, rules.spells.get(s)) == Kind::Blast)
        });
        return if blast { levers.detect_magic } else { 0.0 };
    }
    if GlobalEffect::Awareness.is_in(def) || GlobalEffect::NatureAwareness.is_in(def) {
        return if cast_before.contains(&def.num) {
            0.0
        } else {
            levers.awareness
        };
    }
    if GlobalEffect::AuraOfMajesty.is_in(def) {
        let factor = match view.wizard().map(|w| w.personality()).unwrap_or_default() {
            Personality::Maniacal => levers.majesty_maniacal,
            Personality::Ruthless => levers.majesty_ruthless,
            Personality::Aggressive => levers.majesty_aggressive,
            Personality::Chaotic => levers.majesty_chaotic,
            Personality::Lawful => levers.majesty_lawful,
            Personality::Peaceful => levers.majesty_peaceful,
        };
        return levers.aura_of_majesty * factor;
    }
    0.0
}

/// The power more that the enchantment draws from the nodes the player holds.
fn node_worth(view: &PlayerView, spell: SpellId) -> f32 {
    let nodes = view.nodes().into_iter();
    let held = nodes.filter(|n| n.owner == Some(view.me())).count();
    view.spell(spell).node_power as f32 * held as f32 * per_output(view.content())
}

fn mastery_worth(view: &PlayerView, spell: SpellId) -> f32 {
    use f4x_core::spell::global_enchantment::GlobalEffect;
    let def = view.spell(spell);
    let doom = GlobalEffect::DoomMastery.is_in(def);
    let zombies = GlobalEffect::ZombieMastery.is_in(def);
    if !doom && !zombies {
        return 0.0;
    }
    let rules = &view.content().rules;
    let normal: Vec<hecs::Entity> = view
        .my_units()
        .into_iter()
        .filter(|&u| is_fighter(view, u) && view.unit_def(u).is_some_and(|d| d.kind.is_normal()))
        .collect();
    let power: f32 = normal.iter().map(|&u| view.unit_power(u)).sum();
    if normal.is_empty() || power <= 0.0 {
        return 0.0;
    }
    let levers = &view.levers().spell_value;
    if zombies {
        if view.foes_at_war().is_empty() {
            return 0.0;
        }
        return levers.zombies_at_war
            * (power / normal.len() as f32)
            * rules.config.upkeep_turns as f32
            * levers.output_time_value;
    }
    let Some(channels) = rules.spells.iter().find_map(|(id, d)| {
        (crate::wizardry::kind(rules, d) == crate::wizardry::Kind::Mutate).then_some(id)
    }) else {
        return 0.0;
    };
    let gained: f32 = normal
        .iter()
        .map(|&u| view.unit_power_with_spell(u, channels) - view.unit_power(u))
        .sum();
    let army: f32 = view
        .my_cities()
        .into_iter()
        .filter_map(|(c, _)| view.city_economy(c))
        .map(|e| e.production.as_f32() * levers.military_share * per_output(view.content()))
        .sum();
    army * (gained / power).max(0.0)
}

pub(crate) fn global_worth(view: &PlayerView, spell: SpellId) -> f32 {
    let own: f32 = view
        .my_cities()
        .into_iter()
        .map(|(c, _)| {
            let output = view.city_economy(c).map_or(0.0, |e| e.production.as_f32());
            let army =
                output * view.levers().spell_value.military_share * per_output(view.content());
            city_change(view, c, spell, view.me()) + army * gifts_share(view, c, spell)
        })
        .sum();
    let foes = view.foes_at_war();
    let harm: f32 = foes
        .iter()
        .map(|&enemy| {
            let citizens: u32 = view
                .known_cities()
                .into_iter()
                .filter(|&(_, owner, _)| owner == enemy)
                .filter_map(|(c, _, _)| view.city_report(c).map(|r| r.figures))
                .sum();
            loss_per_citizen(view, spell, enemy) * citizens as f32
        })
        .sum();
    own + army_share(view, spell)
        + mastery_worth(view, spell)
        + node_worth(view, spell)
        + view.levers().spell_value.harm_weight * harm
}

#[cfg(test)]
pub(crate) fn curse_worth(view: &PlayerView, spell: SpellId, city: hecs::Entity) -> f32 {
    curse_worth_kept(view, spell, city, &mut Vec::new())
}

fn curse_worth_kept(
    view: &PlayerView,
    spell: SpellId,
    city: hecs::Entity,
    losses: &mut Vec<(PlayerId, f32)>,
) -> f32 {
    view.city_report(city).map_or(0.0, |r| {
        let loss = match losses.iter().find(|&&(p, _)| p == r.owner) {
            Some(&(_, loss)) => loss,
            None => {
                let loss = loss_per_citizen(view, spell, r.owner);
                losses.push((r.owner, loss));
                loss
            }
        };
        view.levers().spell_value.harm_weight * loss * r.figures as f32
    })
}

fn citizen_output(view: &PlayerView) -> f32 {
    let (made_all, figures) = view
        .my_cities()
        .into_iter()
        .filter_map(|(c, _)| view.city_economy(c))
        .fold((0.0, 0u32), |(m, f), e| (m + made(&e), f + e.figures));
    if figures == 0 {
        0.0
    } else {
        made_all / figures as f32
    }
}

pub(crate) fn strike_worth(view: &PlayerView, spell: SpellId, target: Option<Target>) -> f32 {
    let foes = view.foes_at_war();
    let harm = view.levers().spell_value.harm_weight;
    let side = |owner: PlayerId| {
        if owner == view.me() {
            -1.0
        } else if foes.contains(&owner) {
            harm
        } else {
            0.0
        }
    };
    priced_strike(view, spell, &view.strike_preview(spell, target), side)
}

fn priced_strike(
    view: &PlayerView,
    spell: SpellId,
    preview: &f4x_core::spell::strike::StrikePreview,
    side: impl Fn(PlayerId) -> f32,
) -> f32 {
    if *preview == Default::default() {
        return 0.0;
    }
    let rules = &view.content().rules;
    let levers = &view.levers().spell_value;
    let units: f32 = preview
        .units
        .iter()
        .map(|l| {
            let worth = view.unit_power(l.unit);
            side(l.owner) * worth * (l.death + l.wound * levers.wound_share)
        })
        .sum();
    let buildings: f32 = preview
        .buildings
        .iter()
        .map(|l| {
            side(l.owner) * rules.buildings.get(l.building).cost as f32
                / levers.resources_per_rating.max(f32::MIN_POSITIVE)
        })
        .sum();
    let per_citizen = citizen_output(view);
    let squares =
        f4x_core::city::economy::area_offsets(view.content().rules.config.city.area_radius)
            .count()
            .max(1) as f32;
    let cities: f32 = preview
        .cities
        .iter()
        .map(|l| {
            let output = view.city_economy(l.city).map_or_else(
                || view.city_report(l.city).map_or(0.0, |r| r.figures as f32) * per_citizen,
                |e| made(&e),
            );
            let lost = l.citizens * per_citizen + l.squares * output / squares;
            side(l.owner) * lost * per_output(view.content())
        })
        .sum();
    let turn = units + buildings + cities;
    if view.spell(spell).duration == f4x_def::rules::Duration::Instant {
        turn
    } else {
        turn * rules.config.upkeep_turns as f32 * levers.output_time_value
    }
}

pub(crate) fn land_worth(view: &PlayerView, spell: SpellId, target: Target) -> f32 {
    use f4x_core::city::economy::Supposed;
    use f4x_core::spell::terraform::TerrainEffect;
    let def = view.spell(spell);
    let levers = &view.levers().spell_value;
    if TerrainEffect::EarthLore.is_in(def) {
        let Target::Tile(at) = target else {
            return 0.0;
        };
        let lore = &view.content().rules.config.spell_effects;
        let fresh =
            f4x_core::map::fog::block_offsets(lore.earth_lore_width, lore.earth_lore_height)
                .filter(|&(dx, dy)| view.shift(at, dx, dy).is_some_and(|p| !view.explored(p)))
                .count();
        return fresh as f32 * levers.explored_square;
    }
    if TerrainEffect::EnchantRoad.is_in(def) {
        return match target {
            Target::Tile(at) if view.can_aim(spell, Some(target)) => {
                view.roads_to_enchant(at) as f32 * levers.road_square
            }
            _ => 0.0,
        };
    }
    let supposed = match target {
        Target::Tile(at) => view.square_change(spell, at).map(Supposed::Square),
        Target::City(city) => view.fortress_change(spell, city),
        _ => None,
    };
    let Some(supposed) = supposed else {
        return 0.0;
    };
    let width = view.map_size().map_or(0, |(w, _)| w);
    let per = per_output(view.content());
    let own: f32 = view
        .my_cities()
        .into_iter()
        .filter(|&(_, at)| match supposed {
            Supposed::Square(change) => {
                change.reaches(view.content().rules.config.city.area_radius, width, at)
            }
            _ => true,
        })
        .map(|(c, _)| {
            let (Some(now), Some(later)) = (
                view.city_economy(c),
                view.city_economy_supposing(c, supposed),
            ) else {
                return 0.0;
            };
            let per_figure = if now.figures > 0 {
                made(&now) / now.figures as f32
            } else {
                0.0
            };
            city_worth(view, &later, per_figure) - city_worth(view, &now, per_figure)
        })
        .sum();
    let power = view.power_change(supposed) as f32 * per;
    let foes = match supposed {
        Supposed::Square(change) => levers.harm_weight * foe_land_loss(view, &change),
        _ => 0.0,
    };
    own + power + foes
}

fn foe_land_loss(view: &PlayerView, change: &f4x_core::map::ground::SquareChange) -> f32 {
    let sq = change.at;
    let foes = view.foes_at_war();
    let per = per_output(view.content());
    let nodes: f32 = view
        .nodes()
        .into_iter()
        .filter(|n| n.pos == sq && n.owner.is_some_and(|o| foes.contains(&o)))
        .map(|n| (view.node_power(&n) - view.node_power_after(&n, change)).max(0) as f32 * per)
        .sum();
    let Some((width, _)) = view.map_size().filter(|_| change.spoils()) else {
        return nodes;
    };
    let squares =
        f4x_core::city::economy::area_offsets(view.content().rules.config.city.area_radius)
            .count()
            .max(1) as f32;
    let per_citizen = citizen_output(view);
    let land: f32 = view
        .known_cities()
        .into_iter()
        .filter(|&(_, owner, at)| {
            foes.contains(&owner)
                && at.plane == sq.plane
                && f4x_core::city::economy::works(
                    view.content().rules.config.city.area_radius,
                    width,
                    at,
                    sq,
                )
        })
        .filter_map(|(c, _, _)| view.city_report(c))
        .map(|r| r.figures as f32 * per_citizen / squares * per)
        .sum();
    nodes + land
}

pub(crate) fn city_blow(view: &PlayerView, spell: SpellId, city: hecs::Entity) -> f32 {
    city_blow_kept(view, spell, city, &mut Vec::new())
}

pub(crate) fn city_blow_kept(
    view: &PlayerView,
    spell: SpellId,
    city: hecs::Entity,
    losses: &mut Vec<(PlayerId, f32)>,
) -> f32 {
    curse_worth_kept(view, spell, city, losses)
        + strike_worth(view, spell, Some(Target::City(city)))
}

pub fn rate(view: &PlayerView, spell: SpellId, kind: Kind) -> f32 {
    worth_at(
        view,
        spell,
        kind,
        crate::wizardry::plain_aim(view, spell, kind),
        &[],
    )
}

pub(crate) fn worth_at(
    view: &PlayerView,
    spell: SpellId,
    kind: Kind,
    target: Option<Target>,
    cast_before: &[u16],
) -> f32 {
    let def = view.spell(spell);
    let cost = view.casting_cost(spell).max(1) as f32;
    let upkeep = def.upkeep as f32;
    let base = match kind {
        Kind::Summon => summoned_strength(view, def) / lifetime_mana(view, spell, 0.0),
        Kind::SummonHero => summoned_hero(view, def).map_or(0.0, |(worth, paid)| {
            worth / lifetime_mana(view, spell, paid)
        }),
        Kind::Lycanthropy => match target {
            Some(Target::Unit(u)) => {
                crate::wizardry::lycanthropy_worth(view, spell, u).map_or(0.0, |(r, _)| r)
            }
            _ => 0.0,
        },
        Kind::UnitBuff => match target {
            Some(Target::Unit(u)) => {
                buff_gain(view, spell, u).max(0.0) / lifetime_mana(view, spell, 0.0)
            }
            _ => 0.0,
        },
        Kind::Cross | Kind::Recall | Kind::PlaneShift | Kind::Gate | Kind::EarthGate => {
            move_worth(view, spell, kind, target) / lifetime_mana(view, spell, 0.0)
        }
        Kind::CityBuff => match target {
            Some(Target::City(c)) => {
                view.my_cities()
                    .into_iter()
                    .find(|&(m, _)| m == c)
                    .map_or(0.0, |(c, at)| city_spell_worth(view, c, at, spell).max(0.0))
                    / lifetime_mana(view, spell, 0.0)
            }
            _ => 0.0,
        },
        Kind::GlobalBuff => {
            (global_worth(view, spell)
                + standing_worth(view, spell, cast_before)
                + counter_worth(view, spell))
                / lifetime_mana(view, spell, 0.0)
        }
        Kind::Disjunction => match target {
            Some(Target::Spell(i)) => {
                disjunction_worth(view, spell, i) / lifetime_mana(view, spell, 0.0)
            }
            _ => 0.0,
        },
        Kind::Disenchant => match target {
            Some(Target::Tile(at)) => {
                disenchant_worth(view, spell, at) / lifetime_mana(view, spell, 0.0)
            }
            _ => 0.0,
        },
        Kind::Blast => match target {
            Some(Target::Player(p)) => blast_worth(view, p) / lifetime_mana(view, spell, 0.0),
            _ => 0.0,
        },
        Kind::WizardCurse if f4x_core::spell::wizard::WizardEffect::Subversion.is_in(def) => {
            match target {
                Some(Target::Player(victim)) if view.foes_at_war().contains(&victim) => {
                    view.levers().spell_value.subversion_per_wizard
                        * view.met_by_both(victim) as f32
                        / lifetime_mana(view, spell, 0.0)
                }
                _ => 0.0,
            }
        }
        Kind::PlanarSeal => {
            if view.foes_at_war().is_empty() {
                0.0
            } else {
                view.levers().spell_value.planar_seal / lifetime_mana(view, spell, 0.0)
            }
        }
        Kind::SummoningCircle => target.map_or(0.0, |_| {
            view.levers().spell_value.summoning_circle / lifetime_mana(view, spell, 0.0)
        }),
        Kind::WorldSpell => {
            (global_worth(view, spell) + strike_worth(view, spell, None))
                / lifetime_mana(view, spell, 0.0)
        }
        Kind::CityCurse => match target {
            Some(Target::City(c)) => city_blow(view, spell, c) / lifetime_mana(view, spell, 0.0),
            _ => 0.0,
        },
        Kind::ChangeTerrain
        | Kind::Transmute
        | Kind::LandCurse
        | Kind::LandBoost
        | Kind::EnchantRoad
        | Kind::Explore
        | Kind::MoveFortress => {
            target.map_or(0.0, |t| land_worth(view, spell, t)) / lifetime_mana(view, spell, 0.0)
        }
        Kind::StackStrike => {
            target.map_or(0.0, |t| strike_worth(view, spell, Some(t)))
                / lifetime_mana(view, spell, 0.0)
        }
        Kind::WizardCurse => match target {
            Some(Target::Player(victim)) if view.foes_at_war().contains(&victim) => {
                wizard_curse_worth(view, spell) / lifetime_mana(view, spell, 0.0)
            }
            _ => 0.0,
        },
        Kind::Cure => match target {
            Some(Target::Unit(u)) => cure_worth(view, u) / lifetime_mana(view, spell, 0.0),
            _ => 0.0,
        },
        Kind::Stasis => match target {
            Some(Target::Tile(at)) => stasis_worth(view, at) / lifetime_mana(view, spell, 0.0),
            _ => 0.0,
        },
        Kind::Mutate => match target {
            Some(Target::Unit(u)) => {
                buff_gain(view, spell, u).max(0.0) / lifetime_mana(view, spell, 0.0)
            }
            _ => 0.0,
        },
        Kind::SpellLock => match target {
            Some(Target::Unit(u)) => lock_worth(view, u) / lifetime_mana(view, spell, 0.0),
            _ => 0.0,
        },
        Kind::DarkRituals => match target {
            Some(Target::City(c)) => {
                city_change(view, c, spell, view.me()).max(0.0) / lifetime_mana(view, spell, 0.0)
            }
            _ => 0.0,
        },
        Kind::Resurrection => target.map_or(0.0, |_| resurrection_worth(view, spell)),
        Kind::Mastery | Kind::Other => cost / (1.0 + upkeep),
    };
    base * affinity(view, def)
}

fn affinity(view: &PlayerView, def: &SpellDef) -> f32 {
    view.wizard().map_or(1.0, |w| {
        let total = w.total_books().max(1) as f32;
        let books = w.books_in(def.realm) as f32 / total;
        1.0 + view.levers().magic.rate_affinity * books
    })
}

fn has_battle_spell(view: &PlayerView) -> bool {
    view.wizard().is_some_and(|w| {
        w.known()
            .iter()
            .any(|&s| view.spell(s).contexts.contains(&CastContext::Battle))
    })
}

fn usable_mana(view: &PlayerView) -> f32 {
    let Some(w) = view.wizard() else {
        return 0.0;
    };
    let skill = w.casting_skill(&view.content().rules).max(0) as f32;
    (view.treasury().mana.floor().max(0) as f32).min(skill * view.levers().magic.usable_skill)
}

pub(crate) fn spell_power(view: &PlayerView) -> f32 {
    if !has_battle_spell(view) {
        return 0.0;
    }
    mana_soldiers(view)
}

fn mana_soldiers(view: &PlayerView) -> f32 {
    let levers = view.levers().magic;
    (usable_mana(view) / levers.mana_per_soldier).min(levers.most_soldiers) * average_strength(view)
}

/// What battle spells are worth to the wizard in a fight like those it has before it.
pub(crate) struct BattleWorth {
    sample: Option<f4x_battle::battle::Battle>,
    best_known: f32,
}

impl BattleWorth {
    pub(crate) fn of(view: &PlayerView) -> Self {
        let mut worth = Self {
            sample: sample_fight(view),
            best_known: 0.0,
        };
        let known = view.wizard().map(|w| w.known()).unwrap_or_default();
        worth.best_known = known
            .iter()
            .filter(|&&s| view.spell(s).contexts.contains(&CastContext::Battle))
            .map(|&s| worth.alone(view, s))
            .fold(0.0, f32::max);
        worth
    }

    /// The worth of a battle spell the wizard does not know yet, beside the best it knows.
    pub(crate) fn of_new(&self, view: &PlayerView, spell: SpellId) -> f32 {
        let alone = self.alone(view, spell);
        let share = view.levers().magic.more_battle_spells;
        (alone - self.best_known).max(alone * share) * affinity(view, view.spell(spell))
    }

    fn alone(&self, view: &PlayerView, spell: SpellId) -> f32 {
        let levers = view.levers().magic;
        let least = levers.least_battle_share * average_strength(view);
        let once = (self.sample.as_ref())
            .map_or(0.0, |b| crate::battle::cast::best_cast(b, spell))
            .max(least);
        let cost = view
            .spell_facts(spell)
            .and_then(|f| f.battle_cost)
            .map_or(1, |c| c.max(1));
        let skill = view
            .wizard()
            .map_or(0, |w| w.casting_skill(&view.content().rules));
        // A spell over the whole field is cast once a battle.
        let most = if view.spell(spell).battle_target() == SpellTarget::Battlefield
            && view.spell(spell).duration != Duration::Instant
        {
            1.0
        } else {
            levers.battle_casts
        };
        once * (skill.max(1) as f32 / cost as f32).min(most)
    }
}

/// The strongest fighters of the wizard against the strongest enemies it sees; with none of one side seen, the
/// other side fights its like.
fn sample_fight(view: &PlayerView) -> Option<f4x_battle::battle::Battle> {
    let side = view.levers().magic.sample_side;
    let strongest = |units: Vec<hecs::Entity>| -> Vec<UnitId> {
        let mut rated: Vec<(f32, UnitId)> = units
            .into_iter()
            .filter(|&u| is_fighter(view, u))
            .filter_map(|u| Some((view.unit_power(u), UnitId::new(view.unit_def(u)?.num))))
            .collect();
        rated.sort_by(|a, b| b.0.rank_cmp(&a.0).then(a.1.num().cmp(&b.1.num())));
        rated.into_iter().take(side).map(|(_, id)| id).collect()
    };
    let mut foes = view.foes_at_war();
    if foes.is_empty() {
        foes = view.known_cities().into_iter().map(|(_, o, _)| o).collect();
        foes.retain(|&p| p != view.me());
        foes.sort_unstable();
        foes.dedup();
    }
    let ours = strongest(view.my_units());
    let theirs = strongest(foes.iter().flat_map(|&p| view.seen_units_of(p)).collect());
    let (ours, theirs) = match (ours.is_empty(), theirs.is_empty()) {
        (true, true) => return None,
        (true, false) => (theirs.clone(), theirs),
        (false, true) => (ours.clone(), ours),
        (false, false) => (ours, theirs),
    };
    Some(crate::battle::cast::sample(view.content(), &ours, &theirs))
}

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
        let cost = def.cost.max(1) as f32;
        let grants = def.effects.iter().any(|r| {
            matches!(&r.effect, f4x_core::rules::effects::Effect::GrantAbility(a)
                if view.content().rules.abilities.get(*a).flags.contains(&UnitFlag::MagicalWeapon))
        });
        let field = def.effects.iter().any(|r| {
            matches!(&r.effect, f4x_core::rules::effects::Effect::Custom { name, args }
                if name == "battlefield" && args.first().is_some_and(|a| a == "metal_fires" || a == "blazing_march"))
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
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    type TestResult = Result<(), Box<dyn std::error::Error>>;
    use crate::testworld::{
        at, fresh_game, game, game_rival_across, learn_a_battle_spell, set_mana, spawn, COAST_CITY,
        INLAND_CITY, P0, P1,
    };
    use crate::wizardry::kind;

    fn of_kind(view: &PlayerView, k: Kind) -> Vec<SpellId> {
        let rules = &view.content().rules;
        rules
            .spells
            .iter()
            .filter(|(_, d)| kind(rules, d) == k)
            .map(|(id, _)| id)
            .collect()
    }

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
        rated.sort_by(|a, b| b.0.rank_cmp(&a.0));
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
        w.set_round(400);
        let one = spawn(&mut w, P0, at(10, 6), 113 /* high_men_paladins */, 1);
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
        spawn(&mut w, P0, at(10, 6), 113 /* high_men_paladins */, 4);
        assert!(mana_goal(&PlayerView::new(&w, P0), &[], w.round()) < goal);
        Ok(())
    }

    #[test]
    fn a_party_with_mana_for_spells_is_enough_for_a_tower_it_could_not_take_without() -> TestResult
    {
        let mut w = game_rival_across(COAST_CITY, 8 /* high_men */);
        let paladins = spawn(&mut w, P0, at(10, 6), 113 /* high_men_paladins */, 1);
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

    fn second_city(
        w: &mut f4x_master::Game,
        owner: PlayerId,
        x: u32,
        figures: u32,
    ) -> hecs::Entity {
        let race = w.content().rules.races.id_numbered(8 /* high_men */);
        w.scenario_found_city(owner, at(x, 10), "Second", race, figures)
    }

    #[test]
    fn a_city_spell_is_worth_what_it_changes_in_the_city_it_is_on() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let small = second_city(&mut w, P0, 6, 2);
        let view = PlayerView::new(&w, P0);
        let big = view
            .city_at(at(INLAND_CITY.0, INLAND_CITY.1))
            .ok_or("the first city")?;
        let spells = of_kind(&view, Kind::CityBuff);
        let differ = spells
            .iter()
            .filter(|&&s| city_change(&view, big, s, P0) != city_change(&view, small, s, P0))
            .count();
        assert!(differ > 0, "no city spell tells the cities apart");
        let prosperity = SpellId::new(144 /* prosperity */);
        let (on_big, on_small) = (
            city_change(&view, big, prosperity, P0),
            city_change(&view, small, prosperity, P0),
        );
        assert!(on_big > on_small && on_small > 0.0, "{on_big} {on_small}");
        Ok(())
    }

    #[test]
    fn a_spell_on_the_city_already_is_worth_nothing_there() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let city = PlayerView::new(&w, P0)
            .city_at(at(INLAND_CITY.0, INLAND_CITY.1))
            .ok_or("the city")?;
        let spells = of_kind(&PlayerView::new(&w, P0), Kind::CityBuff);
        for &spell in &spells {
            w.scenario_enchant_city(city, spell, P0);
        }
        let view = PlayerView::new(&w, P0);
        for spell in spells {
            assert_eq!(
                city_change(&view, city, spell, P0),
                0.0,
                "{}",
                view.spell(spell).id
            );
        }
        Ok(())
    }

    #[test]
    fn a_defending_spell_is_worth_more_with_an_enemy_by_the_city() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let home = at(INLAND_CITY.0, INLAND_CITY.1);
        let wall = SpellId::new(2 /* wall_of_stone */);
        let eye = SpellId::new(11 /* natures_eye */);
        let city = PlayerView::new(&w, P0).city_at(home).ok_or("the city")?;
        let worth = |w: &f4x_core::world::World, spell| {
            defence_worth(&PlayerView::new(w, P0), city, home, spell)
        };
        let bare = worth(&w, wall);
        assert!(bare > 0.0, "the city itself is worth defending");
        spawn(&mut w, P0, home, 104 /* high_men_spearmen */, 2);
        let calm = worth(&w, wall);
        assert!(calm > bare, "the garrison adds: {calm} {bare}");
        assert_eq!(worth(&w, eye), 0.0, "no warning wanted in a calm city");
        w.declare_war(P0, P1);
        spawn(
            &mut w,
            P1,
            at(INLAND_CITY.0 + 1, INLAND_CITY.1),
            104, /* high_men_spearmen */
            1,
        );
        let threatened = worth(&w, wall);
        assert!(threatened > calm, "{threatened} {calm}");
        assert!(
            worth(&w, eye) > 0.0,
            "Nature's Eye warns of the enemy by the city"
        );
        Ok(())
    }

    #[test]
    fn every_spell_that_defends_a_city_has_a_share() {
        let rules = &f4x_def::testdir::shipped().rules;
        let levers = &crate::setting::shipped().strategy.spell_value;
        let missing: Vec<&str> = rules
            .spells
            .iter()
            .filter(|(_, d)| f4x_core::spell::city::defends_in_battle(d))
            .filter(|(_, d)| !levers.defence_spells.iter().any(|r| r.spell.num() == d.num))
            .map(|(_, d)| d.id.as_str())
            .collect();
        assert!(
            missing.is_empty(),
            "no share in defence_spells: {missing:?}"
        );
    }

    #[test]
    fn a_curse_on_a_city_is_worth_more_on_a_larger_city() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let small = second_city(&mut w, P1, 30, 2);
        w.cheat_reveal(P0);
        let view = PlayerView::new(&w, P0);
        let big = view.city_at(at(28, 6)).ok_or("the enemy city")?;
        let curses = of_kind(&view, Kind::CityCurse);
        let mut hurt = 0;
        for spell in curses {
            let (on_big, on_small) = (
                curse_worth(&view, spell, big),
                curse_worth(&view, spell, small),
            );
            assert!(
                on_big >= on_small,
                "{}: {on_big} {on_small}",
                view.spell(spell).id
            );
            hurt += usize::from(on_big > on_small);
        }
        assert!(hurt > 0, "no curse takes anything from a city");
        Ok(())
    }

    #[test]
    fn a_strike_counts_a_foes_losses_for_it_and_its_own_against_it() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let unsummoning = SpellId::new(74 /* great_unsummoning */);
        spawn(
            &mut w,
            P1,
            at(INLAND_CITY.0 + 1, INLAND_CITY.1),
            179, /* war_bears */
            3,
        );
        let worth =
            |w: &f4x_core::world::World| strike_worth(&PlayerView::new(w, P0), unsummoning, None);
        assert_eq!(worth(&w), 0.0, "a rival at peace loses nothing that counts");
        w.declare_war(P0, P1);
        let foe = worth(&w);
        assert!(foe > 0.0, "{foe}");
        spawn(
            &mut w,
            P0,
            at(INLAND_CITY.0, INLAND_CITY.1),
            179, /* war_bears */
            3,
        );
        let both = worth(&w);
        assert!(
            both < foe,
            "the caster's creatures count against it: {both} {foe}"
        );
        Ok(())
    }

    #[test]
    fn a_strike_on_a_city_goes_where_it_causes_the_most_loss() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let quake = SpellId::new(25 /* earthquake */);
        let small = second_city(&mut w, P1, 9, 2);
        spawn(&mut w, P0, at(9, 9), 104 /* high_men_spearmen */, 1);
        w.cheat_reveal(P0);
        w.declare_war(P0, P1);
        let aim = |w: &f4x_core::world::World| {
            crate::wizardry::curse_city(&PlayerView::new(w, P0), quake)
        };
        let first = aim(&w);
        assert!(
            first.is_some_and(|c| c != small),
            "the capital has more to lose"
        );
        spawn(&mut w, P1, at(9, 10), 105 /* high_men_swordsmen */, 8);
        assert_eq!(
            aim(&w),
            Some(small),
            "the garrison makes the small city the better blow"
        );
        Ok(())
    }

    #[test]
    fn a_spell_on_the_land_is_worth_what_it_changes_for_whom() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        w.cheat_reveal(P0);
        let corruption = SpellId::new(84 /* corruption */);
        let view = PlayerView::new(&w, P0);
        let own = (1..=2)
            .filter_map(|d| view.shift(at(INLAND_CITY.0, INLAND_CITY.1), d, 0))
            .map(Target::Tile)
            .find(|&t| view.can_aim(corruption, Some(t)))
            .ok_or("a square of the wizard's land to corrupt")?;
        assert!(land_worth(&view, corruption, own) < 0.0, "its own land");
        let theirs = (1..=2)
            .filter_map(|d| view.shift(at(28, 6), d, 0))
            .map(Target::Tile)
            .find(|&t| view.can_aim(corruption, Some(t)))
            .ok_or("a square of the rival's land")?;
        assert_eq!(
            land_worth(&view, corruption, theirs),
            0.0,
            "a rival at peace"
        );
        w.declare_war(P0, P1);
        let view = PlayerView::new(&w, P0);
        assert!(
            land_worth(&view, corruption, theirs) > 0.0,
            "a rival at war"
        );
        let change = SpellId::new(14 /* change_terrain */);
        if let Some((_, t)) = crate::change_terrain::choice(&view, change) {
            assert!(land_worth(&view, change, t) > 0.0, "more food");
        }
        Ok(())
    }

    #[test]
    fn earth_lore_is_worth_the_ground_it_shows() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let lore = SpellId::new(9 /* earth_lore */);
        let far = Target::Tile(at(30, 6));
        let unexplored = land_worth(&PlayerView::new(&w, P0), lore, far);
        assert!(unexplored > 0.0);
        w.cheat_reveal(P0);
        assert_eq!(land_worth(&PlayerView::new(&w, P0), lore, far), 0.0);
        Ok(())
    }

    #[test]
    fn every_overland_spell_has_a_value_or_is_a_rule() -> TestResult {
        let doc = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/ai-design.md"
        ))?;
        let rules_part = doc
            .split("## Outside the score")
            .nth(1)
            .ok_or("the doc's part on the rules outside the score")?
            .split("\n## ")
            .next()
            .unwrap_or("")
            .to_lowercase()
            .replace('\n', " ");
        let w = game(INLAND_CITY, 8 /* high_men */);
        let rules = &w.content().rules;
        for (_, def) in rules.spells.iter() {
            if !def.contexts.contains(&CastContext::Overland)
                || crate::wizardry::kind(rules, def) != Kind::Other
            {
                continue;
            }
            let name = def.id.replace('_', " ");
            assert!(
                rules_part.contains(&name),
                "spell {} ({}) has no value and is no rule of the doc",
                def.num,
                def.id
            );
        }
        Ok(())
    }

    #[test]
    fn a_spell_on_every_wizards_units_weighs_the_foes_at_war() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let surge = SpellId::new(115 /* chaos_surge */);
        let night = SpellId::new(196 /* eternal_night */);
        spawn(
            &mut w,
            P0,
            at(INLAND_CITY.0, INLAND_CITY.1),
            155, /* hell_hounds */
            2,
        );
        spawn(
            &mut w,
            P1,
            at(INLAND_CITY.0 + 1, INLAND_CITY.1),
            159, /* chaos_spawn */
            2,
        );
        let worth = |w: &f4x_core::world::World, s| army_share(&PlayerView::new(w, P0), s);
        let at_peace = worth(&w, surge);
        assert!(at_peace > 0.0, "{at_peace}");
        w.declare_war(P0, P1);
        let at_war = worth(&w, surge);
        assert!(at_war < at_peace, "{at_war} {at_peace}");
        spawn(
            &mut w,
            P0,
            at(INLAND_CITY.0, INLAND_CITY.1),
            175, /* unicorns */
            2,
        );
        let with_life = worth(&w, night);
        assert!(with_life < 0.0, "{with_life}");
        Ok(())
    }

    #[test]
    fn the_masteries_of_units_to_come_are_worth_the_army_they_change() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let doom = SpellId::new(116 /* doom_mastery */);
        let zombies = SpellId::new(187 /* zombie_mastery */);
        assert_eq!(mastery_worth(&PlayerView::new(&w, P0), doom), 0.0);
        spawn(
            &mut w,
            P0,
            at(INLAND_CITY.0, INLAND_CITY.1),
            104, /* high_men_spearmen */
            3,
        );
        let one_city = mastery_worth(&PlayerView::new(&w, P0), doom);
        assert!(one_city > 0.0, "{one_city}");
        second_city(&mut w, P0, 10, 4);
        let two = mastery_worth(&PlayerView::new(&w, P0), doom);
        assert!(two > one_city, "{two} {one_city}");
        assert_eq!(mastery_worth(&PlayerView::new(&w, P0), zombies), 0.0);
        w.declare_war(P0, P1);
        assert!(mastery_worth(&PlayerView::new(&w, P0), zombies) > 0.0);
        Ok(())
    }

    #[test]
    fn the_spells_of_sight_and_standing_are_worth_something_when_they_serve() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let detect = SpellId::new(205 /* detect_magic */);
        let awareness = SpellId::new(208 /* awareness */);
        let aura = SpellId::new(58 /* aura_of_majesty */);
        let seal = SpellId::new(134 /* planar_seal */);
        let worth = |w: &f4x_core::world::World, s, before: &[u16]| {
            let view = PlayerView::new(w, P0);
            let k = crate::wizardry::kind(&view.content().rules, view.spell(s));
            worth_at(&view, s, k, None, before)
        };
        assert_eq!(worth(&w, detect, &[]), 0.0, "no Spell Blast known");
        let blast = SpellId::new(57 /* spell_blast */);
        assert!(w.cheat_learn_spell(P0, blast));
        assert!(worth(&w, detect, &[]) > 0.0, "Spell Blast known");
        let fresh = worth(&w, awareness, &[]);
        let num = w.content().rules.spells.get(awareness).num;
        assert!(worth(&w, awareness, &[num]) < fresh, "{fresh}");
        assert!(worth(&w, aura, &[]) > 0.0);
        assert_eq!(worth(&w, seal, &[]), 0.0, "at peace");
        w.declare_war(P0, P1);
        assert!(worth(&w, seal, &[]) > 0.0, "at war");
        Ok(())
    }

    #[test]
    fn a_magic_contest_is_worth_what_it_ends() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        w.make_contact(P0, P1);
        let home = at(INLAND_CITY.0, INLAND_CITY.1);
        let city = w.economy().city_at(home).ok_or("a city")?;
        let area = SpellId::new(203 /* disenchant_area */);
        let view = PlayerView::new(&w, P0);
        assert_eq!(disenchant_worth(&view, area, home), 0.0, "no curse");
        w.scenario_enchant_city(city, SpellId::new(188 /* famine */), P1);
        assert!(disenchant_worth(&PlayerView::new(&w, P0), area, home) > 0.0);
        w.declare_war(P0, P1);
        w.scenario_add_global(P1, SpellId::new(157 /* crusade */));
        spawn(
            &mut w,
            P1,
            at(INLAND_CITY.0 + 1, INLAND_CITY.1),
            104, /* high_men_spearmen */
            3,
        );
        let view = PlayerView::new(&w, P0);
        let (_, crusade) = *view
            .globals_of_enemies()
            .first()
            .ok_or("the foe's Crusade")?;
        let disjunction = SpellId::new(209 /* disjunction */);
        let ended = disjunction_worth(&view, disjunction, crusade);
        assert!(ended > 0.0, "{ended}");
        let odds = view.dispel_odds(disjunction, SpellId::new(157 /* crusade */), P1);
        assert!(odds > 0.0 && odds < 1.0, "{odds}");
        assert_eq!(blast_worth(&view, P1), 0.0, "nothing cast");
        Ok(())
    }

    #[test]
    fn a_counter_spell_is_worth_the_foes_books_in_its_realms() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        w.make_contact(P0, P1);
        let omens = SpellId::new(197 /* evil_omens */);
        let realms = &w
            .content()
            .rules
            .config
            .spell_effects
            .evil_omens_realms
            .clone();
        let realm = *realms.first().ok_or("a realm Evil Omens strikes")?;
        assert!(w.cheat_set_books(P1, realm, 4));
        assert!(w.cheat_set_books(P0, realm, 1));
        let other = *f4x_def::rules::Realm::ALL
            .iter()
            .find(|r| {
                !realms.contains(r)
                    && w.content()
                        .rules
                        .realms
                        .defs()
                        .iter()
                        .any(|d| d.realm == **r)
            })
            .ok_or("a realm Evil Omens spares")?;
        assert!(w.cheat_set_books(P0, other, 3));
        let view = PlayerView::new(&w, P0);
        assert!(
            counter_worth(&view, omens) < 0.0,
            "nobody at war: only its own books"
        );
        w.declare_war(P0, P1);
        let at_war = counter_worth(&PlayerView::new(&w, P0), omens);
        assert!(at_war > 0.0, "the foe's books outweigh its own: {at_war}");
        Ok(())
    }

    #[test]
    fn the_curses_and_unit_spells_are_worth_what_they_do() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        w.make_contact(P0, P1);
        let drain = SpellId::new(170 /* drain_power */);
        let worth = |w: &f4x_core::world::World, s, t| {
            let view = PlayerView::new(w, P0);
            let k = crate::wizardry::kind(&view.content().rules, view.spell(s));
            worth_at(&view, s, k, Some(t), &[])
        };
        assert_eq!(worth(&w, drain, Target::Player(P1)), 0.0, "at peace");
        let home = at(INLAND_CITY.0, INLAND_CITY.1);
        let stack = spawn(&mut w, P0, home, 104 /* high_men_spearmen */, 2);
        let first = *stack.first().ok_or("a unit")?;
        let cures = SpellId::new(18 /* natures_cures */);
        assert_eq!(worth(&w, cures, Target::Unit(first)), 0.0, "nobody hurt");
        w.scenario_set_hurt(first, 1);
        assert!(worth(&w, cures, Target::Unit(first)) > 0.0, "a wound");
        let there = at(INLAND_CITY.0 + 1, INLAND_CITY.1);
        spawn(&mut w, P1, there, 104 /* high_men_spearmen */, 2);
        let stasis = SpellId::new(67 /* stasis */);
        assert_eq!(worth(&w, stasis, Target::Tile(there)), 0.0, "at peace");
        w.declare_war(P0, P1);
        assert!(worth(&w, drain, Target::Player(P1)) > 0.0, "at war");
        assert!(worth(&w, stasis, Target::Tile(there)) > 0.0, "the foe held");
        let view = PlayerView::new(&w, P0);
        assert_eq!(
            resurrection_worth(&view, SpellId::new(132 /* resurrection */)),
            0.0
        );
        Ok(())
    }

    #[test]
    fn a_spell_that_moves_units_is_worth_what_it_carries() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let field = at(INLAND_CITY.0 + 2, INLAND_CITY.1);
        let stack = spawn(&mut w, P0, field, 104 /* high_men_spearmen */, 3);
        let one = *stack.first().ok_or("a unit")?;
        let view = PlayerView::new(&w, P0);
        let worth = |num: u16, t| {
            let s = SpellId::new(num);
            let k = crate::wizardry::kind(&view.content().rules, view.spell(s));
            move_worth(&view, s, k, Some(t))
        };
        let alone = worth(7 /* water_walking */, Target::Unit(one));
        assert!(alone > 0.0);
        for num in [
            62,  /* wind_walking */
            46,  /* word_of_recall */
            131, /* plane_shift */
        ] {
            let carried = worth(num, Target::Unit(one));
            assert!(
                (carried - 3.0 * alone).abs() < 1e-3,
                "{num}: {carried} {alone}"
            );
        }
        let city = w
            .economy()
            .city_at(at(INLAND_CITY.0, INLAND_CITY.1))
            .ok_or("a city")?;
        assert_eq!(
            worth(152 /* astral_gate */, Target::City(city)),
            0.0,
            "no fighters in it"
        );
        Ok(())
    }

    #[test]
    fn a_global_that_strengthens_the_army_is_worth_a_share_of_it() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let view = PlayerView::new(&w, P0);
        let num = view
            .levers()
            .spell_value
            .army_spells
            .first()
            .ok_or("an army spell")?
            .spell;
        let spell = num;
        let before = global_worth(&view, spell);
        spawn(
            &mut w,
            P0,
            at(INLAND_CITY.0, INLAND_CITY.1),
            104, /* high_men_spearmen */
            4,
        );
        let after = global_worth(&PlayerView::new(&w, P0), spell);
        assert!(after > before, "{after} {before}");
        Ok(())
    }

    #[test]
    fn a_spell_that_trains_recruits_goes_to_the_city_that_makes_the_most_fighters() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let small = second_city(&mut w, P0, 6, 2);
        let view = PlayerView::new(&w, P0);
        let big = view
            .city_at(at(INLAND_CITY.0, INLAND_CITY.1))
            .ok_or("the first city")?;
        let altar = SpellId::new(145 /* altar_of_battle */);
        let (on_big, on_small) = (
            trained_worth(&view, big, altar),
            trained_worth(&view, small, altar),
        );
        assert!(on_big > on_small && on_small > 0.0, "{on_big} {on_small}");
        assert_eq!(best_city(&view, altar).map(|b| b.0), Some(big));
        assert_eq!(
            trained_worth(&view, big, SpellId::new(144 /* prosperity */)),
            0.0
        );
        Ok(())
    }

    #[test]
    fn the_fighters_a_spell_trains_are_bounded_by_what_the_production_buys() -> TestResult {
        let w = game(INLAND_CITY, 8 /* high_men */);
        let view = PlayerView::new(&w, P0);
        let city = view
            .city_at(at(INLAND_CITY.0, INLAND_CITY.1))
            .ok_or("the first city")?;
        let rules = &view.content().rules;
        let altar = SpellId::new(145 /* altar_of_battle */);
        let xp = view
            .city_starting_xp(city, Some(altar))
            .ok_or("starting xp")?;
        let most_gain = rules
            .units
            .iter()
            .filter(|&(id, _)| {
                view.can_build(city, f4x_core::city::production::ProductionItem::Unit(id))
                    .is_ok()
            })
            .filter_map(|(_, d)| {
                let first = rules.combat_rating(d, 0)?;
                let last = rules.combat_rating(d, rules.xp_level(d, xp))?;
                (first > 0.0).then_some(last / first - 1.0)
            })
            .fold(0.0, f32::max);
        let production = view
            .city_economy(city)
            .ok_or("economy")?
            .production
            .as_f32();
        let bound = production
            * view.levers().spell_value.military_share
            * per_output(view.content())
            * most_gain;
        let worth = trained_worth(&view, city, altar);
        assert!(worth > 0.0 && worth <= bound, "{worth} {bound}");
        Ok(())
    }

    #[test]
    fn every_battle_spell_is_worth_research_and_a_known_one_makes_its_like_worth_less() -> TestResult
    {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let home = at(INLAND_CITY.0, INLAND_CITY.1);
        spawn(&mut w, P0, home, 104 /* high_men_spearmen */, 4);
        let bolt = SpellId::new(82 /* fire_bolt */);
        let before = {
            let view = PlayerView::new(&w, P0);
            let worth = BattleWorth::of(&view);
            let nothing: Vec<&str> = view
                .content()
                .rules
                .spells
                .iter()
                .filter(|(_, d)| d.contexts.contains(&CastContext::Battle))
                .filter(|&(id, _)| worth.of_new(&view, id) <= 0.0)
                .map(|(_, d)| d.id.as_str())
                .collect();
            assert!(nothing.is_empty(), "worth nothing: {nothing:?}");
            worth.of_new(&view, bolt)
        };
        assert!(w.cheat_learn_spell(P0, bolt));
        let view = PlayerView::new(&w, P0);
        let after = BattleWorth::of(&view).of_new(&view, bolt);
        assert!(after < before && after > 0.0, "{after} {before}");
        Ok(())
    }
}
