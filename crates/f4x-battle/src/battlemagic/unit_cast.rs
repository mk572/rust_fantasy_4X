//! Spells units cast on their own (`Combat_Cast_Spell`). Divergence: any item's spell can be cast
//! (the original reads only the first slot, bug H22) and its charges stay on the item.

use f4x_def::rules::target_error::TargetError;
use f4x_def::rules::{Rules, SpellDef, SpellId, SpellTarget, UnitId};

use super::caster::SpellAim;
use super::error::SpellError;
use super::spell_type::{LegalCast, SpellType};
use crate::battle::{Battle, BattleError, BattleEvent};
use crate::map::{Pos, GRID_H, GRID_W};
use crate::side::Side;
use crate::unit::{BattleUnit, UnitCasting};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellSource {
    Item(hecs::Entity),
    Ability,
    Mana,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitSpell {
    pub spell: SpellId,
    pub source: SpellSource,
    pub cost: i32,
    pub takes_extra_mana: bool,
    pub target: SpellTarget,
    pub castable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpellCharge {
    pub spell: SpellId,
    pub left: u32,
    pub max: u32,
    pub back_in: Option<u32>,
}

impl Battle {
    pub fn unit_charges(&self, unit: usize) -> Vec<SpellCharge> {
        let Some(u) = self.unit(unit) else {
            return Vec::new();
        };
        u.casting
            .abilities
            .iter()
            .map(|a| SpellCharge {
                spell: a.spell,
                left: a.left,
                max: a.max,
                back_in: (a.recharge > 0 && a.left < a.max).then_some(a.counter + 1),
            })
            .collect()
    }

    pub fn unit_spell_cost(&self, def: &SpellDef, side: Side) -> i32 {
        let cost = unit_cast_cost(def, &self.content.rules, self.evil_omens[side.index()]);
        cost - cost * self.sky.cost_cut / 100
    }

    fn unit_spell_sources(&self, unit: &BattleUnit) -> Vec<(SpellId, SpellSource)> {
        let UnitCasting {
            innate,
            item_charges,
            abilities,
            ..
        } = &unit.casting;
        let mut out: Vec<(SpellId, SpellSource)> = Vec::new();
        let mut add = |spell: SpellId, source: SpellSource| {
            if !out.iter().any(|(s, _)| *s == spell) {
                out.push((spell, source));
            }
        };
        for c in item_charges {
            if c.charges > 0 {
                add(c.spell, SpellSource::Item(c.item));
            }
        }
        for a in abilities.iter().filter(|a| a.left > 0) {
            add(a.spell, SpellSource::Ability);
        }
        for &spell in innate {
            add(spell, SpellSource::Mana);
        }
        if !unit.hero_caster && unit.is_caster(&self.content.rules) {
            if let Some(realm) = unit.realm {
                let spells = &self.content.rules.spells;
                for def in spells.defs() {
                    if def.realm == realm {
                        add(SpellId::new(def.num), SpellSource::Mana);
                    }
                }
            }
        }
        out
    }

    pub fn unit_spells(&self, unit: usize) -> Vec<UnitSpell> {
        let Some(u) = self.unit(unit) else {
            return Vec::new();
        };
        let ready = u.is_active() && u.side == self.active && u.moves_left > 0;
        self.unit_spell_sources(u)
            .into_iter()
            .filter_map(|(spell, source)| {
                let def = self.content.rules.spells.get(spell);
                let kind = SpellType::of(spell, def)?;
                let cost = if source == SpellSource::Mana {
                    self.unit_spell_cost(def, u.side)
                } else {
                    0
                };
                Some(UnitSpell {
                    spell,
                    source,
                    cost,
                    takes_extra_mana: kind.takes_extra_mana(&self.content.rules.battle),
                    target: def.battle_target(),
                    castable: ready && cost <= u.mana && !self.ward_stops(u.side, Some(def.realm)),
                })
            })
            .collect()
    }

    pub fn check_unit_cast(
        &self,
        unit: usize,
        spell: SpellId,
        aim: SpellAim,
        mana: u32,
    ) -> Result<(SpellDef, SpellType, SpellSource, i32, i32), BattleError> {
        let (def, kind, source, paid, pool) = self.check_unit_spell(unit, spell, mana)?;
        let u = self.check_unit(unit)?;
        self.check_aim(u.side, spell, def, &kind, aim)
            .and_then(|()| self.check_caster_state(u, &kind))
            .map_err(BattleError::Spell)?;
        Ok((def.clone(), kind, source, paid, pool))
    }

    /// Whether the unit may cast the spell at all, whatever it aims at.
    fn check_unit_spell(
        &self,
        unit: usize,
        spell: SpellId,
        mana: u32,
    ) -> Result<(&SpellDef, SpellType, SpellSource, i32, i32), BattleError> {
        let err = BattleError::Spell;
        if self.winner.is_some() {
            return Err(BattleError::Over);
        }
        let u = self.unit(unit).ok_or(BattleError::NoSuchUnit)?;
        if !u.is_active() || u.side != self.active {
            return Err(BattleError::NotYours);
        }
        if u.moves_left == 0 {
            return Err(BattleError::NoMovesLeft);
        }
        let (_, source) = self
            .unit_spell_sources(u)
            .into_iter()
            .find(|(s, _)| *s == spell)
            .ok_or(err(SpellError::NotKnown))?;
        let def = self.content.rules.spells.get(spell);
        let kind = SpellType::of(spell, def).ok_or(err(SpellError::Unsupported))?;
        let least = self.unit_spell_cost(def, u.side);
        let (paid, pool) = match source {
            SpellSource::Mana if kind.takes_extra_mana(&self.content.rules.battle) => {
                let pool = if mana == 0 { least } else { mana as i32 };
                if pool < least {
                    return Err(err(SpellError::TooLittle));
                }
                (pool, pool)
            }
            SpellSource::Mana => (least, def.cost as i32),
            _ => (0, def.cost as i32),
        };
        if paid > u.mana {
            return Err(err(SpellError::TooExpensive));
        }
        if self.ward_stops(u.side, Some(def.realm)) {
            return Err(err(SpellError::Warded));
        }
        Ok((def, kind, source, paid, pool))
    }

    /// What some spells ask of the unit that casts them.
    fn check_caster_state(&self, u: &BattleUnit, kind: &SpellType) -> Result<(), SpellError> {
        if *kind == SpellType::InstallTrap && self.has_trap(u.side, u.cell) {
            return Err(SpellError::Target(TargetError::TrapThere));
        }
        if *kind == SpellType::TacticalRetreat {
            if self.active_units(u.side).count() <= 1 {
                return Err(SpellError::Target(TargetError::LastStanding));
            }
            let least = self.content.rules.battle.retreat.at_least_lost_percent;
            if u.lost() * 100 < least * u.max_hit_points() {
                return Err(SpellError::Target(TargetError::TooHealthy));
            }
        }
        if *kind == SpellType::BigRedButton {
            let most = self.content.rules.battle.self_destruct.at_most_percent;
            if u.health() * 100.0 > most as f32 {
                return Err(SpellError::Target(TargetError::TooHealthy));
            }
        }
        Ok(())
    }

    pub fn legal_unit_casts(&self) -> Vec<(usize, LegalCast)> {
        let _held = self.hold();
        let mut candidates = vec![SpellAim::None];
        candidates.extend(self.units.iter().map(|u| SpellAim::Unit(u.id)));
        let circles = self.summon_circles_of(self.player_of(self.active));
        if circles.len() > 1 {
            for u in &self.units {
                candidates.extend(circles.iter().map(|&c| SpellAim::UnitTo(u.id, c)));
            }
        }
        for y in 0..GRID_H {
            for x in 0..GRID_W {
                if self.map.is_playable((x, y)) {
                    candidates.push(SpellAim::Tile((x, y)));
                }
            }
        }
        let mut out = Vec::new();
        // What a spell may be aimed at is the same for every unit of the side.
        let mut aims_of: Vec<(SpellId, Vec<SpellAim>)> = Vec::new();
        for u in self.active_units(self.active) {
            let (id, mana) = (u.id, u.mana);
            for s in self.unit_spells(id) {
                if !s.castable {
                    continue;
                }
                let def = self.content.rules.spells.get(s.spell);
                let cost = self.unit_spell_cost(def, self.active).max(0) as u32;
                let most = if s.takes_extra_mana && s.source == SpellSource::Mana {
                    (mana.max(0) as u32).max(cost)
                } else {
                    cost
                };
                let Ok((def, kind, ..)) = self.check_unit_spell(id, s.spell, cost) else {
                    continue;
                };
                if self.check_caster_state(u, &kind).is_err() {
                    continue;
                }
                let aims = match aims_of.iter().find(|(spell, _)| *spell == s.spell) {
                    Some((_, known)) => known.clone(),
                    None => {
                        let fits = |&aim: &SpellAim| {
                            let checked = self.check_aim(u.side, s.spell, def, &kind, aim);
                            checked.is_ok()
                        };
                        let aims: Vec<SpellAim> = candidates.iter().copied().filter(fits).collect();
                        aims_of.push((s.spell, aims.clone()));
                        aims
                    }
                };
                if !aims.is_empty() {
                    out.push((
                        id,
                        LegalCast {
                            spell: s.spell,
                            aims,
                            least_mana: cost,
                            most_mana: most,
                        },
                    ));
                }
            }
        }
        out
    }

    pub fn pay_unit_cast(
        &mut self,
        unit: usize,
        spell: SpellId,
        source: SpellSource,
        paid: i32,
    ) -> i32 {
        let quick = self.units[unit].quick_cast_moves(&self.content.rules);
        let u = &mut self.units[unit];
        match quick {
            Some(cost) => {
                let cost = f4x_def::half_int::HalfInt::from_int(cost);
                u.set_moves_left((u.moves_left - cost).max(f4x_def::half_int::HalfInt::ZERO));
            }
            None => {
                u.end_moves();
                u.attacked = true;
            }
        }
        u.revealed = true;
        match source {
            SpellSource::Mana => {
                u.spend_mana(paid);
            }
            SpellSource::Item(item) => {
                if let Some(i) = u.casting.item_charges.iter().position(|c| c.item == item) {
                    u.casting.item_charges[i].charges -= 1;
                }
            }
            SpellSource::Ability => {
                if let Some(a) = u.casting.abilities.iter_mut().find(|a| a.spell == spell) {
                    a.left = a.left.saturating_sub(1);
                }
            }
        }
        u.casting.spell_save
    }

    pub fn demon_squares(&self, unit: usize) -> Result<Vec<Pos>, BattleError> {
        if self.winner.is_some() {
            return Err(BattleError::Over);
        }
        let u = self.unit(unit).ok_or(BattleError::NoSuchUnit)?;
        if !u.is_active() || u.side != self.active {
            return Err(BattleError::NotYours);
        }
        if u.moves_left == 0 {
            return Err(BattleError::NoMovesLeft);
        }
        if u.casting.demons == 0 {
            return Err(BattleError::Spell(SpellError::NotKnown));
        }
        let squares = self.edge_squares(u.side);
        if squares.is_empty() {
            return Err(BattleError::Spell(SpellError::NoRoom));
        }
        Ok(squares)
    }

    pub(crate) fn edge_squares(&self, side: Side) -> Vec<Pos> {
        let mut squares: Vec<Pos> = (0..GRID_H)
            .flat_map(|y| (0..GRID_W).map(move |x| (x, y)))
            .filter(|&c| self.is_summon_square(side, c))
            .collect();
        if self.active_units(side).count() >= self.max_side {
            return Vec::new();
        }
        squares.sort_by_key(|&(x, y)| {
            let edge = match side {
                Side::Attacker => x,
                Side::Defender => GRID_W - 1 - x,
            };
            (edge, (y - GRID_H / 2).abs(), y)
        });
        squares.truncate(self.rules().demon_squares);
        squares
    }

    pub fn summon_demon(&mut self, unit: usize) -> Result<BattleEvent, BattleError> {
        let squares = self.demon_squares(unit)?;
        let demon = UnitId::new(169 /* demon */);
        if self.content.rules.units.id_numbered(demon.num()).is_none() {
            return Err(BattleError::Spell(SpellError::Unsupported));
        }
        let side = self.active;
        let cell = squares[self.roll(squares.len() as u32) as usize - 1];
        let copy = BattleUnit::from_def(&self.content.rules, demon, side);
        let u = &mut self.units[unit];
        u.casting.demons -= 1;
        u.end_moves();
        u.attacked = true;
        let id = self.add_summoned(side, copy, cell);
        Ok(BattleEvent::Summoned { unit: id })
    }
}

pub fn unit_cast_cost(def: &SpellDef, rules: &Rules, evil_omens: bool) -> i32 {
    let cost = def.cost as i32;
    let omened = &rules.config.spell_effects.evil_omens_realms;
    if evil_omens && omened.contains(&def.realm) {
        cost + cost * rules.config.wizard.evil_omens_percent / 100
    } else {
        cost
    }
}
