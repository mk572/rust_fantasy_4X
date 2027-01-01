//! An estimate of a unit's combat rating, fitted to the measured ladder.

use serde::{Deserialize, Serialize};

use super::damage_type::{DamageType, DefenceEffect, Delivery, RangedKind};
use super::side_bonus::{Receiver, SideBonus};
use super::stats::{compute, compute_half, passive_modifiers, Modifier, Source, Stat};
use super::{Ability, MovementType, Rules, UnitDef, UnitKind};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct UnitEstimate {
    pub hero_factor: f32,
    pub item_share: f32,
    pub spell_share: f32,
    pub curse_share: f32,
    pub shot_cap: u32,
    pub reference_resistance: i32,
    #[serde(default)]
    pub ignored: Vec<Ability>,
    #[serde(default)]
    pub figure_killers: Vec<Ability>,
    #[serde(default)]
    pub fixed: Vec<FixedWeight>,
    #[serde(default)]
    pub weights: Vec<Weight>,
}

impl UnitEstimate {
    pub fn carried_factor(&self, items: usize, spells: usize, curses: usize) -> f32 {
        (1.0 + self.item_share * items as f32 + self.spell_share * spells as f32
            - self.curse_share * curses as f32)
            .max(0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixedWeight {
    pub ability: Ability,
    pub factor: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weight {
    pub term: Term,
    pub weight: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Base {
    LogMelee,
    LogRanged,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Term {
    Bias,
    Base(Base),
    Product(Base, Base),
    Hero,
    PicksByLevel,
    LogCastingSkill,
    Ability(Ability),
    RangedKind(RangedKind),
    Thrown,
    AttackType(DamageType),
    ArmourPiercing,
    Bodily,
    PassesMagicImmunity,
    Immune(DamageType),
    SeesThrough(DamageType),
    DefenceBonus,
    DefenceFloorGain,
    ResistanceBonus,
    FigureKiller,
}

impl UnitEstimate {
    pub fn weight(&self, term: Term) -> f32 {
        self.weights
            .iter()
            .find(|w| w.term == term)
            .map_or(0.0, |w| w.weight)
    }
}

impl Rules {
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

    pub fn estimated_rating(&self, unit: &UnitDef, level: usize) -> Option<f32> {
        if self.estimate.weights.is_empty() || unit.movement == MovementType::Sailing {
            return None;
        }
        let (inputs, fixed) = self.estimate_inputs(unit, level);
        let sum: f32 = inputs.iter().map(|&(t, v)| self.term_weight(t) * v).sum();
        Some((sum + fixed).exp())
    }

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
            * die.hit_odds((s(Stat::ToHit) + s(Stat::MeleeToHit)) as i32)
            * life;
        let shot = if s(Stat::Ranged) > 0.0 {
            s(Stat::Ranged)
                * die.hit_odds((s(Stat::ToHit) + s(Stat::RangedToHit) + s(Stat::ShotToHit)) as i32)
                * s(Stat::Ammo).clamp(0.0, e.shot_cap as f32)
                * life
        } else {
            0.0
        };
        let thrown = [Stat::Thrown, Stat::ThrownSecond, Stat::Gaze]
            .into_iter()
            .map(|k| s(k).max(0.0))
            .sum::<f32>()
            * die.hit_odds((s(Stat::ToHit) + s(Stat::RangedToHit)) as i32)
            * life;
        let ranged = shot + thrown;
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
            let parts =
                def.attack.is_some() || def.thrown_attack.is_some() || !def.defence.is_empty();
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
            if let Some(at) = &def.thrown_attack {
                add(&mut out, Term::Thrown, 1.0);
                for &t in &at.types {
                    add(&mut out, Term::AttackType(t), 1.0);
                }
                if at.armor_piercing {
                    add(&mut out, Term::ArmourPiercing, 1.0);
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
                    mods.extend(
                        passive_modifiers(effects, Source::Level(i as u8))
                            .into_iter()
                            .filter(|m| {
                                !matches!(m.stat, Stat::Melee | Stat::Ranged)
                                    || unit.has_attack(m.stat)
                            }),
                    );
                }
            }
        }
        for &id in &unit.abilities {
            mods.extend(super::weapon::ability_modifiers(id, &unit.abilities, self));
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
        const STATS: [Stat; 15] = [
            Stat::Melee,
            Stat::Ranged,
            Stat::Thrown,
            Stat::ThrownSecond,
            Stat::Gaze,
            Stat::Defense,
            Stat::Resistance,
            Stat::MaxHp,
            Stat::Figures,
            Stat::ToHit,
            Stat::MeleeToHit,
            Stat::RangedToHit,
            Stat::ShotToHit,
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
        let side_resistance = unit
            .abilities
            .iter()
            .filter_map(|&a| self.abilities.try_get(a))
            .map(|d| d.side_resistance)
            .max()
            .unwrap_or(0);
        // It counts half: a unit does not always defend, nor always outside a city.
        let afield = (unit.abilities.iter())
            .filter_map(|&a| self.abilities.try_get(a))
            .map(|d| d.side_defense_afield)
            .max()
            .unwrap_or(0) as f32
            / 2.0;
        let own = SideBonus {
            holy: if has(27 /* holy_bonus */) { special } else { 0 },
            resist_all: (if has(55 /* resist_all */) { special } else { 0 })
                .max(side_resistance)
                .max(level_of("prayermaster")),
            leadership: level_of("leadership"),
        };
        let gain = own.gain(
            Receiver {
                melee: get(&stats, Stat::Melee) > 0.0,
                ranged: get(&stats, Stat::Ranged) > 0.0
                    || get(&stats, Stat::Thrown) > 0.0
                    || get(&stats, Stat::ThrownSecond) > 0.0
                    || get(&stats, Stat::Gaze) > 0.0,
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
                Stat::Thrown | Stat::ThrownSecond | Stat::Gaze => gain.ranged,
                Stat::Defense => gain.defense,
                Stat::Resistance => gain.resistance,
                _ => 0,
            } as f32;
            if *k == Stat::Defense {
                *v += afield;
            }
        }
        stats
    }
}
