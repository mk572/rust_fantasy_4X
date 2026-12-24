//! A battle written to a save and read back.

use serde::{Deserialize, Serialize};

pub use super::load::BattleLoadError;
use super::world::ActiveBattle;
use super::{Battle, Side};
use crate::world::save::LoadError;
use crate::world::serial::Serial;
use crate::world::World;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveBattleSave {
    pub battle: Battle,
    pub sources: Vec<Serial>,
    pub left_out: Vec<(Side, Serial)>,
    #[serde(default)]
    pub benched: Vec<Serial>,
    pub lair: Option<Serial>,
}

impl World {
    pub fn battle_save(&self, a: &ActiveBattle) -> ActiveBattleSave {
        ActiveBattleSave {
            battle: a.battle.clone(),
            sources: a
                .sources
                .iter()
                .map(|&e| self.units().serial_of(e))
                .collect(),
            left_out: a
                .left_out
                .iter()
                .map(|&(side, e)| (side, self.units().serial_of(e)))
                .collect(),
            benched: a
                .benched
                .iter()
                .map(|&e| self.units().serial_of(e))
                .collect(),
            lair: a.lair.map(|e| self.units().serial_of(e)),
        }
    }

    pub fn restore_battle(&mut self, save: ActiveBattleSave) -> Result<ActiveBattle, LoadError> {
        let bad = |why: &str| LoadError::Inconsistent(format!("the saved battle {why}"));
        let mut battle = save.battle;
        battle.content = super::content_ref::ContentRef::new(self.content.clone());
        let refused = |e: BattleLoadError| match e {
            BattleLoadError::UnknownSpell(n) => LoadError::UnknownId("spell", n.to_string()),
            BattleLoadError::OnePlayerOnBothSides => bad("has one player on both sides"),
            BattleLoadError::UnitsOutOfOrder => bad("numbers its units out of order"),
        };
        battle.check_spells(&self.content.rules).map_err(refused)?;
        battle.check_shape().map_err(refused)?;
        battle.bind_units();
        for (side, player) in [
            (Side::Attacker, battle.attacker),
            (Side::Defender, battle.defender),
        ] {
            if self.player_entity(player).is_none() {
                return Err(bad(&format!("has a missing {side:?} player {}", player.0)));
            }
        }
        let unit_of = |world: &World, serial: Serial| {
            world
                .units()
                .entity_of_serial(serial)
                .filter(|&e| world.units().unit_def(e).is_some())
        };
        let sources = save
            .sources
            .iter()
            .map(|&s| unit_of(self, s).ok_or_else(|| bad("fights with a unit that is gone")))
            .collect::<Result<Vec<_>, _>>()?;
        let left_out = save
            .left_out
            .iter()
            .map(|&(side, s)| {
                unit_of(self, s)
                    .map(|e| (side, e))
                    .ok_or_else(|| bad("left a unit out that is gone"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let benched = save
            .benched
            .iter()
            .map(|&s| unit_of(self, s).ok_or_else(|| bad("benched a unit that is gone")))
            .collect::<Result<Vec<_>, _>>()?;
        let lair = save
            .lair
            .map(|s| {
                self.units()
                    .entity_of_serial(s)
                    .filter(|&e| self.economy().lair_of(e).is_some())
                    .ok_or_else(|| bad("assaults a lair that is gone"))
            })
            .transpose()?;
        for u in &battle.units {
            let Some(source) = u.source else { continue };
            let entity = *sources
                .get(source)
                .ok_or_else(|| bad("copies a unit from a place that is not listed"))?;
            let home = u.bound_from.or(u.turned_from).unwrap_or(u.side);
            if self.units().unit_owner(entity) != Some(battle.player_of(home)) {
                return Err(bad("has a unit that belongs to the wrong player"));
            }
        }
        battle
            .bind_items(|serial| {
                self.units()
                    .entity_of_serial(serial)
                    .filter(|&e| self.items().item(e).is_some())
            })
            .map_err(|_| bad("uses an item that is gone"))?;
        self.battle_between = Some((battle.attacker, battle.defender));
        Ok(ActiveBattle {
            battle,
            sources,
            left_out,
            benched,
            lair,
        })
    }
}
