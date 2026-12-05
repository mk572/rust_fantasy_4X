//! The trades the AI answers and offers (tasks 504 and 597), by worth.
//!
//! The worth of a thing is the core's (`f4x_core::diplomacy::trade`): one gold, one research
//! point, one production and one mana are the same, and a modifier says what the thing is worth
//! to the one who would hold it (a spell by the books of its realm, an item by the heroes that
//! could carry it, a unit by the war its holder fights). The AI judges a trade as the one who
//! gives and gets: it accepts when what it gets, at its own worth, is at least the *margin* of
//! what it gives. The margin is lower for friends: a pact, an alliance and a good relation each
//! ease it, so that two allies accept a fair trade and a stranger wants a profit. A thing that
//! would arm an enemy is never given ([`crate::statecraft::arms_enemy`]).
//!
//! What it offers: a spell swap, a spell for gold either way, and an item or a unit for gold,
//! each by the price the other would accept ([`price`]), picking the offer that gains it most.

use crate::known;
use crate::lever::Levered;
use f4x_core::diplomacy::trade::UnitLot;
use f4x_core::diplomacy::{DiplomacyCommand, Goods, Proposal, ProposalKind, Treaty};
use f4x_core::player::view::{GoodsKind, PlayerView};
use f4x_core::player::PlayerId;
use f4x_core::rules::SpellId;

use crate::diplomacy::Verdict;
use crate::memory::Diplomats;
use crate::statecraft::{arms_enemy, goodwill};

/// What a trade must bring `judge` in percent of what it gives `other`: the margin.
pub(crate) fn margin(
    view: &PlayerView,
    minds: &Diplomats,
    judge: PlayerId,
    other: PlayerId,
) -> i32 {
    let k = view.levers().trade;
    let base = match known::treaty(view, judge, other) {
        Treaty::Alliance => k.margin_alliance,
        Treaty::Pact => k.margin_pact,
        _ => k.margin_none,
    };
    let relation = minds.friendship(view, judge, other);
    let kind = ProposalKind::Trade {
        give: Goods::NONE,
        get: Goods::NONE,
    };
    let eased = base
        - k.margin_per_relation * relation / 10
        - k.margin_per_goodwill * goodwill(view, minds, judge, other, kind) / 10;
    eased.min(k.margin_most).max(k.margin_least)
}

/// Whether handing `goods` to `to` arms an enemy of `from`: a spell, an item or a unit, not gold.
pub(crate) fn arms(view: &PlayerView, from: PlayerId, to: PlayerId, goods: Goods) -> bool {
    (goods.spell.is_some() || goods.item.is_some() || goods.lot.is_some())
        && arms_enemy(view, from, to)
}

/// What `judge` says to the trade `asker` proposes: `give` is what the asker hands over (the
/// judge gets it), `get` what it asks of the judge.
pub(crate) fn verdict(
    view: &PlayerView,
    minds: &Diplomats,
    judge: PlayerId,
    asker: PlayerId,
    give: Goods,
    get: Goods,
) -> Verdict {
    if !view.levers().diplomacy.on_trade {
        return Verdict::Accepted;
    }
    if arms(view, judge, asker, get) || !will_give(view, judge, get) {
        return Verdict::Refused;
    }
    let gets = view.worth(judge, give);
    let costs = view.worth(judge, get);
    if gets * 100 >= costs * margin(view, minds, judge, asker) {
        Verdict::Accepted
    } else {
        Verdict::Refused
    }
}

/// Whether `judge` is willing to part with the unit lot and the hero of `goods`: not while it is
/// at war, not its last defender of a city and not its last hero.
pub(crate) fn will_give(view: &PlayerView, judge: PlayerId, goods: Goods) -> bool {
    let at_war = known::at_war(view, judge);
    // Whether the unit is not the last in its city: the owner knows; of another's units the
    // Trade list shows the kind and level, not where they stand (`docs/player-knowledge.md`, task
    // 910), so the AI asks and the owner decides when it answers.
    let defended = |serial| {
        judge != view.me()
            || view
                .giveable_hero(judge, serial)
                .and_then(|u| view.unit_position(u))
                .is_some_and(|at| view.garrison(at).len() > 1)
    };
    let lot_spared = |lot| judge != view.me() || pick_unit(view, lot).is_some();
    let heroes = if judge == view.me() {
        view.my_heroes().len()
    } else {
        view.mirror(judge).map_or(0, |m| m.heroes().len())
    };
    let unit_ok = goods.lot.is_none_or(|l| !at_war && lot_spared(l));
    let hero_ok = goods
        .hero
        .is_none_or(|h| !at_war && defended(h) && heroes > 1);
    unit_ok && hero_ok
}

/// The unit of `lot` the viewer hands over when it gives the lot: one that is not the last in its
/// city, from the city with the most fighters to spare, the least experienced of those. None
/// when every unit of the lot is the last defender of its city.
pub(crate) fn pick_unit(
    view: &PlayerView,
    lot: UnitLot,
) -> Option<f4x_core::world::serial::Serial> {
    let spare = |at| {
        let fighters = view
            .garrison(at)
            .into_iter()
            .filter(|&u| crate::view::is_fighter(view, u))
            .count() as i64;
        fighters - crate::view::garrison_wanted(view, at) as i64
    };
    view.my_lot_units(lot)
        .into_iter()
        .filter_map(|u| Some((u, view.unit_position(u)?)))
        .filter(|&(_, at)| view.garrison(at).len() > 1)
        .map(|(u, at)| (u, spare(at)))
        // The first of the best: `my_lot_units` puts the least experienced first.
        .fold(
            None,
            |best: Option<(hecs::Entity, i64)>, (u, s)| match best {
                Some((_, b)) if b >= s => best,
                _ => Some((u, s)),
            },
        )
        .map(|(u, _)| view.serial_of(u))
}

/// Choose the unit the AI hands `to` in the deal `kind` it has just proposed (`proposer`) or is about
/// to accept (task 910): [`pick_unit`]. Nothing when the deal hands over no unit lot.
pub(crate) fn pick_for(
    ai: &crate::Ai,
    game: &mut f4x_master::Seat,
    events: &mut Vec<f4x_core::world::Event>,
    to: PlayerId,
    kind: ProposalKind,
    proposer: bool,
) {
    let Some(lot) = kind.part(proposer).lot else {
        return;
    };
    if let Some(unit) = pick_unit(&game.view(), lot) {
        ai.order(
            game,
            f4x_core::world::Command::Diplomacy(DiplomacyCommand::PickUnit {
                player: ai.player,
                to,
                unit,
            }),
            events,
        );
    }
}

/// Every single thing `owner` could hand to `to` (a spell, an item, a unit, a hero), one bundle
/// each, in a stable order; gold is not in the list.
fn holdings(view: &PlayerView, owner: PlayerId, to: PlayerId) -> Vec<Goods> {
    let mut out = Vec::new();
    for kind in [
        GoodsKind::Spell,
        GoodsKind::Item,
        GoodsKind::Unit,
        GoodsKind::Hero,
    ] {
        let mut goods: Vec<Goods> = view
            .trade_goods(owner, to, kind)
            .into_iter()
            .map(|(g, _)| g)
            .collect();
        if kind != GoodsKind::Spell {
            goods.sort_by_key(|g| (g.item, g.lot, g.hero));
        }
        out.extend(goods);
    }
    out
}

/// What the AI answers to a trade: a deal, a refusal or a trade of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reply {
    Accept,
    Reject,
    Counter(ProposalKind),
}

/// The reply of `judge` to a trade proposal made to it (the negotiation, `max_rounds`):
/// - a full offer that clears its margin is accepted;
/// - a short one is countered by asking for one more thing from the asker, or by asking less of
///   itself, whichever it can do and the asker would take;
/// - an open question is answered by naming a price (the asker named only what it wants), or by
///   naming what it would give (the asker named only what it gives);
/// - anything else is refused, and so is every counter past the last round.
pub(crate) fn respond(
    view: &PlayerView,
    minds: &Diplomats,
    judge: PlayerId,
    proposal: Proposal,
) -> Reply {
    let ProposalKind::Trade { give, get } = proposal.kind else {
        return Reply::Reject;
    };
    let asker = proposal.from;
    if !give.is_empty()
        && !get.is_empty()
        && verdict(view, minds, judge, asker, give, get) == Verdict::Accepted
    {
        return Reply::Accept;
    }
    if proposal.round + 1 >= view.content().rules.config.diplomacy.max_rounds
        || !view.levers().diplomacy.on_trade
        || arms(view, judge, asker, get)
        || !will_give(view, judge, get)
    {
        return Reply::Reject;
    }
    let counter = if give.is_empty() {
        name_price(view, minds, judge, asker, get)
    } else if get.is_empty() {
        name_offer(view, minds, judge, asker, give)
    } else {
        counter_short(view, minds, judge, asker, give, get)
    };
    // The counter is the judge's own proposal: it gives what the asker asked for.
    counter
        .filter(|&kind| view.proposal_allowed(judge, asker, kind).is_ok())
        .map_or(Reply::Reject, Reply::Counter)
}

/// Whether the asker could take what the judge counters with (it gets `gives` and hands over
/// `gets`), as far as anybody can tell: by what the things are worth to it and the least margin
/// anyone asks. What it feels is its own.
fn asker_could_take(
    view: &PlayerView,
    judge: PlayerId,
    asker: PlayerId,
    gives: Goods,
    gets: Goods,
) -> bool {
    !arms(view, asker, judge, gets)
        && will_give(view, asker, gets)
        && view.worth(asker, gives) * 100
            >= view.worth(asker, gets) * view.levers().trade.margin_least
}

/// A full offer that is a little short: ask for one more category from the asker.
fn counter_short(
    view: &PlayerView,
    minds: &Diplomats,
    judge: PlayerId,
    asker: PlayerId,
    give: Goods,
    get: Goods,
) -> Option<ProposalKind> {
    let need = view.worth(judge, get) * margin(view, minds, judge, asker) / 100;
    let clears = |new_give: Goods| view.worth(judge, new_give) >= need;
    let ask = holdings(view, asker, judge)
        .into_iter()
        .filter(|c| {
            (c.spell.is_none() || give.spell.is_none())
                && (c.item.is_none() || give.item.is_none())
                && (c.lot.is_none() || give.lot.is_none())
                && (c.hero.is_none() || give.hero.is_none())
        })
        .map(|c| give.with(c))
        .chain({
            // The same bundle with more gold.
            let more = need - view.worth(judge, give) + give.gold;
            (more > give.gold && view.can_hand_over(asker, judge, Goods::gold(more)))
                .then_some(Goods { gold: more, ..give })
        })
        .filter(|&g| clears(g) && asker_could_take(view, judge, asker, get, g))
        .min_by_key(|&g| view.worth(asker, g));
    if let Some(new_give) = ask {
        return Some(ProposalKind::Trade {
            give: get,
            get: new_give,
        });
    }
    // Or ask less of itself: drop a part of what the asker wants.
    let parts = [
        Goods { gold: 0, ..get },
        Goods { spell: None, ..get },
        Goods { item: None, ..get },
        Goods { lot: None, ..get },
        Goods { hero: None, ..get },
    ];
    parts
        .into_iter()
        .filter(|&g| g != get && !g.is_empty())
        .filter(|&g| {
            view.worth(judge, give)
                >= view.worth(judge, g) * margin(view, minds, judge, asker) / 100
        })
        .filter(|&g| asker_could_take(view, judge, asker, g, give))
        .max_by_key(|&g| view.worth(asker, g))
        .map(|less| ProposalKind::Trade {
            give: less,
            get: give,
        })
}

/// The asker wants `get` and names nothing: name a price it can pay, the cheapest for it that
/// the judge takes (gold, one of its things, or a thing and the gold that makes it up).
fn name_price(
    view: &PlayerView,
    minds: &Diplomats,
    judge: PlayerId,
    asker: PlayerId,
    get: Goods,
) -> Option<ProposalKind> {
    let k = view.levers().trade;
    let need =
        (view.worth(judge, get) * margin(view, minds, judge, asker) / 100).max(k.least_price);
    let price = payment(view, judge, asker, need, |g| {
        asker_could_take(view, judge, asker, get, g)
    })?;
    Some(ProposalKind::Trade {
        give: get,
        get: price,
    })
}

/// What `payer` could hand `payee` that is worth `need` to it, the cheapest for the payer of what
/// `takes` lets through: gold, one of its things, or a thing and the gold that makes it up.
pub(crate) fn payment(
    view: &PlayerView,
    payee: PlayerId,
    payer: PlayerId,
    need: i32,
    takes: impl Fn(Goods) -> bool,
) -> Option<Goods> {
    holdings(view, payer, payee)
        .into_iter()
        .map(|c| {
            let short = (need - view.worth(payee, c)).max(0);
            Goods { gold: short, ..c }
        })
        .chain(std::iter::once(Goods::gold(need)))
        .filter(|&g| view.can_hand_over(payer, payee, g))
        .filter(|&g| view.worth(payee, g) >= need)
        .filter(|&g| takes(g))
        .min_by_key(|&g| view.worth(payer, g))
}

/// The asker gives `give` and names nothing: name what the judge would give for it, the thing
/// worth the most to the asker that costs the judge no more than its margin leaves.
fn name_offer(
    view: &PlayerView,
    minds: &Diplomats,
    judge: PlayerId,
    asker: PlayerId,
    give: Goods,
) -> Option<ProposalKind> {
    let k = view.levers().trade;
    let budget = view.worth(judge, give) * 100 / margin(view, minds, judge, asker);
    let gold = budget.min(spendable(view, judge));
    let cheap = |g: Goods| {
        view.worth(judge, g) <= budget && !arms(view, judge, asker, g) && will_give(view, judge, g)
    };
    let pay = holdings(view, judge, asker)
        .into_iter()
        .filter(|&g| cheap(g))
        .chain((gold >= k.least_price).then(|| Goods::gold(gold)))
        .filter(|&g| view.can_hand_over(judge, asker, g))
        .filter(|&g| !(g.is_only_gold() && give.is_only_gold()))
        .filter(|&g| asker_could_take(view, judge, asker, g, give))
        .max_by_key(|&g| view.worth(asker, g))?;
    Some(ProposalKind::Trade {
        give: pay,
        get: give,
    })
}

/// The cheapest gold price at which `seller`'s thing is worth selling to `buyer`: the seller's
/// own worth with its margin (a seller is paid more than it values the thing at), and at most
/// what the buyer would pay at its margin. None when the two do not meet.
fn price(
    view: &PlayerView,
    minds: &Diplomats,
    seller: PlayerId,
    buyer: PlayerId,
    thing: Goods,
) -> Option<i32> {
    let k = view.levers().trade;
    // Rounded up, so that the price clears the seller's own margin (`meets` checks it in hundredths).
    let ask = (view.worth(seller, thing) * margin(view, minds, seller, buyer) + 99) / 100;
    let ask = ask.max(k.least_price);
    let most = view.worth(buyer, thing) * 100 / margin(view, minds, buyer, seller);
    (ask <= most).then_some(ask)
}

/// The gold `me` can spend on a purchase.
pub(crate) fn spendable(view: &PlayerView, me: PlayerId) -> i32 {
    debug_assert_eq!(me, view.me(), "its own purse");
    (known::gold(view, me) - crate::economy::gold_reserve(view)).max(0)
}

/// One offer and what it brings the one who makes it, in gold.
struct Offer {
    give: Goods,
    get: Goods,
    gain: i32,
}

/// A spell swap: of every pair of a spell `me` could give and one it could get, the one that
/// leaves the less content of the two the most content (each side judges the worth to itself);
/// the swap must clear both margins.
fn swap(view: &PlayerView, minds: &Diplomats, me: PlayerId, other: PlayerId) -> Option<Offer> {
    let spells = &view.content().rules.spells;
    let num = |id: SpellId| spells.get(id).num;
    let gives: Vec<_> = known::spells_to_hand(view, me, other)
        .into_iter()
        .map(|id| (id, num(id)))
        .collect();
    let gets: Vec<_> = known::spells_to_hand(view, other, me)
        .into_iter()
        .map(|id| (id, num(id)))
        .collect();
    // How well a pair does for the less content side, in percent of what that side gives up.
    let content = |give: SpellId, get: SpellId| {
        let mine = view.spell_worth(me, get) * 100 / view.spell_worth(me, give).max(1);
        let theirs = view.spell_worth(other, give) * 100 / view.spell_worth(other, get).max(1);
        mine.min(theirs)
    };
    let (give, get) = gives
        .iter()
        .flat_map(|&g| gets.iter().map(move |&t| (g, t)))
        .max_by_key(|&((give, gn), (get, tn))| (content(give, get), std::cmp::Reverse((gn, tn))))
        .map(|((give, _), (get, _))| (give, get))?;
    let offer = Offer {
        give: Goods::spell(give),
        get: Goods::spell(get),
        gain: 0,
    };
    meets(view, minds, me, other, offer)
}

/// The offer with its gain for `me`, when both `me` and `other` would accept it.
fn meets(
    view: &PlayerView,
    minds: &Diplomats,
    me: PlayerId,
    other: PlayerId,
    offer: Offer,
) -> Option<Offer> {
    let (gets, costs) = (view.worth(me, offer.get), view.worth(me, offer.give));
    let ok_me = gets * 100 >= costs * margin(view, minds, me, other);
    let ok_other = verdict(view, minds, other, me, offer.give, offer.get) == Verdict::Accepted;
    (ok_me
        && ok_other
        && view.can_hand_over(me, other, offer.give)
        && view.can_hand_over(other, me, offer.get)
        && !arms(view, me, other, offer.give))
    .then_some(Offer {
        gain: gets - costs,
        ..offer
    })
}

/// Buy a spell `other` knows with gold.
fn buy_spell(view: &PlayerView, minds: &Diplomats, me: PlayerId, other: PlayerId) -> Option<Offer> {
    let budget = spendable(view, me);
    known::spells_to_hand(view, other, me)
        .into_iter()
        .filter_map(|id| {
            let thing = Goods::spell(id);
            let gold = price(view, minds, other, me, thing)?;
            (gold <= budget).then(|| Offer {
                give: Goods::gold(gold),
                get: thing,
                gain: 0,
            })
        })
        .filter_map(|o| meets(view, minds, me, other, o))
        .max_by_key(|o| o.gain)
}

/// Sell something of `me`'s to `other` for gold: a spell, an item from the armory or a unit that
/// is in a city.
fn sell(view: &PlayerView, minds: &Diplomats, me: PlayerId, other: PlayerId) -> Option<Offer> {
    let budget = known::gold(view, other);
    let mut things: Vec<Goods> = known::spells_to_hand(view, me, other)
        .into_iter()
        .map(Goods::spell)
        .collect();
    things.extend(
        view.trade_goods(me, other, GoodsKind::Item)
            .into_iter()
            .map(|(g, _)| g),
    );
    things.extend(surplus_unit(view, me).map(Goods::lot));
    things
        .into_iter()
        .filter_map(|thing| {
            let gold = price(view, minds, me, other, thing)?;
            (gold <= budget).then(|| Offer {
                give: thing,
                get: Goods::gold(gold),
                gain: 0,
            })
        })
        .filter_map(|o| meets(view, minds, me, other, o))
        .max_by_key(|o| o.gain)
}

/// The lot of a unit `me` can do without: the last-made fighter of a city that holds more fighters
/// than `garrison_wanted` asks for, with `unit_spare` to spare, at peace with everybody (`will_give`
/// asks the same of the one who answers). The cheapest first, so the best stay home. Which unit of
/// the lot goes is [`pick_unit`]'s choice.
fn surplus_unit(view: &PlayerView, me: PlayerId) -> Option<UnitLot> {
    if known::at_war(view, me) {
        return None;
    }
    view.my_cities().into_iter().find_map(|(_, city)| {
        let fighters: Vec<_> = view
            .garrison(city)
            .into_iter()
            .filter(|&u| crate::view::is_fighter(view, u))
            .collect();
        let spare = view.levers().trade.unit_spare;
        if fighters.len() <= crate::view::garrison_wanted(view, city) + spare {
            return None;
        }
        let unit = *fighters.last()?;
        view.giveable_unit(me, view.serial_of(unit))
            .and_then(|_| view.lot_of(unit))
    })
}

/// The trade `me` would offer `other` now: the one that gains it most of a swap, a purchase and
/// a sale. None when nothing clears the margins.
pub(crate) fn offer(
    view: &PlayerView,
    minds: &Diplomats,
    me: PlayerId,
    other: PlayerId,
) -> Option<ProposalKind> {
    if !view.levers().diplomacy.on_trade
        || known::treaty(view, me, other) == Treaty::War
        || !view.is_diplomat(other)
    {
        return None;
    }
    [
        swap(view, minds, me, other),
        buy_spell(view, minds, me, other),
        sell(view, minds, me, other),
    ]
    .into_iter()
    .flatten()
    .max_by_key(|o| o.gain)
    .map(|o| ProposalKind::Trade {
        give: o.give,
        get: o.get,
    })
    // Nothing clears both margins as it stands: ask what the other wants for the thing it would
    // like most, and let the negotiation find a price (`respond`).
    .or_else(|| open_ask(view, me, other))
}

/// An open question: the thing of `other`'s that is worth the most more to `me` than to `other`.
fn open_ask(view: &PlayerView, me: PlayerId, other: PlayerId) -> Option<ProposalKind> {
    if arms_enemy(view, other, me) {
        return None;
    }
    let thing = holdings(view, other, me)
        .into_iter()
        .filter(|&g| will_give(view, other, g))
        .map(|g| (view.worth(me, g) - view.worth(other, g), g))
        .filter(|&(surplus, _)| surplus > 0)
        .max_by_key(|&(surplus, _)| surplus)?
        .1;
    let kind = ProposalKind::Trade {
        give: Goods::NONE,
        get: thing,
    };
    view.proposal_allowed(me, other, kind)
        .is_ok()
        .then_some(kind)
}

/// The spell `me` would give `other` for nothing (a gift, a tribute): the cheapest one `other` can
/// learn. None when it would arm an enemy.
pub(crate) fn spell_to_give(
    view: &PlayerView,
    me: PlayerId,
    other: PlayerId,
) -> Option<f4x_core::rules::SpellId> {
    if arms_enemy(view, me, other) {
        return None;
    }
    let spells = &view.content().rules.spells;
    known::spells_to_hand(view, me, other)
        .into_iter()
        .min_by_key(|&id| (view.spell_worth(other, id), spells.get(id).num))
}

#[cfg(test)]
#[allow(clippy::disallowed_types)] // a test builds the world, then plays through a seat (task 906)
mod tests;
