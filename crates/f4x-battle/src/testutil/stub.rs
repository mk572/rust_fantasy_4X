//! The world as a spell's checks see it, stubbed: it holds no rule.

use std::collections::BTreeMap;

use f4x_def::id::PlayerId;
use f4x_def::map::Position;
use f4x_def::rules::{SpellId, UnitKind};

use crate::battle::Battle;

#[derive(Debug, Clone, Default)]
pub struct StubWorld {
    pub source_kinds: BTreeMap<usize, (UnitKind, bool)>,
    pub circles: BTreeMap<PlayerId, Vec<Position>>,
    pub globals: Vec<(PlayerId, SpellId)>,
    pub confirmed: bool,
    pub illusion_immunity_protects: bool,
}

impl StubWorld {
    pub fn sourced(battle: &Battle) -> StubWorld {
        let mut world = StubWorld::default();
        let told = battle.units.iter().any(|u| u.source.is_some());
        for u in battle.units.iter().filter(|u| !told || u.source.is_some()) {
            if let Some(id) = u.unit_id {
                let kind = battle.content.rules.units.get(id).kind;
                world.source_kinds.insert(u.id, (kind, u.undead));
            }
        }
        world
    }

    pub fn install(&self, b: &mut Battle) {
        for (&id, &(_, undead)) in &self.source_kinds {
            if let Some(u) = b.units.get_mut(id) {
                u.source = Some(id);
                u.undead = undead;
            }
        }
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
                race: u.race(),
                hero_caster: u.hero_caster,
                hero_name: u.hero_name.clone(),
                casting: u.casting.clone(),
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
