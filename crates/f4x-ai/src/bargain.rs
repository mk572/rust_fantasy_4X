//! The price of a treaty (`docs/diplomacy.md` 8).

use crate::lever::Levered;
use f4x_core::diplomacy::{Deal, Goods, Proposal, ProposalKind};

use crate::memory::Diplomats;
use crate::trade::{arms, payment, spendable, will_give, Reply};
use f4x_core::player::view::PlayerView;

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
