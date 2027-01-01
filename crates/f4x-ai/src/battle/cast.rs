//! The scripted battle wizard (`docs/ai-design.md` 9).

use super::lever::levers;
use super::order::{self as ai, worth};
use crate::setting::battle::BattleAiRules;
use f4x_battle::battle::{Battle, BattleCommand, RangedKind};
use f4x_battle::battlemagic::caster::{range_percent, BattleCaster, SpellAim};
use f4x_battle::battlemagic::field::Field;
use f4x_battle::map::{self, Pos};
use f4x_battle::{BattleUnit, Side};
use f4x_core::battle::spell::{slay_allows, BattleEffect, SpellType};
use f4x_core::rules::damage_type::DamageType;
use f4x_core::rules::effects::{Effect, EffectRule, TargetSel};
use f4x_core::rules::unit_flag::UnitFlag;
use f4x_core::rules::{ModOp, SpellDef, SpellId, SpellTarget, UnitId};
use f4x_core::spell::unit_effect::UnitEffect;
use f4x_def::half_int::HalfInt;
use f4x_def::id::PlayerId;
use f4x_def::rules::immunity::Immunities;
use f4x_def::rules::realm::Realm;

pub fn next_command(battle: &Battle) -> Option<BattleCommand> {
    let _held = battle.hold();
    Some(
        ai::surface_order(battle)
            .or_else(|| cast_choice(battle))
            .or_else(|| unit_cast_choice(battle))
            .or_else(|| ai::merge_order(battle))
            .or_else(|| ai::retreat(battle))
            .or_else(|| steer_choice(battle))
            .unwrap_or_else(|| ai::next_command(battle)),
    )
}

pub fn unit_cast_choice(battle: &Battle) -> Option<BattleCommand> {
    let side = battle.active;
    let enemies: Vec<&BattleUnit> = battle
        .active_units(side.other())
        .filter(|e| battle.seen_by(side, e.id))
        .collect();
    let friends: Vec<&BattleUnit> = battle.active_units(side).collect();
    let choice = levers(&battle.content).choice;
    let floor = enemies.iter().map(|e| worth(battle, e)).fold(0.0, f32::max) * choice.worth_floor;
    if let Some(unit) = friends
        .iter()
        .map(|u| u.id)
        .find(|&u| battle.demon_squares(u).is_ok())
    {
        return Some(BattleCommand::SummonDemon { unit });
    }
    let scene = Scene {
        battle,
        side,
        friends: &friends,
        enemies: &enemies,
    };
    let dearest = enemies.iter().map(|e| worth(battle, e)).fold(0.0, f32::max);
    let mut best: Option<(Tier, f32, BattleCommand)> = None;
    // Units of a side often know the same spells, and what a cast is worth does not hang on who casts it.
    let mut known: Vec<((SpellId, u32), Vec<Judged>)> = Vec::new();
    for (unit, cast) in battle.legal_unit_casts() {
        let free = battle
            .unit_spells(unit)
            .iter()
            .any(|s| s.spell == cast.spell && s.cost == 0);
        let mana = if free { 0 } else { cast.least_mana };
        let def = battle.content.rules.spells.get(cast.spell);
        let judge_all = || -> Vec<Judged> {
            let aims = cast.aims.iter();
            aims.map(|&aim| scene.judge(cast.spell, def, aim, cast.least_mana, cast.least_mana))
                .collect()
        };
        let key = (cast.spell, cast.least_mana);
        let place = if BattleEffect::of(def) == Some(BattleEffect::InstallTrap) {
            let trap = scene.trap_judged(unit, cast.least_mana);
            known.push((key, vec![trap; cast.aims.len()]));
            known.len() - 1
        } else if let Some(at) = known.iter().position(|(k, _)| *k == key) {
            at
        } else {
            known.push((key, judge_all()));
            known.len() - 1
        };
        for (&aim, &judged) in cast.aims.iter().zip(&known[place].1) {
            if judged.value < scene.floor_for(&judged, floor) {
                continue;
            }
            let tier = judged.tier(choice.wound_enough * dearest);
            let score = judged.value / (mana as f32 + choice.mana_softening);
            if best
                .as_ref()
                .is_none_or(|(t, s, _)| (tier, score) > (*t, *s))
            {
                best = Some((
                    tier,
                    score,
                    BattleCommand::UnitCast {
                        unit,
                        spell: cast.spell,
                        aim,
                        mana: cast.least_mana,
                    },
                ));
            }
        }
    }
    best.map(|(_, _, c)| c)
}

pub fn cast_choice(battle: &Battle) -> Option<BattleCommand> {
    let side = battle.active;
    let reserve = battle.mana_of(side).map_or(0, |m| m.floor());
    let upkeep = battle.upkeep_of(side).map_or(0, |m| m.ceil());
    let enemies: Vec<&BattleUnit> = battle
        .active_units(side.other())
        .filter(|e| battle.seen_by(side, e.id))
        .collect();
    let friends: Vec<&BattleUnit> = battle.active_units(side).collect();
    let scene = Scene {
        battle,
        side,
        friends: &friends,
        enemies: &enemies,
    };
    let dearest = enemies.iter().map(|e| worth(battle, e)).fold(0.0, f32::max);
    let choice = levers(&battle.content).choice;
    let mut best: Option<(Tier, f32, BattleCommand)> = None;
    for cast in battle.legal_casts() {
        let def = battle.content.rules.spells.get(cast.spell);
        for &aim in &cast.aims {
            let spare = u32::try_from(reserve - upkeep).unwrap_or(0);
            let most = cast.most_mana.min(spare).max(cast.least_mana);
            let judged = scene.judge(cast.spell, def, aim, cast.least_mana, most);
            let mana = judged.mana;
            if (reserve - mana as i32) < upkeep || judged.value <= 0.0 {
                continue;
            }
            let tier = judged.tier(choice.wound_enough * dearest);
            let score = judged.value / (mana as f32 + choice.mana_softening);
            if best
                .as_ref()
                .is_none_or(|(t, s, _)| (tier, score) > (*t, *s))
            {
                best = Some((
                    tier,
                    score,
                    BattleCommand::Cast {
                        spell: cast.spell,
                        aim,
                        mana,
                    },
                ));
            }
        }
    }
    best.map(|(_, _, c)| c)
}

/// A fight of these units on open ground, with a wizard of ample mana on each side, to judge spells in.
pub(crate) fn sample(
    content: &std::sync::Arc<f4x_def::content::Content>,
    ours: &[UnitId],
    theirs: &[UnitId],
) -> Battle {
    let rules = &content.rules;
    let mut units = Vec::new();
    for (side, x, kinds) in [(Side::Attacker, 9, ours), (Side::Defender, 12, theirs)] {
        for (i, &kind) in kinds.iter().enumerate() {
            let mut unit = BattleUnit::from_def(rules, kind, side);
            unit.bind(content);
            unit.cell = (x, 7 + i as i32);
            units.push(unit);
        }
    }
    let map = map::BattleMap::open(rules.battle.movement);
    let mut battle = Battle::new(content.clone(), PlayerId(0), PlayerId(1), map, units, 0);
    let range = range_percent(&rules.config.casting_range, None, |d| d);
    for side in [Side::Attacker, Side::Defender] {
        let ample = HalfInt::from_int(i32::from(i16::MAX));
        battle.set_caster(side, BattleCaster::with_mana(ample.floor(), ample, range));
    }
    battle
}

/// What the best cast of the spell is worth to the attacker of the battle, in unit worth.
pub(crate) fn best_cast(battle: &Battle, spell: SpellId) -> f32 {
    let friends: Vec<&BattleUnit> = battle.active_units(Side::Attacker).collect();
    let enemies: Vec<&BattleUnit> = battle.active_units(Side::Defender).collect();
    let scene = Scene {
        battle,
        side: Side::Attacker,
        friends: &friends,
        enemies: &enemies,
    };
    let def = battle.content.rules.spells.get(spell);
    let aims = battle
        .units
        .iter()
        .flat_map(|u| [SpellAim::Unit(u.id), SpellAim::Tile(u.cell)])
        .chain([SpellAim::None]);
    aims.map(|aim| scene.judge(spell, def, aim, def.cost, def.cost).value)
        .fold(0.0, f32::max)
}

struct Scene<'a> {
    battle: &'a Battle,
    side: Side,
    friends: &'a [&'a BattleUnit],
    enemies: &'a [&'a BattleUnit],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    Scratch,
    Support,
    Wound,
    Kill,
    Arm,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Judged {
    value: f32,
    harm: f32,
    kills: bool,
    mana: u32,
    arms: bool,
}

impl Judged {
    fn tier(&self, wound_from: f32) -> Tier {
        if self.arms {
            Tier::Arm
        } else if self.kills {
            Tier::Kill
        } else if self.harm >= wound_from {
            Tier::Wound
        } else if self.value > self.harm {
            Tier::Support
        } else {
            Tier::Scratch
        }
    }
}

impl Scene<'_> {
    fn levers(&self) -> BattleAiRules {
        levers(&self.battle.content)
    }

    fn floor_for(&self, judged: &Judged, blow_floor: f32) -> f32 {
        let choice = self.levers().choice;
        if judged.harm >= choice.blow_share * judged.value {
            blow_floor
        } else {
            choice.worth_floor
                * self
                    .friends
                    .iter()
                    .map(|u| worth(self.battle, u))
                    .fold(0.0, f32::max)
        }
    }

    fn blocked(&self) -> Vec<&BattleUnit> {
        let rules = &self.battle.content.rules;
        let immune = self.enemies.iter().any(|u| {
            Immunities::of(&u.abilities, &u.enchantments, rules)
                .has(f4x_core::rules::damage_type::DamageType::MundaneWeapon)
        });
        if !immune {
            return Vec::new();
        }
        self.friends
            .iter()
            .copied()
            .filter(|u| !u.flag(UnitFlag::MagicalWeapon) && self.battle.now_of(u).melee() > 0)
            .collect()
    }

    fn sum(&self, units: &[&BattleUnit], keep: impl Fn(&BattleUnit) -> bool) -> f32 {
        units
            .iter()
            .filter(|u| keep(u))
            .map(|u| worth(self.battle, u))
            .sum()
    }

    fn field_value(&self, field: Field) -> (f32, f32) {
        let (own, foe) = (self.friends, self.enemies);
        let all = |_: &BattleUnit| true;
        let spared = |u: &BattleUnit| self.battle.field_spares(u, field);
        let realm = |r: Realm| move |u: &BattleUnit| u.realm == Some(r);
        let levers = self.levers();
        let f = levers.field_spells;
        let (gain, harm) = match field {
            Field::Prayer => (f.prayer_share * self.sum(own, all), 0.0),
            Field::HighPrayer => (f.high_prayer_share * self.sum(own, all), 0.0),
            Field::BlackPrayer => (0.0, f.black_prayer_share * self.sum(foe, all)),
            Field::MetalFires => (
                f.metal_fires_share * self.sum(own, |u| !u.is_fantastic())
                    + levers.unit_spells.arm_share * self.sum(&self.blocked(), |_| true),
                0.0,
            ),
            Field::BlazingMarch => (
                f.blazing_march_share * self.sum(own, all)
                    + levers.unit_spells.arm_share * self.sum(&self.blocked(), |_| true),
                0.0,
            ),
            Field::MassInvisibility => (f.mass_invisibility_share * self.sum(own, all), 0.0),
            Field::Blur => {
                let shooters = self.sum(foe, |u| u.ranged_kind != RangedKind::None);
                let total = self.sum(foe, all).max(1.0);
                (f.blur_share * self.sum(own, all) * shooters / total, 0.0)
            }
            Field::Terror => (0.0, f.terror_share * self.sum(foe, |u| !spared(u))),
            Field::Entangle => (0.0, f.entangle_share * self.sum(foe, all)),
            Field::Wrack | Field::GateOfHades | Field::DeathReckoning => {
                (0.0, f.wrack_share * self.sum(foe, |u| !spared(u)))
            }
            Field::CallLightning => (0.0, f.lightning_share * self.sum(foe, all)),
            Field::Rally => (f.prayer_share * self.sum(own, all), 0.0),
            Field::Breakthrough => (f.blazing_march_share * self.sum(own, all), 0.0),
            Field::BeatOfSwiftness => (f.prayer_share * self.sum(own, all), 0.0),
            Field::TemporalTwist => (0.0, f.entangle_share * self.sum(foe, all)),
            Field::Hurricane => {
                // Both sides lose: worth it when the other side shoots and flies more.
                let hit =
                    |u: &BattleUnit| u.ranged_kind != RangedKind::None || u.flag(UnitFlag::Flies);
                let foes = f.blur_share * self.sum(foe, hit);
                (foes - f.blur_share * self.sum(own, hit), foes)
            }
            // No wizard casts it: it comes with a sick city.
            Field::Plague | Field::Gloom => (0.0, 0.0),
            // Worth what it may wipe away of theirs.
            Field::TabulaRasa => (0.0, f.entangle_share * self.sum(foe, all)),
            Field::Snowstorm => {
                // Both sides shoot worse and come down; the others lose a turn as well.
                let hit =
                    |u: &BattleUnit| u.ranged_kind != RangedKind::None || u.flag(UnitFlag::Flies);
                let foes =
                    f.blur_share * self.sum(foe, hit) + f.entangle_share * self.sum(foe, all);
                (foes - f.blur_share * self.sum(own, hit), foes)
            }
            Field::FreezingRain => (0.0, f.lightning_share * self.sum(foe, |u| !spared(u))),
            Field::LightningStorm => {
                // The same storm as Call Lightning, worth as much less as its bolts are weaker.
                let rules = &self.battle.content.rules.battle;
                let weaker = rules.fields.lightning_storm_strength as f32
                    / rules.call_lightning_strength.max(1) as f32;
                (0.0, weaker * f.lightning_share * self.sum(foe, all))
            }
            Field::SupremeLight => (
                f.high_prayer_share
                    * self.sum(own, |u| {
                        u.realm == Some(Realm::Life) || u.ranged_kind == RangedKind::Magic
                    }),
                0.0,
            ),
            Field::ManaLeak => {
                let has_mana = self.battle.caster(self.side.other()).is_some();
                let dearest = foe
                    .iter()
                    .map(|u| worth(self.battle, u))
                    .fold(0.0, f32::max);
                (
                    0.0,
                    if has_mana {
                        f.mana_leak_share * dearest
                    } else {
                        0.0
                    },
                )
            }
            Field::TrueLight | Field::Darkness => {
                let (good, bad) = if field == Field::TrueLight {
                    (Realm::Life, Realm::Death)
                } else {
                    (Realm::Death, Realm::Life)
                };
                let up = self.sum(own, realm(good)) + self.sum(foe, realm(bad));
                let down = self.sum(own, realm(bad)) + self.sum(foe, realm(good));
                let hurt = f.light_share * self.sum(foe, realm(bad));
                (f.light_share * (up - down), hurt)
            }
            Field::WarpReality => {
                let hit = |u: &BattleUnit| u.realm != Some(Realm::Chaos);
                let foes = f.warp_reality_share * self.sum(foe, hit);
                (foes - f.warp_reality_share * self.sum(own, hit), foes)
            }
        };
        let value = gain + harm;
        (value.max(0.0), harm.min(value.max(0.0)))
    }

    fn ground_value(&self, effect: BattleEffect, cell: Pos) -> f32 {
        let battle = self.battle;
        let walks = BattleUnit::on_the_ground;
        let near = |u: &&BattleUnit, reach: u32| map::distance(u.cell, cell) <= reach;
        let ours = |reach: u32| self.sum(self.friends, |u| walks(u) && near(&u, reach));
        let theirs = |reach: u32| self.sum(self.enemies, |u| walks(u) && near(&u, reach));
        let own_worth: f32 = self.friends.iter().map(|u| worth(self.battle, u)).sum();
        let g = self.levers().ground_spells;
        let breach = if self.side == Side::Attacker && battle.map.has_wall(cell) {
            let gap = if self.enemies.iter().any(|u| near(u, g.breach_reach)) {
                1.0
            } else {
                g.breach_far_part
            };
            g.wall_break_share * own_worth * gap
        } else {
            0.0
        };
        match effect {
            BattleEffect::EarthToMud => {
                (g.mud_share * (theirs(g.mud_reach) - ours(g.mud_reach))).max(0.0)
            }
            BattleEffect::CracksCall => {
                let over = |units: &[&BattleUnit]| {
                    self.sum(units, |u| u.cell == cell && u.can_fall_in_fissure())
                };
                let rules = &battle.content.rules.battle;
                let odds = rules.changes.burial.map_or(rules.fissure_odds(), |b| {
                    let defense = self
                        .enemies
                        .iter()
                        .find(|u| u.cell == cell)
                        .map_or(0, |u| u.own_defense.max(0) as u32);
                    ((defense * b.percent_per_defense) as f32 / 100.0).min(1.0)
                });
                (odds * (over(self.enemies) - over(self.friends)) + breach).max(0.0)
            }
            BattleEffect::SappingWall => {
                let struck = self.sum(self.enemies, |u| u.cell == cell);
                g.sap_share * struck + breach
            }
            _ => breach,
        }
    }

    /// The blow of an Ice Comet, and the turns lost by the units it freezes round its target.
    fn comet_value(&self, target: &BattleUnit) -> f32 {
        let rules = &self.battle.content.rules;
        let blow = rules.battle.fields.comet_strength as f32 * rules.battle.combat_die.hit_odds(0);
        let left = target.hit_points().max(1) as f32;
        let share = self.levers().unit_spells.lasting_share;
        let frozen = |units: &[&BattleUnit]| {
            self.sum(units, |u| {
                map::distance(target.cell, u.cell) <= 1
                    && !u.is_immune_to(&[DamageType::Cold], rules)
                    && !u.flag(UnitFlag::NonCorporeal)
                    && !u.flag(UnitFlag::Immolates)
            })
        };
        let struck = if target.is_immune_to(&[DamageType::Cold], rules) {
            0.0
        } else {
            blow.min(left) / left * worth(self.battle, target)
        };
        struck + share * (frozen(self.enemies) - frozen(self.friends))
    }

    fn trap_judged(&self, unit: usize, mana: u32) -> Judged {
        let g = self.levers().ground_spells;
        let value = self.unit(unit).map_or(0.0, |u| {
            g.trap_share
                * self.sum(self.enemies, |e| {
                    e.on_the_ground() && map::distance(e.cell, u.cell) <= g.trap_reach
                })
        });
        Judged {
            value,
            harm: value,
            kills: false,
            mana,
            arms: false,
        }
    }

    fn counter_value(&self) -> f32 {
        if self.battle.caster(self.side.other()).is_some() {
            self.levers().unit_spells.counter_share
                * self
                    .friends
                    .iter()
                    .map(|u| worth(self.battle, u))
                    .fold(0.0, f32::max)
        } else {
            0.0
        }
    }

    fn unit(&self, id: usize) -> Option<&BattleUnit> {
        self.friends
            .iter()
            .chain(self.enemies.iter())
            .find(|u| u.id == id)
            .copied()
    }

    fn damage_value(
        &self,
        spell: SpellId,
        target: &BattleUnit,
        least: u32,
        most: u32,
    ) -> Option<(f32, bool, u32)> {
        let odds = self.battle.preview_spell_damage(spell, target.id, 0)?;
        let left = target.hit_points().max(1) as f32;
        let hurt = |mean: f32| (mean.min(left) / left) * worth(self.battle, target);
        let choice = self.levers().choice;
        let killed = || choice.kill_bonus * worth(self.battle, target);
        if odds.kill_chance >= choice.kill_odds {
            return Some((killed(), true, least));
        }
        // More mana never makes a kill less likely, so the least that is enough is found by halving.
        let kills = |extra: u32| {
            let odds = self.battle.preview_spell_damage(spell, target.id, extra);
            odds.is_some_and(|odds| odds.kill_chance >= choice.kill_odds)
        };
        let (mut short, mut enough) = (0, most.saturating_sub(least));
        if enough > 0 && kills(enough) {
            while enough - short > 1 {
                let between = short + (enough - short) / 2;
                if kills(between) {
                    enough = between;
                } else {
                    short = between;
                }
            }
            return Some((killed(), true, least + enough));
        }
        Some((hurt(odds.mean), false, least))
    }

    fn judge(
        &self,
        spell: SpellId,
        def: &SpellDef,
        aim: SpellAim,
        least: u32,
        most: u32,
    ) -> Judged {
        let aimed = match aim {
            SpellAim::Unit(id) | SpellAim::UnitTo(id, _) => self.unit(id),
            _ => None,
        };
        let own = BattleEffect::of(def);
        let spells = self.levers().unit_spells;
        let landing = match aimed {
            Some(u)
                if def.save.is_some()
                    && u.side != self.side
                    && !def
                        .effects
                        .iter()
                        .any(|r| matches!(r.effect, Effect::Damage { .. })) =>
            {
                self.battle.save_failure_chance(def, u.id)
            }
            _ => 1.0,
        };
        let mut out = Judged {
            value: 0.0,
            harm: 0.0,
            kills: false,
            mana: least,
            arms: false,
        };
        if def.effects.is_empty() && !def.defence.is_empty() {
            out.value +=
                aimed.map_or(0.0, |u| spells.lasting_share * worth(self.battle, u)) * landing;
        }
        // A spell of several others is worth what they are.
        for &part in &def.casts {
            let part_def = self.battle.content.rules.spells.get(part);
            let laid_on = match part_def.battle_target() {
                SpellTarget::OwnUnit => Some(self.friends.iter().map(|u| u.id).collect()),
                SpellTarget::EnemyUnit => self.battle.laid_on(self.side, def, part),
                _ => None,
            };
            let judged = match (aim, laid_on) {
                (SpellAim::None, Some(on)) => on
                    .into_iter()
                    .map(|u| self.judge(part, part_def, SpellAim::Unit(u), least, least))
                    .fold((0.0, 0.0), |sum, j| (sum.0 + j.value, sum.1 + j.harm)),
                _ => {
                    let j = self.judge(part, part_def, aim, least, least);
                    (j.value, j.harm)
                }
            };
            out.value += judged.0;
            out.harm += judged.1;
        }
        for rule in &def.effects {
            let (value, harm) = match &rule.effect {
                Effect::Damage { .. } => {
                    let targets: Vec<&BattleUnit> = match rule.target {
                        TargetSel::AllEnemyUnits => self.enemies.to_vec(),
                        _ => aimed.into_iter().filter(|u| u.side != self.side).collect(),
                    };
                    let mut sum = 0.0;
                    for t in targets {
                        if let Some((v, kills, mana)) = self.damage_value(spell, t, least, most) {
                            sum += v;
                            if kills {
                                out.kills = true;
                                out.mana = out.mana.max(mana);
                            }
                        }
                    }
                    (sum, sum)
                }
                Effect::Custom { .. }
                    if matches!(
                        own,
                        Some(BattleEffect::CallChaos | BattleEffect::Apocalypse)
                    ) =>
                {
                    let v = self
                        .enemies
                        .iter()
                        .map(|u| {
                            (spells.chaos_damage.min(u.hit_points().max(1) as f32)
                                / u.hit_points().max(1) as f32)
                                * worth(self.battle, u)
                        })
                        .sum();
                    (v, v)
                }
                Effect::Custom { .. } if own == Some(BattleEffect::WaveOfDespair) => {
                    let die = self.battle.content.rules.battle.combat_die;
                    let chance = die.hit_odds(0);
                    let v = self
                        .enemies
                        .iter()
                        .map(|u| {
                            let life = u.hit_points().max(1) as f32;
                            let hits = self.battle.despair_dice(self.side, u.id) as f32 * chance;
                            hits.min(life) / life * worth(self.battle, u)
                        })
                        .sum();
                    (v, v)
                }
                Effect::Custom { .. } if own == Some(BattleEffect::Bud) => {
                    match (aim, SpellType::of(spell, def)) {
                        (SpellAim::Tile(cell), Some(SpellType::Bud(kind))) => {
                            let rules = &self.battle.content.rules;
                            let near = self
                                .enemies
                                .iter()
                                .map(|e| map::distance(e.cell, cell))
                                .min()
                                .unwrap_or(0);
                            let v = spells.summon_share
                                * rules.unit_worth(rules.units.get(kind), 0)
                                / (1 + near) as f32;
                            (v, 0.0)
                        }
                        _ => (0.0, 0.0),
                    }
                }
                Effect::Custom { .. } if own == Some(BattleEffect::Vortex) => match aim {
                    SpellAim::Tile(cell) => {
                        let v = vortex_reach_value(self.battle, cell, self.friends, self.enemies);
                        (v, v.max(0.0))
                    }
                    _ => (0.0, 0.0),
                },
                Effect::Custom { .. } if own == Some(BattleEffect::WarpWood) => {
                    let v = aimed
                        .filter(|u| {
                            u.side != self.side
                                && u.ranged_kind == RangedKind::Missile
                                && u.ammo > 0
                        })
                        .map_or(0.0, |u| spells.warp_wood_share * worth(self.battle, u));
                    (v, v)
                }
                Effect::Custom { .. } if own == Some(BattleEffect::Rust) => {
                    let modifier = self.battle.content.rules.battle.fields.rust.first_modifier;
                    let v = aimed
                        .filter(|u| {
                            u.side != self.side
                                && !u.is_immune_to(
                                    &[DamageType::ChaosRealm],
                                    &self.battle.content.rules,
                                )
                        })
                        .map_or(0.0, |u| {
                            let chance =
                                self.battle.failure_chance(u.id, Some(def.realm), modifier);
                            spells.lasting_share * worth(self.battle, u) * chance
                        });
                    (v, v)
                }
                Effect::Custom { .. } if own == Some(BattleEffect::IceComet) => {
                    let v = aimed
                        .filter(|u| u.side != self.side)
                        .map_or(0.0, |u| self.comet_value(u));
                    (v, v.max(0.0))
                }
                Effect::Custom { .. } if own == Some(BattleEffect::WhisperingEcho) => {
                    let fields = &self.battle.content.rules.battle.fields;
                    let fails = |u: &BattleUnit, by| self.battle.failure_chance(u.id, None, by);
                    let v = self
                        .enemies
                        .iter()
                        .map(|u| {
                            let turned = fails(u, fields.echo_modifier);
                            let confused =
                                (1.0 - turned) * fails(u, fields.echo_confusion_modifier);
                            (spells.steal_share * turned + spells.hold_share * confused)
                                * worth(self.battle, u)
                        })
                        .sum();
                    (v, v)
                }
                Effect::Custom { .. } if own == Some(BattleEffect::ConjuringPact) => {
                    let v = aimed.filter(|u| u.side != self.side).map_or(0.0, |u| {
                        let share = if u.is_fantastic() {
                            spells.steal_share
                        } else {
                            spells.lasting_share
                        };
                        let chance = self.battle.failure_chance(u.id, Some(def.realm), 0);
                        share * chance * worth(self.battle, u)
                    });
                    (v, v)
                }
                Effect::Custom { .. } if own == Some(BattleEffect::AetherSurge) => {
                    let casters = |u: &BattleUnit| u.mana > 0;
                    (spells.lasting_share * self.sum(self.friends, casters), 0.0)
                }
                Effect::Custom { name, .. } if name == "battlefield" => {
                    if matches!(
                        Field::of(def),
                        Some(Field::MetalFires | Field::BlazingMarch)
                    ) && !self.blocked().is_empty()
                    {
                        out.arms = true;
                    }
                    Field::of(def).map_or((0.0, 0.0), |f| self.field_value(f))
                }
                Effect::GrantAbility(a)
                    if self
                        .battle
                        .content
                        .rules
                        .abilities
                        .get(*a)
                        .flags
                        .contains(&UnitFlag::MagicalWeapon)
                        && aimed.is_some_and(|u| {
                            u.side == self.side && self.blocked().iter().any(|b| b.id == u.id)
                        }) =>
                {
                    out.arms = true;
                    (
                        spells.arm_share * aimed.map_or(0.0, |u| worth(self.battle, u)),
                        0.0,
                    )
                }
                Effect::Custom { name, .. } if name == "wall" => {
                    let v = spells.wall_share
                        * self
                            .friends
                            .iter()
                            .map(|u| worth(self.battle, u))
                            .sum::<f32>();
                    (v, 0.0)
                }
                Effect::Custom { name, args } if name == "counter_effect" => {
                    match args.first().map(String::as_str) {
                        Some("dispel") => {
                            let off = |u: &BattleUnit| {
                                let most = spells.dispel_most_spells as usize;
                                spells.dispel_share
                                    * worth(self.battle, u)
                                    * u.enchantments.len().min(most) as f32
                            };
                            let v = if def.battle_target() == def.target {
                                aimed.filter(|u| u.side != self.side).map_or(0.0, off)
                            } else {
                                self.enemies.iter().map(|u| off(u)).sum()
                            };
                            (v, v)
                        }
                        Some("counter_magic") => (self.counter_value(), 0.0),
                        _ => (0.0, 0.0),
                    }
                }
                Effect::Custom { name, .. }
                    if name == "recall" || own == Some(BattleEffect::TacticalRecall) =>
                {
                    let v = aimed.filter(|u| u.side == self.side).map_or(0.0, |u| {
                        let left = u.health();
                        if left < spells.recall_health {
                            spells.recall_share * (1.0 - left) * worth(self.battle, u)
                        } else {
                            0.0
                        }
                    });
                    (v, 0.0)
                }
                Effect::Custom { .. } if own == Some(BattleEffect::Rocks) => {
                    let g = self.levers().ground_spells;
                    let v = aimed.filter(|u| u.side == self.side).map_or(0.0, |u| {
                        let near = |reach: u32| {
                            self.sum(self.enemies, |e| {
                                e.on_the_ground() && map::distance(e.cell, u.cell) <= reach
                            })
                        };
                        let shoots = u.own_ranged > 0 && u.ammo > 0;
                        if shoots && near(1) == 0.0 {
                            g.rock_share * near(g.rock_reach)
                        } else {
                            0.0
                        }
                    });
                    (v, 0.0)
                }
                Effect::Custom { .. } if own == Some(BattleEffect::Teleport) => {
                    // For a fighter that no enemy is next to.
                    let v = aimed.filter(|u| u.side == self.side).map_or(0.0, |u| {
                        let engaged = self
                            .enemies
                            .iter()
                            .any(|e| map::distance(e.cell, u.cell) <= 1);
                        let fights = u.own_melee > 0 && u.ranged_kind == RangedKind::None;
                        if fights
                            && !engaged
                            && !u.moves_instantly()
                            && u.moves_left > f4x_def::half_int::HalfInt::ZERO
                        {
                            spells.lasting_share * worth(self.battle, u)
                        } else {
                            0.0
                        }
                    });
                    (v, 0.0)
                }
                Effect::Custom { .. }
                    if matches!(own, Some(BattleEffect::Shrapnel | BattleEffect::Puddle)) =>
                {
                    let Some(center) = aimed.map(|u| u.cell) else {
                        continue;
                    };
                    let share = |u: &BattleUnit| match own {
                        // On average half the hit points of one figure.
                        Some(BattleEffect::Shrapnel) => 0.5 / u.figures.max(1) as f32,
                        _ if u.on_the_ground() => self.levers().ground_spells.mud_share,
                        _ => 0.0,
                    };
                    let near = |units: &[&BattleUnit]| -> f32 {
                        units
                            .iter()
                            .filter(|u| map::distance(u.cell, center) <= 1)
                            .map(|u| share(u) * worth(self.battle, u))
                            .sum()
                    };
                    let foes = near(self.enemies);
                    (foes - near(self.friends), foes)
                }
                Effect::Custom { .. } if own == Some(BattleEffect::LifeDrain) => {
                    let v = aimed
                        .filter(|u| u.side != self.side)
                        .map_or(0.0, |u| spells.drain_share * worth(self.battle, u));
                    (v, v)
                }
                Effect::Custom { .. }
                    if matches!(
                        own,
                        Some(
                            BattleEffect::EarthToMud
                                | BattleEffect::CracksCall
                                | BattleEffect::Disrupt
                                | BattleEffect::SappingWall
                        )
                    ) =>
                {
                    let v = match (aim, own) {
                        (SpellAim::Tile(cell), Some(effect)) => self.ground_value(effect, cell),
                        _ => 0.0,
                    };
                    (v, v)
                }
                Effect::Custom { .. }
                    if matches!(own, Some(BattleEffect::Raise | BattleEffect::Animate)) =>
                {
                    let share = if own == Some(BattleEffect::Raise) {
                        spells.raise_share
                    } else {
                        spells.animate_share
                    };
                    let v = match aim {
                        SpellAim::Unit(id) => self
                            .battle
                            .unit(id)
                            .map_or(0.0, |u| share * worth(self.battle, u)),
                        _ => 0.0,
                    };
                    (v, 0.0)
                }
                Effect::Custom { name, args } if name == "unit_effect" || name == "heroism" => {
                    let share = if args
                        .iter()
                        .any(|a| a == "possession" || a == "creature_binding")
                    {
                        spells.steal_share
                    } else if args.iter().any(|a| a == "holds") {
                        spells.hold_share
                    } else {
                        spells.lasting_share
                    };
                    let v = aimed.map_or(0.0, |u| share * worth(self.battle, u));
                    (
                        v,
                        if aimed.is_some_and(|u| u.side != self.side) {
                            v
                        } else {
                            0.0
                        },
                    )
                }
                _ => {
                    let v = rule_value(
                        self.battle,
                        rule,
                        aimed,
                        self.side,
                        self.friends,
                        self.enemies,
                    );
                    let on_enemy = matches!(rule.target, TargetSel::AllEnemyUnits)
                        || aimed.is_some_and(|u| u.side != self.side);
                    (v, if on_enemy { v } else { 0.0 })
                }
            };
            out.value += value * landing;
            out.harm += harm * landing;
        }
        out
    }
}

fn vortex_reach_value(
    battle: &Battle,
    cell: Pos,
    friends: &[&BattleUnit],
    enemies: &[&BattleUnit],
) -> f32 {
    let ground = levers(&battle.content).ground_spells;
    let sum = |units: &[&BattleUnit]| -> f32 {
        units
            .iter()
            .filter(|u| map::distance(u.cell, cell) <= ground.vortex_reach)
            .map(|u| worth(battle, u))
            .sum()
    };
    ground.vortex_share * (sum(enemies) - sum(friends))
}

pub fn steer_choice(battle: &Battle) -> Option<BattleCommand> {
    let side = battle.active;
    let enemies: Vec<&BattleUnit> = battle
        .active_units(side.other())
        .filter(|e| battle.seen_by(side, e.id))
        .collect();
    let friends: Vec<&BattleUnit> = battle.active_units(side).collect();
    let landing_share = levers(&battle.content).ground_spells.vortex_landing_share;
    let mut best: Option<(f32, BattleCommand)> = None;
    for (index, v) in battle.vortices.iter().enumerate() {
        if v.owner != side || v.steered {
            continue;
        }
        for dy in -1..=1 {
            for dx in -1..=1 {
                let to = (v.cell.0 + dx, v.cell.1 + dy);
                if map::distance(v.cell, to) != 1
                    || !battle.map.is_playable(to)
                    || battle.vortex_at(to).is_some()
                {
                    continue;
                }
                let on_square = battle.unit_at(to).map_or(0.0, |u| {
                    let sign = if u.side == side { -1.0 } else { 1.0 };
                    sign * worth(battle, u)
                });
                let value =
                    vortex_reach_value(battle, to, &friends, &enemies) + landing_share * on_square;
                if value > 0.0 && best.as_ref().is_none_or(|(s, _)| value > *s) {
                    best = Some((value, BattleCommand::MoveVortex { index, to }));
                }
            }
        }
    }
    best.map(|(_, c)| c)
}

fn victims<'a>(
    rule: &EffectRule,
    aimed: Option<&'a BattleUnit>,
    friends: &[&'a BattleUnit],
    enemies: &[&'a BattleUnit],
) -> Vec<&'a BattleUnit> {
    match rule.target {
        TargetSel::AllEnemyUnits => enemies.to_vec(),
        TargetSel::AllOwnUnits => friends.to_vec(),
        TargetSel::Chosen | TargetSel::This => aimed.into_iter().collect(),
        _ => Vec::new(),
    }
}

fn rule_value(
    battle: &Battle,
    rule: &EffectRule,
    aimed: Option<&BattleUnit>,
    side: Side,
    friends: &[&BattleUnit],
    enemies: &[&BattleUnit],
) -> f32 {
    let on = victims(rule, aimed, friends, enemies);
    let ours = |u: &BattleUnit| u.side == side;
    let spells = levers(&battle.content).unit_spells;
    match &rule.effect {
        Effect::Slay {
            types,
            realm,
            modifier,
            only,
            fantastic_modifier,
            ..
        } => on
            .iter()
            .filter(|u| {
                !ours(u)
                    && !u.is_immune_to(types, &battle.content.rules)
                    && slay_allows(*only, u)
                    && !u
                        .effects(&battle.content.rules)
                        .contains(UnitEffect::SpellLock)
            })
            .map(|u| {
                let extra = if u.is_fantastic() {
                    *fantastic_modifier
                } else {
                    0
                };
                let chance = battle.failure_chance(u.id, Some(*realm), modifier + extra);
                spells.slay_share * worth(battle, u) * chance
            })
            .sum(),
        Effect::Heal(points) => on
            .iter()
            .filter(|u| ours(u) && u.health() <= spells.heal_health)
            .map(|u| {
                let missing = u.lost().max(0) as f32;
                (missing.min(*points as f32) / u.max_hit_points().max(1) as f32) * worth(battle, u)
            })
            .sum(),
        Effect::Exalt(points) => on
            .iter()
            .filter(|u| ours(u))
            .map(|u| {
                (*points as f32 / u.max_hit_points().max(1) as f32).min(1.0) * worth(battle, u)
            })
            .fold(0.0, f32::max),
        Effect::Summon {
            unit: id, count, ..
        } => {
            let rules = &battle.content.rules;
            spells.summon_share * rules.unit_worth(rules.units.get(*id), 0) * f32::from(*count)
        }
        Effect::Modify { op, value, .. } => {
            let zero = f4x_def::half_int::HalfInt::ZERO;
            let good =
                *value >= zero && !(*op == ModOp::Set && *value == zero) && *op != ModOp::Max;
            on.iter()
                .filter(|u| ours(u) == good)
                .map(|u| spells.lasting_share * worth(battle, u))
                .sum()
        }
        Effect::GrantAbility(a) => on
            .iter()
            .filter(|u| ours(u) != battle.content.rules.abilities.get(*a).is_curse() && !u.has(*a))
            .map(|u| spells.lasting_share * worth(battle, u))
            .sum(),
        _ => 0.0,
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, shipped, COAST_CITY, P0, P1};
    use f4x_battle::battle::BattleCommand;
    use f4x_battle::Side;
    use f4x_core::player::view::PlayerView;
    use f4x_core::rules::Stat;
    use f4x_core::world::Command;
    use f4x_def::testdir::TestResult;
    use f4x_master::Game;
    use f4x_master::Seat;

    fn spell_duel(
        spell: u16,
        foes: usize,
        mana: i32,
        reserve: i32,
    ) -> Result<Game, Box<dyn std::error::Error>> {
        spell_duel_hurt(spell, foes, mana, reserve, 0)
    }

    fn spell_duel_hurt(
        spell: u16,
        foes: usize,
        mana: i32,
        reserve: i32,
        hurt: u32,
    ) -> Result<Game, Box<dyn std::error::Error>> {
        let mut w = game(COAST_CITY, 7);
        let id = shipped()
            .rules
            .spells
            .id_numbered(spell)
            .ok_or("the spell is not in the content")?;
        w.cheat_learn_spell(P0, id);
        w.wizard_mut(P0)
            .ok_or("no wizard")?
            .get_mut::<f4x_core::wizard::sheet::Skill>()
            .left = 500;
        w.treasury_mut(P0).ok_or("no treasury")?.mana =
            f4x_def::half_int::HalfInt::from_int(reserve);
        let walker = shipped()
            .rules
            .units
            .id_numbered(107 /* high_men_cavalry */)
            .ok_or("no cavalry")?;
        let ours = w.spawn_unit(P0, at(4, 4), walker);
        w.scenario_set_hurt(ours, hurt);
        let theirs: Vec<_> = (0..foes)
            .map(|_| w.spawn_unit(P1, at(5, 4), walker))
            .collect();
        w.command(Command::BeginBattle {
            attackers: vec![ours],
            defenders: theirs,
        });
        w.scenario_edit_battle(|b| {
            b.set_caster(
                Side::Attacker,
                f4x_battle::battlemagic::caster::BattleCaster::new(mana, reserve, 10),
            );
        });
        Ok(w)
    }

    #[test]
    fn the_scripted_wizard_casts_a_damage_spell_at_an_enemy_when_it_can_pay() -> TestResult {
        let w = spell_duel(82 /* fire_bolt */, 2, 50, 50)?;
        let bolt = shipped()
            .rules
            .spells
            .id_numbered(82 /* fire_bolt */)
            .ok_or("no fire bolt")?;
        let Some(BattleCommand::Cast { spell, aim, .. }) =
            next_command(w.battle().expect("a battle"))
        else {
            return Err("the wizard did not cast".into());
        };
        assert_eq!(spell, bolt);
        let SpellAim::Unit(target) = aim else {
            return Err(format!("a bolt is aimed at a unit, not {aim:?}").into());
        };
        let battle = w.battle().ok_or("battle is missing")?;
        assert_eq!(
            battle.unit(target).ok_or("no such unit")?.side,
            Side::Defender
        );
        Ok(())
    }

    #[test]
    fn the_scripted_wizard_casts_call_chaos_and_a_magic_vortex_when_enemies_are_there() -> TestResult
    {
        for name in [114 /* call_chaos */, 104 /* magic_vortex */] {
            let w = spell_duel(name, 3, 200, 200)?;
            let id = shipped()
                .rules
                .spells
                .id_numbered(name)
                .ok_or("no such spell")?;
            let Some(BattleCommand::Cast { spell, aim, .. }) =
                next_command(w.battle().expect("a battle"))
            else {
                return Err(format!("the wizard did not cast {name}").into());
            };
            assert_eq!(spell, id, "{name}");
            if name == 105 {
                let SpellAim::Tile(cell) = aim else {
                    return Err(format!("a vortex is raised on a square, not {aim:?}").into());
                };
                let battle = w.battle().ok_or("battle is missing")?;
                assert!(
                    battle.units.iter().any(|u| u.side == Side::Defender
                        && map::distance(u.cell, cell)
                            <= f4x_ai::setting::of(shipped())
                                .battle
                                .ground_spells
                                .vortex_reach),
                    "the vortex is raised among the enemy, not at {cell:?}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn the_scripted_side_steers_its_vortex_onto_an_enemy_once_and_leaves_the_enemys_alone() {
        let mut b = crate::testworld::real_battle(
            &[(105 /* high_men_swordsmen */, (3, 10))],
            &[(105, (10, 10))],
            5,
        );
        b.make_vortex(Side::Attacker, (9, 10));
        assert_eq!(
            steer_choice(&b),
            Some(BattleCommand::MoveVortex {
                index: 0,
                to: (10, 10)
            })
        );
        b.vortices[0].steered = true;
        assert_eq!(steer_choice(&b), None, "once a turn");
        b.vortices[0].steered = false;
        b.vortices[0].owner = Side::Defender;
        assert_eq!(
            steer_choice(&b),
            None,
            "the other side's vortex is not ours to move"
        );
    }

    #[test]
    fn a_vortex_is_steered_onto_an_enemy_on_any_side_of_it_and_never_onto_a_forbidden_square() {
        let mut b = crate::testworld::real_battle(
            &[(105 /* high_men_swordsmen */, (3, 4))],
            &[(105, (10, 10))],
            5,
        );
        let around = |c: Pos, far: u32| {
            let r = far as i32;
            (-r..=r)
                .flat_map(move |dy| (-r..=r).map(move |dx| (c.0 + dx, c.1 + dy)))
                .filter(move |&p| map::distance(c, p) == far)
        };
        let from = (9, 10);
        b.make_vortex(Side::Attacker, from);
        for cell in around(from, 1) {
            b.units[1].cell = cell;
            let onto = Some(BattleCommand::MoveVortex { index: 0, to: cell });
            assert_eq!(steer_choice(&b), onto);
        }
        let mut edges = 0;
        for y in 0..map::GRID_H {
            for x in 0..map::GRID_W {
                if !b.map.is_playable((x, y)) {
                    continue;
                }
                b.vortices[0].cell = (x, y);
                edges += usize::from(around((x, y), 1).any(|p| !b.map.is_playable(p)));
                for foe in around((x, y), 2).filter(|&p| b.map.is_playable(p)) {
                    b.units[1].cell = foe;
                    if let Some(BattleCommand::MoveVortex { to, .. }) = steer_choice(&b) {
                        assert!(b.map.is_playable(to), "{to:?} is off the field");
                        assert_eq!(map::distance((x, y), to), 1);
                    }
                }
            }
        }
        assert!(edges > 0, "no square at the edge");
        b.vortices[0].cell = from;
        b.units[1].cell = (10, 10);
        b.make_vortex(Side::Defender, (10, 10));
        let to = match steer_choice(&b) {
            Some(BattleCommand::MoveVortex { index: 0, to }) => to,
            other => panic!("{other:?}"),
        };
        assert_ne!(to, (10, 10), "another vortex is there");
    }

    #[test]
    fn a_vortex_goes_round_a_unit_of_its_own_side() {
        let mut b = crate::testworld::real_battle(
            &[(104 /* high_men_spearmen */, (10, 10))],
            &[(113 /* high_men_paladins */, (11, 10))],
            5,
        );
        assert!(worth(&b, &b.units[1]) > worth(&b, &b.units[0]));
        b.make_vortex(Side::Attacker, (9, 10));
        let Some(BattleCommand::MoveVortex { to, .. }) = steer_choice(&b) else {
            panic!("the enemy is worth a move");
        };
        assert_ne!(to, (10, 10));
    }

    #[test]
    fn only_units_that_strike_with_plain_weapons_are_stopped_by_an_immunity_to_them() -> TestResult
    {
        let immune = unit_with_ability(71 /* weapon_immunity */)?.num();
        let swordsmen = 105 /* high_men_swordsmen */;
        let blocked = |foe: u16| {
            let mut b = crate::testworld::real_battle(
                &[
                    (swordsmen, (3, 10)),
                    (swordsmen, (3, 11)),
                    (111 /* high_men_settlers */, (3, 12)),
                ],
                &[(foe, (10, 10))],
                5,
            );
            b.units[1].put_flag(UnitFlag::MagicalWeapon);
            assert!(b.units[1].flag(UnitFlag::MagicalWeapon));
            assert_eq!(b.now_of(&b.units[2]).melee(), 0);
            let friends: Vec<_> = b.active_units(Side::Attacker).collect();
            let enemies: Vec<_> = b.active_units(Side::Defender).collect();
            let scene = Scene {
                battle: &b,
                side: Side::Attacker,
                friends: &friends,
                enemies: &enemies,
            };
            scene.blocked().iter().map(|u| u.id).collect::<Vec<_>>()
        };
        assert_eq!(blocked(immune), [0]);
        assert_eq!(blocked(swordsmen), Vec::<usize>::new());
        Ok(())
    }

    #[test]
    fn the_scripted_wizard_with_no_mana_to_spare_moves_its_units_instead() -> TestResult {
        let w = spell_duel(82 /* fire_bolt */, 2, 0, 50)?;
        assert!(!matches!(
            next_command(w.battle().expect("a battle")),
            Some(BattleCommand::Cast { .. })
        ));
        let mut w = spell_duel(82 /* fire_bolt */, 2, 50, 50)?;
        w.scenario_edit_battle(|b| {
            let mut caster = f4x_battle::battlemagic::caster::BattleCaster::new(50, 50, 10);
            caster.upkeep = f4x_def::half_int::HalfInt::from_int(60);
            b.set_caster(Side::Attacker, caster);
        });
        assert!(!matches!(
            next_command(w.battle().expect("a battle")),
            Some(BattleCommand::Cast { .. })
        ));
        Ok(())
    }

    #[test]
    fn the_scripted_wizard_heals_a_unit_down_to_half_but_not_a_whole_or_scratched_one() -> TestResult
    {
        let w = spell_duel(124 /* healing */, 1, 50, 50)?;
        assert!(
            !matches!(
                next_command(w.battle().expect("a battle")),
                Some(BattleCommand::Cast { .. })
            ),
            "nothing is hurt"
        );
        let hits = cavalry_hit_points()?;
        let w = spell_duel_hurt(124 /* healing */, 1, 50, 50, hits.div_ceil(2) - 1)?;
        assert!(
            !matches!(
                next_command(w.battle().expect("a battle")),
                Some(BattleCommand::Cast { .. })
            ),
            "a unit above half health is left alone"
        );
        let w = spell_duel_hurt(124 /* healing */, 1, 50, 50, hits.div_ceil(2))?;
        let Some(BattleCommand::Cast { aim, .. }) = next_command(w.battle().expect("a battle"))
        else {
            return Err("the wizard did not heal".into());
        };
        let ours = w
            .battle()
            .ok_or("no battle")?
            .units
            .iter()
            .find(|u| u.side == Side::Attacker)
            .ok_or("no attacker")?
            .id;
        assert_eq!(aim, SpellAim::Unit(ours));
        Ok(())
    }

    #[allow(clippy::type_complexity)]
    fn strategic_setup(
        spells: &[u16],
        mana: i32,
    ) -> Result<(Game, Vec<hecs::Entity>, Vec<hecs::Entity>), Box<dyn std::error::Error>> {
        let mut w = game(COAST_CITY, 7);
        w.init_wizard(
            P0,
            &[
                (f4x_core::rules::Realm::Nature, 5),
                (f4x_core::rules::Realm::Life, 5),
                (f4x_core::rules::Realm::Death, 5),
            ],
            &[],
            None,
        )
        .map_err(|e| format!("{e:?}"))?;
        for name in spells {
            let id = shipped()
                .rules
                .spells
                .id_numbered(*name)
                .ok_or("no such spell")?;
            w.cheat_learn_spell(P0, id);
        }
        w.treasury_mut(P0).ok_or("no treasury")?.mana = f4x_def::half_int::HalfInt::from_int(mana);
        let walker = shipped()
            .rules
            .units
            .id_numbered(107 /* high_men_cavalry */)
            .ok_or("no cavalry")?;
        let ours: Vec<_> = (0..3).map(|_| w.spawn_unit(P0, at(4, 4), walker)).collect();
        let theirs: Vec<_> = (0..6).map(|_| w.spawn_unit(P1, at(5, 4), walker)).collect();
        Ok((w, ours, theirs))
    }

    fn spent(w: &mut Game, mana: i32) -> Result<i32, Box<dyn std::error::Error>> {
        assert!(!w.in_battle());
        Ok(mana - w.treasury_mut(P0).ok_or("no treasury")?.mana.floor())
    }

    fn strategic_fight(
        spells: &[u16],
        mana: i32,
        budget: Option<u32>,
    ) -> Result<i32, Box<dyn std::error::Error>> {
        let (mut w, ours, theirs) = strategic_setup(spells, mana)?;
        w.command(Command::AutoResolve {
            attackers: ours,
            defenders: theirs,
            mana_budget: budget.map(|b| (P0, b)),
        });
        spent(&mut w, mana)
    }

    fn strategic_ai_fight(
        spells: &[u16],
        mana: i32,
    ) -> Result<(Option<u32>, i32), Box<dyn std::error::Error>> {
        let (mut w, ours, theirs) = strategic_setup(spells, mana)?;
        let budget = crate::budget::for_attack(&PlayerView::new(&w, P0), &ours, &theirs)
            .map(|(_, mana)| mana);
        let mut ai = crate::Ai::new(P0);
        crate::military::engage(
            &mut ai,
            &mut Seat::new(&mut w, P0),
            ours,
            theirs,
            &mut Vec::new(),
        );
        Ok((budget, spent(&mut w, mana)?))
    }

    #[test]
    fn the_strategic_ai_starts_its_fights_with_a_budget_the_battle_ai_keeps_to() -> TestResult {
        let spells = [
            3,   /* giant_strength */
            6,   /* stone_skin */
            120, /* bless */
        ];
        let mana = 40;
        let free = strategic_fight(&spells, mana, None)?;
        let (budget, used) = strategic_ai_fight(&spells, mana)?;
        let budget = budget.ok_or("the fight was given no budget")?;
        assert!(
            i64::from(budget) < i64::from(mana),
            "a part of the reserve: {budget}"
        );
        assert!(
            free > i32::try_from(budget)?,
            "unlimited it spends {free}, over {budget}"
        );
        assert!(used <= i32::try_from(budget)?, "spent {used} of {budget}");
        Ok(())
    }

    #[test]
    fn the_battle_ai_spends_mana_in_a_strategic_fight_and_a_limit_stops_it() -> TestResult {
        let spells = [
            3,   /* giant_strength */
            6,   /* stone_skin */
            120, /* bless */
        ];
        let free = strategic_fight(&spells, 500, None)?;
        assert!(free > 3, "the AI casts when it may: spent {free}");
        let limited = strategic_fight(&spells, 500, Some(3))?;
        assert!(limited <= 3, "limited to 3, spent {limited}");
        assert_eq!(strategic_fight(&spells, 500, Some(0))?, 0);
        Ok(())
    }

    #[test]
    fn a_unit_that_casts_by_its_ability_makes_the_cast_at_the_enemy() -> TestResult {
        let rules = &shipped().rules;
        let ability = rules
            .abilities
            .id_numbered(4 /* casts_fireball */)
            .ok_or("no casts_fireball")?;
        let fireball = rules
            .spells
            .id_numbered(95 /* fireball */)
            .ok_or("no fireball")?;
        let caster = rules
            .units
            .defs()
            .iter()
            .find(|d| d.abilities.contains(&ability))
            .ok_or("no unit casts fireball")?;
        let mut w = game(COAST_CITY, 7);
        let walker = rules
            .units
            .id_numbered(107 /* high_men_cavalry */)
            .ok_or("no cavalry")?;
        let ours = w.spawn_unit(P0, at(4, 4), f4x_core::rules::UnitId::new(caster.num));
        let theirs = w.spawn_unit(P1, at(5, 4), walker);
        w.command(Command::BeginBattle {
            attackers: vec![ours],
            defenders: vec![theirs],
        });
        let mut battle = w.battle().ok_or("no battle")?.clone();
        let reach = levers(&battle.content).ground_spells.trap_reach as i32;
        for gap in [1, reach + 2] {
            let from = battle.units[0].cell;
            battle.units[1].cell = (from.0 + gap, from.1);
            assert!(battle.map.is_playable(battle.units[1].cell));
            let chosen = unit_cast_choice(&battle);
            assert!(
                matches!(chosen, Some(BattleCommand::UnitCast { spell, aim: SpellAim::Unit(1), .. }) if spell == fireball),
                "{gap} squares away: {chosen:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn a_unit_sets_a_trap_only_with_an_enemy_walker_in_reach() -> TestResult {
        use f4x_battle::battle::BattleCommand;
        use f4x_battle::testutil::{open_map, rich_caster, A, D};
        use f4x_battle::unit::AbilityCast;
        let content = f4x_def::testdir::shipped_base().clone();
        let trap = content
            .rules
            .spells
            .id_numbered(256 /* install_trap */)
            .ok_or("no install_trap")?;
        let reach = f4x_ai::setting::of(&content)
            .battle
            .ground_spells
            .trap_reach;
        let walker = content
            .rules
            .units
            .id_numbered(104 /* high_men_spearmen */)
            .ok_or("no spearmen")?;
        for (gap, sets) in [(reach as i32, true), (reach as i32 + 4, false)] {
            let make = |side, cell| {
                let mut u = BattleUnit::from_def(&content.rules, walker, side);
                u.bind(&content);
                u.at(cell)
            };
            let mut ours = make(Side::Attacker, (4, 10));
            ours.casting.abilities.push(AbilityCast {
                spell: trap,
                max: 1,
                left: 1,
                recharge: 0,
                counter: 0,
            });
            let units = vec![ours, make(Side::Defender, (4 + gap, 10))];
            let mut battle = Battle::new(content.clone(), A, D, open_map(), units, 3);
            for side in [Side::Attacker, Side::Defender] {
                battle.set_caster(side, rich_caster());
            }
            let _ = battle.start();
            let chosen = unit_cast_choice(&battle);
            let cast = matches!(
                chosen,
                Some(BattleCommand::UnitCast { spell, aim: SpellAim::None, .. }) if spell == trap
            );
            assert_eq!(cast, sets, "an enemy {gap} squares away: {chosen:?}");
        }
        Ok(())
    }

    #[test]
    fn a_unit_with_two_spells_judges_each_by_its_own_worth() -> TestResult {
        use f4x_battle::testutil::{open_map, A, D};
        use f4x_battle::unit::AbilityCast;
        let content = f4x_def::testdir::shipped_base().clone();
        let rules = &content.rules;
        let walker = rules
            .units
            .id_numbered(105 /* high_men_swordsmen */)
            .ok_or("no swordsmen")?;
        let chosen = |spells: &[u16]| -> Result<Option<SpellId>, Box<dyn std::error::Error>> {
            let make = |side, cell| {
                let mut u = BattleUnit::from_def(rules, walker, side);
                u.bind(&content);
                u.at(cell)
            };
            let mut ours = make(Side::Attacker, (4, 10));
            for &num in spells {
                ours.casting.abilities.push(AbilityCast {
                    spell: rules.spells.id_numbered(num).ok_or("no such spell")?,
                    max: 1,
                    left: 1,
                    recharge: 0,
                    counter: 0,
                });
            }
            let units = vec![ours, make(Side::Defender, (12, 10))];
            let mut battle = Battle::new(content.clone(), A, D, open_map(), units, 3);
            let _ = battle.start();
            Ok(match unit_cast_choice(&battle) {
                Some(BattleCommand::UnitCast { spell, .. }) => Some(spell),
                _ => None,
            })
        };
        let mut worth_casting = Vec::new();
        for def in rules.spells.defs() {
            if chosen(&[def.num])?.is_some() {
                worth_casting.push(def.num);
            }
        }
        assert!(worth_casting.len() > 1, "{worth_casting:?}");
        // Two of equal worth go to the one listed first; a better one is chosen from either place.
        let mut better = 0;
        for pair in worth_casting.windows(2) {
            let (one, two) = (pair[0], pair[1]);
            better += u32::from(chosen(&[one, two])? == chosen(&[two, one])?);
        }
        assert!(better > 0, "the first listed is always taken");
        Ok(())
    }

    #[test]
    fn a_unit_buds_on_the_square_nearest_the_enemy() -> TestResult {
        use f4x_battle::battle::BattleCommand;
        use f4x_battle::testutil::{open_map, rich_caster, A, D};
        use f4x_battle::unit::AbilityCast;
        let content = f4x_def::testdir::shipped_base().clone();
        let budding = content
            .rules
            .spells
            .id_numbered(257 /* budding_spearmen */)
            .ok_or("no budding_spearmen")?;
        let goblin = content
            .rules
            .units
            .id_numbered(310 /* goblin_spearmen */)
            .ok_or("no goblin spearmen")?;
        let make = |side, cell| {
            let mut u = BattleUnit::from_def(&content.rules, goblin, side);
            u.bind(&content);
            u.at(cell)
        };
        let mut ours = make(Side::Attacker, (4, 10));
        ours.casting.abilities.push(AbilityCast {
            spell: budding,
            max: 1,
            left: 1,
            recharge: 0,
            counter: 0,
        });
        let foe = (9, 10);
        let units = vec![ours, make(Side::Defender, foe)];
        let mut battle = Battle::new(content.clone(), A, D, open_map(), units, 3);
        for side in [Side::Attacker, Side::Defender] {
            battle.set_caster(side, rich_caster());
        }
        let _ = battle.start();
        let Some(BattleCommand::UnitCast {
            spell,
            aim: SpellAim::Tile(cell),
            ..
        }) = unit_cast_choice(&battle)
        else {
            return Err("the unit does not bud".into());
        };
        assert_eq!(spell, budding);
        let best = battle
            .legal_unit_casts()
            .into_iter()
            .flat_map(|(_, c)| c.aims)
            .filter_map(|a| match a {
                SpellAim::Tile(t) => Some(map::distance(t, foe)),
                _ => None,
            })
            .min()
            .ok_or("no square")?;
        assert_eq!(map::distance(cell, foe), best);
        Ok(())
    }

    #[test]
    fn a_unit_casts_again_when_a_charge_has_come_back() -> TestResult {
        use f4x_battle::battle::BattleCommand;
        use f4x_battle::testutil::{open_map, rich_caster, A, D};
        use f4x_battle::unit::AbilityCast;
        let content = f4x_def::testdir::shipped_base().clone();
        let budding = content
            .rules
            .spells
            .id_numbered(257 /* budding_spearmen */)
            .ok_or("no budding_spearmen")?;
        let goblin = content
            .rules
            .units
            .id_numbered(310 /* goblin_spearmen */)
            .ok_or("no goblin spearmen")?;
        let make = |side, cell| {
            let mut u = BattleUnit::from_def(&content.rules, goblin, side);
            u.bind(&content);
            u.at(cell)
        };
        let mut ours = make(Side::Attacker, (4, 10));
        ours.casting.abilities.push(AbilityCast {
            spell: budding,
            max: 1,
            left: 0,
            recharge: 2,
            counter: 2,
        });
        let units = vec![ours, make(Side::Defender, (9, 10))];
        let mut battle = Battle::new(content.clone(), A, D, open_map(), units, 3);
        for side in [Side::Attacker, Side::Defender] {
            battle.set_caster(side, rich_caster());
        }
        let _ = battle.start();
        let casts = |b: &Battle| {
            matches!(
                unit_cast_choice(b),
                Some(BattleCommand::UnitCast { spell, .. }) if spell == budding
            )
        };
        assert!(!casts(&battle), "every charge is spent");
        let told = battle.unit_charges(0)[0].back_in.ok_or("no turns told")?;
        let mut turns = 0;
        while !casts(&battle) {
            assert!(turns < 10, "no charge came back");
            battle.units[0].casting.recharge();
            turns += 1;
        }
        assert_eq!(turns, told, "the turns told are the turns it took");
        Ok(())
    }

    #[test]
    fn an_attacker_saps_a_wall_section() -> TestResult {
        use f4x_battle::battle::BattleCommand;
        use f4x_battle::testutil::{rich_caster, A, D};
        use f4x_battle::unit::AbilityCast;
        let content = f4x_def::testdir::shipped_base().clone();
        let spell = content
            .rules
            .spells
            .id_numbered(261 /* sapping_wall */)
            .ok_or("no sapping_wall")?;
        let walker = content
            .rules
            .units
            .id_numbered(104 /* high_men_spearmen */)
            .ok_or("no spearmen")?;
        let make = |side, cell| {
            let mut u = BattleUnit::from_def(&content.rules, walker, side);
            u.bind(&content);
            u.at(cell)
        };
        let mut ours = make(Side::Attacker, (3, 10));
        ours.casting.abilities.push(AbilityCast {
            spell,
            max: 1,
            left: 1,
            recharge: 0,
            counter: 0,
        });
        let map = f4x_battle::map::BattleMap::open(content.rules.battle.movement)
            .with_city(true, content.rules.battle.city_wall);
        let mut battle = Battle::new(
            content.clone(),
            A,
            D,
            map,
            vec![ours, make(Side::Defender, (12, 10))],
            3,
        );
        for side in [Side::Attacker, Side::Defender] {
            battle.set_caster(side, rich_caster());
        }
        let _ = battle.start();
        let Some(BattleCommand::UnitCast {
            spell: cast,
            aim: SpellAim::Tile(cell),
            ..
        }) = unit_cast_choice(&battle)
        else {
            return Err("the unit does not sap".into());
        };
        assert_eq!(cast, spell);
        assert!(battle.map.has_wall(cell));
        Ok(())
    }

    fn duel_with(
        spells: &[u16],
        foe: f4x_core::rules::UnitId,
    ) -> Result<Game, Box<dyn std::error::Error>> {
        duel_prepared(spells, foe, |_, _, _| {})
    }

    fn duel_prepared(
        spells: &[u16],
        foe: f4x_core::rules::UnitId,
        prepare: impl FnOnce(&mut Game, hecs::Entity, hecs::Entity),
    ) -> Result<Game, Box<dyn std::error::Error>> {
        let mut w = game(COAST_CITY, 7);
        for &n in spells {
            let id = shipped()
                .rules
                .spells
                .id_numbered(n)
                .ok_or("no such spell")?;
            w.cheat_learn_spell(P0, id);
        }
        w.wizard_mut(P0)
            .ok_or("no wizard")?
            .get_mut::<f4x_core::wizard::sheet::Skill>()
            .left = 500;
        w.treasury_mut(P0).ok_or("no treasury")?.mana = f4x_def::half_int::HalfInt::from_int(200);
        let walker = shipped()
            .rules
            .units
            .id_numbered(107 /* high_men_cavalry */)
            .ok_or("no cavalry")?;
        let ours = w.spawn_unit(P0, at(4, 4), walker);
        let theirs = w.spawn_unit(P1, at(5, 4), foe);
        prepare(&mut w, ours, theirs);
        w.command(Command::BeginBattle {
            attackers: vec![ours],
            defenders: vec![theirs],
        });
        w.scenario_battle_caster(Side::Attacker, 100);
        Ok(w)
    }

    fn best_worth(w: &Game, spell: u16) -> Result<f32, Box<dyn std::error::Error>> {
        let battle = w.battle().ok_or("no battle")?;
        let enemy: Vec<&BattleUnit> = battle.active_units(Side::Defender).collect();
        let friends: Vec<&BattleUnit> = battle.active_units(Side::Attacker).collect();
        let scene = Scene {
            battle: w.battle().ok_or("no battle")?,
            side: Side::Attacker,
            friends: &friends,
            enemies: &enemy,
        };
        let id = shipped()
            .rules
            .spells
            .id_numbered(spell)
            .ok_or("no such spell")?;
        let def = w.content().rules.spells.get(id);
        let mut aims = vec![SpellAim::None];
        for u in &battle.units {
            aims.push(SpellAim::Unit(u.id));
            aims.push(SpellAim::Tile(u.cell));
        }
        Ok(aims
            .into_iter()
            .map(|aim| scene.judge(id, def, aim, def.cost, def.cost).value)
            .fold(0.0, f32::max))
    }

    fn needs(
        spell: u16,
        foe: f4x_core::rules::UnitId,
        prepare: impl FnOnce(&mut Game, hecs::Entity, hecs::Entity),
    ) -> TestResult {
        let plain = best_worth(&duel_with(&[], foe)?, spell)?;
        assert_eq!(
            plain, 0.0,
            "spell {spell} is worth something in a plain duel"
        );
        let met = best_worth(&duel_prepared(&[], foe, prepare)?, spell)?;
        assert!(
            met > 0.0,
            "spell {spell} is worth nothing even with its need met"
        );
        Ok(())
    }

    fn cavalry_hit_points() -> Result<u32, Box<dyn std::error::Error>> {
        let def = shipped().rules.units.get(cavalry()?);
        let stat = |s: Stat| def.stats.get(&s).map_or(0, |v| v.floor()).max(1) as u32;
        Ok(stat(Stat::MaxHp) * stat(Stat::Figures))
    }

    fn cavalry() -> Result<f4x_core::rules::UnitId, Box<dyn std::error::Error>> {
        Ok(shipped()
            .rules
            .units
            .id_numbered(107 /* high_men_cavalry */)
            .ok_or("no cavalry")?)
    }

    fn unit_with_ability(num: u16) -> Result<f4x_core::rules::UnitId, Box<dyn std::error::Error>> {
        let rules = &shipped().rules;
        let ability = rules.abilities.id_numbered(num).ok_or("no such ability")?;
        let def = rules
            .units
            .defs()
            .iter()
            .find(|d| d.abilities.contains(&ability))
            .ok_or("no unit has the ability")?;
        Ok(f4x_core::rules::UnitId::new(def.num))
    }

    #[test]
    fn magical_weapons_come_first_against_an_enemy_that_normal_weapons_barely_hurt() -> TestResult {
        let flame_blade = shipped()
            .rules
            .spells
            .id_numbered(93 /* flame_blade */)
            .ok_or("no flame blade")?;
        let immune = unit_with_ability(71 /* weapon_immunity */)?;
        let w = duel_with(&[82 /* fire_bolt */, 93 /* flame_blade */], immune)?;
        let Some(BattleCommand::Cast { spell, aim, .. }) =
            next_command(w.battle().expect("a battle"))
        else {
            return Err("the wizard cast nothing".into());
        };
        assert_eq!(spell, flame_blade, "Flame Blade before any bolt");
        let SpellAim::Unit(id) = aim else {
            return Err("Flame Blade is aimed at a unit".into());
        };
        assert_eq!(
            w.battle()
                .ok_or("no battle")?
                .unit(id)
                .ok_or("no unit")?
                .side,
            Side::Attacker
        );
        let w = duel_with(&[82 /* fire_bolt */, 93 /* flame_blade */], cavalry()?)?;
        assert!(
            !matches!(next_command(w.battle().expect("a battle")), Some(BattleCommand::Cast { spell, .. }) if spell == flame_blade),
            "no rush to arm the cavalry against an enemy that weapons hurt"
        );
        Ok(())
    }

    #[test]
    fn a_fire_bolt_is_not_cast_at_a_unit_that_is_immune_to_fire_but_a_blessing_is() -> TestResult {
        let foe = unit_with_ability(20 /* fire_immunity */)?;
        let w = duel_with(&[82 /* fire_bolt */], foe)?;
        assert!(
            !matches!(
                next_command(w.battle().expect("a battle")),
                Some(BattleCommand::Cast { .. })
            ),
            "nothing worth casting: {:?}",
            next_command(w.battle().expect("a battle"))
        );
        let w = duel_with(&[82 /* fire_bolt */, 120 /* bless */], foe)?;
        let bless = shipped()
            .rules
            .spells
            .id_numbered(120 /* bless */)
            .ok_or("no bless")?;
        let Some(BattleCommand::Cast { spell, aim, .. }) =
            next_command(w.battle().expect("a battle"))
        else {
            return Err("the wizard did not fall back on a blessing".into());
        };
        assert_eq!(spell, bless);
        let SpellAim::Unit(id) = aim else {
            return Err("a blessing is aimed at a unit".into());
        };
        assert_eq!(
            w.battle()
                .ok_or("no battle")?
                .unit(id)
                .ok_or("no unit")?
                .side,
            Side::Attacker
        );
        Ok(())
    }

    fn curse_value(
        spell: u16,
        foe: f4x_core::rules::UnitId,
    ) -> Result<f32, Box<dyn std::error::Error>> {
        let w = duel_with(&[spell], foe)?;
        let battle = w.battle().ok_or("no battle")?;
        let enemy: Vec<&BattleUnit> = battle.active_units(Side::Defender).collect();
        let friends: Vec<&BattleUnit> = battle.active_units(Side::Attacker).collect();
        let scene = Scene {
            battle: w.battle().ok_or("no battle")?,
            side: Side::Attacker,
            friends: &friends,
            enemies: &enemy,
        };
        let id = shipped()
            .rules
            .spells
            .id_numbered(spell)
            .ok_or("no spell")?;
        let def = w.content().rules.spells.get(id);
        Ok(scene
            .judge(id, def, SpellAim::Unit(enemy[0].id), 0, 0)
            .value)
    }

    #[test]
    fn a_curse_is_worth_less_against_a_unit_that_resists_it_better() -> TestResult {
        let rules = &shipped().rules;
        let resistance =
            |d: &f4x_core::rules::UnitDef| d.stats.get(&Stat::Resistance).map_or(0, |v| v.floor());
        let defs = rules.units.defs();
        let weak = defs
            .iter()
            .filter(|d| d.num != 107)
            .min_by_key(|d| resistance(d))
            .ok_or("no unit")?;
        let strong = defs.iter().max_by_key(|d| resistance(d)).ok_or("no unit")?;
        assert!(resistance(strong) > resistance(weak));
        let (weak, strong) = (
            f4x_core::rules::UnitId::new(weak.num),
            f4x_core::rules::UnitId::new(strong.num),
        );
        let against = |foe| curse_value(87 /* shatter */, foe);
        let (easy, hard) = (against(weak)?, against(strong)?);
        assert!(
            easy > 0.0,
            "a curse on a weak-willed unit is worth something"
        );
        assert!(hard < easy, "{hard} against {easy}");
        Ok(())
    }

    #[test]
    fn the_worth_of_every_battle_spell_on_every_unit_is_finite_and_nothing_for_the_immune(
    ) -> TestResult {
        use f4x_core::rules::defs::CastContext;
        let rules = &shipped().rules;
        let spells: Vec<&SpellDef> = rules
            .spells
            .defs()
            .iter()
            .filter(|d| d.contexts.contains(&CastContext::Battle))
            .collect();
        assert!(spells.len() > 20, "the battle spells are listed");
        let (mut immune_cases, mut fought) = (0, 0);
        for foe in rules.units.defs().iter().filter(|d| d.num != 107) {
            let w = duel_with(&[], f4x_core::rules::UnitId::new(foe.num))?;
            let Some(battle) = w.battle() else { continue };
            fought += 1;
            let enemy: Vec<&BattleUnit> = battle.active_units(Side::Defender).collect();
            let friends: Vec<&BattleUnit> = battle.active_units(Side::Attacker).collect();
            let scene = Scene {
                battle,
                side: Side::Attacker,
                friends: &friends,
                enemies: &enemy,
            };
            let target = enemy.first().ok_or("an enemy")?;
            for def in &spells {
                let id = SpellId::new(def.num);
                let aims = [
                    SpellAim::None,
                    SpellAim::Tile((4, 4)),
                    SpellAim::Unit(target.id),
                ];
                for aim in aims {
                    let value = scene.judge(id, def, aim, def.cost, def.cost).value;
                    assert!(
                        value.is_finite() && value >= 0.0,
                        "{} on {}: {value}",
                        def.id,
                        foe.id
                    );
                }
                let harm_only = def.effects.len() == 1;
                let stopped = def.effects.iter().any(|r| match &r.effect {
                    Effect::Damage { .. } => {
                        battle.preview_spell_damage(id, target.id, 0).is_none()
                    }
                    Effect::Slay { types, .. } => target.is_immune_to(types, rules),
                    _ => false,
                });
                if harm_only && stopped {
                    immune_cases += 1;
                    let value = scene
                        .judge(id, def, SpellAim::Unit(target.id), def.cost, def.cost)
                        .value;
                    assert_eq!(value, 0.0, "{} is immune to {}", foe.id, def.id);
                }
            }
        }
        assert!(fought > 100, "most units are fought ({fought})");
        assert!(immune_cases > 0, "some unit is immune to some spell");
        Ok(())
    }

    fn unvalued_in_a_plain_duel() -> Result<Vec<String>, Box<dyn std::error::Error>> {
        use f4x_core::rules::defs::CastContext;
        let walker = shipped()
            .rules
            .units
            .id_numbered(107 /* high_men_cavalry */)
            .ok_or("no cavalry")?;
        let w = duel_with(&[], walker)?;
        let battle = w.battle().ok_or("no battle")?;
        let enemy: Vec<&BattleUnit> = battle.active_units(Side::Defender).collect();
        let friends: Vec<&BattleUnit> = battle.active_units(Side::Attacker).collect();
        let scene = Scene {
            battle: w.battle().ok_or("no battle")?,
            side: Side::Attacker,
            friends: &friends,
            enemies: &enemy,
        };
        let mut aims = vec![SpellAim::None, SpellAim::Tile((4, 4))];
        aims.extend(battle.units.iter().map(|u| SpellAim::Unit(u.id)));
        let mut none = Vec::new();
        for def in shipped().rules.spells.defs() {
            if !def.contexts.contains(&CastContext::Battle) {
                continue;
            }
            let id = SpellId::new(def.num);
            let best = aims
                .iter()
                .map(|&aim| scene.judge(id, def, aim, def.cost, def.cost).value)
                .fold(0.0, f32::max);
            if best <= 0.0 {
                none.push(def.id.clone());
            }
        }
        Ok(none)
    }

    #[test]
    fn every_battle_spell_has_a_value_or_waits_for_what_it_needs() -> TestResult {
        let mut waits = unvalued_in_a_plain_duel()?;
        waits.sort();
        let mut expected = vec![
            "banish",
            "blur",
            "cracks_call",
            "dispel_evil",
            "dispel_magic",
            "dispel_magic_true",
            "disrupt",
            "earth_to_mud",
            "healing",
            "holy_word",
            "magic_vortex",
            "mass_healing",
            "recall_hero",
            "true_light",
            "darkness",
            "warp_wood",
            "word_of_recall",
        ];
        expected.sort();
        assert_eq!(waits, expected, "a spell gained or lost its worth");
        Ok(())
    }

    #[test]
    fn healing_is_worth_something_only_for_a_unit_of_ours_down_to_half_its_hit_points() -> TestResult
    {
        let hits = cavalry_hit_points()?;
        let half = hits.div_ceil(2);
        for spell in [124 /* healing */, 148 /* mass_healing */] {
            needs(spell, cavalry()?, |w, ours, _| {
                w.scenario_set_hurt(ours, half)
            })?;
            let scratched = best_worth(
                &duel_prepared(&[], cavalry()?, |w, ours, _| {
                    w.scenario_set_hurt(ours, half - 1)
                })?,
                spell,
            )?;
            assert_eq!(scratched, 0.0, "spell {spell} for a unit above half health");
        }
        Ok(())
    }

    fn healer_hero_battle(hurt: u32) -> Result<Game, Box<dyn std::error::Error>> {
        use f4x_core::hero::{Hero, HeroAbilities};
        let rules = &shipped().rules;
        let healing = rules
            .spells
            .id_numbered(124 /* healing */)
            .ok_or("no healing")?;
        let kind = rules
            .units
            .defs()
            .iter()
            .find_map(|d| d.hero.as_ref().map(|_| d.num))
            .ok_or("no hero")? as usize;
        let mut w = game(COAST_CITY, 7);
        w.scenario_make_hero(Hero {
            of: None,
            shape: Default::default(),
            kind,
            name: "Ann".into(),
            abilities: HeroAbilities::default(),
            casting_skill: 200,
            spells: vec![healing],
        });
        let hero = w
            .spawn_hero(P0, at(4, 4), kind)
            .map_err(|e| format!("{e:?}"))?;
        let walker = rules
            .units
            .id_numbered(107 /* high_men_cavalry */)
            .ok_or("no cavalry")?;
        let friend = w.spawn_unit(P0, at(4, 4), walker);
        w.scenario_set_hurt(friend, hurt);
        let foe = w.spawn_unit(P1, at(5, 4), walker);
        w.command(Command::BeginBattle {
            attackers: vec![hero, friend],
            defenders: vec![foe],
        });
        Ok(w)
    }

    #[test]
    fn a_unit_that_knows_healing_heals_a_friend_down_to_half_but_not_a_scratched_one() -> TestResult
    {
        let hits = cavalry_hit_points()?;
        let w = healer_hero_battle(hits.div_ceil(2) - 1)?;
        let b = w.battle().ok_or("no battle")?;
        assert!(
            !matches!(
                unit_cast_choice(b),
                Some(BattleCommand::UnitCast { spell, .. }) if spell == shipped().rules.spells.id_numbered(124 /* healing */).ok_or("no healing")?
            ),
            "a friend above half health is left alone"
        );
        let w = healer_hero_battle(hits.div_ceil(2))?;
        let b = w.battle().ok_or("no battle")?;
        let chosen = unit_cast_choice(b);
        assert!(
            matches!(
                chosen,
                Some(BattleCommand::UnitCast {
                    aim: SpellAim::Unit(1),
                    ..
                })
            ),
            "the hero should heal the hurt friend: {chosen:?}"
        );
        Ok(())
    }

    #[test]
    fn a_dispel_is_worth_something_only_against_a_lasting_spell_on_an_enemy() -> TestResult {
        let bless = shipped()
            .rules
            .spells
            .id_numbered(120 /* bless */)
            .ok_or("no bless")?;
        for spell in [201 /* dispel_magic */, 41 /* dispel_magic_true */] {
            needs(spell, cavalry()?, |w, _, theirs| {
                w.scenario_enchant_unit(theirs, bless, P1);
            })?;
        }
        Ok(())
    }

    #[test]
    fn a_recall_is_worth_something_only_for_a_unit_that_is_nearly_dead() -> TestResult {
        let hits = {
            let def = shipped().rules.units.get(cavalry()?);
            let stat = |s: Stat| def.stats.get(&s).map_or(0, |v| v.floor()).max(1) as u32;
            stat(Stat::MaxHp) * stat(Stat::Figures)
        };
        for spell in [46 /* word_of_recall */, 204 /* recall_hero */] {
            needs(spell, cavalry()?, |w, ours, _| {
                w.scenario_set_hurt(ours, hits - 1);
            })?;
        }
        Ok(())
    }

    #[test]
    fn blur_is_worth_something_only_against_shooters() -> TestResult {
        let shooter = unit_with_ability(2 /* bow */)?;
        let plain = best_worth(&duel_with(&[], cavalry()?)?, 50 /* blur */)?;
        let shot = best_worth(&duel_with(&[], shooter)?, 50 /* blur */)?;
        assert_eq!(plain, 0.0, "no shooter, no use for blur");
        assert!(shot > 0.0, "against archers blur is worth {shot}");
        Ok(())
    }

    #[test]
    fn light_and_the_slays_of_a_realm_are_worth_something_only_against_its_creatures() -> TestResult
    {
        let rules = &shipped().rules;
        let skeletons = rules
            .units
            .id_numbered(165 /* skeletons */)
            .ok_or("no skeletons")?;
        let angel = rules.units.id_numbered(177 /* angel */).ok_or("no angel")?;
        needs_foe(127 /* true_light */, skeletons)?;
        needs_foe(168 /* darkness */, angel)?;
        for spell in [
            63,  /* banish */
            149, /* holy_word */
            133, /* dispel_evil */
        ] {
            needs_foe(spell, skeletons)?;
        }
        Ok(())
    }

    fn needs_foe(spell: u16, foe: f4x_core::rules::UnitId) -> TestResult {
        let plain = best_worth(&duel_with(&[], cavalry()?)?, spell)?;
        assert_eq!(
            plain, 0.0,
            "spell {spell} is worth something against cavalry"
        );
        let met = best_worth(&duel_with(&[], foe)?, spell)?;
        assert!(
            met > 0.0,
            "spell {spell} is worth nothing against its realm"
        );
        Ok(())
    }

    #[test]
    fn the_ground_spells_are_worth_something_only_against_an_enemy_walker_on_the_square(
    ) -> TestResult {
        let mammoth = shipped()
            .rules
            .units
            .id_numbered(153 /* troll_war_mammoths */)
            .ok_or("no mammoth")?;
        for spell in [
            0,   /* earth_to_mud */
            10,  /* cracks_call */
            104, /* magic_vortex */
        ] {
            let plain = best_worth(&duel_with(&[], cavalry()?)?, spell)?;
            let met = best_worth(&duel_with(&[], mammoth)?, spell)?;
            assert!(met > plain, "spell {spell}: {met} against {plain}");
            assert!(
                met > 0.0,
                "spell {spell} is worth nothing against a mammoth"
            );
        }
        Ok(())
    }

    #[test]
    fn counter_magic_and_mana_leak_are_worth_something_once_the_enemy_wizard_has_mana() -> TestResult
    {
        let walker = shipped()
            .rules
            .units
            .id_numbered(107 /* high_men_cavalry */)
            .ok_or("no cavalry")?;
        let mut w = duel_with(&[], walker)?;
        w.scenario_battle_caster(Side::Defender, 100);
        let battle = w.battle().ok_or("no battle")?;
        let enemy: Vec<&BattleUnit> = battle.active_units(Side::Defender).collect();
        let friends: Vec<&BattleUnit> = battle.active_units(Side::Attacker).collect();
        let scene = Scene {
            battle: w.battle().ok_or("no battle")?,
            side: Side::Attacker,
            friends: &friends,
            enemies: &enemy,
        };
        for name in ["counter_magic", "mana_leak"] {
            let def = w
                .content()
                .rules
                .spells
                .defs()
                .iter()
                .find(|d| d.id == name)
                .ok_or("no such spell")?;
            let judged = scene.judge(
                SpellId::new(def.num),
                def,
                SpellAim::None,
                def.cost,
                def.cost,
            );
            assert!(judged.value > 0.0, "{name} is worth nothing");
        }
        Ok(())
    }

    #[test]
    fn a_damage_spell_that_cannot_kill_is_fed_mana_until_it_does() -> TestResult {
        let walker = shipped()
            .rules
            .units
            .id_numbered(107 /* high_men_cavalry */)
            .ok_or("no cavalry")?;
        let w = duel_with(&[82 /* fire_bolt */], walker)?;
        let battle = w.battle().ok_or("no battle")?;
        let enemy: Vec<&BattleUnit> = battle.active_units(Side::Defender).collect();
        let friends: Vec<&BattleUnit> = battle.active_units(Side::Attacker).collect();
        let scene = Scene {
            battle: w.battle().ok_or("no battle")?,
            side: Side::Attacker,
            friends: &friends,
            enemies: &enemy,
        };
        let bolt = shipped()
            .rules
            .spells
            .id_numbered(82 /* fire_bolt */)
            .ok_or("no bolt")?;
        let def = w.content().rules.spells.get(bolt);
        let aim = SpellAim::Unit(enemy[0].id);
        let cheap = scene.judge(bolt, def, aim, 5, 5);
        let fed = scene.judge(bolt, def, aim, 5, 100);
        assert!(
            !cheap.kills,
            "five points do not kill a horseman: {cheap:?}"
        );
        assert!(fed.kills && fed.mana > 5, "fed with mana it kills: {fed:?}");
        assert!(fed.value > cheap.value);
        Ok(())
    }

    #[test]
    fn warp_wood_is_worth_something_only_against_archers_with_arrows() -> TestResult {
        let walker = shipped()
            .rules
            .units
            .id_numbered(107 /* high_men_cavalry */)
            .ok_or("no cavalry")?;
        let w = duel_with(&[80 /* warp_wood */], walker)?;
        let wood = shipped()
            .rules
            .spells
            .id_numbered(80 /* warp_wood */)
            .ok_or("no warp wood")?;
        let def = w.content().rules.spells.get(wood);
        let mut archer = crate::testworld::real_battle(
            &[(107 /* high_men_cavalry */, (3, 10))],
            &[(101 /* high_elf_longbowmen */, (10, 10))],
            1,
        )
        .units[1]
            .clone();
        assert_eq!(archer.ranged_kind, RangedKind::Missile);
        archer.id = 7;
        let mut spent = archer.clone();
        spent.set_ammo(0);
        let mut plain = archer.clone();
        plain.put_ranged_kind(RangedKind::None);
        let value = |u: &BattleUnit| {
            let enemies = [u];
            let scene = Scene {
                battle: w.battle().expect("a battle is on"),
                side: Side::Attacker,
                friends: &[],
                enemies: &enemies,
            };
            scene.judge(wood, def, SpellAim::Unit(7), 10, 10).value
        };
        assert!(value(&archer) > 0.0);
        assert_eq!(value(&spent), 0.0, "no arrows left to destroy");
        assert_eq!(value(&plain), 0.0, "no bow to warp");
        Ok(())
    }

    #[test]
    fn a_kill_outranks_a_wound_which_outranks_a_blessing_which_outranks_a_scratch() {
        let wound_from = 30.0;
        let j = |value, harm, kills| Judged {
            value,
            harm,
            kills,
            mana: 5,
            arms: false,
        };
        assert!(j(10.0, 10.0, true).tier(wound_from) > j(50.0, 50.0, false).tier(wound_from));
        assert!(j(50.0, 50.0, false).tier(wound_from) > j(20.0, 0.0, false).tier(wound_from));
        assert!(j(20.0, 0.0, false).tier(wound_from) > j(5.0, 5.0, false).tier(wound_from));
    }

    fn with_mods(
        mods: &[&str],
    ) -> Result<std::sync::Arc<f4x_def::content::Content>, Box<dyn std::error::Error>> {
        use f4x_def::modding::{ModList, Part, GAME_VERSION};
        let dir = |m: &&str| f4x_def::testdir::mods_dir().join(m);
        let list = ModList::load(&mods.iter().map(dir).collect::<Vec<_>>(), GAME_VERSION)?;
        let layers = list.layers(Part::Content);
        let base = f4x_def::testdir::shipped_dir();
        let dirs: Vec<&std::path::Path> = layers
            .iter()
            .map(|p| p.as_path())
            .chain([base.as_path()])
            .collect();
        Ok(std::sync::Arc::new(crate::setting::load_game(
            &dirs,
            &crate::setting::layers(&list),
        )?))
    }

    #[test]
    fn every_enchantment_and_curse_more_stuff_adds_is_worth_something_in_a_fight() -> TestResult {
        let below = with_mods(&["caster_of_magic_2"])?;
        let content = with_mods(&["caster_of_magic_2", "more_stuff"])?;
        let spearmen = [UnitId::new(104 /* high_men_spearmen */); 3];
        let fight = sample(&content, &spearmen, &spearmen);
        let battle = f4x_core::rules::CastContext::Battle;
        let mut judged = 0;
        for (id, def) in content.rules.spells.iter() {
            let new = below.rules.spells.try_get(id).is_none();
            let harm = def
                .effects
                .iter()
                .any(|r| r.when == f4x_def::rules::effects::Trigger::Passive);
            if new && def.contexts.contains(&battle) && (harm || !def.casts.is_empty()) {
                assert!(best_cast(&fight, id) > 0.0, "{}", def.id);
                judged += 1;
            }
        }
        assert!(judged > 0);
        Ok(())
    }

    #[test]
    fn the_battle_spells_warlord_adds_are_worth_something_in_a_fight() -> TestResult {
        let content = with_mods(&["warlord"])?;
        let spearmen = [UnitId::new(104 /* high_men_spearmen */); 3];
        let fight = sample(&content, &spearmen, &spearmen);
        let mut judged = 0;
        for (id, def) in content.rules.spells.iter() {
            let own = matches!(
                BattleEffect::of(def),
                Some(
                    BattleEffect::Rust
                        | BattleEffect::IceComet
                        | BattleEffect::Apocalypse
                        | BattleEffect::WhisperingEcho
                        | BattleEffect::ConjuringPact
                )
            );
            if own || !def.casts.is_empty() {
                assert!(best_cast(&fight, id) > 0.0, "{}", def.id);
                judged += 1;
            }
        }
        assert!(judged > 0, "Warlord has such spells");
        Ok(())
    }
}
