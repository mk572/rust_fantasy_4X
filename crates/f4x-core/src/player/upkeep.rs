//! The choice of upkeep to give up when mana runs short.

use crate::player::PlayerId;
use crate::spell::cast::{UpkeepItem, UpkeepKind};
use crate::wizard::magic::MagicError;
use crate::world::{Event, World};
use f4x_def::half_int::HalfInt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpkeepLine {
    pub kind: UpkeepKind,
    pub mana: HalfInt,
    pub cost: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortfall {
    pub reserve: HalfInt,
    pub owed: HalfInt,
    pub lines: Vec<UpkeepLine>,
}

impl Shortfall {
    pub fn default_release(&self) -> Vec<UpkeepKind> {
        let mut owed = self.owed;
        let mut out = Vec::new();
        let entries: Vec<(i32, i32)> = self.lines.iter().map(|l| (l.mana.raw(), l.cost)).collect();
        for i in crate::wizard::magic::upkeep_release_order(&entries) {
            if owed <= self.reserve {
                break;
            }
            out.push(self.lines[i].kind);
            owed -= self.lines[i].mana;
        }
        out
    }
}

impl World {
    pub fn upkeep_shortfall(&self, player: PlayerId) -> Option<Shortfall> {
        let percent = self.wizard(player)?.upkeep_percent(&self.content.rules);
        let items = self.upkeep_items(player);
        let part = |mana: i32| HalfInt::from_int(mana).percent(percent);
        let owed = part(items.iter().map(|i| i.mana).sum::<i32>());
        let income = if self.time_stopper() == Some(player) {
            HalfInt::ZERO
        } else {
            self.income(player).split.mana.max(HalfInt::ZERO)
        };
        let reserve = self.player(player)?.treasury().mana + income;
        if owed <= reserve {
            return None;
        }
        let lines = items
            .iter()
            .map(|i| UpkeepLine {
                kind: i.kind,
                mana: part(i.mana),
                cost: i.cost,
            })
            .collect();
        Some(Shortfall {
            reserve,
            owed,
            lines,
        })
    }

    pub fn release_upkeep(
        &mut self,
        player: PlayerId,
        kinds: &[UpkeepKind],
    ) -> Result<Vec<Event>, MagicError> {
        let items = self.upkeep_items(player);
        let mut chosen = Vec::new();
        for kind in kinds {
            let item = items
                .iter()
                .find(|i| i.kind == *kind)
                .ok_or(MagicError::NotAvailable)?;
            if !chosen.iter().any(|c: &UpkeepItem| c.kind == *kind) {
                chosen.push(*item);
            }
        }
        let mut events = Vec::new();
        if self.upkeep_shortfall(player).is_some() {
            events.push(Event::Shortage {
                player,
                what: crate::world::Shortage::Mana,
            });
        }
        for item in chosen {
            events.extend(self.drop_upkeep_item(player, item));
        }
        Ok(events)
    }
}
