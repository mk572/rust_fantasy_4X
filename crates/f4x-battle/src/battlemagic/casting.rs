//! A wizard's means and what spells do to units.

use crate::attack::roll_successes;
use f4x_def::half_int::HalfInt;
use f4x_def::id::PlayerId;
use f4x_def::rules::attack_nature::AttackNature;
use f4x_def::rules::damage_type::{DamageType, DamageTypes};
use f4x_def::rules::effects::DamageTraits;
use f4x_def::rules::immunity::effective_resistance;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::stats::{ModOp, Modifier, Source, Stat};
use f4x_def::rules::unit_effect::{UnitEffect, UnitEffects};
use f4x_def::rules::{Ability, RetortUnits, Rules, SpellId};
use rand::Rng;

use super::caster::BattleCaster;
use super::error::SpellError;
use crate::attack::{
    kill_figure, spell_attack, unblockable, Combatant, Damage, DefenderState, Mode, Volley,
};
use crate::battle::{Battle, BattleError, BattleEvent};
use crate::map::Pos;
use crate::side::Side;
use crate::unit::Resurrection;
use crate::unit::{BattleUnit, FieldBonus, Lasting, Sheet, Status};

pub fn damage_unit_with_spell(
    rules: &Rules,
    unit: &mut BattleUnit,
    bonus: FieldBonus,
    strength: i32,
    traits: &DamageTraits,
    nature: AttackNature,
    rng: &mut dyn Rng,
) -> Option<Damage> {
    let mut state = unit.defender_state(rules, bonus);
    let dmg = damage_state_with_spell(rules, &mut state, strength, traits, nature, rng)?;
    unit.set_from(&state);
    unit.record(dmg);
    Some(dmg)
}

pub fn damage_state_with_spell(
    rules: &Rules,
    state: &mut DefenderState,
    strength: i32,
    traits: &DamageTraits,
    nature: AttackNature,
    rng: &mut dyn Rng,
) -> Option<Damage> {
    if (nature.types.contains(DamageType::Magic) && state.immunities.has(DamageType::Magic))
        || state
            .immunities
            .stops(nature.types.with(DamageType::Ranged))
    {
        return None;
    }
    let volley = if traits.area && !traits.once_a_unit {
        Volley::Area
    } else if traits.decaying {
        Volley::Chain
    } else {
        Volley::Bolt
    };
    let spell = Combatant {
        strength,
        to_hit: traits.to_hit,
        mode: Mode::Ranged,
        nature: AttackNature {
            armor_piercing: traits.armor_piercing,
            ..nature
        },
        special: Default::default(),
        ..Combatant::default()
    };
    let dealt = spell_attack(&rules.battle, &spell, volley, state, rng);
    Some(if traits.for_good {
        dealt.all_gone()
    } else {
        dealt
    })
}

impl Battle {
    pub fn set_caster(&mut self, side: Side, caster: BattleCaster) {
        self.casters[side.index()] = Some(caster);
    }

    pub fn set_mana_budget(&mut self, side: Side, budget: Option<u32>) {
        if let Some(c) = self.casters[side.index()].as_mut() {
            c.budget = budget.map(|b| HalfInt::from_int(b.min(i32::MAX as u32 / 4) as i32));
        }
    }

    pub fn caster(&self, side: Side) -> Option<&BattleCaster> {
        self.casters[side.index()].as_ref()
    }

    pub fn check_caster(&self) -> Result<BattleCaster, BattleError> {
        if self.winner.is_some() {
            return Err(BattleError::Over);
        }
        let caster = self
            .caster(self.active)
            .ok_or(BattleError::Spell(SpellError::NoWizard))?;
        if caster.cast_this_turn {
            return Err(BattleError::Spell(SpellError::AlreadyCast));
        }
        Ok(*caster)
    }

    pub fn pay_for_spell(&mut self, skill: i32) -> HalfInt {
        let Some(caster) = self.casters[self.active.index()].as_mut() else {
            return HalfInt::default();
        };
        let mana = caster.mana_for(skill).min(caster.mana);
        caster.skill_left -= skill;
        caster.mana -= mana;
        if let Some(b) = caster.budget.as_mut() {
            *b = (*b - mana).max(HalfInt::default());
        }
        caster.cast_this_turn = true;
        mana
    }

    pub fn is_summon_square(&self, side: Side, cell: Pos) -> bool {
        let own_half = match side {
            Side::Attacker => cell.0 <= crate::map::GRID_W / 2,
            Side::Defender => cell.0 >= crate::map::GRID_W / 2,
        };
        own_half
            && self.map.enter_cost(cell, false).is_some()
            && !self.map.is_shut_tower(cell)
            && !self.is_occupied(cell)
    }

    pub fn first_summon_square(&self, side: Side) -> Option<Pos> {
        (0..crate::map::GRID_H)
            .flat_map(|y| (0..crate::map::GRID_W).map(move |x| (x, y)))
            .filter(|&c| self.is_summon_square(side, c))
            .min_by_key(|&(x, y)| {
                let edge = match side {
                    Side::Attacker => x,
                    Side::Defender => crate::map::GRID_W - 1 - x,
                };
                (edge, (y - crate::map::GRID_H / 2).abs(), y)
            })
    }

    pub(crate) fn raise_dead(&mut self, side: Side, id: usize) -> Vec<BattleEvent> {
        let percent = self.content.rules.battle.spells.raise_dead_figures_percent;
        let health = self.content.rules.battle.changes.raise_dead_health_percent;
        if health.is_some() && self.unit(id).is_some_and(|u| u.unhealable) {
            return Vec::new();
        }
        if !self.revive(side, id, false) {
            return Vec::new();
        }
        let figures = (self.units[id].figures_start * percent)
            .div_ceil(100)
            .max(1);
        if let Some(health) = health {
            let u = &mut self.units[id];
            let whole = u.hit_points();
            let mut state = u.defender_state(&self.content.rules, Default::default());
            // The health kept is rounded up.
            let kept = (whole * health as i32 + 99).div_euclid(100).max(1);
            let lost = whole - kept;
            crate::attack::unblockable(&mut state, lost);
            u.set_from(&state);
            u.unhealable = true;
            u.surged = true;
        } else {
            self.units[id].set_figures(figures);
        }
        self.units[id].resurrected = Some(Resurrection::Raised);
        vec![BattleEvent::Raised { unit: id }]
    }

    pub(crate) fn animate_dead(&mut self, side: Side, id: usize) -> Vec<BattleEvent> {
        let enemy = self.unit(id).is_some_and(|u| u.side != side);
        if !self.revive(side, id, true) {
            return Vec::new();
        }
        if let Some(bonus) = self.content.rules.battle.changes.animate_bonus {
            self.animate_unit(id, bonus);
            self.units[id].animated_enemy = enemy;
        }
        self.units[id].resurrected = Some(Resurrection::Animated);
        vec![BattleEvent::Raised { unit: id }]
    }

    /// What Animate Dead adds to a unit for the battle.
    pub(crate) fn animate_unit(&mut self, id: usize, bonus: i32) {
        let lasting = self.units[id].lasting().to_vec();
        let mut sheet = self.units[id].sheet().clone();
        let spell =
            crate::battlemagic::spell_type::BattleEffect::Animate.spell_in(&self.content.rules);
        if let Some(spell) = spell {
            let plus = self.content.rules.battle.combat_die.plus_percent;
            for (stat, bonus) in [
                (Stat::Melee, bonus),
                (Stat::Defense, bonus),
                (Stat::ToHit, bonus * plus),
            ] {
                sheet
                    .modifiers
                    .push(Modifier::new(stat, ModOp::Add, bonus, Source::Spell(spell)));
            }
        }
        sheet.abilities.push(Ability::new(71 /* weapon_immunity */));
        self.rebuild_unit(id, sheet, lasting);
    }

    fn revive(&mut self, side: Side, id: usize, animated: bool) -> bool {
        let Some(cell) = self.first_summon_square(side) else {
            return false;
        };
        let Some(source) = self.unit(id).and_then(|u| u.source) else {
            return false;
        };
        let Some(revival) = self.revival.get(&source) else {
            return false;
        };
        let facts = if animated {
            &revival.animated
        } else {
            &revival.raised
        };
        let mut unit = facts.build(side, &self.content.arc());
        self.overland.remove(&source);
        unit.source = Some(source);
        unit.id = id;
        unit.cell = cell;
        self.put_unit(id, unit);
        true
    }

    pub fn add_summoned(&mut self, side: Side, mut unit: BattleUnit, cell: Pos) -> usize {
        let id = self.units.len();
        unit.id = id;
        unit.side = side;
        unit.cell = cell;
        unit.source = None;
        unit.refill_moves();
        unit.attacked = false;
        unit.status = Status::Active;
        unit.bind(&self.content.arc());
        unit.set_wizards(self.wizards.clone());
        self.add_retort_bonuses(side, &mut unit);
        self.units.push(unit);
        self.note_invisibility();
        id
    }

    fn add_retort_bonuses(&self, side: Side, unit: &mut BattleUnit) {
        let rules = &self.content.rules;
        let Some(def) = unit.unit_id.and_then(|id| rules.units.try_get(id)) else {
            return;
        };
        let has = |s: Stat| def.has_attack(s);
        let mut sheet = unit.sheet().clone();
        for &r in &self.wizards[side.index()].retorts {
            let Some(row) = rules.retorts.try_get(r) else {
                continue;
            };
            for bonus in &row.battle {
                let away = side != Side::Defender || !self.wizards[side.index()].at_home;
                if bonus.units == RetortUnits::Heroes || (bonus.at_home && away) {
                    continue;
                }
                for (stat, value) in [
                    (Stat::Melee, bonus.melee),
                    (Stat::Ranged, bonus.ranged),
                    (Stat::Defense, bonus.defense),
                    (Stat::Resistance, bonus.resistance),
                    (Stat::ToHit, bonus.to_hit),
                ] {
                    let attack = matches!(stat, Stat::Melee | Stat::Ranged);
                    if value != 0 && (!attack || has(stat)) {
                        sheet.modifiers.push(Modifier::new(
                            stat,
                            ModOp::Add,
                            value,
                            Source::Retort(r),
                        ));
                    }
                }
            }
        }
        unit.set_sheet(sheet);
    }

    pub fn spell_damage(
        &mut self,
        target: usize,
        strength: i32,
        traits: &DamageTraits,
        nature: AttackNature,
    ) -> Option<Damage> {
        let bonus = self.field_bonus_for(&self.units[target]);
        let rng: &mut dyn Rng = &mut self.rng;
        damage_unit_with_spell(
            &self.content.rules,
            &mut self.units[target],
            bonus,
            strength,
            traits,
            nature,
            rng,
        )
    }

    pub fn roll(&mut self, sides: u32) -> u32 {
        use rand::RngExt;
        self.rng.random_range(1..=sides.max(1))
    }

    pub fn spell_slay(
        &mut self,
        target: usize,
        realm: Realm,
        modifier: i32,
        types: &[DamageType],
        below: Option<i32>,
    ) -> Option<Damage> {
        let unit = &self.units[target];
        if unit.is_immune_to(types, &self.content.rules) {
            return None;
        }
        let mut state = unit.defender_state(&self.content.rules, self.field_bonus_for(unit));
        let dmg = if let Some(limit) = below {
            let res = effective_resistance(state.resistance, &state.immunities, Some(realm));
            if res + modifier < limit {
                let all = state.hit_points();
                unblockable(&mut state, all)
            } else {
                Damage::default()
            }
        } else {
            let rng: &mut dyn Rng = &mut self.rng;
            let mut total = Damage::default();
            for _ in 0..state.figures {
                if state.resistance_failure(&self.content.rules.battle, Some(realm), modifier, rng)
                    > 0
                {
                    total += kill_figure(&mut state);
                }
            }
            total
        };
        self.units[target].set_from(&state);
        let dmg = dmg.all_gone();
        self.units[target].record(dmg);
        Some(dmg)
    }

    /// Destroys a unit, leaving nothing to heal or raise.
    pub fn destroy_unit(&mut self, target: usize) -> Damage {
        self.take_for_good(target, DefenderState::hit_points)
    }

    pub(super) fn take_for_good(
        &mut self,
        target: usize,
        amount: impl Fn(&DefenderState) -> i32,
    ) -> Damage {
        let u = &self.units[target];
        let mut state = u.defender_state(&self.content.rules, self.field_bonus_for(u));
        let amount = amount(&state);
        let dmg = unblockable(&mut state, amount).all_gone();
        self.units[target].set_from(&state);
        self.units[target].record(dmg);
        dmg
    }

    pub fn drain_life(&mut self, target: usize, modifier: i32, spell: SpellId) -> Option<Damage> {
        let unit = &self.units[target];
        if self.spares(unit, spell) {
            return None;
        }
        let mut state = unit.defender_state(&self.content.rules, self.field_bonus_for(unit));
        let rng: &mut dyn Rng = &mut self.rng;
        let amount = state.resistance_failure(
            &self.content.rules.battle,
            Some(Realm::Death),
            modifier - self.save_penalty,
            rng,
        );
        let dmg = unblockable(&mut state, amount).all_drained();
        self.units[target].set_from(&state);
        self.units[target].record(dmg);
        Some(dmg)
    }

    pub fn despair_dice(&self, side: Side, target: usize) -> i32 {
        let numbers = self.content.rules.battle.spells.wave_of_despair;
        let unit = &self.units[target];
        if unit.is_immune_to(&[DamageType::Cold, DamageType::Magic], &self.content.rules) {
            return 0;
        }
        let state = unit.defender_state(&self.content.rules, self.field_bonus_for(unit));
        let crowd = numbers.crowd + self.enemies_of(side).len() as i32;
        (numbers.pool / crowd.max(1) - numbers.less - state.resistance).max(0)
    }

    pub fn wave_of_despair(&mut self, side: Side) -> Vec<BattleEvent> {
        let die = self.content.rules.battle.combat_die;
        let dice: Vec<(usize, i32)> = self
            .enemies_of(side)
            .into_iter()
            .map(|t| (t, self.despair_dice(side, t)))
            .collect();
        let mut events = Vec::new();
        for (target, dice) in dice {
            let unit = &self.units[target];
            let mut state = unit.defender_state(&self.content.rules, self.field_bonus_for(unit));
            let hits = roll_successes(die, dice, die.lowest_hit(0), &mut self.rng);
            let dmg = unblockable(&mut state, hits).all_gone();
            if dmg.points > 0 {
                self.units[target].set_from(&state);
                self.units[target].record(dmg);
                events.extend(self.spell_events_for_damage(
                    target,
                    Some(dmg),
                    DamageTypes::of(&[DamageType::Cold]),
                ));
            }
        }
        events
    }

    pub fn spread_mud(&mut self, center: Pos) {
        let radius = self.rules().spells.mud_radius;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                self.map.make_mud((center.0 + dx, center.1 + dy));
            }
        }
    }

    pub fn spell_heal(&mut self, target: usize, points: i32) -> i32 {
        let healed = self.units[target].heal_points(points, false);
        if healed > 0 && self.amplified(self.units[target].side) {
            healed + self.units[target].heal_points(1, false)
        } else {
            healed
        }
    }

    pub fn change_sides(&mut self, target: usize, to: Side) {
        let for_good = self.taken_units_die;
        let u = &mut self.units[target];
        if u.side == to {
            return;
        }
        u.bound_from.get_or_insert(u.side);
        u.loses_for_good = for_good;
        u.side = to;
        u.end_moves();
        u.attacked = true;
    }

    pub fn return_unit(&mut self, target: usize) {
        let u = &mut self.units[target];
        if let Some(owner) = u.bound_from.take() {
            u.turned_from = None;
            u.loses_for_good = false;
            u.side = owner;
            u.end_moves();
            u.attacked = true;
        }
    }

    pub fn enchant_unit(
        &mut self,
        target: usize,
        spell: SpellId,
        caster: PlayerId,
        mods: &[Modifier],
        grants: &[Ability],
    ) {
        let web_hits = self.rules().web_hits;
        let unit = &mut self.units[target];
        let effects = UnitEffects::of(self.content.rules.spells.get(spell));
        unit.made_undead |= self.content.rules.spells.get(spell).makes_undead;
        let webbing = effects.contains(UnitEffect::Web);
        if webbing && unit.enchantments.contains(&spell) {
            unit.web_closes(web_hits);
            return;
        }
        if effects.contains(UnitEffect::BlackSleep) {
            unit.attacked = true;
        }
        unit.lasting_mut().push(Lasting {
            spell,
            caster,
            mods: mods.to_vec(),
            grants: grants.to_vec(),
        });
        if webbing {
            unit.web_closes(web_hits);
        }
        if effects.contains(UnitEffect::MysticSurge) && !unit.surged {
            self.surge(target, caster);
        }
    }

    pub fn rebuild_unit(&mut self, target: usize, sheet: Sheet, lasting: Vec<Lasting>) {
        let unit = &mut self.units[target];
        unit.set_sheet(sheet);
        *unit.lasting_mut() = lasting;
        let rules = &self.content.rules;
        let unit = &mut self.units[target];
        if !unit
            .effects(rules)
            .contains(f4x_def::rules::unit_effect::UnitEffect::Web)
        {
            unit.web_hits = 0;
        }
        // A unit left with no hit points is dead (`divergences.md` 45).
        if unit.hit_points() <= 0 && unit.is_active() {
            unit.kill();
            unit.status = crate::Status::Dead;
        }
    }

    pub fn spell_events_for_damage(
        &self,
        target: usize,
        dmg: Option<Damage>,
        types: DamageTypes,
    ) -> Vec<BattleEvent> {
        let mut events = Vec::new();
        match dmg {
            None => {
                let by = self.units[target]
                    .defender_state(
                        &self.content.rules,
                        self.field_bonus_for(&self.units[target]),
                    )
                    .immunities
                    .stopped_by(types.with(DamageType::Ranged));
                events.push(BattleEvent::SpellImmune { unit: target, by });
            }
            Some(d) => {
                events.push(BattleEvent::SpellDamaged {
                    unit: target,
                    dealt: d.points,
                    kills: d.kills,
                });
                if !self.units[target].is_active() {
                    events.push(BattleEvent::UnitDied { unit: target });
                }
            }
        }
        events
    }
}
