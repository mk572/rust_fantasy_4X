//! The AI's side of the talk: it answers the proposals made to it, accepting, refusing or countering
//! (`trade.rs`, `bargain.rs`, `war_call.rs`, `diplo_b_talk::rate`, which asks `map_swap.rs`).

use f4x_core::diplomacy::{Deal, DiplomacyCommand, ProposalKind};
use f4x_core::world::{Command, Event};

use crate::trade::Reply;
use crate::Ai;
use f4x_master::Seat;

/// Answer every proposal other wizards have made to this one. A proposal nobody answers lapses
/// as refused when the turn ends.
pub(crate) fn answer(ai: &Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let pending = game.view().proposals_to_me();
    for proposal in pending {
        let reply = match (proposal.kind, Deal::of(proposal.kind)) {
            (ProposalKind::Trade { .. }, _) => {
                crate::trade::respond(&game.view(), &ai.minds(), ai.player, proposal)
            }
            (_, Some(deal)) => {
                crate::bargain::respond(&game.view(), &ai.minds(), proposal, deal, game.round())
            }
            (ProposalKind::WarOn(third), _) if game.view().is_call_to_arms(proposal) => {
                crate::war_call::respond(&game.view(), &ai.minds(), proposal, third, game.round())
            }
            (kind, None) => {
                match crate::diplo_b_talk::rate(game, proposal.from, ai.player, kind, &ai.minds()) {
                    Verdict::Accepted => Reply::Accept,
                    Verdict::Refused => Reply::Reject,
                }
            }
        };
        if let Reply::Counter(kind) = reply {
            let sent = ai.send(
                game,
                Command::Diplomacy(DiplomacyCommand::Counter {
                    player: ai.player,
                    from: proposal.from,
                    kind,
                }),
                events,
            );
            if sent.is_ok() {
                crate::trade::pick_for(ai, game, events, proposal.from, kind, true);
                continue;
            }
        }
        if reply == Reply::Accept {
            crate::trade::pick_for(ai, game, events, proposal.from, proposal.kind, false);
        }
        ai.order(
            game,
            Command::Diplomacy(DiplomacyCommand::Answer {
                player: ai.player,
                from: proposal.from,
                accept: reply == Reply::Accept,
            }),
            events,
        );
    }
}

/// How the AI rates a proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    Refused,
    Accepted,
}
