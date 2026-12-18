//! Instant overland spells that strike at a wizard or across the whole map: Drain
//! Power, Cruel Unminding, Subversion, Great Unsummoning, Death Wish and Earthquake. Each is a
//! hook the spell runs (`spell/cast.rs`); the targets they accept are checked by `check_target`.
//!
//! Where the original's help and code disagree the code is followed, except Subversion (see
//! `docs/archive/help-vs-implementation-conflicts.md`, rows B30 to B33).
//!
//! Tests: at the end of this file, `tests/it/c9_spell_strike.rs` and (Black Wind) `tests/it/c9_spell_unit.rs`.

use crate::player::PlayerId;
use crate::rules::unit_flag::UnitFlag;
use crate::rules::UnitKind;
use crate::spell::target_error::TargetError;
use crate::wizard::magic::{base_casting_skill, skill_points_for};
use crate::world::rng::GameRng;
use crate::world::{Event, World};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::resistance::resistance_failure;

/// The hook of the spells aimed straight at an opponent wizard.
pub const WIZARD_EFFECT: &str = "wizard_effect";

crate::hook::effect_enum! {
    /// What a spell with the `wizard_effect` hook does to the wizard it is aimed at: the argument
    /// of the hook (`Custom(name: "wizard_effect", args: ["drain_power"])`).
    pub enum WizardEffect in WIZARD_EFFECT;
    DrainPower = "drain_power",
    CruelUnminding = "cruel_unminding",
    SpellBlast = "spell_blast",
    Subversion = "subversion",
}

/// The hook of the spells that strike a city: the argument says which.
pub const CITY_STRIKE: &str = "city_strike";

crate::hook::effect_enum! {
    /// What a spell with the `city_strike` hook does to the city it is aimed at.
    pub enum CityStrike in CITY_STRIKE;
    Earthquake = "earthquake",
    CallTheVoid = "call_the_void",
}

/// The hook of the spells that kill across the whole map: the argument says which.
pub const WORLD_KILL: &str = "world_kill";

crate::hook::effect_enum! {
    /// What a spell with the `world_kill` hook does everywhere.
    pub enum WorldKill in WORLD_KILL;
    GreatUnsummoning = "great_unsummoning",
    DeathWish = "death_wish",
}

impl World {
    /// Drain Power: the victim loses 10 to 200 mana (not more than they have); returns what
    /// was taken.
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

    /// The mana Drain Power takes on average, before the victim's pool caps it.
    pub fn expected_drain(&self) -> f32 {
        let e = &self.content.rules.config.spell_effects;
        if let Some((flat, _)) = e.changes.drain {
            return flat as f32;
        }
        e.drain_rolls as f32 * (e.drain_die as f32 + 1.0) / 2.0
    }

    /// The skill Cruel Unminding takes on average from a wizard of casting skill `skill`, with the
    /// die of the rules (`unminding_die`).
    pub fn expected_unminding(rules: &crate::rules::Rules, skill: i32) -> f32 {
        let die = rules.config.spell_effects.unminding_die;
        (skill as f32 * (die as f32 + 1.0) / 2.0 / 100.0).max(1.0)
    }

    /// Cruel Unminding: the victim permanently loses 1 to `unminding_die` (10) percent of their
    /// casting skill (at least a point). Returns the skill lost.
    pub(crate) fn cruel_unminding(&mut self, victim: PlayerId, rng: &mut GameRng) -> i32 {
        let Some((mut wizard, rules)) = self.wizard_mut_with_rules(victim) else {
            return 0;
        };
        let bonus = wizard
            .view()
            .stat(rules, crate::rules::Stat::CastingSkill, 0);
        let skill = wizard.view().casting_skill(rules);
        let lost = (skill * rng.roll(rules.config.spell_effects.unminding_die) as i32 / 100).max(1);
        // The extra points the retorts give are not part of what the spell eats into.
        let target = (skill - lost - bonus).max(0);
        let mut sheet = wizard.get_mut::<crate::wizard::sheet::Skill>();
        sheet.points = sheet.points.min(skill_points_for(target, 0));
        let now = base_casting_skill(sheet.points, bonus);
        sheet.left = sheet.left.min(now);
        skill - now
    }

    /// Whether the spell, which harms units with a damage type (`harm_types`), spares the unit
    /// because the unit is immune to that type. The spells that are the original's exceptions
    /// to death immunity are not spared when the rule `death_immunity_exceptions` is on.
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

    /// The units on the map that the spell may touch, with the realm each is judged by.
    pub(crate) fn all_units_with_owner(&self) -> Vec<(hecs::Entity, PlayerId)> {
        let units = self.units();
        self.player_ids()
            .into_iter()
            .flat_map(|p| units.player_units(p).into_iter().map(move |u| (u, p)))
            .collect()
    }

    /// Slay the units `chosen` picks that fail a resistance check against `realm`. Returns how
    /// many died.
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

    /// Black Wind on one unit (the spell reaches every unit on the square through
    /// `TargetSel::UnitsOnChosenSquare`): it rolls a resistance check against death at -1 for
    /// each of its figures, and each failure costs it one figure's hit points. Returns whether
    /// the unit died.
    pub(crate) fn black_wind_unit(&mut self, unit: hecs::Entity, rng: &mut GameRng) -> bool {
        use crate::unit::Hurt;
        let units = self.units();
        let spell = self.content.rules.spells.id_numbered(186 /* black_wind */);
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

    /// Whether a spell is aimed at a square and hits what stands on it, in a city or not: any
    /// spell with an effect on `TargetSel::UnitsOnChosenSquare` (Black Wind, Ice Storm, Fire
    /// Storm). Such a spell needs an enemy unit on the square to be cast.
    pub fn is_square_spell(&self, spell: crate::rules::SpellId) -> bool {
        self.content
            .rules
            .spells
            .get(spell)
            .effects
            .iter()
            .any(|e| e.target == crate::rules::effects::TargetSel::UnitsOnChosenSquare)
    }

    /// Whether Lycanthropy may be cast on the unit: a normal unit that is no construct (ships are
    /// constructs) and not undead.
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

    /// Lycanthropy: the unit becomes Werewolves for good, starting again from no experience. It
    /// keeps the damage it has taken and, unless the rules clear them
    /// (`lycanthropy_clears`), its spells. Returns what it was and what it is.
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
            // More damage than the new body can take: it is left on its last hit point. The
            // one exception to "no hit points, no unit" (`divergences.md` 45): this replaces a
            // unit with another and does not end an effect.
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

    /// Great Unsummoning: every fantastic creature on both planes, the caster's too, must resist
    /// at -2 or be banished.
    pub(crate) fn great_unsummoning(&mut self, caster: PlayerId, rng: &mut GameRng) -> u32 {
        let own = self
            .content
            .rules
            .config
            .spell_effects
            .unsummoning_strikes_own;
        let spell = self
            .content
            .rules
            .spells
            .id_numbered(74 /* great_unsummoning */);
        self.slay_units(
            Realm::Sorcery,
            self.content.rules.config.spell_effects.unsummoning_modifier,
            rng,
            spell,
            move |w, u, owner| (own || owner != caster) && w.units().unit_realm(u).is_some(),
        )
    }

    /// Death Wish: every normal unit of the other wizards must resist or die.
    pub(crate) fn death_wish(&mut self, caster: PlayerId, rng: &mut GameRng) -> u32 {
        let spell = self.content.rules.spells.id_numbered(198 /* death_wish */);
        self.slay_units(Realm::Death, 0, rng, spell, |w, u, owner| {
            owner != caster
                && w.units().unit_realm(u).is_none()
                && w.units().unit_def(u).is_some_and(|d| d.kind.is_normal())
        })
    }

    /// Earthquake: every unit in the city that neither flies nor has no body has a one in four
    /// chance of dying, and each building a 15 percent chance of falling (unless another needs
    /// it). Returns the units and buildings lost, or why nothing was shaken.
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

    /// Tremors in a city: each unit that neither flies nor lacks a body dies with `unit_percent`,
    /// each building falls with `building_percent`. Returns the units and buildings lost; for
    /// something that is not a city (no owner, no square, no buildings) nothing is touched and
    /// it says so, instead of shaking half of it.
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

/// Why a city could not be shaken (Earthquake, Nature's Wrath).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShakeError {
    /// The entity has no square or no buildings: it is not a city.
    NotACity,
}

#[cfg(test)]
mod tests {
    use crate::player::PlayerId;
    use crate::world::rng::GameRng;
    use crate::world::testutil::fresh;
    use f4x_def::half_int::HalfInt;

    /// The averages the AI weighs the curses by (task 893) are those of the rolls: Drain Power's
    /// over many casts on a full pool, Cruel Unminding's over many casts on a fresh skill.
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
        // Each cast on the skill the wizard starts with.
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
