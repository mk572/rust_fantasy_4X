//! The movement helper's work for the ship bridges (`unit/task_walk.rs`): a ship that holds
//! `Role::Bridge` sails to the square of its task and parks there (`transport::Bridge`); one
//! parked without that role is taken off its post. A player calls it with `Command::CheckTasks`
//! (`Check::Bridges`). Which ship bridges which strait, and for how long, is the player's choice
//! (`docs/ai-unit-registry.md`, "Ships").
//!
//! Tests: in `tests/it/c9_voyage.rs`, and the bridges of the computer player in `f4x-ai`,
//! `bridge.rs`.

use crate::map::Position;
use crate::player::view::PlayerView;
use crate::player::PlayerId;
use crate::unit::task::{Change, Role};
use crate::world::rng::GameRng;
use crate::world::serial::Serial;
use crate::world::{Command, Event, World};

/// A ship of the player as the post-keeping looks at it.
struct Ship {
    unit: hecs::Entity,
    serial: Serial,
    at: Option<Position>,
    /// The square of its `Role::Bridge`, if it holds one.
    post: Option<Position>,
    /// Whether the game has it parked as a bridge.
    parked: bool,
    ordered: bool,
}

impl World {
    /// `Check::Bridges`: the bridge ships sail to their squares and park there; a ship that is a
    /// bridge for the game but holds no role of it (a role given back, a saved game) is let off
    /// its post, and a bridge role with no square is given back.
    pub(crate) fn keep_bridges(
        &mut self,
        player: PlayerId,
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let ships: Vec<Ship> = {
            let view = PlayerView::new(self, player);
            let tasks = view.tasks();
            view.my_units()
                .into_iter()
                .filter(|&u| self.economy().is_ship(u))
                .map(|u| {
                    let s = view.serial_of(u);
                    Ship {
                        unit: u,
                        serial: s,
                        at: view.unit_position(u),
                        post: tasks.roles.target_of(s, Role::Bridge),
                        parked: self.economy().is_bridge(u),
                        ordered: view.unit_has_order(u),
                    }
                })
                .collect()
        };
        let mut events = Vec::new();
        for Ship {
            unit: ship,
            serial,
            at,
            post,
            parked,
            ordered,
        } in ships
        {
            let held = self.player_tasks(player).roles.is(serial, Role::Bridge);
            if !held {
                if parked {
                    let order = Command::SetBridge {
                        unit: ship,
                        on: false,
                    };
                    self.helper_order(player, order, round, rng, &mut events);
                }
                continue;
            }
            let Some(post) = post else {
                self.change_task(player, Change::ReleaseAny { serial }, round);
                continue;
            };
            if at == Some(post) {
                if !parked {
                    let order = Command::SetBridge {
                        unit: ship,
                        on: true,
                    };
                    self.helper_order(player, order, round, rng, &mut events);
                }
            } else if !ordered {
                self.helper_walk(player, vec![ship], post, round, rng, &mut events);
            }
        }
        events
    }
}
