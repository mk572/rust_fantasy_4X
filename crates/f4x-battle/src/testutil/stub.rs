//! The world as a spell's checks see it, stubbed (`docs/f4x-battle-test-design.md`, "What the crate's
//! tests can and cannot use"): every answer is a field a test sets. It holds no rule: it answers
//! questions, the battle decides. What the real world answers is core's test.

use std::collections::BTreeMap;

use f4x_def::id::PlayerId;
use f4x_def::map::Position;
use f4x_def::rules::{SpellId, UnitKind};

use crate::battle::Battle;

/// What a test says about the game around a battle. The battle holds these facts itself now (task 940):
/// [`StubWorld::install`] puts them into it before a command.
#[derive(Debug, Clone, Default)]
pub struct StubWorld {
    /// The battle units (by id) that were copied from an overland unit, and whether that unit is
    /// undead there (its kind is the one of the unit's definition). A unit not listed was made in
    /// the battle.
    pub source_kinds: BTreeMap<usize, (UnitKind, bool)>,
    /// Each player's summoning circles.
    pub circles: BTreeMap<PlayerId, Vec<Position>>,
    /// The global enchantments each player keeps.
    pub globals: Vec<(PlayerId, SpellId)>,
    /// The caster has confirmed a cast that would do nothing.
    pub confirmed: bool,
    /// The rule setting: illusion immunity protects against curses with a save.
    pub illusion_immunity_protects: bool,
}

impl StubWorld {
    /// The overland unit behind every unit of a battle is of the kind its definition says, and
    /// undead as the battle unit is: the world a battle of real overland units would answer.
    pub fn sourced(battle: &Battle) -> StubWorld {
        let mut world = StubWorld::default();
        // A battle that was set up before already says which of its units came from the world:
        // the others were made in the fight.
        let told = battle.units.iter().any(|u| u.source.is_some());
        for u in battle.units.iter().filter(|u| !told || u.source.is_some()) {
            if let Some(id) = u.unit_id {
                let kind = battle.content.rules.units.get(id).kind;
                world.source_kinds.insert(u.id, (kind, u.undead));
            }
        }
        world
    }

    /// Put what the test says into the battle: the units' sources, the circles, the global
    /// enchantments of the wizards, the confirmation and the setting.
    pub fn install(&self, b: &mut Battle) {
        for (&id, &(_, undead)) in &self.source_kinds {
            if let Some(u) = b.units.get_mut(id) {
                u.source = Some(id);
                u.undead = undead;
            }
        }
        // What each unit is when a spell brings it back: the unit as it is made.
        for u in &b.units {
            let (Some(source), Some(unit_id)) = (u.source, u.unit_id) else {
                continue;
            };
            let raised = crate::battle::facts::UnitFacts {
                sheet: u.sheet().clone(),
                unit_id,
                figures: u.figures_start,
                lost: 0,
                weapon_quality: u.weapon_quality,
                hero_caster: u.hero_caster,
                hero_name: u.hero_name.clone(),
                casting: u.casting.clone(),
                sails: u.sails,
                swims: u.swims,
                in_stasis: false,
                realm: u.realm,
                undead: u.undead,
                carrier: None,
                heroism: u.heroism.clone(),
                deck: None,
                wind_walking: false,
                fights_at_sea: false,
                landlocked_ship: false,
                revival: None,
                overland: None,
            };
            let mut animated = raised.clone();
            animated.undead = true;
            animated.realm = Some(f4x_def::rules::realm::Realm::Death);
            b.revival
                .entry(source)
                .or_insert(crate::battle::facts::Revival { raised, animated });
        }
        for side in [crate::Side::Attacker, crate::Side::Defender] {
            let player = b.player_of(side);
            if let Some(circles) = self.circles.get(&player) {
                b.summon_circles[side.index()] = circles.clone();
            }
            for &(owner, spell) in &self.globals {
                let globals = &mut b.wizards[side.index()].globals;
                if owner == player && !globals.contains(&spell) {
                    globals.push(spell);
                }
            }
        }
        b.confirmed = self.confirmed;
        b.illusion_immunity_protects = self.illusion_immunity_protects;
    }
}
