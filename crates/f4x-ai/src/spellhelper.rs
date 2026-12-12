//! The spell helper (task 488): the AI decides what it wants to spend mana on, an intent (the
//! `Kind` of spell: an army, a buff, a blow at an enemy city), and the helper rates the spells the
//! wizard knows for that intent and returns them best first. The rating uses the mana cost, the
//! upkeep, what the spell brings (the strength of the creatures it summons) and how much the
//! wizard's books favour its realm. The AI never names a spell itself. The weights are numbers
//! in one place, so a run can tune them (`AIS_RATE_*`) and a later fit can learn them.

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
/// What `spell` adds to the strength of unit `u`.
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
    // The first of equals in serial order wins: the sort is stable.
    rated.sort_by(|a, b| b.0.rank_cmp(&a.0));
    rated
        .into_iter()
        .find(|&(_, u)| view.can_aim(spell, Some(f4x_core::rules::exec::Target::Unit(u))))
        .map(|(gain, u)| (u, gain / mana))
}

// ---- the spells that change a city or the whole army (task 876) ----------------------------

/// What `spell`, cast by `caster` and lasting, changes in one of the wizard's own cities, in
/// spearmen (negative for a loss): the wizard's own spell, or what an enemy's would do there.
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

/// What a lasting spell `caster` keeps on one of the wizard's cities or on the world costs the
/// city, in spearmen (positive for a loss): the city without it less the city as it is.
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

/// What a spell that defends a city is worth there (`defence_spells`, task 885): its share of the
/// city's worth over the horizon ([`city_worth`]) and the worth of the wizard's units in it,
/// `calm_defence` of that while no enemy at war is near; a spell that only warns of an attack
/// (Nature's Eye, `threatened_only`) nothing then. Nothing for a spell without a row.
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

/// What a spell that trains the units a city builds (Altar of Battle: they start with more
/// experience) is worth there, in spearmen (task 883): the army that `military_share` of the
/// city's production buys over the horizon, by the output measure (`per_output`: its upkeep is in
/// `resources_per_rating`), grown by what the spell adds to each of them: the rating of the
/// strongest fighter the city can build (as a forge city does, `forge.rs`) at the level it would
/// start at, over its rating at the level it starts at now. Nothing for a spell that trains no one.
fn trained_worth(view: &PlayerView, city: hecs::Entity, spell: SpellId) -> f32 {
    let (Some(now), Some(then), Some(economy)) = (
        view.city_starting_xp(city, None),
        view.city_starting_xp(city, Some(spell)),
        view.city_economy(city),
    ) else {
        return 0.0;
    };
    if then <= now {
        return 0.0;
    }
    let rules = &view.content().rules;
    let strongest = rules
        .units
        .iter()
        .filter(|(_, d)| d.kind == f4x_def::rules::UnitKind::Normal && d.level_path.is_some())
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
        return 0.0;
    };
    let rating = |xp| {
        rules
            .combat_rating(unit, rules.xp_level(unit, xp))
            .unwrap_or(0.0)
    };
    let before = rating(now);
    if before <= 0.0 {
        return 0.0;
    }
    let army =
        economy.production.as_f32() * view.levers().spell_value.military_share * per_output(rules);
    army * (rating(then) / before - 1.0)
}

/// The city a lasting spell on one of the wizard's cities does most for, with what it is worth
/// there in spearmen: what it changes in the city's figures ([`city_change`]), what it adds to
/// the fighters the city trains ([`trained_worth`]: Altar of Battle goes to the city that makes
/// the most of them) and, for a spell that defends the city, a share of the city and its
/// garrison ([`defence_worth`]). Only a city with citizens that does not carry the spell yet and that the game lets it be cast on counts;
/// a spell worth nothing anywhere has no city.
/// What `spell` is worth on the wizard's own city `c` at `at`, in spearmen: what it changes in
/// what the city makes, trains and holds.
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
    // The first of equals in serial order wins: the sort is stable.
    rated.sort_by(|a, b| b.0.rank_cmp(&a.0));
    rated
        .into_iter()
        .find(|&(_, c)| view.can_aim(spell, Some(f4x_core::rules::exec::Target::City(c))))
        .map(|(worth, c)| (c, worth))
}

/// What `spell` cast by `enemy` would take from a city of the wizard for each of its citizens,
/// in spearmen, over all its cities: the measure of its harm to another's city, whose figures
/// the wizard cannot see (it sees the citizens, `city_report`).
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

/// What the fighters of a group (`army_spells`) among `units` are worth in a fight.
fn group_power(
    view: &PlayerView,
    units: &[hecs::Entity],
    scope: f4x_def::rules::ai_strategy::ArmyScope,
) -> f32 {
    use f4x_def::rules::ai_strategy::ArmyScope;
    units
        .iter()
        .filter(|&&u| is_fighter(view, u))
        .filter(|&&u| match scope {
            ArmyScope::ShipsAndFliers => view.unit_is_ship_or_flier(u),
            _ => view.unit_def(u).is_some_and(|d| match scope {
                ArmyScope::All => true,
                ArmyScope::Normal => d.kind == f4x_def::rules::UnitKind::Normal,
                ArmyScope::Realm(r) => d.realm == Some(r),
                ArmyScope::ShipsAndFliers => false,
            }),
        })
        .map(|&u| view.unit_power(u))
        .sum()
}

/// What a global enchantment that changes units in every fight is worth (`army_spells`, task
/// 890): for each group of units it changes, its share of the worth of the wizard's fighters of
/// the group, less, at `harm_weight`, its `rivals` share of the fighters of the group the wizard
/// sees of each wizard at war with it (a gain to them counts against the spell, a loss in its
/// favour).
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
        return 0.0;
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

// ---- the magic contests (task 892) --------------------------------------------------------

/// The realms a counter spell acts on and whether it strikes its caster too (Evil Omens), or
/// `None` for a spell that is none.
fn counter_realms(view: &PlayerView, spell: SpellId) -> Option<(Vec<f4x_def::rules::Realm>, bool)> {
    use f4x_core::spell::global_enchantment::GlobalEffect;
    let def = view.spell(spell);
    let effects = &view.content().rules.config.spell_effects;
    if GlobalEffect::SuppressMagic.is_in(def) {
        Some((f4x_def::rules::Realm::ALL.to_vec(), false))
    } else if GlobalEffect::LifeForce.is_in(def) {
        Some((effects.life_force_realms.clone(), false))
    } else if GlobalEffect::Tranquility.is_in(def) {
        Some((effects.tranquility_realms.clone(), false))
    } else if GlobalEffect::NaturesWrath.is_in(def) {
        Some((effects.natures_wrath_realms.clone(), false))
    } else if GlobalEffect::EvilOmens.is_in(def) {
        Some((effects.evil_omens_realms.clone(), true))
    } else {
        None
    }
}

/// What a counter spell kept by the wizard is worth, in spearmen (task 892): `counter_spell`
/// times the share of the books in its realms of each wizard at war with it, less the wizard's
/// own share where it strikes the caster too. Nothing for another spell.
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

/// What a lasting spell `held`, kept by another wizard `caster`, costs the wizard, in spearmen
/// (task 892): by the rules of the families, from the wizard's side. What it changes in the
/// wizard's cities, its units (the `rivals` share of `army_spells`), its losses to a lasting
/// strike, its books under a counter spell, in full; what it gives a caster at war with the
/// wizard (the `share` of its units the wizard sees), at `harm_weight`.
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

/// What ending (or taking) another wizard's global enchantment `instance` is worth, in
/// spearmen: what it costs the wizard, times the chance of the spell (core's dispel odds); Spell
/// Binding also what the enchantment is worth to the wizard once it keeps it.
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

/// What Disenchant at `at` is worth, in spearmen: for each curse on the wizard's city there, what
/// it costs the city times the chance of the dispel.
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

/// What Spell Blast on `rival` is worth, in spearmen: the full cost of the spell it is casting,
/// as far as the wizard sees it (Detect Magic), at `harm_weight`.
fn blast_worth(view: &PlayerView, rival: PlayerId) -> f32 {
    let Some(casting) = view.casting_of(rival) else {
        return 0.0;
    };
    let levers = &view.levers().spell_value;
    levers.harm_weight * view.spell(casting).cost as f32
        / levers.resources_per_rating.max(f32::MIN_POSITIVE)
}

// ---- moving by magic (task 894) -----------------------------------------------------------

/// What a spell that moves units is worth at `target`, in spearmen (task 894,
/// `docs/overland-spell-ai.md`, "Moving"): `move_share` of the worth of the wizard's units it
/// carries. A unit's stack where the spell takes the stack (Wind Walking, Word of Recall, Plane
/// Shift), the unit alone where it takes one (Water Walking, Flight), the units waiting for a
/// ship where it raises an island, the fighters in the city where it raises a gate.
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
            // In serial order (`needing`), as the units are.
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

// ---- the curses on a wizard, the unit spells, Resurrection (task 893) --------------------

/// What a curse on a wizard at war is worth, in spearmen, at `harm_weight`: Drain Power the mana
/// it takes on average at `resources_per_rating`; Cruel Unminding the skill it takes on average
/// (from a skill guessed as the wizard's own: another's is not on show) as a flow by the output
/// measure. Nothing for another curse.
fn wizard_curse_worth(view: &PlayerView, spell: SpellId) -> f32 {
    use f4x_core::spell::wizard::WizardEffect;
    let def = view.spell(spell);
    let levers = &view.levers().spell_value;
    let taken = if WizardEffect::DrainPower.is_in(def) {
        view.expected_drain() / levers.resources_per_rating.max(f32::MIN_POSITIVE)
    } else if WizardEffect::CruelUnminding.is_in(def) {
        view.expected_unminding() * per_output(&view.content().rules)
    } else {
        0.0
    };
    levers.harm_weight * taken
}

/// What Nature's Cures on the stack of unit `u` is worth, in spearmen: the hit points it heals,
/// as a share of each unit's, of the unit's worth at `wound_share`.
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

/// What Stasis at `at` is worth, in spearmen: `stasis_share` of the worth of the units of
/// wizards at war it holds there, at `harm_weight`.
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

/// What Spell Lock on unit `u` is worth while the wizard is at war, in spearmen: `spell_lock_share`
/// of what the enchantments it guards cost, at `resources_per_rating`.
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

/// What Resurrection is worth for its mana, as a Summon Hero: the worth of the hero it would bring
/// back (`hero_prospect` of it), over the spell's mana and the hero's upkeep; nothing without a
/// fallen hero.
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

/// What a spell of sight or standing is worth, in spearmen (task 891, `docs/overland-spell-ai.md`,
/// "Sight, diplomacy and fame"), by levers: Detect Magic once the wizard knows Spell Blast,
/// Awareness and Nature Awareness until the wizard has cast it once (`cast_before`), Aura of
/// Majesty times the factor of the wizard's personality. Nothing for another spell.
fn standing_worth(view: &PlayerView, spell: SpellId, cast_before: &[u16]) -> f32 {
    use f4x_core::spell::global_enchantment::GlobalEffect;
    use f4x_core::wizard::objective::Personality;
    let def = view.spell(spell);
    let levers = &view.levers().spell_value;
    let rules = &view.content().rules;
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

/// What a mastery that changes the units to come is worth (task 890, `docs/overland-spell-ai.md`,
/// "Spells on every unit"): Doom Mastery as Altar of Battle, the army the military share of the
/// cities' production buys by the output measure, grown by the mean gain of a mutation (Chaos
/// Channels on the wizard's normal fighters); Zombie Mastery, at war only, `zombies_at_war` a turn
/// over the horizon, each worth the mean of the wizard's normal fighters. Nothing for another
/// spell.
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
        .filter(|&u| {
            is_fighter(view, u)
                && view
                    .unit_def(u)
                    .is_some_and(|d| d.kind == f4x_def::rules::UnitKind::Normal)
        })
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
        .map(|e| e.production.as_f32() * levers.military_share * per_output(rules))
        .sum();
    army * (gained / power).max(0.0)
}

/// What a global enchantment kept by the wizard is worth, in spearmen: what it changes in the
/// wizard's cities, the share of the units it strengthens, and, at `harm_weight`, what it takes
/// from the cities of the wizards at war with it (their citizens, at [`loss_per_citizen`]).
pub(crate) fn global_worth(view: &PlayerView, spell: SpellId) -> f32 {
    let own: f32 = view
        .my_cities()
        .into_iter()
        .map(|(c, _)| city_change(view, c, spell, view.me()))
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
        + view.levers().spell_value.harm_weight * harm
}

/// What a curse on an enemy's city is worth, in spearmen: what it would take from the city
/// (its citizens at [`loss_per_citizen`]), at `harm_weight`.
#[cfg(test)]
pub(crate) fn curse_worth(view: &PlayerView, spell: SpellId, city: hecs::Entity) -> f32 {
    curse_worth_kept(view, spell, city, &mut Vec::new())
}

/// [`curse_worth`], with the loss per citizen of each owner kept in `losses` for the next city of
/// the same owner: it is the same for all of them (task 902).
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

// ---- the strikes (task 887) ---------------------------------------------------------------

/// What a citizen of the wizard makes a turn, the mean over its cities: what the wizard guesses
/// of a citizen of another's city, whose figures it does not see.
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

/// What the losses of a strike are worth to the wizard, in spearmen (task 887,
/// `docs/overland-spell-ai.md`, "Strikes"): core's preview of them at `target`
/// (`PlayerView::strike_preview`), priced as a unit killed its worth, a wound its share of hit
/// points of the worth at `wound_share`, a building its cost at `resources_per_rating`, the
/// citizens and the land a city loses as the output they made by the output measure (a square
/// its share of the city's output). The wizard's own losses count against the spell in full, a
/// wizard at war with it at `harm_weight`, anyone else not at all; a lasting strike's one turn
/// counts over `upkeep_turns` at `output_time_value`. Nothing for a spell that is no strike.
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

/// The losses of a strike (`preview`) priced as [`strike_worth`] says, each owner's at `side`.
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
    let squares = f4x_core::city::economy::area_offsets().count().max(1) as f32;
    let cities: f32 = preview
        .cities
        .iter()
        .map(|l| {
            let output = view.city_economy(l.city).map_or_else(
                || view.city_report(l.city).map_or(0.0, |r| r.figures as f32) * per_citizen,
                |e| made(&e),
            );
            let lost = l.citizens * per_citizen + l.squares * output / squares;
            side(l.owner) * lost * per_output(rules)
        })
        .sum();
    let turn = units + buildings + cities;
    if view.spell(spell).duration == f4x_def::rules::Duration::Instant {
        turn
    } else {
        turn * rules.config.upkeep_turns as f32 * levers.output_time_value
    }
}

// ---- the land and the fortress (task 889) ----------------------------------------------

/// What a spell that changes the land or moves the fortress is worth at `target`, in spearmen
/// (task 889, `docs/overland-spell-ai.md`, "The land"): from core's preview of the change (task
/// 888: the one square a land spell changes, `PlayerView::square_change`, or the capital race of
/// a moved fortress, `PlayerView::fortress_change`), the change of what the wizard's own cities
/// that it reaches make over the horizon ([`city_worth`], their growth too) and of its power
/// outside them (`PlayerView::power_change`) by the output measure, in full; and, at
/// `harm_weight`, what a wizard at war loses: a square of one of its cities spoiled (corrupted, or
/// a volcano) its share of the city's output as the wizard guesses it (the citizens at what its
/// own make), a node of its warped the power the node gave. Enchant Road (`road_square` for each
/// road square it enchants) and Earth Lore (`explored_square` for each square of its block not
/// explored) by levers. Nothing where it cannot be cast.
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
    let per = per_output(&view.content().rules);
    let own: f32 = view
        .my_cities()
        .into_iter()
        .filter(|&(_, at)| match supposed {
            Supposed::Square(change) => change.reaches(width, at),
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

/// What the wizards at war with the wizard lose of their land with the square changed, in
/// spearmen: a spoiled square of a city of theirs its share of the city's guessed output, a node
/// of theirs the power it no longer gives.
fn foe_land_loss(view: &PlayerView, change: &f4x_core::map::ground::SquareChange) -> f32 {
    let sq = change.at;
    let foes = view.foes_at_war();
    let per = per_output(&view.content().rules);
    let nodes: f32 = view
        .nodes()
        .into_iter()
        .filter(|n| n.pos == sq && n.owner.is_some_and(|o| foes.contains(&o)))
        .map(|n| (view.node_power(&n) - view.node_power_after(&n, change)).max(0) as f32 * per)
        .sum();
    let Some((width, _)) = view.map_size().filter(|_| change.spoils()) else {
        return nodes;
    };
    let squares = f4x_core::city::economy::area_offsets().count().max(1) as f32;
    let per_citizen = citizen_output(view);
    let land: f32 = view
        .known_cities()
        .into_iter()
        .filter(|&(_, owner, at)| {
            foes.contains(&owner)
                && at.plane == sq.plane
                && f4x_core::city::economy::works(width, at, sq)
        })
        .filter_map(|(c, _, _)| view.city_report(c))
        .map(|r| r.figures as f32 * per_citizen / squares * per)
        .sum();
    nodes + land
}

/// What a curse or a strike on an enemy's city is worth: what it takes from the city's figures
/// ([`curse_worth`]) and the losses it causes there ([`strike_worth`]).
pub(crate) fn city_blow(view: &PlayerView, spell: SpellId, city: hecs::Entity) -> f32 {
    city_blow_kept(view, spell, city, &mut Vec::new())
}

/// [`city_blow`] for one city of several weighed in a row: `losses` keeps what the curse takes
/// per citizen of each owner ([`curse_worth_kept`]); start it empty for each spell.
pub(crate) fn city_blow_kept(
    view: &PlayerView,
    spell: SpellId,
    city: hecs::Entity,
    losses: &mut Vec<(PlayerId, f32)>,
) -> f32 {
    curse_worth_kept(view, spell, city, losses)
        + strike_worth(view, spell, Some(Target::City(city)))
}

/// How good the spell is for its intent: higher is better. A spell that adds to the army is rated
/// by the strength it adds for each point of mana it costs over its life ([`lifetime_mana`]): a
/// summon by the creatures it brings, a hero summoning by the hero ([`summoned_hero`]), a lasting
/// spell on a unit by what it adds to the unit it does most for ([`best_buff`]). A spell on a city,
/// a global enchantment and a curse on a city by what they change in spearmen, as the battle AI
/// rates its casts (task 876): a city spell at the city it does most for ([`best_city`]), a global
/// by the wizard's cities, army and enemies ([`global_worth`]), a curse by its harm
/// ([`curse_worth`]); a strike by the losses it causes at its best target ([`strike_worth`],
/// task 887); a spell on the land or the fortress by what it changes ([`land_worth`], task 889). Every other spell by its cost, a dear spell being the stronger, less its upkeep
/// (the spells that answer a need, task 877).
pub fn rate(view: &PlayerView, spell: SpellId, kind: Kind) -> f32 {
    worth_at(
        view,
        spell,
        kind,
        crate::wizardry::plain_aim(view, spell, kind),
        &[],
    )
}

/// What `spell` (of `kind`) is worth for its mana aimed at `target`, the aim its finder picks
/// (task 896: the turn's appraisal finds the aim once and values the spell there): see [`rate`].
/// A spell that needs an aim is worth nothing without one. `cast_before`: the spells the wizard
/// has cast, by number (Awareness is worth casting once).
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
        // The strength the werewolf adds over the unit it replaces for the spell's mana and the
        // unit given up, one for one: a summon of the same strength and cost is better, as it
        // costs no unit.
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
        // The spells that move units where they are going, valued alike (task 894): the share of
        // the worth of what they carry, so the cheapest way for the units goes first.
        Kind::Cross | Kind::Recall | Kind::PlaneShift | Kind::Gate | Kind::EarthGate => {
            move_worth(view, spell, kind, target) / lifetime_mana(view, spell, 0.0)
        }
        // What the spell changes in a city, the army or the enemy's cities over its mana.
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
        // A magic contest: what the spell ends, at its odds (task 892).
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
        // Subversion for the wizards it sets against the victim; the other curses on a wizard by
        // the cost until task 893.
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
        // A world strike: what it changes in the cities and the army, and the losses it causes.
        Kind::WorldSpell => {
            (global_worth(view, spell) + strike_worth(view, spell, None))
                / lifetime_mana(view, spell, 0.0)
        }
        Kind::CityCurse => match target {
            Some(Target::City(c)) => city_blow(view, spell, c) / lifetime_mana(view, spell, 0.0),
            _ => 0.0,
        },
        // What it changes in the land, the cities and the power, at the aim its finder picks.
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
        // The curses on a wizard, the unit spells, Dark Rituals and Resurrection (task 893).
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
        // The Spell of Mastery is a rule outside the score, as is a spell the AI does not cast.
        Kind::Mastery | Kind::Other => cost / (1.0 + upkeep),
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
    mana_soldiers(view)
}

/// The soldiers the usable mana is worth in a fight with a battle spell, at most `most_soldiers`.
fn mana_soldiers(view: &PlayerView) -> f32 {
    let levers = view.levers().magic;
    (usable_mana(view) / levers.mana_per_soldier).min(levers.most_soldiers) * average_strength(view)
}

/// What a first spell for battle adds to the wizard's fights (task 878, the worth of researching
/// one): the soldiers its usable mana is worth then; nothing once it knows one.
pub(crate) fn battle_spell_gain(view: &PlayerView) -> f32 {
    if has_battle_spell(view) {
        0.0
    } else {
        mana_soldiers(view)
    }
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
#[allow(clippy::disallowed_types)] // a test builds the world, then plays through a seat (task 906)
mod tests {
    use super::*;
    type TestResult = Result<(), Box<dyn std::error::Error>>;
    use crate::testworld::{
        at, fresh_game, game, game_rival_across, learn_a_battle_spell, set_mana, spawn, COAST_CITY,
        INLAND_CITY, P0, P1,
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
        rated.sort_by(|a, b| b.0.rank_cmp(&a.0));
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

    /// A second city of the west wizard beside its first, with `figures` citizens.
    fn second_city(
        w: &mut f4x_master::Game,
        owner: PlayerId,
        x: u32,
        figures: u32,
    ) -> hecs::Entity {
        let race = w.content().rules.races.id_numbered(8 /* high_men */);
        w.scenario_found_city(owner, at(x, 10), "Second", race, figures)
    }

    /// A spell on a city is worth what it changes in that city: one spell is worth two amounts
    /// in two cities of different sizes, and the larger city's gold doubles to more.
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
        let prosperity = SpellId::new(145 /* prosperity */);
        let (on_big, on_small) = (
            city_change(&view, big, prosperity, P0),
            city_change(&view, small, prosperity, P0),
        );
        assert!(on_big > on_small && on_small > 0.0, "{on_big} {on_small}");
        Ok(())
    }

    /// A spell the city carries already changes nothing there, so it is worth nothing there.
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

    /// A spell that defends a city is worth a share of its garrison, more with an enemy near.
    #[test]
    fn a_defending_spell_is_worth_more_with_an_enemy_by_the_city() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let home = at(INLAND_CITY.0, INLAND_CITY.1);
        let wall = SpellId::new(3 /* wall_of_stone */);
        let eye = SpellId::new(12 /* natures_eye */);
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

    /// Every spell that defends a city in its battles has its share in `defence_spells`.
    #[test]
    fn every_spell_that_defends_a_city_has_a_share() {
        let rules = &f4x_def::testdir::shipped().rules;
        let levers = &rules.ai_strategy.spell_value;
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

    /// A curse on an enemy's city is worth more on a city of more citizens, and nothing to a
    /// wizard none of whose own cities it would hurt.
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

    /// A strike is worth the losses it causes to a wizard at war, nothing to one at peace, and
    /// the caster's own count against it (Great Unsummoning takes every fantastic creature).
    #[test]
    fn a_strike_counts_a_foes_losses_for_it_and_its_own_against_it() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let unsummoning = SpellId::new(75 /* great_unsummoning */);
        // The rival's creatures by the wizard's city, where it sees them.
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

    /// A blow on a city goes where it does most: Earthquake to the smaller city once a garrison
    /// stands in it.
    #[test]
    fn a_strike_on_a_city_goes_where_it_causes_the_most_loss() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let quake = SpellId::new(26 /* earthquake */);
        let small = second_city(&mut w, P1, 9, 2);
        // A scout of the wizard's by the small city sees what stands in it.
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

    /// A spell on the land is worth what it changes there: Corruption costs the wizard on its own
    /// land, is worth nothing on a rival's at peace and something at war; Change Terrain where it
    /// feeds the city more is worth something.
    #[test]
    fn a_spell_on_the_land_is_worth_what_it_changes_for_whom() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        w.cheat_reveal(P0);
        let corruption = SpellId::new(85 /* corruption */);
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
        let change = SpellId::new(15 /* change_terrain */);
        if let Some((_, t)) = crate::change_terrain::choice(&view, change) {
            assert!(land_worth(&view, change, t) > 0.0, "more food");
        }
        Ok(())
    }

    /// Earth Lore is worth the squares it shows that the wizard has not explored.
    #[test]
    fn earth_lore_is_worth_the_ground_it_shows() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let lore = SpellId::new(10 /* earth_lore */);
        let far = Target::Tile(at(30, 6));
        let unexplored = land_worth(&PlayerView::new(&w, P0), lore, far);
        assert!(unexplored > 0.0);
        w.cheat_reveal(P0);
        assert_eq!(land_worth(&PlayerView::new(&w, P0), lore, far), 0.0);
        Ok(())
    }

    /// The table of `docs/overland-spell-ai.md` holds (task 896): every overland spell is of a
    /// kind the AI values (`worth_at` names every kind), or one of the rules outside the score
    /// that the doc names, or waits for the task that values it.
    #[test]
    fn every_overland_spell_has_a_value_or_is_a_rule() -> TestResult {
        let doc = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/overland-spell-ai.md"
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

    /// A spell on every wizard's units counts a foe's gain against it and its loss for it (task
    /// 890): Chaos Surge is worth less once a rival at war shows Chaos creatures, nothing of them
    /// counts at peace; Eternal Night is worth less to a wizard of Life creatures than nothing.
    #[test]
    fn a_spell_on_every_wizards_units_weighs_the_foes_at_war() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let surge = SpellId::new(116 /* chaos_surge */);
        let night = SpellId::new(197 /* eternal_night */);
        spawn(
            &mut w,
            P0,
            at(INLAND_CITY.0, INLAND_CITY.1),
            155, /* hell_hounds */
            2,
        );
        // The rival's Chaos creatures by the wizard's city, where it sees them.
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

    /// Doom Mastery is worth the mutations of the fighters the cities train, more with more
    /// production, nothing without normal fighters to measure a mutation by; Zombie Mastery is
    /// worth something at war only.
    #[test]
    fn the_masteries_of_units_to_come_are_worth_the_army_they_change() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let doom = SpellId::new(117 /* doom_mastery */);
        let zombies = SpellId::new(188 /* zombie_mastery */);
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

    /// The spells of sight and standing by their rules (task 891): Detect Magic once Spell Blast
    /// is known, Awareness until cast once, Planar Seal at war, Aura of Majesty something.
    #[test]
    fn the_spells_of_sight_and_standing_are_worth_something_when_they_serve() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let detect = SpellId::new(206 /* detect_magic */);
        let awareness = SpellId::new(209 /* awareness */);
        let aura = SpellId::new(59 /* aura_of_majesty */);
        let seal = SpellId::new(135 /* planar_seal */);
        let worth = |w: &f4x_core::world::World, s, before: &[u16]| {
            let view = PlayerView::new(w, P0);
            let k = crate::wizardry::kind(&view.content().rules, view.spell(s));
            worth_at(&view, s, k, None, before)
        };
        assert_eq!(worth(&w, detect, &[]), 0.0, "no Spell Blast known");
        let blast = SpellId::new(58 /* spell_blast */);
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

    /// The magic contests are worth what they end at their odds (task 892): Disenchant the
    /// famine on the wizard's city, Disjunction a foe's Crusade while its soldiers are in sight,
    /// Spell Blast a cast the wizard sees.
    #[test]
    fn a_magic_contest_is_worth_what_it_ends() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        w.make_contact(P0, P1);
        let home = at(INLAND_CITY.0, INLAND_CITY.1);
        let city = w.economy().city_at(home).ok_or("a city")?;
        let area = SpellId::new(204 /* disenchant_area */);
        let view = PlayerView::new(&w, P0);
        assert_eq!(disenchant_worth(&view, area, home), 0.0, "no curse");
        w.scenario_enchant_city(city, SpellId::new(189 /* famine */), P1);
        assert!(disenchant_worth(&PlayerView::new(&w, P0), area, home) > 0.0);
        w.declare_war(P0, P1);
        w.scenario_add_global(P1, SpellId::new(158 /* crusade */));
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
        let disjunction = SpellId::new(210 /* disjunction */);
        let ended = disjunction_worth(&view, disjunction, crusade);
        assert!(ended > 0.0, "{ended}");
        let odds = view.dispel_odds(disjunction, SpellId::new(158 /* crusade */), P1);
        assert!(odds > 0.0 && odds < 1.0, "{odds}");
        assert_eq!(blast_worth(&view, P1), 0.0, "nothing cast");
        Ok(())
    }

    /// A counter spell is worth the books a foe at war has in its realms, and Evil Omens less for
    /// the wizard's own books there.
    #[test]
    fn a_counter_spell_is_worth_the_foes_books_in_its_realms() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        w.make_contact(P0, P1);
        let omens = SpellId::new(198 /* evil_omens */);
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

    /// The curses on a wizard count at war only, Nature's Cures the wounds of the stack, Stasis
    /// the foe's units it holds, Resurrection nothing with no hero fallen (task 893).
    #[test]
    fn the_curses_and_unit_spells_are_worth_what_they_do() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        w.make_contact(P0, P1);
        let drain = SpellId::new(171 /* drain_power */);
        let worth = |w: &f4x_core::world::World, s, t| {
            let view = PlayerView::new(w, P0);
            let k = crate::wizardry::kind(&view.content().rules, view.spell(s));
            worth_at(&view, s, k, Some(t), &[])
        };
        assert_eq!(worth(&w, drain, Target::Player(P1)), 0.0, "at peace");
        let home = at(INLAND_CITY.0, INLAND_CITY.1);
        let stack = spawn(&mut w, P0, home, 104 /* high_men_spearmen */, 2);
        let first = *stack.first().ok_or("a unit")?;
        let cures = SpellId::new(19 /* natures_cures */);
        assert_eq!(worth(&w, cures, Target::Unit(first)), 0.0, "nobody hurt");
        w.scenario_set_hurt(first, 1);
        assert!(worth(&w, cures, Target::Unit(first)) > 0.0, "a wound");
        let there = at(INLAND_CITY.0 + 1, INLAND_CITY.1);
        spawn(&mut w, P1, there, 104 /* high_men_spearmen */, 2);
        let stasis = SpellId::new(68 /* stasis */);
        assert_eq!(worth(&w, stasis, Target::Tile(there)), 0.0, "at peace");
        w.declare_war(P0, P1);
        assert!(worth(&w, drain, Target::Player(P1)) > 0.0, "at war");
        assert!(worth(&w, stasis, Target::Tile(there)) > 0.0, "the foe held");
        let view = PlayerView::new(&w, P0);
        assert_eq!(
            resurrection_worth(&view, SpellId::new(133 /* resurrection */)),
            0.0
        );
        Ok(())
    }

    /// The spells that move units are valued alike, by what they carry (task 894): Water Walking
    /// the unit alone, Wind Walking, Word of Recall and Plane Shift its stack, Astral Gate the
    /// fighters in the city.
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
        let alone = worth(8 /* water_walking */, Target::Unit(one));
        assert!(alone > 0.0);
        for num in [
            63,  /* wind_walking */
            47,  /* word_of_recall */
            132, /* plane_shift */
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
            worth(153 /* astral_gate */, Target::City(city)),
            0.0,
            "no fighters in it"
        );
        Ok(())
    }

    /// A global enchantment that strengthens the army is worth a share of the units it reaches.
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

    /// A spell that trains the units a city builds (Altar of Battle) is worth more in the city
    /// that makes more of them, and goes there.
    #[test]
    fn a_spell_that_trains_recruits_goes_to_the_city_that_makes_the_most_fighters() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let small = second_city(&mut w, P0, 6, 2);
        let view = PlayerView::new(&w, P0);
        let big = view
            .city_at(at(INLAND_CITY.0, INLAND_CITY.1))
            .ok_or("the first city")?;
        let altar = SpellId::new(146 /* altar_of_battle */);
        let (on_big, on_small) = (
            trained_worth(&view, big, altar),
            trained_worth(&view, small, altar),
        );
        assert!(on_big > on_small && on_small > 0.0, "{on_big} {on_small}");
        assert_eq!(best_city(&view, altar).map(|b| b.0), Some(big));
        // A spell that trains no one adds nothing to the fighters.
        assert_eq!(
            trained_worth(&view, big, SpellId::new(145 /* prosperity */)),
            0.0
        );
        Ok(())
    }

    /// The fighters a spell trains are worth no more than the army the city's military share of
    /// production buys by the output measure, grown by the most a unit the city can build gains
    /// from its first level to the level the spell starts it at: not as many fighters as the production pays the
    /// purchase of, upkeep left out (task 883: Altar of Battle came to more than a Sky Drake).
    #[test]
    fn the_fighters_a_spell_trains_are_bounded_by_what_the_production_buys() -> TestResult {
        let w = game(INLAND_CITY, 8 /* high_men */);
        let view = PlayerView::new(&w, P0);
        let city = view
            .city_at(at(INLAND_CITY.0, INLAND_CITY.1))
            .ok_or("the first city")?;
        let rules = &view.content().rules;
        let altar = SpellId::new(146 /* altar_of_battle */);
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
        let bound =
            production * view.levers().spell_value.military_share * per_output(rules) * most_gain;
        let worth = trained_worth(&view, city, altar);
        assert!(worth > 0.0 && worth <= bound, "{worth} {bound}");
        Ok(())
    }
}
