//! Whether a spell may be aimed at a unit or a square of a battle. The facts of the world that the
//! check needs (what a unit was overland, the wizard's circle and enchantments) were handed over with the facts
//! are in the battle (`Battle::summon_circles`, the wizard sheets, the units); everything about the units, squares and sides of the battle is decided here.
//!
//! Tests: `tests/it/c1_refusal.rs` (every refusal), `c10_magic.rs` (every spell at the aims it
//! takes).

use f4x_def::id::PlayerId;
use f4x_def::map::Position;
use f4x_def::rules::damage_type::{DamageType, RangedKind};
use f4x_def::rules::defs::{SpellDef, SpellSave, SpellTarget};
use f4x_def::rules::stacking::{stacking_refusal, unit_only_refusal, Carrier};
use f4x_def::rules::target_error::TargetError;
use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::{SpellId, UnitKind};

use super::caster::SpellAim;
use super::error::SpellError;
use super::spell_type::{may_be_thrown_at, slay_allows, CityWall, SpellType};
use crate::battle::Battle;
use crate::side::Side;
use crate::unit::{BattleUnit, Fate, Status};
use f4x_def::rules::realm::Realm;
use f4x_def::rules::stacking::Stacking;

/// The damage types a curse's target may be immune to: the spell's `save` types, less illusion when
/// illusion immunity does not protect.
pub fn save_types(save: &SpellSave, illusion_immunity_protects: bool) -> Vec<DamageType> {
    save.types
        .iter()
        .copied()
        .filter(|t| illusion_immunity_protects || *t != DamageType::Illusion)
        .collect()
}

impl From<Stacking> for SpellError {
    fn from(why: Stacking) -> Self {
        match why {
            Stacking::AlreadyEnchanted => Self::AlreadyEnchanted,
            Stacking::NotCumulative => Self::NotCumulative,
            Stacking::AlreadyAble => Self::AlreadyAble,
        }
    }
}

impl Battle {
    /// Whether the spell may be aimed here.
    pub fn check_aim(
        &self,
        side: Side,
        spell: SpellId,
        def: &SpellDef,
        kind: &SpellType,
        aim: SpellAim,
    ) -> Result<(), SpellError> {
        // A unit and the circle it goes to: checked as the unit, and the circle as part of Recall.
        let (aim, circle) = match aim {
            SpellAim::UnitTo(id, circle) => (SpellAim::Unit(id), Some(circle)),
            other => (other, None),
        };
        if circle.is_some() && !matches!(kind, SpellType::Recall { .. }) {
            return Err(SpellError::Target(TargetError::WrongCircle));
        }
        match (def.battle_target(), aim) {
            (SpellTarget::None | SpellTarget::Battlefield, SpellAim::None) => {
                // A spell on every enemy needs one it can touch.
                let hits = |ok: &dyn Fn(&BattleUnit) -> bool| {
                    self.units
                        .iter()
                        .any(|u| u.is_active() && u.side != side && ok(u))
                };
                match kind {
                    SpellType::Slay {
                        only, all: true, ..
                    } if !hits(&|u| slay_allows(*only, u)) => {
                        return Err(SpellError::Target(TargetError::NothingToHit));
                    }
                    SpellType::Damage { all: true, .. }
                        if !def.only_against.is_empty() && !hits(&|u| may_be_thrown_at(def, u)) =>
                    {
                        return Err(SpellError::Target(TargetError::NothingToHit));
                    }
                    _ => {}
                }
                if let SpellType::Field(f) = kind {
                    if self.has_field(side, *f) {
                        return Err(SpellError::AlreadyUp);
                    }
                }
                Ok(())
            }
            (SpellTarget::OwnCity, SpellAim::None) => match kind {
                // Only the defender, at its own city, and not what already stands.
                SpellType::CityWall(wall) if side == Side::Defender && self.map.is_city() => {
                    let up = match wall {
                        CityWall::Stone => self.map.is_fully_walled(),
                        CityWall::Fire => self.wall_of_fire,
                        CityWall::Darkness => self.wall_of_darkness,
                    };
                    if up {
                        Err(SpellError::AlreadyUp)
                    } else {
                        Ok(())
                    }
                }
                _ => Err(SpellError::Unsupported),
            },
            (SpellTarget::Tile, SpellAim::Tile(cell))
                if matches!(kind, SpellType::Disrupt | SpellType::SappingWall) =>
            {
                if self.map.has_wall(cell) {
                    Ok(())
                } else {
                    Err(SpellError::Target(TargetError::NoWall))
                }
            }
            (SpellTarget::Tile, SpellAim::Tile(cell)) if matches!(kind, SpellType::Vortex) => {
                if self.can_make_vortex(cell) {
                    Ok(())
                } else {
                    Err(SpellError::Target(TargetError::NoVortexRoom))
                }
            }
            (SpellTarget::Tile, SpellAim::Tile(cell))
                if matches!(kind, SpellType::EarthToMud | SpellType::CracksCall) =>
            {
                if self.map.is_playable(cell) {
                    Ok(())
                } else {
                    Err(SpellError::Target(TargetError::BadSquare))
                }
            }
            (SpellTarget::Tile, SpellAim::Tile(cell)) => {
                if self.active_units(side).count() >= self.max_side
                    || !self.is_summon_square(side, cell)
                {
                    return Err(SpellError::NoRoom);
                }
                Ok(())
            }
            (SpellTarget::AnyUnit, SpellAim::Unit(id)) if matches!(kind, SpellType::Raise) => {
                if self.active_units(side).count() >= self.max_side
                    || self.first_summon_square(side).is_none()
                {
                    return Err(SpellError::NoRoom);
                }
                if self.can_raise(side, id) {
                    Ok(())
                } else {
                    Err(SpellError::Target(TargetError::NothingToRaise))
                }
            }
            (SpellTarget::AnyUnit, SpellAim::Unit(id)) if matches!(kind, SpellType::Animate) => {
                if self.active_units(side).count() >= self.max_side
                    || self.first_summon_square(side).is_none()
                {
                    return Err(SpellError::NoRoom);
                }
                if self.can_animate(side, id) {
                    Ok(())
                } else {
                    Err(SpellError::Target(TargetError::NothingToAnimate))
                }
            }
            (
                target @ (SpellTarget::OwnUnit | SpellTarget::EnemyUnit | SpellTarget::AnyUnit),
                SpellAim::Unit(id),
            ) => {
                let u = self
                    .unit(id)
                    .filter(|u| u.is_active())
                    .ok_or(SpellError::Target(TargetError::NotInBattle))?;
                let own = u.side == side;
                if target == SpellTarget::OwnUnit && !own {
                    return Err(SpellError::Target(TargetError::NotYourUnit));
                }
                if target == SpellTarget::EnemyUnit && own {
                    return Err(SpellError::Target(TargetError::NotEnemyUnit));
                }
                // An invisible enemy that cannot be seen cannot be picked.
                if !self.seen_by(side, id) {
                    return Err(SpellError::Target(TargetError::Unseen));
                }
                // Death creatures, born so or undead, cannot be healed.
                if matches!(kind, SpellType::Heal { all: false, .. })
                    && u.realm == Some(Realm::Death)
                {
                    return Err(SpellError::Target(TargetError::Deathly));
                }
                if let SpellType::Turn { bind, .. } = kind {
                    // Binding takes fantastic creatures, Possession normal units and heroes.
                    if *bind && !u.is_fantastic() {
                        return Err(SpellError::Target(TargetError::CannotBind));
                    }
                    if !*bind && u.is_fantastic() {
                        return Err(SpellError::Target(TargetError::NotNormalUnit));
                    }
                    if u.bound_from.is_some() {
                        return Err(SpellError::Target(TargetError::AlreadyBound));
                    }
                    if self.active_units(side).count() >= self.max_side {
                        return Err(SpellError::NoRoom);
                    }
                }
                // Recall Hero takes one of the wizard's own heroes, and needs a place to send it.
                if let SpellType::Recall { anyone } = kind {
                    if !own {
                        return Err(SpellError::Target(TargetError::NotYourUnit));
                    }
                    if !anyone
                        && !self
                            .source_kind(u)
                            .is_some_and(|(kind, _)| kind == UnitKind::Hero)
                    {
                        return Err(SpellError::Target(TargetError::RecallOnlyHeroes));
                    }
                    let circles = self.summon_circles_of(self.player_of(side));
                    if circles.is_empty() {
                        return Err(SpellError::Target(TargetError::NoCircle));
                    }
                    // With several circles the wizard says which one the unit goes to.
                    let circle = match circle {
                        Some(c) if circles.contains(&c) => c,
                        Some(_) => return Err(SpellError::Target(TargetError::WrongCircle)),
                        None if circles.len() > 1 => {
                            return Err(SpellError::Target(TargetError::NeedsCircle))
                        }
                        None => circles[0],
                    };
                    // A fight at the circle itself has nowhere to recall to (1.50 note 704).
                    if self.site == Some(circle) {
                        return Err(SpellError::Target(TargetError::CircleHere));
                    }
                }
                if matches!(kind, SpellType::Channel) {
                    if let Some(why) = self.mutation_refusal(u) {
                        return Err(SpellError::Target(why));
                    }
                }
                if self.spares(u, spell) {
                    return Err(SpellError::Target(
                        if matches!(kind, SpellType::LifeDrain) {
                            TargetError::Deathly
                        } else {
                            TargetError::NotAffected
                        },
                    ));
                }
                // A curse the target is immune to is refused before it costs anything
                // (`Combat_Spell_Target_Screen`); the types it is stopped by are in the spell's
                // data (`save` in `spells.ron`: illusion for Sorcery, death for Death).
                if let Some(save) = &def.save {
                    if u.is_immune_to(
                        &save_types(save, self.illusion_immunity_protects),
                        &self.content.rules,
                    ) {
                        return Err(SpellError::Target(TargetError::NotAffected));
                    }
                }
                if matches!(kind, SpellType::Enchant { .. }) {
                    // A unit made in the battle has no source: a conjured creature.
                    let (unit_kind, undead) =
                        self.source_kind(u).unwrap_or((UnitKind::Summoned, false));
                    if let Some(why) =
                        unit_only_refusal(&def.unit_only, unit_kind, undead || u.undead)
                    {
                        return Err(SpellError::Target(why));
                    }
                    self.check_stacking(self.player_of(side), spell, def, u)?;
                }
                if UnitEffect::Web.is_in(def) && u.flag(UnitFlag::NonCorporeal) {
                    return Err(SpellError::Target(TargetError::NonCorporeal));
                }
                // Warp Wood needs a missile unit, whatever its kind, and a unit is warped once.
                if matches!(kind, SpellType::WarpWood)
                    && (u.ranged_kind != RangedKind::Missile || u.ammo <= 0)
                {
                    return Err(SpellError::Target(TargetError::NeedsMissile));
                }
                if matches!(kind, SpellType::Warp { .. }) && u.warp.is_some() {
                    return Err(SpellError::Target(TargetError::AlreadyWarped));
                }
                if !may_be_thrown_at(def, u) {
                    return Err(SpellError::Target(TargetError::NotAffected));
                }
                if let SpellType::Slay {
                    only, all: false, ..
                } = kind
                {
                    if !slay_allows(*only, u) {
                        return Err(SpellError::Target(TargetError::NotAffected));
                    }
                }
                Ok(())
            }
            _ => Err(SpellError::Target(TargetError::WrongTarget)),
        }
    }

    /// The refusals for a lasting spell on a unit that cannot take it: it has the spell
    /// already, one the spell is not cumulative with, or the ability by its nature
    /// (`spell/stacking.rs` has the same rules for the map).
    pub fn check_stacking(
        &self,
        player: PlayerId,
        spell: SpellId,
        def: &SpellDef,
        unit: &BattleUnit,
    ) -> Result<(), SpellError> {
        // A web that has been broken may be cast again; the curse that is left changes nothing.
        if UnitEffect::Web.is_in(def) && !unit.held_by_web(&self.content.rules) {
            return Ok(());
        }
        let carrier = Carrier {
            has_spell: &|id| unit.enchantments.contains(&id),
            has_ability: &|a| unit.has(a),
            effects: unit.effects(&self.content.rules),
        };
        match stacking_refusal(spell, def, &carrier, &|id| {
            self.caster_has_global(player, id)
        }) {
            Some(why) if !(why.is_pointless() && self.confirmed) => Err(why.into()),
            _ => Ok(()),
        }
    }

    /// Whether the dead unit may be raised as undead by `side`.
    pub fn can_animate(&self, side: Side, id: usize) -> bool {
        let Some(u) = self.unit(id) else {
            return false;
        };
        let changes = &self.content.rules.battle.changes;
        let rules = &self.content.rules;
        let own = u.side == side;
        u.status == Status::Dead
            && u.fate() != Fate::Gone
            && (own || changes.animate_foes)
            // With Death creatures allowed, a unit already undead is still not raised again.
            && !(changes.animate_death_creatures && u.undead)
            // A foe immune to magic is refused; the caster's own is not.
            && (own || !u.is_immune_to(&[DamageType::Magic], rules))
            // Death Immunity keeps a unit from rising as undead (1.50 notes 496, 498).
            && (changes.animate_death_creatures
                || !u.is_immune_to(&[DamageType::Death], rules))
            && self
                .source_kind(u)
                .is_some_and(|(kind, _)| kind != UnitKind::Hero)
    }

    /// Whether the dead unit may be raised whole (a normal unit, not a creature or undead).
    pub fn can_raise(&self, side: Side, id: usize) -> bool {
        self.unit(id)
            .is_some_and(|u| !u.is_fantastic() && !u.undead)
            && self.can_animate(side, id)
    }
}

impl Battle {
    /// The kind of the overland unit a battle unit was copied from, and whether it counts as undead
    /// there; `None` for a unit made in the battle (a conjured creature).
    pub fn source_kind(&self, unit: &BattleUnit) -> Option<(UnitKind, bool)> {
        unit.source?;
        let kind = self.content.rules.units.get(unit.unit_id?).kind;
        Some((kind, unit.undead))
    }

    /// Why the overland unit behind a battle unit cannot be mutated (Chaos Channels), if it cannot.
    pub fn mutation_refusal(&self, unit: &BattleUnit) -> Option<TargetError> {
        let Some((kind, undead)) = self.source_kind(unit) else {
            return Some(TargetError::NotNormalUnit);
        };
        if !(kind.is_normal() || kind == UnitKind::Hero) {
            return Some(TargetError::NotNormalUnit);
        }
        if undead {
            return Some(TargetError::Undead);
        }
        let mutated = self.content.rules.config.abilities.mutation.mutated;
        if unit.has(mutated) {
            return Some(TargetError::AlreadyMutated);
        }
        None
    }

    /// Every summoning circle of a player (several with `multiple_summoning_circles`).
    pub fn summon_circles_of(&self, player: PlayerId) -> Vec<Position> {
        self.side_of(player)
            .map(|s| self.summon_circles[s.index()].clone())
            .unwrap_or_default()
    }

    /// Whether the player keeps the global enchantment.
    pub fn caster_has_global(&self, player: PlayerId, spell: SpellId) -> bool {
        self.side_of(player)
            .is_some_and(|s| self.wizards[s.index()].globals.contains(&spell))
    }
}
