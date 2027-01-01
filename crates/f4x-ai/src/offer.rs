//! Hero and mercenary offers (`AI_Accept_Hero`, `AI_Accept_Mercenaries`).

use crate::lever::Levered;
use crate::setting::strategy::ItemLevers;
use f4x_core::item::armory::ItemSpot;
use f4x_core::item::Item;
use f4x_core::player::offer::Offer;
use f4x_core::player::view::PlayerView;
use f4x_core::world::{Command, Event};
use f4x_def::half_int::HalfInt;

use crate::Ai;
use f4x_master::Seat;

pub(crate) fn use_value(view: &PlayerView, hero: hecs::Entity, item: &Item) -> i32 {
    let caster = view.hero_mana(hero) > 0;
    let b = &item.bonus;
    let magic = b.spell_skill + b.spell_save + i32::from(item.charges.is_some());
    let melee = b.attack + b.to_hit + b.defense + b.resistance + b.health;
    let cost = item.cost as i32;
    let levers = view.levers().items;
    match (caster, magic > 0, melee > 0) {
        (true, true, _) | (false, _, true) => cost * levers.use_suits_percent / 100,
        (false, true, false) => cost * levers.use_misfit_percent / 100,
        _ => cost,
    }
}

pub fn equip(ai: &Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let (heroes, fortress) = {
        let view = game.view();
        (view.my_heroes(), view.fortress())
    };
    let better_percent = game.levers().items.better_percent;
    for hero in heroes {
        let mut far = false;
        let slots = {
            let view = game.view();
            if view.own_position(hero) != fortress {
                far = true;
                if view.treasury().mana.floor() < view.levers().shared.mana_reserve {
                    continue;
                }
            }
            game.view()
                .hero_slots(hero)
                .map_or_else(Vec::new, |s| s.into_iter().enumerate().collect::<Vec<_>>())
        };
        for (slot, kind) in slots {
            let from = {
                let view = game.view();
                let carried = view
                    .carried(hero)
                    .into_iter()
                    .find(|(s, _)| usize::from(*s) == slot)
                    .map(|(_, item)| use_value(&view, hero, &item));
                let armory = view.armory();
                let vault = armory
                    .vault
                    .iter()
                    .enumerate()
                    .filter_map(|(i, item)| Some((ItemSpot::Vault(i), item.as_ref()?)));
                vault
                    .filter(|(_, item)| kind.fits(item.kind))
                    .map(|(spot, item)| (spot, use_value(&view, hero, item)))
                    .max_by_key(|&(_, value)| value)
                    .filter(|&(_, value)| carried.is_none_or(|c| value * 100 >= c * better_percent))
                    .map(|(spot, _)| spot)
            };
            if let Some(from) = from {
                ai.order(
                    game,
                    Command::MoveItem {
                        player: ai.player,
                        from,
                        to: ItemSpot::Hero(hero, slot),
                        pay: far,
                    },
                    events,
                );
            }
        }
    }
    teach(ai, game, events);
    scrap(ai, game, events);
}

/// Each vial goes to the hero of the highest level that can learn from it.
fn teach(ai: &Ai, game: &mut Seat, events: &mut Vec<Event>) {
    for i in 0..game.view().armory().vault.len() {
        let pupil = {
            let view = game.view();
            let armory = view.armory();
            let Some(ability) = armory.vault[i].as_ref().and_then(|item| item.teaches) else {
                continue;
            };
            let near = |h| view.own_position(h) == view.fortress();
            let rich = view.treasury().mana.floor() >= view.levers().shared.mana_reserve;
            (view.my_heroes().into_iter())
                .filter(|&h| (rich || near(h)) && view.hero_can_learn(h, ability))
                .max_by_key(|&h| view.hero_level(h))
                .map(|h| (h, !near(h)))
        };
        if let Some((hero, far)) = pupil {
            ai.order(
                game,
                Command::MoveItem {
                    player: ai.player,
                    from: ItemSpot::Vault(i),
                    to: ItemSpot::Hero(hero, 0),
                    pay: far,
                },
                events,
            );
        }
    }
}

fn scrap(ai: &Ai, game: &mut Seat, events: &mut Vec<Event>) {
    use f4x_core::item::armory::Spot;
    loop {
        let doomed = {
            let view = game.view();
            let heroes = view.my_heroes();
            if heroes.is_empty() {
                return;
            }
            let kinds: Vec<_> = heroes
                .iter()
                .filter_map(|&h| view.hero_slots(h))
                .flatten()
                .collect();
            let armory = view.armory();
            let vault = armory
                .vault
                .iter()
                .enumerate()
                .filter_map(|(i, item)| Some((Spot::Vault(i), item.as_ref()?)));
            let mut unusable: Vec<(Spot, u32)> = vault
                .filter(|(_, item)| match item.teaches {
                    Some(a) => !heroes.iter().any(|&h| view.hero_can_learn(h, a)),
                    None => !kinds.iter().any(|k| k.fits(item.kind)),
                })
                .map(|(spot, item)| (spot, item.cost))
                .collect();
            if unusable.len() <= game.levers().items.keep_unusable {
                return;
            }
            unusable.sort_by_key(|&(_, cost)| cost);
            unusable[0].0
        };
        if !ai
            .send(
                game,
                Command::ScrapItem {
                    player: ai.player,
                    from: doomed,
                },
                events,
            )
            .is_ok()
        {
            return;
        }
    }
}

/// Whether a price is at most a share (percent) of the gold there is.
fn within_share(price: i32, gold: HalfInt, percent: i32) -> bool {
    i64::from(HalfInt::from_int(price).raw()) * 100 <= i64::from(gold.raw()) * i64::from(percent)
}

/// `AI_Accept_Hero`: we follow its comment, not its arithmetic.
fn accepts_hero(levers: &ItemLevers, price: i32, gold: HalfInt) -> bool {
    within_share(price, gold, levers.hero_gold_percent)
}

/// Computer wizards meet the merchant too (`divergences.md` 11).
fn accepts_item(levers: &ItemLevers, price: i32, gold: HalfInt, heroes: usize) -> bool {
    heroes > 0 && within_share(price, gold, levers.item_gold_percent)
}

fn accepts_mercenaries(levers: &ItemLevers, turn: u32, price: i32, gold: HalfInt) -> bool {
    turn >= levers.mercenary_turn && within_share(price, gold, levers.mercenary_gold_percent)
}

fn item_wanted(view: &PlayerView, item: &Item, price: i32, gold: HalfInt) -> bool {
    let heroes = view.my_heroes().len();
    let levers = &view.levers().items;
    let markup = view.content().rules.config.offer.item_price_markup as i32;
    accepts_item(levers, price, gold, heroes)
        && view.item_worth(item) * markup * 100 >= price * levers.worth_percent
}

pub fn answer(ai: &Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let count = game.view().offers().len();
    for index in (0..count).rev() {
        let (offer, gold, turn) = {
            let view = game.view();
            let Some(offer) = view.offers().get(index).cloned() else {
                continue;
            };
            (offer, view.treasury().gold, game.view().round())
        };
        let accept = match &offer {
            Offer::Hero { price, .. } => accepts_hero(&game.levers().items, *price, gold),
            Offer::Summoned { .. } => true,
            Offer::Mercenaries { price, .. } => {
                accepts_mercenaries(&game.levers().items, turn, *price, gold)
            }
            Offer::Item { item, price } | Offer::Resale { item, price, .. } => {
                item_wanted(&game.view(), item, *price, gold)
            }
        };
        let command = if accept {
            Command::AcceptOffer {
                player: ai.player,
                index,
                name: None,
                at: crate::wizardry::best_circle(&game.view()),
            }
        } else {
            Command::RejectOffer {
                player: ai.player,
                index,
            }
        };
        if !ai.send(game, command, events).is_ok() && accept {
            ai.order(
                game,
                Command::RejectOffer {
                    player: ai.player,
                    index,
                },
                events,
            );
        }
    }
}

#[allow(clippy::disallowed_types)]
pub fn answer_resales(game: &mut f4x_master::Game, ais: &[Ai]) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..game.player_ids().len() {
        let waiting: Vec<_> = game
            .player_ids()
            .into_iter()
            .filter(|&p| ais.iter().any(|ai| ai.player == p))
            .filter(|&p| {
                PlayerView::new(game, p)
                    .offers()
                    .iter()
                    .any(|o| matches!(o, Offer::Resale { .. }))
            })
            .collect();
        if waiting.is_empty() {
            break;
        }
        for player in waiting {
            let Some(ai) = ais.iter().find(|ai| ai.player == player) else {
                continue;
            };
            let (index, price, item, gold) = {
                let view = PlayerView::new(game, player);
                let Some(index) = view
                    .offers()
                    .iter()
                    .position(|o| matches!(o, Offer::Resale { .. }))
                else {
                    continue;
                };
                let Offer::Resale { item, price, .. } = view.offers()[index].clone() else {
                    continue;
                };
                (index, price, item, view.treasury().gold)
            };
            let command = if item_wanted(&PlayerView::new(game, player), &item, price, gold) {
                Command::AcceptOffer {
                    player,
                    index,
                    name: None,
                    at: None,
                }
            } else {
                Command::RejectOffer { player, index }
            };
            ai.order(&mut Seat::new(game, player), command, &mut events);
        }
    }
    events
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::levers;
    use f4x_core::player::offer::OfferKind;
    use f4x_core::player::PlayerId;
    use f4x_core::world::World;
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    const P1: PlayerId = PlayerId(1);

    fn game() -> Result<Game, Box<dyn std::error::Error>> {
        crate::testworld::fresh_game()
    }

    fn set_gold(w: &mut Game, player: PlayerId, gold: i32) -> TestResult {
        w.treasury_mut(player)
            .ok_or("the player has a treasury")?
            .gold = f4x_def::half_int::HalfInt::from_int(gold);
        Ok(())
    }

    fn offer_hero(w: &mut Game) {
        w.set_fame(P1, 100);
        let round = w.round();
        assert!(
            (0..500).any(|_| w.cheat_offer(P1, OfferKind::Hero, round).is_some()),
            "no hero was ever offered"
        );
    }

    #[test]
    fn a_computer_wizard_hires_the_hero_it_can_pay_for_and_turns_down_one_it_cannot() -> TestResult
    {
        let mut w = game()?;
        let ai = Ai::new(P1);
        set_gold(&mut w, P1, 5000)?;
        offer_hero(&mut w);
        let mut events = Vec::new();
        answer(&ai, &mut Seat::new(&mut w, P1), &mut events);
        assert!(
            events.iter().any(|e| matches!(e, Event::HeroJoined { .. })),
            "{events:?}"
        );
        assert!(w.offers(P1).is_empty());
        set_gold(&mut w, P1, 0)?;
        offer_hero(&mut w);
        let mut events = Vec::new();
        answer(&ai, &mut Seat::new(&mut w, P1), &mut events);
        assert!(!events.iter().any(|e| matches!(e, Event::HeroJoined { .. })));
        assert!(w.offers(P1).is_empty());
        Ok(())
    }

    #[test]
    fn a_company_is_hired_from_its_turn_on_for_its_share_of_the_gold() {
        let items = &levers().items;
        let (first, gold) = (items.mercenary_turn, HalfInt::from_int(1000));
        let most = 10 * items.mercenary_gold_percent;
        assert!(accepts_mercenaries(items, first, most, gold));
        assert!(!accepts_mercenaries(items, first, most + 1, gold));
        assert!(!accepts_mercenaries(items, first - 1, most, gold));
    }

    #[test]
    fn mercenaries_wait_for_the_first_mercenary_turn() -> TestResult {
        let mut w = game()?;
        let ai = Ai::new(P1);
        set_gold(&mut w, P1, 100_000)?;
        let first = levers().items.mercenary_turn;
        w.set_round(first - 10);
        let mut got = 0;
        for _ in 0..50 {
            let round = w.round();
            if w.cheat_offer(P1, OfferKind::Mercenaries, round).is_some() {
                got += 1;
            }
        }
        assert!(
            got > 0,
            "the wizard needs a unit on a plane to be offered any"
        );
        let mut events = Vec::new();
        answer(&ai, &mut Seat::new(&mut w, P1), &mut events);
        assert!(!events
            .iter()
            .any(|e| matches!(e, Event::MercenariesHired { .. })));
        assert!(w.offers(P1).is_empty());
        w.set_round(first);
        let round = w.round();
        w.cheat_offer(P1, OfferKind::Mercenaries, round);
        let mut events = Vec::new();
        answer(&ai, &mut Seat::new(&mut w, P1), &mut events);
        assert!(events
            .iter()
            .any(|e| matches!(e, Event::MercenariesHired { .. })));
        Ok(())
    }

    #[test]
    fn a_computer_wizard_buys_the_merchants_item_once_it_has_a_hero_and_puts_it_on_the_hero(
    ) -> TestResult {
        let mut w = game()?;
        let ai = Ai::new(P1);
        set_gold(&mut w, P1, 100_000)?;
        let round = w.round();
        w.cheat_offer(P1, OfferKind::Item, round)
            .ok_or("an item is offered")?;
        let mut events = Vec::new();
        answer(&ai, &mut Seat::new(&mut w, P1), &mut events);
        assert!(w.offers(P1).is_empty());
        assert!(w.items().armory(P1).items().next().is_none());
        offer_hero(&mut w);
        answer(&ai, &mut Seat::new(&mut w, P1), &mut events);
        let hero = *PlayerView::new(&w, P1)
            .my_heroes()
            .first()
            .ok_or("the wizard hired a hero")?;
        let mut equipped = false;
        for _ in 0..40 {
            let round = w.round();
            if w.cheat_offer(P1, OfferKind::Item, round).is_none() {
                continue;
            }
            answer(&ai, &mut Seat::new(&mut w, P1), &mut events);
            equip(&ai, &mut Seat::new(&mut w, P1), &mut events);
            if !w.items().carried(hero).is_empty() {
                equipped = true;
                break;
            }
        }
        assert!(equipped, "the hero never got an item");
        Ok(())
    }

    #[test]
    fn a_hero_away_from_the_fortress_gets_the_item_when_the_mana_pays_the_move() -> TestResult {
        let mut w = game()?;
        let ai = Ai::new(P1);
        set_gold(&mut w, P1, 100_000)?;
        let hero = w.hire_hero(P1, 1).map_err(|e| format!("{e:?}"))?;
        let fortress = PlayerView::new(&w, P1).fortress().ok_or("a fortress")?;
        let away = crate::testworld::at(fortress.x + 3, fortress.y);
        w.cheat_move_unit(hero, away);
        let item = sword(&w)?;
        w.give_item(P1, item);
        let mana = |w: &mut Game, m: i32| -> TestResult {
            w.treasury_mut(P1).ok_or("a treasury")?.mana = f4x_def::half_int::HalfInt::from_int(m);
            Ok(())
        };
        mana(&mut w, levers().shared.mana_reserve - 1)?;
        equip(&ai, &mut Seat::new(&mut w, P1), &mut Vec::new());
        assert!(
            w.items().carried(hero).is_empty(),
            "too little mana: it waits"
        );
        mana(&mut w, levers().shared.mana_reserve + 100)?;
        equip(&ai, &mut Seat::new(&mut w, P1), &mut Vec::new());
        assert!(
            !w.items().carried(hero).is_empty(),
            "the far hero takes the item"
        );
        Ok(())
    }

    fn sword(w: &World) -> Result<f4x_core::item::Item, &'static str> {
        w.content()
            .rules
            .items
            .iter()
            .map(|(_, def)| def)
            .find(|def| def.kind == f4x_def::rules::ItemKind::Sword)
            .map(f4x_core::item::Item::from_def)
            .ok_or("the shipped content has a sword")
    }

    #[test]
    fn a_computer_wizard_with_a_hero_and_the_gold_buys_a_resold_item_and_one_without_does_not(
    ) -> TestResult {
        use f4x_core::item::armory::Spot;
        let mut w = game()?;
        let seller = PlayerId(0);
        let sell = |w: &mut Game| -> Result<Vec<Event>, &'static str> {
            let item = sword(w)?;
            w.give_item(seller, item);
            let mut events = w.command(Command::SellItem {
                player: seller,
                from: Spot::Vault(0),
            });
            events.extend(answer_resales(w, &crate::computer_ais(w)));
            Ok(events)
        };
        set_gold(&mut w, P1, 5000)?;
        let events = sell(&mut w)?;
        assert!(w.offers(P1).is_empty());
        assert!(!events.iter().any(|e| matches!(e, Event::ItemMade { .. })));
        assert_eq!(w.items().armory(P1).vault.iter().flatten().count(), 0);
        offer_hero(&mut w);
        let mut hired = Vec::new();
        answer(&Ai::new(P1), &mut Seat::new(&mut w, P1), &mut hired);
        assert!(!w.units().hero_units(P1).is_empty(), "{hired:?}");
        let gold = |w: &mut Game, player| w.treasury_mut(player).map(|t| t.gold);
        let (buyer_before, seller_before) = (gold(&mut w, P1), gold(&mut w, seller));
        let events = sell(&mut w)?;
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::ItemMade { player: P1, .. })),
            "{events:?}"
        );
        let paid = gold(&mut w, seller).zip(seller_before).map(|(a, b)| a - b);
        assert!(paid.is_some_and(|p| p > 0), "the seller was paid: {paid:?}");
        assert_eq!(
            gold(&mut w, P1),
            buyer_before.zip(paid).map(|(g, p)| g - p),
            "the buyer pays what the seller was paid"
        );
        assert_eq!(w.items().armory(P1).vault.iter().flatten().count(), 1);
        Ok(())
    }

    fn shipped_item(num: u16) -> f4x_core::item::Item {
        let content = crate::testworld::shipped();
        let id = content
            .rules
            .items
            .id_numbered(num)
            .expect("the content has the item");
        f4x_core::item::Item::from_def(content.rules.items.get(id))
    }

    fn with_hero_of(
        kind: f4x_def::rules::HeroKind,
    ) -> Result<(Game, Ai, hecs::Entity), Box<dyn std::error::Error>> {
        for burn in 0..200 {
            let mut w = game()?;
            for _ in 0..burn {
                w.roll(2);
            }
            set_gold(&mut w, P1, 100_000)?;
            offer_hero(&mut w);
            let ai = Ai::new(P1);
            answer(&ai, &mut Seat::new(&mut w, P1), &mut Vec::new());
            let Some(&hero) = PlayerView::new(&w, P1).my_heroes().first() else {
                continue;
            };
            let of_kind = w
                .units()
                .unit_def(hero)
                .and_then(|d| d.hero.as_ref())
                .is_some_and(|h| h.kind == kind);
            if of_kind {
                return Ok((w, ai, hero));
            }
        }
        Err("no hero of that kind was offered".into())
    }

    #[test]
    fn a_hero_gives_up_an_item_for_one_that_suits_it_a_good_deal_better() -> TestResult {
        let (mut w, ai, hero) = with_hero_of(f4x_def::rules::HeroKind::Warrior)?;
        let (base, little, much) = (
            shipped_item(1 /* sword_of_mallana */),
            shipped_item(160 /* sword_of_cannae, as good */),
            shipped_item(163 /* the_revenge_of_orculs */),
        );
        let (base_cost, much_cost) = (base.cost, much.cost);
        w.give_item(P1, base);
        equip(&ai, &mut Seat::new(&mut w, P1), &mut Vec::new());
        assert_eq!(w.items().carried(hero).len(), 1);
        w.give_item(P1, little);
        equip(&ai, &mut Seat::new(&mut w, P1), &mut Vec::new());
        assert_eq!(w.items().carried(hero)[0].1.cost, base_cost);
        w.give_item(P1, much);
        equip(&ai, &mut Seat::new(&mut w, P1), &mut Vec::new());
        assert_eq!(w.items().carried(hero)[0].1.cost, much_cost);
        assert!(w.items().armory(P1).items().any(|i| i.cost == base_cost));
        Ok(())
    }

    #[test]
    fn items_no_hero_can_carry_are_scrapped_for_mana_but_two_are_kept() -> TestResult {
        let (mut w, ai, _) = with_hero_of(f4x_def::rules::HeroKind::Warrior)?;
        let staves: Vec<_> = [40, 41, 128, 204].map(shipped_item).into();
        let mut costs: Vec<u32> = staves.iter().map(|i| i.cost).collect();
        costs.sort();
        for staff in staves {
            w.give_item(P1, staff);
        }
        let mana = w.player(P1).ok_or("a player")?.treasury().mana;
        equip(&ai, &mut Seat::new(&mut w, P1), &mut Vec::new());
        let left: Vec<u32> = w.items().armory(P1).items().map(|i| i.cost).collect();
        assert_eq!(left.len(), 2, "{left:?}");
        assert!(
            left.iter().all(|&c| c >= costs[2]),
            "the cheapest go first: {left:?}"
        );
        assert!(w.player(P1).ok_or("a player")?.treasury().mana > mana);
        Ok(())
    }
}
