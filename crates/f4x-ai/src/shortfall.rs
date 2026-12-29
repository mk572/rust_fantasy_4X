//! Choosing what to give up when mana, gold or food run short.

use f4x_core::player::shortfall::TreasuryShortfall;
use f4x_core::player::upkeep::Shortfall;
use f4x_core::player::view::PlayerView;
use f4x_core::spell::cast::UpkeepKind;
use f4x_core::world::{Command, Event};
use f4x_def::half_int::HalfInt;
use std::cmp::Reverse;

use crate::lever::Levered;
use crate::Ai;
use f4x_master::Seat;

pub fn run(ai: &Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let me = ai.player;
    if let Some(short) = game.view().upkeep_shortfall() {
        let items = choose_upkeep(&short);
        ai.order(game, Command::ReleaseUpkeep { player: me, items }, events);
    }
    sell_for_gold(ai, game, events);
    // The turn brought eaters and moved garrisons since its start: workers farm before anybody starves.
    if game.view().treasury_shortfall().is_some() {
        ai.order(game, Command::BalanceFarmers { player: me }, events);
    }
    let Some(short) = game.view().treasury_shortfall() else {
        return;
    };
    let units = choose_troops(&short);
    let scrap = game
        .view()
        .item_overflow(&units)
        .map(|o| o.default_scrap)
        .unwrap_or_default();
    ai.order(
        game,
        Command::ReleaseTroops {
            player: me,
            units,
            scrap,
        },
        events,
    );
}

fn sell_for_gold(ai: &Ai, game: &mut Seat, events: &mut Vec<Event>) {
    loop {
        let missing = game
            .view()
            .treasury_shortfall()
            .map_or(HalfInt::ZERO, |s| s.missing(&[]).1);
        if missing == HalfInt::ZERO {
            return;
        }
        let Some((city, building)) = next_sale(&game.view()) else {
            return;
        };
        if !ai
            .send(game, Command::SellBuilding { city, building }, events)
            .is_ok()
        {
            return;
        }
    }
}

fn next_sale(view: &PlayerView) -> Option<(hecs::Entity, f4x_def::rules::BuildingId)> {
    let rules = &view.content().rules;
    let order = &view.levers().economy.sell_order;
    view.my_cities()
        .into_iter()
        .filter(|&(city, _)| !view.sold_this_turn(city))
        .flat_map(|(city, _)| {
            view.city_buildings(city)
                .into_iter()
                .map(move |building| (city, building))
        })
        .filter_map(|(city, building)| {
            let paid_for = rules.buildings.get(building).upkeep_gold > 0;
            let rank = order.iter().position(|&b| b == building && paid_for)?;
            view.sale_price(city, building).ok()?;
            Some((rank, (city, building)))
        })
        .min_by_key(|&(rank, _)| rank)
        .map(|(_, sale)| sale)
}

fn choose_upkeep(short: &Shortfall) -> Vec<UpkeepKind> {
    let mut order: Vec<usize> = (0..short.lines.len()).collect();
    order.sort_by_key(|&i| {
        let line = &short.lines[i];
        (Reverse(line.mana), line.cost, Reverse(i))
    });
    let mut owed = short.owed;
    let mut items = Vec::new();
    for i in order {
        if owed <= short.reserve {
            break;
        }
        items.push(short.lines[i].kind);
        owed -= short.lines[i].mana;
    }
    items
}

fn choose_troops(short: &TreasuryShortfall) -> Vec<hecs::Entity> {
    let mut released: Vec<hecs::Entity> = Vec::new();
    for want_food in [true, false] {
        let mut order: Vec<usize> = (0..short.troops.len()).collect();
        order.sort_by_key(|&i| {
            let t = &short.troops[i];
            let upkeep = if want_food {
                t.food.raw()
            } else {
                t.gold.raw()
            };
            let worth_per_upkeep = if upkeep > 0 {
                t.cost.saturating_mul(100) / upkeep as u32
            } else {
                u32::MAX
            };
            (
                t.hero,
                t.ship && t.aboard > 0,
                worth_per_upkeep,
                Reverse(upkeep),
                Reverse(i),
            )
        });
        for &i in &order {
            let (food, gold) = short.missing(&released);
            let missing = if want_food {
                food > f4x_def::half_int::HalfInt::ZERO
            } else {
                gold > 0
            };
            if !missing {
                break;
            }
            let t = &short.troops[i];
            let helps = if want_food {
                t.food.raw() > 0
            } else {
                t.gold > 0
            };
            if helps && !released.contains(&t.unit) {
                released.push(t.unit);
            }
        }
    }
    released
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn, COAST_CITY, P0};
    use f4x_core::world::World;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn the_ai_lets_go_of_the_units_it_cannot_feed_or_pay_for() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.command(Command::SetTaxRate {
            player: P0,
            rate: 0,
        });
        // More than the town feeds with every citizen on the fields.
        let mut army = Vec::new();
        for x in [8, 9, 10] {
            army.extend(spawn(
                &mut w,
                P0,
                at(x, 6),
                104, /* high_men_spearmen */
                8,
            ));
            w.command(Command::BalanceFarmers { player: P0 });
            let t = w.budget(P0);
            if t.food_upkeep > t.food_surplus {
                break;
            }
        }
        w.treasury_mut(P0).ok_or("player 0 has a treasury")?.gold =
            f4x_def::half_int::HalfInt::from_int(3);
        let t = w.budget(P0);
        assert!(t.food_upkeep > t.food_surplus, "the town cannot feed them");
        assert!(w.treasury_shortfall(P0).is_some());
        let mut events = Vec::new();
        run(&Ai::new(P0), &mut Seat::new(&mut w, P0), &mut events);
        assert!(w.treasury_shortfall(P0).is_none(), "the books balance");
        let left = army
            .iter()
            .filter(|&&u| w.units().unit_owner(u).is_some())
            .count();
        assert!(left < army.len(), "some went");
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Shortage {
                what: f4x_core::world::Shortage::Food,
                ..
            }
        )));
        let kept: Vec<_> = army
            .iter()
            .map(|&u| w.units().unit_owner(u).is_some())
            .collect();
        assert!(kept.windows(2).all(|pair| pair[0] || !pair[1]), "{kept:?}");
        Ok(())
    }

    #[test]
    fn workers_go_to_the_fields_before_a_unit_is_let_go() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.command(Command::BalanceFarmers { player: P0 });
        let mut army = 0;
        while w.treasury_shortfall(P0).is_none() {
            spawn(&mut w, P0, at(9, 6), 104 /* high_men_spearmen */, 1);
            army += 1;
        }
        run(&Ai::new(P0), &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(w.treasury_shortfall(P0).is_none());
        assert_eq!(w.units().units_at(at(9, 6)).len(), army, "nobody went");
        Ok(())
    }

    #[test]
    fn a_building_another_one_needs_is_not_put_up_for_sale() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let pos = at(COAST_CITY.0, COAST_CITY.1);
        crate::testworld::build(
            &mut w,
            pos,
            &[
                0,  /* barracks */
                5,  /* smithy */
                13, /* library */
            ],
        );
        let city = w.economy().city_at(pos).ok_or("player 0 has a city")?;
        let smithy = f4x_def::rules::BuildingId::new(5 /* smithy */);
        let library = f4x_def::rules::BuildingId::new(13 /* library */);
        let name = |w: &World, b| w.content().rules.buildings.get(b).id.clone();
        let sale = |w: &World| next_sale(&PlayerView::new(w, P0)).map(|(_, b)| name(w, b));
        assert_eq!(sale(&w).as_deref(), Some("library"));
        crate::testworld::build(&mut w, pos, &[6 /* stables */]);
        assert!(w.economy().sale_price(city, smithy).is_err());
        assert_eq!(sale(&w).as_deref(), Some("library"));
        w.scenario_set_building(city, library, false);
        assert_eq!(sale(&w), None);
        Ok(())
    }

    #[test]
    fn heroes_and_loaded_ships_are_the_last_to_go() {
        use f4x_core::player::shortfall::{TreasuryShortfall, TroopLine};
        let mut ecs = hecs::World::new();
        let e: Vec<_> = (0..4).map(|_| ecs.spawn(())).collect();
        let line = |unit, cost, hero, ship, aboard| TroopLine {
            unit,
            gold: f4x_def::half_int::HalfInt::from_int(1),
            food: f4x_def::half_int::HalfInt::ZERO,
            hero,
            cost,
            ship,
            aboard,
        };
        let short = TreasuryShortfall {
            food_upkeep: f4x_def::half_int::HalfInt::ZERO,
            food_surplus: f4x_def::half_int::HalfInt::ZERO,
            gold: f4x_def::half_int::HalfInt::from_int(1),
            fame: 0,
            troops: vec![
                line(e[0], 500, true, false, 0),
                line(e[1], 100, false, true, 2),
                line(e[2], 100, false, false, 0),
                line(e[3], 50, false, false, 0),
            ],
            default_release: Vec::new(),
        };
        assert_eq!(choose_troops(&short), vec![e[3], e[2], e[1]]);
    }
}
