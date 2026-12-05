//! The price of a treaty (`docs/ai-diplomacy-b.md`): what a wizard answers to a pact, an alliance or
//! a peace, with or without a price. How many points it is short of accepting
//! (`diplo_b_talk::shortfall`) is worth gold: short of it, it names a price; with points to spare, it
//! pays up to their worth. Too far short, it refuses whatever is offered.
//!
//! Tests: in `diplo_b_talk.rs`.

use crate::lever::Levered;
use f4x_core::diplomacy::{Deal, Goods, Proposal, ProposalKind};

use crate::memory::Diplomats;
use crate::trade::{arms, payment, spendable, will_give, Reply};
use f4x_core::player::view::PlayerView;

/// The reply of the receiver of `proposal`, which is about `deal`.
pub(crate) fn respond(
    view: &PlayerView,
    minds: &Diplomats,
    proposal: Proposal,
    deal: Deal,
    round: u32,
) -> Reply {
    let (judge, asker) = (proposal.to, proposal.from);
    let k = view.levers().diplomacy_b;
    let short = crate::diplo_b_talk::shortfall(view, asker, judge, deal, minds, round);
    if short > k.counter_reach {
        return Reply::Reject;
    }
    // What the judge must still get, in gold: what is below 0 it can pay.
    let required = short * k.gold_per_point;
    let (offered, asked) = match proposal.kind {
        ProposalKind::Priced { give, get, .. } => (give, get),
        _ => (Goods::NONE, Goods::NONE),
    };
    let parts_with = !arms(view, judge, asker, asked) && will_give(view, judge, asked);
    let net = view.worth(judge, offered) - view.worth(judge, asked);
    if parts_with && net >= required {
        return Reply::Accept;
    }
    if proposal.round + 1 >= view.content().rules.config.diplomacy.max_rounds {
        return Reply::Reject;
    }
    let least = view.levers().trade.least_price;
    let price = if required > 0 {
        payment(view, judge, asker, required.max(least), |g| {
            will_give(view, asker, g)
        })
        .map(|get| (Goods::NONE, get))
    } else {
        let gold = (-required).min(spendable(view, judge));
        (gold >= least).then(|| (Goods::gold(gold), Goods::NONE))
    };
    price
        .map(|(give, get)| ProposalKind::Priced { deal, give, get })
        .filter(|&kind| view.proposal_allowed(judge, asker, kind).is_ok())
        .map_or(Reply::Reject, Reply::Counter)
}
