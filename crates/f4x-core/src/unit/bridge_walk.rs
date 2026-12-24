//! The movement helper for ship bridges.

use crate::map::Position;
use crate::player::view::PlayerView;
use crate::player::PlayerId;
use crate::unit::task::{Change, Role};
use crate::world::rng::GameRng;
use crate::world::serial::Serial;
use crate::world::{Command, Event, World};

struct Ship {
    unit: hecs::Entity,
    serial: Serial,
    at: Option<Position>,
    post: Option<Position>,
    parked: bool,
    ordered: bool,
}

impl World {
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
                        at: view.own_position(u),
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
