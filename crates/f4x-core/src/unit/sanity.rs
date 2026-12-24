//! The hard ceiling on units per square.

use std::collections::HashMap;

use crate::map::Position;
use crate::unit::TILE_SANITY_LIMIT;
use crate::world::{Event, LossCause, World};

impl World {
    pub(crate) fn watch_tile(&mut self, at: Position) {
        if !self.tile_watch.contains(&at) {
            self.tile_watch.push(at);
        }
    }

    pub(crate) fn enforce_tile_sanity(&mut self) -> Vec<Event> {
        if self.battle_between.is_some() {
            return Vec::new();
        }
        let mut over = std::mem::take(&mut self.tile_watch);
        over.retain(|&at| self.units().units_at(at).len() > TILE_SANITY_LIMIT);
        over.sort_by_key(|p| (p.plane as u8, p.y, p.x));
        let events = self.disband_over(over);
        debug_assert!(
            self.crowded_anywhere().is_empty(),
            "a square was not watched"
        );
        events
    }

    pub fn crowded_anywhere(&self) -> Vec<Position> {
        let mut count: HashMap<Position, usize> = HashMap::new();
        for (_, (_, at)) in self
            .ecs
            .query::<(hecs::Entity, (&crate::unit::Unit, &Position))>()
            .iter()
        {
            *count.entry(*at).or_default() += 1;
        }
        let mut over: Vec<Position> = count
            .into_iter()
            .filter(|&(_, n)| n > TILE_SANITY_LIMIT)
            .map(|(p, _)| p)
            .collect();
        over.sort_by_key(|p| (p.plane as u8, p.y, p.x));
        over
    }

    fn disband_over(&mut self, over: Vec<Position>) -> Vec<Event> {
        let mut events = Vec::new();
        for at in over {
            let mut here = self.units().units_at(at);
            self.units().sort_by_serial(&mut here);
            while here.len() > TILE_SANITY_LIMIT {
                let cheapest = here
                    .iter()
                    .enumerate()
                    .min_by_key(|&(i, &u)| {
                        let cost = self.units().unit_def(u).map_or(0, |d| d.cost);
                        (cost, std::cmp::Reverse(i))
                    })
                    .map(|(i, _)| i)
                    .expect("a square that is over the limit holds units");
                let unit = here.remove(cheapest);
                let (owner, kind) = (
                    self.units().unit_owner(unit),
                    self.units().unit_kind_id(unit),
                );
                if self
                    .units()
                    .unit_def(unit)
                    .is_some_and(|d| d.kind == crate::rules::UnitKind::Hero)
                {
                    if let Some(owner) = owner {
                        self.pass_items(unit, owner);
                    }
                }
                self.remove_unit(unit, crate::hero::Fate::Released);
                if let (Some(player), Some(unit)) = (owner, kind) {
                    events.push(Event::UnitLost {
                        player,
                        unit,
                        cause: LossCause::Crowded,
                    });
                }
            }
        }
        events
    }
}
