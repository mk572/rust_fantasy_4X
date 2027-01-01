//! Whether a spell may be aimed at a unit or square.

use f4x_def::id::PlayerId;
use f4x_def::map::Position;
use f4x_def::rules::damage_type::{DamageType, DamageTypes, RangedKind};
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
use crate::unit::{BattleUnit, Fate, LastingCurse, Status};
use f4x_def::rules::realm::Realm;
use f4x_def::rules::stacking::Stacking;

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
    pub fn check_aim(
        &self,
        side: Side,
        spell: SpellId,
        def: &SpellDef,
        kind: &SpellType,
        aim: SpellAim,
    ) -> Result<(), SpellError> {
        let (aim, circle) = match aim {
            SpellAim::UnitTo(id, circle) => (SpellAim::Unit(id), Some(circle)),
            other => (other, None),
        };
        if circle.is_some() && !matches!(kind, SpellType::Recall { .. }) {
            return Err(SpellError::Target(TargetError::WrongCircle));
        }
        match (def.battle_target(), aim) {
            (SpellTarget::None | SpellTarget::Battlefield, SpellAim::None) => {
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
                if !self.seen_by(side, id) {
                    return Err(SpellError::Target(TargetError::Unseen));
                }
                if matches!(kind, SpellType::Heal { all: false, .. })
                    && u.realm == Some(Realm::Death)
                {
                    return Err(SpellError::Target(TargetError::Deathly));
                }
                if let SpellType::Turn { bind, .. } = kind {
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
                    let circle = match circle {
                        Some(c) if circles.contains(&c) => c,
                        Some(_) => return Err(SpellError::Target(TargetError::WrongCircle)),
                        None if circles.len() > 1 => {
                            return Err(SpellError::Target(TargetError::NeedsCircle))
                        }
                        None => circles[0],
                    };
                    // A fight at the circle has nowhere to recall to (1.50 note 704).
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
                // Refused before it costs anything (`Combat_Spell_Target_Screen`).
                if let Some(save) = &def.save {
                    if u.is_immune_to(
                        &save_types(save, self.illusion_immunity_protects),
                        &self.content.rules,
                    ) {
                        return Err(SpellError::Target(TargetError::NotAffected));
                    }
                }
                if matches!(kind, SpellType::Enchant { .. }) {
                    if let Some(why) = self.kind_refusal(def, u) {
                        return Err(SpellError::Target(why));
                    }
                    self.check_stacking(self.player_of(side), spell, def, u)?;
                }
                if UnitEffect::Web.is_in(def) && u.flag(UnitFlag::NonCorporeal) {
                    return Err(SpellError::Target(TargetError::NonCorporeal));
                }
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
                if !self.confirmed && self.is_immune(u, def, kind) {
                    return Err(SpellError::Immune);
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

    fn kind_refusal(&self, def: &SpellDef, u: &BattleUnit) -> Option<TargetError> {
        let (mut unit_kind, undead) = self.source_kind(u).unwrap_or((UnitKind::Summoned, false));
        if unit_kind == UnitKind::Summoned && !u.is_fantastic() {
            unit_kind = UnitKind::Normal;
        }
        unit_only_refusal(&def.unit_only, unit_kind, undead || u.undead)
    }

    /// The units that `part`, one of the spells `whole` casts, is laid on when `whole` is aimed at none:
    /// for an enchantment all of the caster's side, for a curse every enemy it may be cast on.
    pub fn laid_on(&self, side: Side, whole: &SpellDef, part: SpellId) -> Option<Vec<usize>> {
        let def = self.content.rules.spells.get(part);
        if def.duration == f4x_def::rules::Duration::Instant {
            return None;
        }
        let kind = SpellType::of(part, def);
        if !matches!(kind, None | Some(SpellType::Enchant { .. })) {
            return None;
        }
        match (def.target, kind) {
            (SpellTarget::OwnUnit, _) => Some(self.active_units(side).map(|u| u.id).collect()),
            (SpellTarget::EnemyUnit, Some(kind)) => {
                let mut foes = self.enemies_of(side);
                foes.retain(|&id| {
                    let aim = SpellAim::Unit(id);
                    self.kind_refusal(whole, &self.units[id]).is_none()
                        && self.check_aim(side, part, def, &kind, aim).is_ok()
                });
                Some(foes)
            }
            _ => None,
        }
    }

    /// Whether the spell would do nothing to the unit, whatever the dice say.
    fn is_immune(&self, unit: &BattleUnit, def: &SpellDef, kind: &SpellType) -> bool {
        let pierces = def.death_immunity_exception && self.death_immunity_exceptions;
        let types = match kind {
            SpellType::Damage { types, .. } => *types,
            SpellType::Slay { types, .. } if !pierces => DamageTypes::of(types),
            SpellType::Rust => DamageTypes::of(&[DamageType::ChaosRealm]),
            SpellType::LifeDrain => DamageTypes::of(&[DamageType::Death]),
            _ => return false,
        };
        unit.is_immune_to_set(types, &self.content.rules)
    }

    pub fn check_stacking(
        &self,
        player: PlayerId,
        spell: SpellId,
        def: &SpellDef,
        unit: &BattleUnit,
    ) -> Result<(), SpellError> {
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
            && !(changes.animate_death_creatures && u.undead)
            && (own || !u.is_immune_to(&[DamageType::Magic], rules))
            // Death Immunity keeps a unit from rising as undead (1.50 notes 496, 498).
            && (changes.animate_death_creatures
                || !u.is_immune_to(&[DamageType::Death], rules))
            && self
                .source_kind(u)
                .is_some_and(|(kind, _)| kind != UnitKind::Hero)
    }

    pub fn can_raise(&self, side: Side, id: usize) -> bool {
        self.unit(id)
            .is_some_and(|u| !u.is_fantastic() && !u.undead)
            && self.can_animate(side, id)
    }
}

impl Battle {
    pub fn source_kind(&self, unit: &BattleUnit) -> Option<(UnitKind, bool)> {
        unit.source?;
        let kind = self.content.rules.units.get(unit.unit_id?).kind;
        Some((kind, unit.undead))
    }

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

    pub fn summon_circles_of(&self, player: PlayerId) -> Vec<Position> {
        self.side_of(player)
            .map(|s| self.summon_circles[s.index()].clone())
            .unwrap_or_default()
    }

    /// Whether what the player casts stays on its target after the battle, whatever tries to dispel it.
    pub fn lasts_for_good(&self, spell: SpellId, player: PlayerId) -> bool {
        self.content
            .rules
            .spells
            .get(spell)
            .lasting_under
            .is_some_and(|keeper| self.caster_has_global(player, keeper))
    }

    /// The curses that go with the unit when the battle is over, once each.
    pub(crate) fn lasting_curses(&self, u: &BattleUnit) -> Vec<LastingCurse> {
        let brought = &u.sheet().curses;
        let mut out = brought.clone();
        for l in u.lasting() {
            let own = self.player_of(u.sheet().home);
            let warps = UnitEffect::WarpCreature.is_in(self.content.rules.spells.get(l.spell));
            if l.caster == own || !self.lasts_for_good(l.spell, l.caster) {
                continue;
            }
            // The last casting holds what the ones before it did.
            out.retain(|c| c.curse.spell != l.spell);
            out.push(LastingCurse {
                curse: l.clone(),
                warps: if warps { u.warped.clone() } else { Vec::new() },
            });
        }
        out
    }

    pub fn caster_has_global(&self, player: PlayerId, spell: SpellId) -> bool {
        self.side_of(player)
            .is_some_and(|s| self.wizards[s.index()].globals.contains(&spell))
    }
}
