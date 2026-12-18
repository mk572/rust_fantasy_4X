//! An estimate of a unit's combat rating from its stats and abilities: `unit_estimate.ron`, fitted to
//! the ratings the ladder measured (the tool's reference, `crates/f4x-tools/reference/unit_ratings.ron`)
//! by `f4x-tools duel ladder --estimate FILE`. The game rates every unit this way, so a unit a mod
//! adds or changes is rated like the shipped ones. The log of the rating is a sum
//! of weighted inputs ([`Term`]): the attack and toughness of the unit at its level with their
//! squares and products, what a hero brings, and the abilities by the parts of their definition.
//! `docs/combat-rating.md`, "The estimate"; task 899.
//!
//! Tests: at the end of this file.

use serde::{Deserialize, Serialize};

use super::damage_type::{DamageType, DefenceEffect, Delivery, RangedKind};
use super::side_bonus::{Receiver, SideBonus};
use super::stats::{compute, compute_half, passive_modifiers, Modifier, Source, Stat};
use super::{Ability, MovementType, Rules, UnitDef, UnitKind};

/// The weights of the estimate and the choices made by hand that the fit works around.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct UnitEstimate {
    /// What a hero is worth beyond its estimate (the rows were fought without the abilities, spells
    /// and items the game rolls for a hero): a hero's rating is its estimate times this.
    pub hero_factor: f32,
    /// What each item a hero carries adds to its worth, as a share of its rating. A placeholder
    /// until it is measured (task 724).
    pub item_share: f32,
    /// What each lasting spell of its own side adds to a unit's worth, as a share of its rating
    /// (Heroism is in the unit's level instead). A placeholder until it is measured (task 870).
    pub spell_share: f32,
    /// What each lasting spell of another side (a curse) takes from a unit's worth, as a share of
    /// its rating. A placeholder until it is measured (task 870).
    pub curse_share: f32,
    /// The most shots of a ranged attack that count (a unit with more fires them in no battle
    /// the ladder fought).
    pub shot_cap: u32,
    /// The resistance the kill chance of a figure-killing ability is worked out against: the
    /// median resistance of the rated units (written by the fit).
    pub reference_resistance: i32,
    /// Abilities that get no input: what acts only on the map, in one scenario of battle (walls),
    /// or for the other units of the side (the ladder fights one unit against one; task 900).
    #[serde(default)]
    pub ignored: Vec<Ability>,
    /// Abilities that kill whole figures on a failed resistance roll: one input for them all,
    /// the chance that a figure of `reference_resistance` fails against the unit's special level.
    #[serde(default)]
    pub figure_killers: Vec<Ability>,
    /// Abilities whose worth is set by hand, as a factor on the rating (too few units have them
    /// to measure it); the fit keeps them and fits the rest around them.
    #[serde(default)]
    pub fixed: Vec<FixedWeight>,
    /// The fitted weights; an input with no weight counts nothing.
    #[serde(default)]
    pub weights: Vec<Weight>,
}

impl UnitEstimate {
    /// What a unit's rating is multiplied by for what it carries beyond its level: `items` items,
    /// `spells` lasting spells of its own side and `curses` of another side. Never below 0.
    pub fn carried_factor(&self, items: usize, spells: usize, curses: usize) -> f32 {
        (1.0 + self.item_share * items as f32 + self.spell_share * spells as f32
            - self.curse_share * curses as f32)
            .max(0.0)
    }
}

/// A factor on the rating set by hand for each unit with the ability.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixedWeight {
    pub ability: Ability,
    pub factor: f32,
}

/// The weight of one input in the log of the rating.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weight {
    pub term: Term,
    pub weight: f32,
}

/// A stat-like input, also used in pairs ([`Term::Product`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Base {
    /// ln(1 + melee x hit odds x the figures' worth over the unit's life, (figures + 1) / 2): a
    /// unit loses its attack with its figures, a single figure fights at full strength to the end.
    LogMelee,
    /// The same for the ranged attack, times its shots (up to `shot_cap`).
    LogRanged,
    /// ln(figures x hit points), at least 0.
    LogHits,
    Defense,
    Resistance,
    Moves,
}

impl Base {
    pub const ALL: [Base; 6] = [
        Base::LogMelee,
        Base::LogRanged,
        Base::LogHits,
        Base::Defense,
        Base::Resistance,
        Base::Moves,
    ];
}

/// One input of the estimate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Term {
    /// Always 1.
    Bias,
    Base(Base),
    /// The product of two inputs (a square when they are the same).
    Product(Base, Base),
    /// 1 for a hero: what its rolled abilities and spells bring on average.
    Hero,
    /// A hero's random ability picks times its level (from 1): what they give grows with it.
    PicksByLevel,
    /// ln(1 + a hero's casting skill).
    LogCastingSkill,
    /// 1 for an ability whose working is in the code, not in its definition.
    Ability(Ability),
    /// The unit has a ranged attack of this kind (`AbilityAttack::kind`).
    RangedKind(RangedKind),
    /// An attack of the unit is made of this damage type.
    AttackType(DamageType),
    /// An attack of the unit halves the defence it meets.
    ArmourPiercing,
    /// A ranged attack of the unit is thrown by its body (rocks), not shot.
    Bodily,
    /// An attack of the unit passes magic immunity.
    PassesMagicImmunity,
    /// The unit is immune to attacks of this type.
    Immune(DamageType),
    /// The unit sees through attacks of this type (illusions).
    SeesThrough(DamageType),
    /// Defence the unit's abilities add against some attacks, in points.
    DefenceBonus,
    /// Defence a floor of the unit's abilities lifts it by against some attacks (weapon
    /// immunity), over its own defence, in points.
    DefenceFloorGain,
    /// Resistance the unit's abilities add against some attacks, in points.
    ResistanceBonus,
    /// The chance that a figure of `reference_resistance` fails against the unit's
    /// figure-killing ability.
    FigureKiller,
}

impl UnitEstimate {
    /// The weight of an input (0 when the file has none).
    pub fn weight(&self, term: Term) -> f32 {
        self.weights
            .iter()
            .find(|w| w.term == term)
            .map_or(0.0, |w| w.weight)
    }
}

impl Rules {
    /// The weight of an input: the fitted one, or for a new ability that has none yet
    /// (`unmeasured`) the mean of the fitted ability weights.
    pub fn term_weight(&self, term: Term) -> f32 {
        let new = matches!(term, Term::Ability(a)
            if self.abilities.try_get(a).is_some_and(|d| d.unmeasured));
        if !new || self.estimate.weights.iter().any(|w| w.term == term) {
            return self.estimate.weight(term);
        }
        let (sum, n) = self
            .estimate
            .weights
            .iter()
            .filter(|w| matches!(w.term, Term::Ability(_)))
            .fold((0.0, 0u16), |(sum, n), w| (sum + w.weight, n + 1));
        sum / f32::from(n.max(1))
    }

    /// The estimated combat rating of a unit at a level (from 0), in spearmen, before the hero
    /// factor: `None` without weights (no `unit_estimate.ron`) and for a ship, which fights at sea,
    /// where the ladder has measured nothing (task 869).
    pub fn estimated_rating(&self, unit: &UnitDef, level: usize) -> Option<f32> {
        if self.estimate.weights.is_empty() || unit.movement == MovementType::Sailing {
            return None;
        }
        let (inputs, fixed) = self.estimate_inputs(unit, level);
        let sum: f32 = inputs.iter().map(|&(t, v)| self.term_weight(t) * v).sum();
        Some((sum + fixed).exp())
    }

    /// The inputs of the estimate for a unit at a level (from 0), and the log of the factors
    /// set by hand that its abilities carry. The fit (`f4x-tools`) reads the same inputs.
    pub fn estimate_inputs(&self, unit: &UnitDef, level: usize) -> (Vec<(Term, f32)>, f32) {
        let e = &self.estimate;
        let template = (unit.kind == UnitKind::Hero)
            .then(|| {
                self.hero_templates
                    .iter()
                    .find(|t| t.unit.num() == unit.num)
            })
            .flatten();
        let path = unit.level_path.and_then(|p| self.level_paths.try_get(p));
        let level = path.map_or(0, |p| level.min(p.level_count().saturating_sub(1)));
        let stats = self.estimate_stats(unit, level, template);
        let s = |stat: Stat| stats.iter().find(|(k, _)| *k == stat).map_or(0.0, |v| v.1);
        let die = self.battle.combat_die;
        let figures = s(Stat::Figures).max(0.0);
        let life = (figures + 1.0) / 2.0;
        let melee = s(Stat::Melee).max(0.0)
            * die.odds((s(Stat::ToHit) + s(Stat::MeleeToHit)) as i32)
            * life;
        let ranged = if s(Stat::Ranged) > 0.0 {
            s(Stat::Ranged)
                * die.odds((s(Stat::ToHit) + s(Stat::RangedToHit)) as i32)
                * s(Stat::Ammo).clamp(0.0, e.shot_cap as f32)
                * life
        } else {
            0.0
        };
        let base = |b: Base| match b {
            Base::LogMelee => melee.ln_1p(),
            Base::LogRanged => ranged.ln_1p(),
            Base::LogHits => (figures * s(Stat::MaxHp)).max(1.0).ln(),
            Base::Defense => s(Stat::Defense),
            Base::Resistance => s(Stat::Resistance),
            Base::Moves => s(Stat::Moves),
        };
        let mut out = vec![(Term::Bias, 1.0)];
        out.extend(Base::ALL.iter().map(|&b| (Term::Base(b), base(b))));
        for (i, &a) in Base::ALL.iter().enumerate() {
            for &b in &Base::ALL[i..] {
                out.push((Term::Product(a, b), base(a) * base(b)));
            }
        }
        let hero = template.map_or((0.0, 0.0, 0.0), |t| {
            (
                1.0,
                (t.picks as usize * (level + 1)) as f32,
                (t.casting_skill as f32).ln_1p(),
            )
        });
        out.push((Term::Hero, f32::from(u8::from(unit.kind == UnitKind::Hero))));
        out.push((Term::PicksByLevel, hero.1));
        out.push((Term::LogCastingSkill, hero.2));
        let mut fixed = 0.0;
        let add = |out: &mut Vec<(Term, f32)>, term: Term, value: f32| match out
            .iter_mut()
            .find(|(t, _)| *t == term)
        {
            Some(slot) => slot.1 = slot.1.max(value),
            None => out.push((term, value)),
        };
        let own_defense = s(Stat::Defense);
        for &id in &unit.abilities {
            if e.ignored.contains(&id) {
                continue;
            }
            if let Some(f) = e.fixed.iter().find(|f| f.ability == id) {
                fixed += f.factor.max(f32::MIN_POSITIVE).ln();
                continue;
            }
            if e.figure_killers.contains(&id) {
                let chance = self.battle.resistance_failure_chance(
                    e.reference_resistance,
                    -(s(Stat::SpecialLevel) as i32),
                );
                add(&mut out, Term::FigureKiller, chance);
            }
            let Some(def) = self.abilities.try_get(id) else {
                continue;
            };
            let parts = def.attack.is_some() || !def.defence.is_empty();
            if let Some(at) = &def.attack {
                if at.kind != RangedKind::None {
                    add(&mut out, Term::RangedKind(at.kind), 1.0);
                }
                for &t in &at.types {
                    add(&mut out, Term::AttackType(t), 1.0);
                }
                if at.armor_piercing {
                    add(&mut out, Term::ArmourPiercing, 1.0);
                }
                if at.bodily {
                    add(&mut out, Term::Bodily, 1.0);
                }
                if at.magic_immunity_exception {
                    add(&mut out, Term::PassesMagicImmunity, 1.0);
                }
            }
            for rule in &def.defence {
                match rule.effect {
                    DefenceEffect::Immune => {
                        for t in rule.against.iter() {
                            add(&mut out, Term::Immune(t), 1.0);
                        }
                    }
                    DefenceEffect::SeeThrough => {
                        for t in rule.against.iter() {
                            add(&mut out, Term::SeesThrough(t), 1.0);
                        }
                    }
                    DefenceEffect::DefenceBonus(n) => add(&mut out, Term::DefenceBonus, n as f32),
                    DefenceEffect::DefenceFloor(n) => add(
                        &mut out,
                        Term::DefenceFloorGain,
                        (n as f32 - own_defense).max(0.0),
                    ),
                    DefenceEffect::ResistanceBonus(n) => {
                        add(&mut out, Term::ResistanceBonus, n as f32)
                    }
                    DefenceEffect::Unpierced | DefenceEffect::BecomesDoom(_) => {}
                }
            }
            if !parts && !e.figure_killers.contains(&id) {
                add(&mut out, Term::Ability(id), 1.0);
            }
        }
        (out, fixed)
    }

    /// The stats of a unit at a level (already within its path) as the battle sees them, but for
    /// spells, items and fields: its own, its level's, its abilities', a hero's abilities' and its
    /// own share of the side bonuses ([`SideBonus`]).
    fn estimate_stats(
        &self,
        unit: &UnitDef,
        level: usize,
        template: Option<&super::HeroTemplate>,
    ) -> Vec<(Stat, f32)> {
        let mut mods: Vec<Modifier> = Vec::new();
        if let Some(path) = unit.level_path.and_then(|p| self.level_paths.try_get(p)) {
            for i in 0..=level {
                if let Some(effects) = path.level(i) {
                    // A level's attack plus only counts for a unit that has the attack.
                    mods.extend(
                        passive_modifiers(effects, Source::Level(i as u8))
                            .into_iter()
                            .filter(|m| {
                                !matches!(m.stat, Stat::Melee | Stat::Ranged)
                                    || unit.stats.get(&m.stat).map_or(0, |v| v.floor()) > 0
                            }),
                    );
                }
            }
        }
        for &id in &unit.abilities {
            if let Some(def) = self.abilities.try_get(id) {
                mods.extend(passive_modifiers(&def.effects, Source::Ability(id)));
            }
        }
        let magic_ranged = unit.abilities.iter().any(|&id| {
            self.abilities.try_get(id).is_some_and(|d| {
                d.attack
                    .as_ref()
                    .is_some_and(|a| a.delivery == Delivery::Ranged && a.kind == RangedKind::Magic)
            })
        });
        let hero = template.map(|t| crate::hero::HeroAbilities::from_ids(&t.abilities));
        if let Some(h) = &hero {
            // Not `ranged_kind_of`: a dangling ability number is a check's problem, not a panic.
            let kind = [RangedKind::Magic, RangedKind::Missile]
                .into_iter()
                .find(|&k| {
                    unit.abilities.iter().any(|&id| {
                        self.abilities.try_get(id).is_some_and(|d| {
                            d.attack
                                .as_ref()
                                .is_some_and(|a| a.delivery == Delivery::Ranged && a.kind == k)
                        })
                    })
                })
                .unwrap_or(RangedKind::None);
            mods.extend(h.modifiers(self, level, kind));
        }
        const STATS: [Stat; 11] = [
            Stat::Melee,
            Stat::Ranged,
            Stat::Defense,
            Stat::Resistance,
            Stat::MaxHp,
            Stat::Figures,
            Stat::ToHit,
            Stat::MeleeToHit,
            Stat::RangedToHit,
            Stat::Ammo,
            Stat::SpecialLevel,
        ];
        let mut stats: Vec<(Stat, f32)> = STATS
            .iter()
            .map(|&k| {
                let own = unit.stats.get(&k).map_or(0, |v| v.floor());
                (k, compute(k, own, &mods) as f32)
            })
            .collect();
        let own_moves = unit.stats.get(&Stat::Moves).copied().unwrap_or_default();
        stats.push((
            Stat::Moves,
            compute_half(Stat::Moves, own_moves, &mods).as_f32(),
        ));
        let get = |stats: &[(Stat, f32)], k: Stat| {
            stats.iter().find(|(s, _)| *s == k).map_or(0.0, |v| v.1)
        };
        let has = |n: u16| unit.abilities.contains(&Ability::new(n));
        let special = get(&stats, Stat::SpecialLevel) as i32;
        let level_of = |name: &str| {
            hero.map_or(0, |h| {
                let tier = match name {
                    "prayermaster" => h.prayermaster,
                    _ => h.leadership,
                };
                self.hero_value(name, tier, level)
            })
        };
        let own = SideBonus {
            holy: if has(27 /* holy_bonus */) { special } else { 0 },
            resist_all: (if has(55 /* resist_all */) { special } else { 0 })
                .max(level_of("prayermaster")),
            leadership: level_of("leadership"),
        };
        let gain = own.gain(
            Receiver {
                melee: get(&stats, Stat::Melee) > 0.0,
                ranged: get(&stats, Stat::Ranged) > 0.0,
                magic_ranged,
                led: unit.realm.is_none(),
            },
            self.battle.fields.leadership_ranged_percent,
            self.abilities
                .by_num(27 /* holy_bonus */)
                .map_or(0, |a| a.ranged_percent),
        );
        for (k, v) in &mut stats {
            *v += match k {
                Stat::Melee => gain.melee,
                Stat::Ranged => gain.ranged,
                Stat::Defense => gain.defense,
                Stat::Resistance => gain.resistance,
                _ => 0,
            } as f32;
        }
        stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::UnitDef;

    fn rules() -> Rules {
        crate::testdir::shipped().rules.clone()
    }

    /// A unit that fights on land.
    fn rated(r: &Rules) -> UnitDef {
        r.units
            .iter()
            .map(|(_, u)| u)
            .find(|u| u.movement != MovementType::Sailing)
            .expect("a unit on land")
            .clone()
    }

    #[test]
    fn every_unit_on_land_is_worth_its_estimate_at_every_level_and_the_last_past_them() {
        let r = rules();
        for (_, unit) in r
            .units
            .iter()
            .filter(|(_, u)| u.movement != MovementType::Sailing)
        {
            let factor = if unit.kind == UnitKind::Hero {
                r.estimate.hero_factor
            } else {
                1.0
            };
            let count = unit
                .level_path
                .and_then(|p| r.level_paths.try_get(p))
                .map_or(1, |p| p.level_count().max(1));
            for level in 0..count {
                let est = r.estimated_rating(unit, level).expect("an estimate");
                assert!(est.is_finite() && est > 0.0, "{} {est}", unit.id);
                assert_eq!(
                    r.combat_rating(unit, level),
                    Some(est * factor),
                    "{}",
                    unit.id
                );
            }
            assert_eq!(
                r.combat_rating(unit, count),
                r.combat_rating(unit, count - 1),
                "{}",
                unit.id
            );
        }
    }

    #[test]
    fn a_changed_unit_is_worth_what_its_new_stats_say() {
        let mut r = rules();
        let unit = rated(&r);
        let before = r.combat_rating(&unit, 0).expect("a rating");
        r.units
            .by_num_mut(unit.num)
            .expect("the unit")
            .stats
            .insert(Stat::Melee, crate::half_int::HalfInt::from_int(40));
        r.resolve_worth();
        let after = r.combat_rating(&unit, 0).expect("a rating");
        assert!(after > before, "{before} -> {after}");
    }

    #[test]
    fn the_carried_factor_adds_the_shares_and_never_goes_below_zero() {
        let e = UnitEstimate {
            item_share: 0.5,
            spell_share: 0.25,
            curse_share: 0.5,
            ..UnitEstimate::default()
        };
        assert_eq!(e.carried_factor(0, 0, 0), 1.0);
        assert_eq!(e.carried_factor(2, 1, 0), 2.25);
        assert_eq!(e.carried_factor(0, 0, 9), 0.0);
    }

    #[test]
    fn there_is_no_estimate_without_weights_nor_for_a_ship() {
        let mut r = rules();
        let unit = rated(&r);
        let ship = r
            .units
            .iter()
            .map(|(_, u)| u)
            .find(|u| u.movement == MovementType::Sailing)
            .expect("a ship")
            .clone();
        assert_eq!(r.estimated_rating(&ship, 0), None);
        r.estimate.weights.clear();
        assert_eq!(r.estimated_rating(&unit, 0), None);
    }

    #[test]
    fn the_bearer_of_holy_bonus_counts_its_own_share_in_defence() {
        let r = rules();
        let holy = Ability::new(27 /* holy_bonus */);
        let bearer = r
            .units
            .iter()
            .map(|(_, u)| u)
            .find(|u| u.abilities.contains(&holy) && u.stat(Stat::SpecialLevel) > 0.0)
            .expect("a unit with holy bonus");
        let mut plain = bearer.clone();
        plain.abilities.retain(|&a| a != holy);
        let defense = |u: &UnitDef| {
            r.estimate_inputs(u, 0)
                .0
                .iter()
                .find(|(t, _)| *t == Term::Base(Base::Defense))
                .map(|v| v.1)
        };
        let level = bearer.stat(Stat::SpecialLevel);
        assert_eq!(
            defense(bearer).zip(defense(&plain)).map(|(a, b)| a - b),
            Some(level)
        );
    }

    #[test]
    fn a_hero_counts_the_abilities_of_its_template_as_stats_that_grow_with_its_level() {
        let r = rules();
        let might = crate::hero::HeroAbilities::from_ids(&[Ability::new(84 /* might */)]);
        let t = r
            .hero_templates
            .iter()
            .find(|t| crate::hero::HeroAbilities::from_ids(&t.abilities).might == might.might)
            .expect("a hero with Might");
        let hero = r.units.get(t.unit).clone();
        let mut without = r.clone();
        without.hero_templates.clear();
        let melee = |rules: &Rules, level| {
            rules
                .estimate_inputs(&hero, level)
                .0
                .iter()
                .find(|(t, _)| *t == Term::Base(Base::LogMelee))
                .map_or(0.0, |v| v.1)
        };
        let top = r
            .level_paths
            .get(hero.level_path.expect("a hero has a level path"))
            .level_count()
            - 1;
        assert!(melee(&r, top) > melee(&without, top));
    }
}
