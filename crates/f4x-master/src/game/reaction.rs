//! What a player may do on another player's turn (`docs/turn-structure.md` 10.4).

use f4x_core::diplomacy::{DiplomacyCommand, DiplomacyEvent};
use f4x_core::item::armory::ItemSpot;
use f4x_core::player::offer::Offer;
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::world::{Command, Event};
use serde::{Deserialize, Serialize};

use super::Game;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reaction {
    Contact {
        player: PlayerId,
        with: PlayerId,
    },
    CityTaken {
        player: PlayerId,
        by: PlayerId,
    },
    /// Items go to the vault first; nothing tells them from what lay there.
    Items {
        player: PlayerId,
    },
    Banished {
        player: PlayerId,
    },
}

fn opened_by(event: &Event) -> Vec<Reaction> {
    match *event {
        Event::Diplomacy(DiplomacyEvent::ContactMade { a, b }) => vec![
            Reaction::Contact { player: a, with: b },
            Reaction::Contact { player: b, with: a },
        ],
        Event::CityCaptured { from, to, .. } => vec![Reaction::CityTaken {
            player: from,
            by: to,
        }],
        Event::ItemsAwarded { player, .. } => vec![Reaction::Items { player }],
        Event::WizardBanished { player, .. } => vec![Reaction::Banished { player }],
        _ => Vec::new(),
    }
}

impl Game {
    pub fn reactions(&self) -> &[Reaction] {
        &self.state.reactions
    }

    pub(super) fn open_reactions(&mut self, events: &[Event]) -> bool {
        let before = self.state.reactions.len();
        for reaction in events.iter().flat_map(opened_by) {
            if !self.state.reactions.contains(&reaction) {
                self.state.reactions.push(reaction);
            }
        }
        self.state.reactions.len() > before
    }

    pub(super) fn is_reaction(&self, player: PlayerId, command: &Command) -> bool {
        let open = |reaction| self.state.reactions.contains(&reaction);
        let items = || open(Reaction::Items { player });
        let asked = |from: PlayerId| {
            let proposals = self.world.diplomacy.proposals();
            proposals.iter().any(|p| p.from == from && p.to == player)
        };
        let resale = |index: usize| {
            let offers = PlayerView::new(&self.world, player).offers();
            matches!(offers.get(index), Some(Offer::Resale { .. }))
        };
        match command {
            Command::Anyway(inner) => self.is_reaction(player, inner),
            Command::Defend { .. } | Command::Battle(_) => true,
            Command::Diplomacy(talk) => match *talk {
                DiplomacyCommand::Answer { from, .. } | DiplomacyCommand::Counter { from, .. } => {
                    asked(from)
                }
                DiplomacyCommand::GiveGold { to, .. } => asked(to),
                DiplomacyCommand::PickUnit { to, .. } => {
                    asked(to)
                        || self
                            .world
                            .diplomacy
                            .proposals()
                            .iter()
                            .any(|p| p.from == player && p.to == to)
                }
                DiplomacyCommand::DeclareWar { on, .. } => {
                    asked(on) || open(Reaction::CityTaken { player, by: on })
                }
                DiplomacyCommand::Greeted { with, .. } => open(Reaction::Contact { player, with }),
                DiplomacyCommand::Propose { .. }
                | DiplomacyCommand::BreakTreaty { .. }
                | DiplomacyCommand::GiveSpell { .. }
                | DiplomacyCommand::Warn { .. }
                | DiplomacyCommand::Overlook { .. }
                | DiplomacyCommand::Remark { .. } => false,
            },
            Command::AcceptOffer { index, .. } | Command::RejectOffer { index, .. } => {
                resale(*index)
            }
            Command::MoveItem { from, .. } => !matches!(from, ItemSpot::Hero(..)) && items(),
            Command::SellItem { .. } | Command::ScrapItem { .. } => items(),
            Command::Resign { .. } => open(Reaction::Banished { player }),
            _ => false,
        }
    }
}
