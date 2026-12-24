//! Trades answered and offered, by worth.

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

pub(crate) fn arms(view: &PlayerView, from: PlayerId, to: PlayerId, goods: Goods) -> bool {
    (goods.spell.is_some() || goods.item.is_some() || goods.lot.is_some())
        && arms_enemy(view, from, to)
}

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

pub(crate) fn will_give(view: &PlayerView, judge: PlayerId, goods: Goods) -> bool {
    let at_war = known::at_war(view, judge);
    let defended = |serial| {
        judge != view.me()
            || view
                .giveable_hero(judge, serial)
                .and_then(|u| view.own_position(u))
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
        .filter_map(|u| Some((u, view.own_position(u)?)))
        .filter(|&(_, at)| view.garrison(at).len() > 1)
        .map(|(u, at)| (u, spare(at)))
        .fold(
            None,
            |best: Option<(hecs::Entity, i64)>, (u, s)| match best {
                Some((_, b)) if b >= s => best,
                _ => Some((u, s)),
            },
        )
        .map(|(u, _)| view.serial_of(u))
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reply {
    Accept,
    Reject,
    Counter(ProposalKind),
}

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
    counter
        .filter(|&kind| view.proposal_allowed(judge, asker, kind).is_ok())
        .map_or(Reply::Reject, Reply::Counter)
}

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

fn price(
    view: &PlayerView,
    minds: &Diplomats,
    seller: PlayerId,
    buyer: PlayerId,
    thing: Goods,
) -> Option<i32> {
    let k = view.levers().trade;
    let ask = (view.worth(seller, thing) * margin(view, minds, seller, buyer) + 99) / 100;
    let ask = ask.max(k.least_price);
    let most = view.worth(buyer, thing) * 100 / margin(view, minds, buyer, seller);
    (ask <= most).then_some(ask)
}

pub(crate) fn spendable(view: &PlayerView, me: PlayerId) -> i32 {
    debug_assert_eq!(me, view.me(), "its own purse");
    (known::gold(view, me) - crate::economy::gold_reserve(view)).max(0)
}

struct Offer {
    give: Goods,
    get: Goods,
    gain: i32,
}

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
    .or_else(|| open_ask(view, me, other))
}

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
#[allow(clippy::disallowed_types)]
mod tests;
