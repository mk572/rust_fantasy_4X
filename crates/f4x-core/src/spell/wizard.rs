//! Instant spells that strike at a wizard or the whole map.

use crate::player::PlayerId;
use crate::rules::unit_flag::UnitFlag;
use crate::rules::UnitKind;
use crate::spell::target_error::TargetError;
use crate::wizard::magic::{base_casting_skill, skill_points_for};
use crate::world::rng::GameRng;
use crate::world::{Event, World};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::effects::{Effect, TargetSel};
use f4x_def::rules::realm::Realm;
use f4x_def::rules::resistance::resistance_failure;
use f4x_def::rules::stats::Stat;
use f4x_def::rules::unit_effect::UnitEffect;

pub const WIZARD_EFFECT: &str = "wizard_effect";

crate::hook::effect_enum! {
    pub enum WizardEffect in WIZARD_EFFECT;
    DrainPower = "drain_power",
    CruelUnminding = "cruel_unminding",
    SpellBlast = "spell_blast",
    Subversion = "subversion",
}

pub const CITY_STRIKE: &str = "city_strike";

crate::hook::effect_enum! {
    pub enum CityStrike in CITY_STRIKE;
    Earthquake = "earthquake",
    CallTheVoid = "call_the_void",
    DivineJudgement = "divine_judgement",
    Disillusion = "disillusion",
}

pub const WORLD_KILL: &str = "world_kill";

crate::hook::effect_enum! {
    pub enum WorldKill in WORLD_KILL;
    GreatUnsummoning = "great_unsummoning",
    DeathWish = "death_wish",
}

impl World {
    pub(crate) fn drain_power(&mut self, victim: PlayerId, rng: &mut GameRng) -> HalfInt {
        if let Some((flat, percent)) = self.content.rules.config.spell_effects.changes.drain {
            let Some(t) = self.treasury_mut(victim) else {
                return HalfInt::ZERO;
            };
            let have = t.mana.max(HalfInt::ZERO);
            let wanted = flat + have.floor() * percent as i32 / 100;
            let taken = HalfInt::from_int(wanted).min(have);
            t.mana -= taken;
            return taken;
        }
        let wanted = HalfInt::from_int(
            (0..self.content.rules.config.spell_effects.drain_rolls)
                .map(|_| rng.roll(self.content.rules.config.spell_effects.drain_die) as i32)
                .sum(),
        );
        let Some(t) = self.treasury_mut(victim) else {
            return HalfInt::ZERO;
        };
        let taken = wanted.min(t.mana.max(HalfInt::ZERO));
        t.mana -= taken;
        taken
    }

    pub fn expected_drain(&self) -> f32 {
        let e = &self.content.rules.config.spell_effects;
        if let Some((flat, _)) = e.changes.drain {
            return flat as f32;
        }
        e.drain_rolls as f32 * (e.drain_die as f32 + 1.0) / 2.0
    }

    pub fn expected_unminding(rules: &crate::rules::Rules, skill: i32) -> f32 {
        let die = rules.config.spell_effects.unminding_die;
        (skill as f32 * (die as f32 + 1.0) / 2.0 / 100.0).max(1.0)
    }

    pub(crate) fn cruel_unminding(&mut self, victim: PlayerId, rng: &mut GameRng) -> i32 {
        let Some((mut wizard, rules)) = self.wizard_mut_with_rules(victim) else {
            return 0;
        };
        let bonus = wizard
            .view()
            .stat(rules, crate::rules::Stat::CastingSkill, 0);
        let skill = wizard.view().casting_skill(rules);
        let lost = (skill * rng.roll(rules.config.spell_effects.unminding_die) as i32 / 100).max(1);
        let target = (skill - lost - bonus).max(0);
        let mut sheet = wizard.get_mut::<crate::wizard::sheet::Skill>();
        sheet.points = sheet.points.min(skill_points_for(target, 0));
        let now = base_casting_skill(sheet.points, bonus);
        sheet.left = sheet.left.min(now);
        skill - now
    }

    pub(crate) fn spell_spares_unit(
        &self,
        unit: hecs::Entity,
        spell: crate::rules::SpellId,
    ) -> bool {
        let def = self.content.rules.spells.get(spell);
        let types = def.harmful_types(
            self.settings.rules.death_immunity_exceptions,
            self.settings.rules.magic_immunity_exceptions,
        );
        let units = self.units();
        f4x_def::rules::immunity::Immunities::of(
            &units.unit_abilities(unit),
            &units.unit_enchantment_ids(unit),
            &self.content.rules,
        )
        .meets(types)
    }

    pub(crate) fn all_units_with_owner(&self) -> Vec<(hecs::Entity, PlayerId)> {
        let units = self.units();
        self.player_ids()
            .into_iter()
            .flat_map(|p| units.player_units(p).into_iter().map(move |u| (u, p)))
            .collect()
    }

    fn slay_units(
        &mut self,
        realm: Realm,
        modifier: i32,
        rng: &mut GameRng,
        spell: Option<crate::rules::SpellId>,
        chosen: impl Fn(&World, hecs::Entity, PlayerId) -> bool,
    ) -> u32 {
        let mut slain = 0;
        for (unit, owner) in self.all_units_with_owner() {
            if !chosen(self, unit, owner) {
                continue;
            }
            if self.units().unit_protected_from(unit, Some(realm))
                || spell.is_some_and(|s| self.spell_spares_unit(unit, s))
            {
                continue;
            }
            let resistance = self.units().unit_resistance_against(unit, Some(realm));
            if resistance_failure(&self.content.rules.battle, resistance, modifier, rng) > 0 {
                self.remove_unit(unit, crate::hero::Fate::Slain);
                slain += 1;
            }
        }
        slain
    }

    pub(crate) fn black_wind_unit(&mut self, unit: hecs::Entity, rng: &mut GameRng) -> bool {
        use crate::unit::Hurt;
        let units = self.units();
        let spell = UnitEffect::BlackWind.spell_in(&self.content.rules);
        if units.unit_protected_from(unit, Some(Realm::Death))
            || spell.is_some_and(|s| self.spell_spares_unit(unit, s))
        {
            return false;
        }
        let figures = units.unit_stat(unit, crate::rules::Stat::Figures).max(1);
        let hits_each = units.unit_stat(unit, crate::rules::Stat::MaxHp).max(0) as u32;
        let resistance = units.unit_resistance_against(unit, Some(Realm::Death));
        let (left, _) = units.unit_hits(unit);
        let failed = (0..figures)
            .filter(|_| {
                resistance_failure(
                    &self.content.rules.battle,
                    resistance,
                    self.content.rules.config.spell_effects.black_wind_modifier,
                    rng,
                ) > 0
            })
            .count() as u32;
        let damage = failed * hits_each;
        if damage >= left {
            self.remove_unit(unit, crate::hero::Fate::Slain);
            return true;
        }
        if damage > 0 {
            let hurt = self.ecs.get::<&Hurt>(unit).map_or(0, |h| h.0);
            self.put(unit, Hurt(hurt + damage));
        }
        false
    }

    pub fn is_square_spell(&self, spell: crate::rules::SpellId) -> bool {
        self.content
            .rules
            .spells
            .get(spell)
            .effects
            .iter()
            .any(|e| e.target == crate::rules::effects::TargetSel::UnitsOnChosenSquare)
    }

    pub fn check_become_werewolf(&self, unit: hecs::Entity) -> Result<(), TargetError> {
        let units = self.units();
        let def = units.unit_def(unit).ok_or(TargetError::WrongTarget)?;
        match def.kind {
            UnitKind::Normal => {}
            UnitKind::Hero => return Err(TargetError::Hero),
            UnitKind::Summoned => return Err(TargetError::Summoned),
            UnitKind::Construct | UnitKind::Ship => return Err(TargetError::Construct),
            UnitKind::Undead => return Err(TargetError::NotNormalUnit),
        }
        if def.realm.is_some() {
            return Err(TargetError::NotNormalUnit);
        }
        if units.unit_counts_as_undead(unit) {
            return Err(TargetError::Undead);
        }
        if units.unit_is_mutated(unit) {
            return Err(TargetError::AlreadyMutated);
        }
        if self
            .content
            .rules
            .units
            .try_get(self.content.rules.config.spell_effects.werewolves)
            .is_none()
        {
            return Err(TargetError::WrongTarget);
        }
        Ok(())
    }

    pub(crate) fn lycanthropy(
        &mut self,
        unit: hecs::Entity,
    ) -> Option<(crate::rules::UnitId, crate::rules::UnitId)> {
        if self.check_become_werewolf(unit).is_err() {
            return None;
        }
        let to = self
            .content
            .rules
            .units
            .try_get(self.content.rules.config.spell_effects.werewolves)
            .map(|_| self.content.rules.config.spell_effects.werewolves)?;
        let from = self.ecs.get::<&crate::unit::Unit>(unit).ok()?.0;
        self.put(unit, crate::unit::Unit(to));
        self.strip::<crate::unit::Experience>(unit);
        let clears = self
            .content
            .rules
            .config
            .spell_effects
            .lycanthropy_clears
            .clone();
        if !clears.spells.is_empty() {
            crate::spell::instance::remove_on(
                &mut self.ecs,
                crate::spell::instance::SpellTarget::Unit(unit),
                |s, _| clears.spells.contains(&s),
            );
        }
        if clears.weapon_quality {
            self.strip::<crate::unit::WeaponQuality>(unit);
        }
        if !clears.abilities.is_empty() {
            if let Ok(mut list) = self
                .ecs
                .get::<&mut crate::spell::temp_effect::TempEffects>(unit)
            {
                list.0.retain(|t| {
                    !matches!(&t.kind, crate::spell::temp_effect::TempKind::Grant(a)
                        if clears.abilities.contains(a))
                });
            }
        }
        let (left, _) = self.units().unit_hits(unit);
        if left == 0 {
            // The one exception to "no hit points, no unit" (`divergences.md` 45).
            let max = self
                .units()
                .unit_stat(unit, crate::rules::Stat::MaxHp)
                .max(0) as u32
                * self
                    .units()
                    .unit_stat(unit, crate::rules::Stat::Figures)
                    .max(0) as u32;
            self.put(unit, crate::unit::Hurt(max.saturating_sub(1)));
        }
        Some((from, to))
    }

    pub(crate) fn great_unsummoning(&mut self, caster: PlayerId, rng: &mut GameRng) -> u32 {
        let own = self
            .content
            .rules
            .config
            .spell_effects
            .unsummoning_strikes_own;
        let spell = WorldKill::GreatUnsummoning.spell_in(&self.content.rules);
        self.slay_units(
            Realm::Sorcery,
            self.content.rules.config.spell_effects.unsummoning_modifier,
            rng,
            spell,
            move |w, u, owner| (own || owner != caster) && w.units().unit_realm(u).is_some(),
        )
    }

    /// Every unit of the player that fails its save takes a blow as large as itself; only what
    /// blunts damage keeps it alive.
    /// The saving rolls beyond the first that this wizard's enchantments ask of the units of others.
    fn more_saves_against(&self, caster: PlayerId) -> i32 {
        let rules = &self.content.rules;
        let kept = rules
            .spells
            .iter()
            .filter(|&(s, _)| self.has_global(caster, s));
        kept.flat_map(|(_, d)| &d.effects)
            .filter(|r| r.target == TargetSel::AllEnemyUnits)
            .filter_map(|r| match r.effect {
                Effect::Modify {
                    stat: Stat::SaveRolls,
                    value,
                    ..
                } => Some(value.floor()),
                _ => None,
            })
            .sum::<i32>()
            .max(0)
    }

    pub(crate) fn divine_judgement(
        &mut self,
        caster: PlayerId,
        victim: PlayerId,
        spell: crate::rules::SpellId,
        rng: &mut GameRng,
    ) -> u32 {
        let modifier = self.content.rules.config.spell_effects.judgement_modifier;
        let blocked = self.content.rules.battle.invulnerability_block.max(0) as u32;
        let rolls = 1 + self.more_saves_against(caster);
        let mut slain = 0;
        for (unit, owner) in self.all_units_with_owner() {
            if owner != victim
                || self.units().unit_protected_from(unit, Some(Realm::Life))
                || self.spell_spares_unit(unit, spell)
            {
                continue;
            }
            let units = self.units();
            let resistance = units.unit_resistance_against(unit, Some(Realm::Life));
            let invulnerable = units.unit_enchantment_ids(unit).into_iter().any(|s| {
                f4x_def::rules::unit_effect::UnitEffects::of(self.content.rules.spells.get(s))
                    .contains(f4x_def::rules::unit_effect::UnitEffect::Invulnerability)
            });
            let (left, whole) = units.unit_hits(unit);
            let battle = &self.content.rules.battle;
            if !(0..rolls).any(|_| resistance_failure(battle, resistance, modifier, rng) > 0) {
                continue;
            }
            let blow = whole.saturating_sub(if invulnerable { blocked } else { 0 });
            if blow >= left {
                self.remove_unit(unit, crate::hero::Fate::Slain);
                slain += 1;
            } else {
                self.hurt_directly(unit, blow);
            }
        }
        slain
    }

    /// Ends the enchantments the owner of the city keeps on it; how many there were.
    /// Each enchantment the city's owner keeps on it is put to a dispel of `strength`.
    pub(crate) fn disillusion(
        &mut self,
        city: hecs::Entity,
        by: PlayerId,
        strength: u32,
        rng: &mut GameRng,
    ) -> u32 {
        let Some(owner) = self.economy().city_owner(city) else {
            return 0;
        };
        let own: Vec<_> = self
            .economy()
            .city_spells(city)
            .into_iter()
            .filter(|&(_, caster)| caster == owner)
            .collect();
        let (_, gone) = self.dispel_list(own, strength, by, false, rng);
        for &(spell, caster) in &gone {
            self.remove_city_enchantment(city, spell, caster);
        }
        self.note_production_change(city);
        gone.len() as u32
    }

    pub(crate) fn death_wish(&mut self, caster: PlayerId, rng: &mut GameRng) -> u32 {
        let spell = WorldKill::DeathWish.spell_in(&self.content.rules);
        self.slay_units(Realm::Death, 0, rng, spell, |w, u, owner| {
            owner != caster
                && w.units().unit_realm(u).is_none()
                && w.units().unit_def(u).is_some_and(|d| d.kind.is_normal())
        })
    }

    pub(crate) fn earthquake(
        &mut self,
        city: hecs::Entity,
        rng: &mut GameRng,
    ) -> Result<Event, ShakeError> {
        let floating = self
            .content
            .rules
            .config
            .spell_effects
            .changes
            .earthquake_spares_floating
            && self
                .economy()
                .city_has_effect(city, crate::spell::city::CityEffect::FlyingFortress);
        if floating {
            return Ok(Event::EarthquakeStruck {
                city,
                units_lost: 0,
                buildings_lost: 0,
            });
        }
        self.mark_struck_outpost(city);
        let (units_lost, buildings_lost) = self.shake_city(
            city,
            self.content
                .rules
                .config
                .spell_effects
                .earthquake_unit_percent,
            self.content
                .rules
                .config
                .spell_effects
                .earthquake_building_percent,
            rng,
        )?;
        Ok(Event::EarthquakeStruck {
            city,
            units_lost,
            buildings_lost,
        })
    }

    pub(crate) fn shake_city(
        &mut self,
        city: hecs::Entity,
        unit_percent: u32,
        building_percent: u32,
        rng: &mut GameRng,
    ) -> Result<(u32, u32), ShakeError> {
        let at = self
            .ecs
            .get::<&crate::map::Position>(city)
            .map(|p| *p)
            .map_err(|_| ShakeError::NotACity)?;
        let built: Vec<_> = self
            .ecs
            .get::<&crate::city::economy::Buildings>(city)
            .map(|b| b.0.clone())
            .map_err(|_| ShakeError::NotACity)?;
        let mut units_lost = 0;
        for unit in self.units().units_at(at) {
            let units = self.units();
            let flies = units
                .unit_def(unit)
                .is_some_and(|d| d.movement == crate::rules::MovementType::Flying);
            if flies
                || units.unit_has_flag(unit, UnitFlag::Flies)
                || units.unit_has_flag(unit, UnitFlag::NonCorporeal)
            {
                continue;
            }
            if rng.roll(100) <= unit_percent {
                self.remove_unit(unit, crate::hero::Fate::Slain);
                units_lost += 1;
            }
        }
        let mut buildings_lost = 0;
        for b in built {
            if rng.roll(100) <= building_percent && self.destroy_building(city, b).is_ok() {
                buildings_lost += 1;
            }
        }
        Ok((units_lost, buildings_lost))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShakeError {
    NotACity,
}

#[cfg(test)]
mod tests {
    use crate::player::PlayerId;
    use crate::world::rng::GameRng;
    use crate::world::testutil::fresh;
    use f4x_def::half_int::HalfInt;

    #[test]
    fn the_expected_drain_and_unminding_are_the_mean_of_the_rolls() -> Result<(), String> {
        let victim = PlayerId(1);
        let mut w = fresh(2, 7)?;
        let mut rng = GameRng::new(5);
        let casts = 2000;
        let (mut drained, mut unminded) = (0.0, 0.0);
        let skill = w
            .wizard(victim)
            .map(|m| m.casting_skill(&w.content().rules))
            .ok_or("a wizard")?;
        for _ in 0..casts {
            w.treasury_mut(victim).ok_or("a treasury")?.mana = HalfInt::from_int(100_000);
            drained += w.drain_power(victim, &mut rng).as_f32();
        }
        let minds = 200;
        for _ in 0..minds {
            let mut copy = fresh(2, 7)?;
            unminded += copy.cruel_unminding(victim, &mut rng) as f32;
        }
        let (drain, unmind) = (drained / casts as f32, unminded / minds as f32);
        let want_drain = w.expected_drain();
        assert!(
            (drain - want_drain).abs() < want_drain * 0.05,
            "{drain} {want_drain}"
        );
        let want_unmind = crate::world::World::expected_unminding(&w.content.rules, skill);
        assert!(
            (unmind - want_unmind).abs() < want_unmind * 0.15 + 0.5,
            "{unmind} {want_unmind} (skill {skill})"
        );
        Ok(())
    }
}
