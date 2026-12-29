//! The wizard's and units' casts, from the first check to the effect; effects on the overland world
//! come back as a [`PendingCast`].

use f4x_def::half_int::HalfInt;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::{SpellDef, SpellId};

use super::caster::SpellAim;
use super::error::SpellError;
use super::spell::Cast;
use super::spell_type::{BattleSpell, LegalCast, SpellType};
use super::unit_cast::SpellSource;
use crate::battle::{Battle, BattleError, BattleEvent};
use crate::map::{GRID_H, GRID_W};
use crate::side::Side;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KnownSpell {
    pub spell: SpellId,
    pub cost: i32,
    pub cut: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WizardMagic {
    pub spells: Vec<KnownSpell>,
    pub dispel_percent: [u32; 6],
    pub dispel_power_percent: u32,
    pub node_mastery: bool,
    #[serde(default)]
    pub researched_mastery: bool,
    /// While time stands still, when each spell cast makes the next dearer.
    #[serde(default)]
    pub time_stopped: Option<TimeStopped>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TimeStopped {
    /// The spells cast since time stopped, before this battle.
    pub casts: u32,
    /// The prices without what those casts add.
    pub costs: Vec<(SpellId, i32)>,
}

impl Default for WizardMagic {
    fn default() -> Self {
        Self {
            spells: Vec::new(),
            dispel_percent: [100; 6],
            dispel_power_percent: 100,
            node_mastery: false,
            researched_mastery: false,
            time_stopped: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Casting {
    pub events: Vec<BattleEvent>,
    pub ended: Vec<BattleEvent>,
}

impl Battle {
    fn known_spell(&self, side: Side, spell: SpellId) -> Option<&KnownSpell> {
        self.magic[side.index()]
            .spells
            .iter()
            .find(|k| k.spell == spell)
    }

    pub fn battle_spells(&self, side: Side) -> Vec<BattleSpell> {
        let caster = self.caster(side).copied();
        self.magic[side.index()]
            .spells
            .iter()
            .filter_map(|k| {
                let def = self.content.rules.spells.get(k.spell);
                let kind = SpellType::of(k.spell, def).filter(|kind| !kind.unit_only())?;
                Some(BattleSpell {
                    spell: k.spell,
                    cost: k.cost,
                    takes_extra_mana: kind.takes_extra_mana(&self.content.rules.battle),
                    target: def.battle_target(),
                    castable: caster.is_some_and(|c| !c.cast_this_turn && k.cost <= c.affordable())
                        && !self.ward_stops(side, Some(def.realm)),
                })
            })
            .collect()
    }

    pub fn spell_price(
        &self,
        side: Side,
        spell: SpellId,
        mana: u32,
    ) -> Result<(i32, i32), SpellError> {
        let def = self.content.rules.spells.get(spell);
        let kind = SpellType::of(spell, def).ok_or(SpellError::Unsupported)?;
        let known = self.known_spell(side, spell);
        let least = known.map_or(def.cost as i32, |k| k.cost);
        if !kind.takes_extra_mana(&self.content.rules.battle) {
            return Ok((least, def.cost as i32));
        }
        let pool = if mana == 0 {
            def.cost as i32
        } else {
            mana as i32
        };
        if pool < def.cost as i32 {
            return Err(SpellError::TooLittle);
        }
        let cut = known.map_or(0, |k| k.cut);
        Ok((least + (pool - def.cost as i32) * (100 - cut) / 100, pool))
    }

    pub fn spell_most_mana(&self, side: Side, spell: SpellId) -> i32 {
        let def = self.content.rules.spells.get(spell);
        let Some(caster) = self.caster(side) else {
            return 0;
        };
        let mut best = def.cost as i32;
        while let Ok((skill, pool)) = self.spell_price(side, spell, best as u32 + 1) {
            if skill > caster.affordable() || pool <= best {
                break;
            }
            best = pool;
        }
        best
    }

    pub fn check_spell(
        &self,
        spell: SpellId,
        mana: u32,
    ) -> Result<(SpellDef, SpellType, i32, i32), BattleError> {
        let err = BattleError::Spell;
        let caster = self.check_caster()?;
        let side = self.active;
        let def = self.content.rules.spells.get(spell).clone();
        if self.known_spell(side, spell).is_none() {
            return Err(err(SpellError::NotKnown));
        }
        if !def
            .contexts
            .contains(&f4x_def::rules::defs::CastContext::Battle)
        {
            return Err(err(SpellError::NotForBattle));
        }
        let kind = SpellType::of(spell, &def)
            .filter(|kind| !kind.unit_only())
            .ok_or(err(SpellError::Unsupported))?;
        let (skill, pool) = self.spell_price(side, spell, mana).map_err(err)?;
        if skill > caster.affordable() {
            return Err(err(SpellError::TooExpensive));
        }
        if self.ward_stops(side, Some(def.realm)) {
            return Err(err(SpellError::Warded));
        }
        Ok((def, kind, skill, pool))
    }

    pub fn check_cast(
        &self,
        spell: SpellId,
        aim: SpellAim,
        mana: u32,
    ) -> Result<(SpellDef, SpellType, i32, i32), BattleError> {
        let (def, kind, skill, pool) = self.check_spell(spell, mana)?;
        self.check_aim(self.active, spell, &def, &kind, aim)
            .map_err(BattleError::Spell)?;
        Ok((def, kind, skill, pool))
    }

    pub fn legal_casts(&self) -> Vec<LegalCast> {
        let side = self.active;
        let mut out = Vec::new();
        for s in self.battle_spells(side) {
            if !s.castable {
                continue;
            }
            let cost = self.content.rules.spells.get(s.spell).cost;
            let most = self.spell_most_mana(side, s.spell).max(0) as u32;
            let (least_mana, most_mana) = if s.takes_extra_mana {
                (cost, most.max(cost))
            } else {
                (cost, cost)
            };
            let mut candidates = vec![SpellAim::None];
            candidates.extend(self.units.iter().map(|u| SpellAim::Unit(u.id)));
            for y in 0..GRID_H {
                for x in 0..GRID_W {
                    if self.map.is_playable((x, y)) {
                        candidates.push(SpellAim::Tile((x, y)));
                    }
                }
            }
            let Ok((def, kind, _, _)) = self.check_spell(s.spell, least_mana) else {
                continue;
            };
            let aims: Vec<SpellAim> = candidates
                .into_iter()
                .filter(|&aim| self.check_aim(side, s.spell, &def, &kind, aim).is_ok())
                .collect();
            if !aims.is_empty() {
                out.push(LegalCast {
                    spell: s.spell,
                    aims,
                    least_mana,
                    most_mana,
                });
            }
        }
        out
    }

    pub fn spell_stopped(&mut self, side: Side, realm: Option<Realm>, difficulty: u32) -> bool {
        let mastery = self.magic[side.index()].node_mastery;
        if !mastery && self.node_stops(realm, difficulty) {
            return true;
        }
        if self.rules().changes.mastery_is_uncounterable
            && self.magic[side.index()].researched_mastery
        {
            return false;
        }
        self.counter_magic_stops(side, difficulty)
    }

    pub fn dispel_percent_of(&self, side: Side, realm: Realm) -> u32 {
        self.magic[side.index()].dispel_percent[realm.index()]
    }

    pub fn cast(
        &mut self,
        spell: SpellId,
        aim: SpellAim,
        mana: u32,
    ) -> Result<Casting, BattleError> {
        let (def, kind, skill, pool) = self.check_cast(spell, aim, mana)?;
        let side = self.active;
        let player = self.player_of(side);
        let paid = self.pay_for_spell(skill);
        let mut events = vec![BattleEvent::SpellCast {
            side,
            spell,
            skill,
            mana: paid,
        }];
        let difficulty = pool as u32 * self.dispel_percent_of(side, def.realm) / 100;
        if self.spell_stopped(side, Some(def.realm), difficulty) {
            events.push(BattleEvent::SpellCountered { side, spell });
        } else {
            let cast = Cast {
                spell,
                def: &def,
                kind,
                side,
                player,
                aim,
                pool,
            };
            self.count_cast();
            events.extend(self.apply_spell(&cast));
        }
        let ended = self.settle_cast();
        Ok(Casting { events, ended })
    }

    pub fn unit_cast(
        &mut self,
        unit: usize,
        spell: SpellId,
        aim: SpellAim,
        mana: u32,
    ) -> Result<Casting, BattleError> {
        let (def, kind, source, paid, pool) = self.check_unit_cast(unit, spell, aim, mana)?;
        let side = self.active;
        let player = self.player_of(side);
        let spell_save = self.pay_unit_cast(unit, spell, source, paid);
        let mut events = vec![BattleEvent::UnitSpellCast {
            unit,
            spell,
            mana: paid,
        }];
        let exempt = source == SpellSource::Ability
            && (f4x_def::rules::unit_effect::UnitEffect::Web.is_in(&def)
                || self.units[unit]
                    .sheet()
                    .abilities
                    .iter()
                    .filter_map(|&a| self.content.rules.abilities.try_get(a))
                    .any(|a| a.uncounterable));
        let difficulty = pool as u32 * self.dispel_percent_of(side, def.realm) / 100;
        let stopped = !exempt && self.spell_stopped(side, Some(def.realm), difficulty);
        if stopped {
            events.push(BattleEvent::SpellCountered { side, spell });
        } else {
            self.save_penalty = spell_save;
            self.spell_caster = Some(unit);
            let cast = Cast {
                spell,
                def: &def,
                kind,
                side,
                player,
                aim,
                pool,
            };
            self.count_cast();
            events.extend(self.apply_spell(&cast));
            self.save_penalty = 0;
            self.spell_caster = None;
        }
        let ended = self.settle_cast();
        Ok(Casting { events, ended })
    }

    fn count_cast(&mut self) {
        self.casts += 1;
        let content = self.content.clone();
        let rules = &content.rules;
        for magic in &mut self.magic {
            let Some(stopped) = &magic.time_stopped else {
                continue;
            };
            let casts = stopped.casts + self.casts;
            for known in &mut magic.spells {
                if let Some(&(spell, cost)) = stopped.costs.iter().find(|(s, _)| *s == known.spell)
                {
                    let def = rules.spells.get(spell);
                    known.cost = rules
                        .config
                        .time_stopped_price(spell, def, true, cost, casts);
                }
            }
        }
    }

    fn settle_cast(&mut self) -> Vec<BattleEvent> {
        self.save_penalty = 0;
        self.spell_caster = None;
        self.note_invisibility();
        self.settle()
    }

    pub fn mana_of(&self, side: Side) -> Option<HalfInt> {
        self.caster(side).map(|c| c.mana)
    }

    pub fn upkeep_of(&self, side: Side) -> Option<HalfInt> {
        self.caster(side).map(|c| c.upkeep)
    }
}
