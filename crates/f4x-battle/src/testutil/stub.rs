//! The world as a spell's checks see it, stubbed (`docs/f4x-battle-test-design.md`, "What the crate's
//! tests can and cannot use"): every answer is a field a test sets. It holds no rule: it answers
//! questions, the battle decides. What the real world answers is core's test.

use std::collections::BTreeMap;

use f4x_def::id::PlayerId;
use f4x_def::map::Position;
use f4x_def::rules::target_error::TargetError;
use f4x_def::rules::{Modifier, SpellId, UnitKind};

use crate::battlemagic::aim::AimWorld;
use crate::battlemagic::spell::CastWorld;
use crate::unit::BattleUnit;

#[derive(Debug, Clone, Default)]
pub struct StubWorld {
    /// The kind of the overland unit behind each battle unit (by battle id), and whether it is
    /// undead there. A unit not listed was made in the battle.
    pub source_kinds: BTreeMap<usize, (UnitKind, bool)>,
    /// Why the overland unit behind a battle unit (by id) cannot be mutated.
    pub mutation_refusals: BTreeMap<usize, TargetError>,
    /// Each player's summoning circles.
    pub circles: BTreeMap<PlayerId, Vec<Position>>,
    /// The global enchantments each player keeps.
    pub globals: Vec<(PlayerId, SpellId)>,
    /// The caster has confirmed a cast that would do nothing.
    pub confirmed: bool,
    /// The rule setting: illusion immunity protects against curses with a save.
    pub illusion_immunity_protects: bool,
    /// What the unit's overland state adds to an enchantment's bonuses.
    pub extra_mods: Vec<Modifier>,
}

impl StubWorld {
    /// The world a cast of the battle asks (`Battle::apply_spell`).
    pub fn cast_world(&self) -> CastWorld {
        CastWorld {
            illusion_immunity_protects: self.illusion_immunity_protects,
            extra_mods: self.extra_mods.clone(),
        }
    }

    /// The overland unit behind every unit of a battle is of the kind its definition says, and
    /// undead as the battle unit is: the world a battle of real overland units would answer.
    pub fn sourced(battle: &crate::battle::Battle) -> StubWorld {
        let mut world = StubWorld::default();
        for u in &battle.units {
            if let Some(id) = u.unit_id {
                let kind = battle.content.rules.units.get(id).kind;
                world.source_kinds.insert(u.id, (kind, u.undead));
            }
        }
        world
    }
}

impl AimWorld for StubWorld {
    fn source_kind(&self, unit: &BattleUnit) -> Option<(UnitKind, bool)> {
        self.source_kinds.get(&unit.id).copied()
    }

    fn mutation_refusal(&self, unit: &BattleUnit) -> Option<TargetError> {
        self.mutation_refusals.get(&unit.id).copied()
    }

    fn summon_point(&self, player: PlayerId) -> Option<Position> {
        self.circles.get(&player).and_then(|c| c.first().copied())
    }

    fn summon_circles(&self, player: PlayerId) -> Vec<Position> {
        self.circles.get(&player).cloned().unwrap_or_default()
    }

    fn caster_has_global(&self, player: PlayerId, spell: SpellId) -> bool {
        self.globals.contains(&(player, spell))
    }

    fn confirmed(&self) -> bool {
        self.confirmed
    }

    fn illusion_immunity_protects(&self) -> bool {
        self.illusion_immunity_protects
    }
}
