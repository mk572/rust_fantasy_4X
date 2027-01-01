//! Attacks that wait for the player attacked (`docs/turn-structure.md` 10.4).

use f4x_core::battle::world::BattleStartError;
use f4x_core::player::PlayerId;
use f4x_core::world::{Command, Event};
use f4x_def::id::Serial;
use serde::{Deserialize, Serialize};

use super::Game;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldAttack {
    attackers: Vec<Serial>,
    defenders: Vec<Serial>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attack {
    pub attackers: Vec<hecs::Entity>,
    pub defenders: Vec<hecs::Entity>,
    pub defender: PlayerId,
}

impl Game {
    pub fn waiting_attack(&self) -> Option<Attack> {
        self.state.attacks.iter().find_map(|a| self.standing(a))
    }

    /// An attack waits for its answer, or its battle is being fought.
    pub fn fight_is_open(&self) -> bool {
        self.in_battle() || self.waiting_attack().is_some()
    }

    fn standing(&self, held: &HeldAttack) -> Option<Attack> {
        let units = self.world.units();
        let find = |serials: &[Serial]| -> Option<Vec<hecs::Entity>> {
            serials.iter().map(|&s| units.entity_of_serial(s)).collect()
        };
        let attackers = find(&held.attackers)?;
        let defenders = find(&held.defenders)?;
        self.world.check_attack(&attackers, &defenders).ok()?;
        let defender = units.unit_owner(*defenders.first()?)?;
        Some(Attack {
            attackers,
            defenders,
            defender,
        })
    }

    pub(super) fn attack_to_hold<'a>(
        &self,
        command: &'a Command,
    ) -> Option<(&'a [hecs::Entity], &'a [hecs::Entity])> {
        let (attackers, defenders) = match command {
            Command::Anyway(inner) => return self.attack_to_hold(inner),
            Command::BeginBattle {
                attackers,
                defenders,
            }
            | Command::AutoResolve {
                attackers,
                defenders,
                ..
            } => (attackers, defenders),
            _ => return None,
        };
        let owner = |stack: &[hecs::Entity]| {
            let first = stack.first()?;
            self.world.units().unit_owner(*first)
        };
        let defender = owner(defenders).filter(|&d| self.world.is_human(d))?;
        (owner(attackers) != Some(defender)).then_some((attackers, defenders))
    }

    pub(super) fn hold_attack(
        &mut self,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
    ) -> Result<(), BattleStartError> {
        self.world.check_attack(attackers, defenders)?;
        let units = self.world.units();
        let serials = |stack: &[hecs::Entity]| stack.iter().map(|&u| units.serial_of(u)).collect();
        let held = HeldAttack {
            attackers: serials(attackers),
            defenders: serials(defenders),
        };
        if !self.state.attacks.contains(&held) {
            self.state.attacks.push(held);
        }
        Ok(())
    }

    pub(super) fn answered_attack(&self, command: &Command) -> Option<usize> {
        let (attackers, fighters) = match command {
            Command::Anyway(inner) => return self.answered_attack(inner),
            Command::Defend {
                attackers,
                fighters,
                ..
            } => (attackers, fighters),
            _ => return None,
        };
        self.state.attacks.iter().position(|held| {
            self.standing(held).is_some_and(|attack| {
                attack.attackers == *attackers
                    && !fighters.is_empty()
                    && fighters.iter().all(|u| attack.defenders.contains(u))
            })
        })
    }

    pub fn leave_attack(&mut self, attack: &Attack) -> Vec<Event> {
        let events = self.apply(
            attack.defender,
            Command::Defend {
                attackers: attack.attackers.clone(),
                fighters: attack.defenders.clone(),
                auto: true,
                mana: None,
            },
        );
        let held = &self.state.attacks;
        let stuck = held
            .iter()
            .position(|h| self.standing(h).as_ref() == Some(attack));
        if let Some(at) = stuck {
            self.state.attacks.remove(at);
        }
        events
    }
}
