//! Running short of mana, gold or food: the AI chooses what to give up as a
//! player does, through `ReleaseUpkeep` and `ReleaseTroops`, instead of leaving it to the turn
//! end. The choice is the AI's own (the game's default is only a fallback), and plain and fixed,
//! so the scripted AI is deterministic: what costs the most of the missing resource goes first
//! and, among equals, what is cheapest to replace, then the newest; ships with passengers and
//! heroes last. Mana: spells and summons; gold: first sell buildings that do the AI no good,
//! then let go of units; food: units that eat.

use f4x_core::player::shortfall::TreasuryShortfall;
use f4x_core::player::upkeep::Shortfall;
use f4x_core::player::view::PlayerView;
use f4x_core::spell::cast::UpkeepKind;
use f4x_core::world::{Command, Event};
use f4x_def::half_int::HalfInt;
use std::cmp::Reverse;

use crate::Ai;
use f4x_master::Seat;

/// Buildings the AI sells first when the gold runs out, most dispensable first.
const SELL_ORDER: &[&str] = &[
    "university",
    "sages_guild",
    "library",
    "armory",
    "smithy",
    "sawmill",
    "foresters_guild",
    "miners_guild",
    "bank",
];

pub fn run(ai: &Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let me = ai.player;
    if let Some(short) = game.view().upkeep_shortfall() {
        let items = choose_upkeep(&short);
        ai.order(game, Command::ReleaseUpkeep { player: me, items }, events);
    }
    sell_for_gold(ai, game, events);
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

/// Sell dispensable buildings while the gold is short, one at a time.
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
    let cities = view.my_cities();
    let rules = &view.content().rules;
    for name in SELL_ORDER {
        for &(city, _) in &cities {
            if view.sold_this_turn(city) {
                continue;
            }
            // Not one that another building of the city needs: the sale would be refused.
            if let Some(b) = view.city_buildings(city).into_iter().find(|&b| {
                rules.buildings.get(b).id == *name
                    && rules.buildings.get(b).upkeep_gold > 0
                    && view.sale_price(city, b).is_ok()
            }) {
                return Some((city, b));
            }
        }
    }
    None
}

/// The spells and summons to give up: the highest mana upkeep first, then the cheapest to
/// replace, then the newest, until the reserve covers the rest.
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

/// The units to let go: those with the highest upkeep in the missing resource first, then the
/// cheapest to make, then the newest; ships carrying passengers and heroes last. Food is settled
/// first, and a unit let go for food no longer counts for gold.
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
            // The least worth for what it costs to keep goes first: a spearman before a dragon,
            // whatever the dragon's upkeep. Units that do not cost the resource are not let go.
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
#[allow(clippy::disallowed_types)] // a test builds the world, then plays through a seat (task 906)
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn, COAST_CITY, P0};
    use f4x_core::world::World;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn the_ai_lets_go_of_the_units_it_cannot_feed_or_pay_for() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let army = spawn(&mut w, P0, at(9, 6), 104 /* high_men_spearmen */, 8);
        w.treasury_mut(P0).ok_or("player 0 has a treasury")?.gold =
            f4x_def::half_int::HalfInt::from_int(3);
        w.command(Command::SetTaxRate {
            player: P0,
            rate: 0,
        });
        let t = w.budget(P0);
        assert!(t.food_upkeep > t.food_surplus, "the town cannot feed eight");
        assert!(w.treasury_shortfall(P0).is_some());
        let mut events = Vec::new();
        run(&Ai::new(P0), &mut Seat::new(&mut w, P0), &mut events);
        assert!(w.treasury_shortfall(P0).is_none(), "the books balance");
        let left = army
            .iter()
            .filter(|&&u| w.units().unit_owner(u).is_some())
            .count();
        assert!(left < 8, "some went");
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Shortage {
                what: f4x_core::world::Shortage::Food,
                ..
            }
        )));
        // Those let go are the last made: the oldest stay as long as any do.
        let kept: Vec<_> = army
            .iter()
            .map(|&u| w.units().unit_owner(u).is_some())
            .collect();
        assert!(kept.windows(2).all(|pair| pair[0] || !pair[1]), "{kept:?}");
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
                3,  /* barracks */
                8,  /* smithy */
                16, /* library */
            ],
        );
        let city = w.economy().city_at(pos).ok_or("player 0 has a city")?;
        let smithy = f4x_def::rules::BuildingId::new(8) /* smithy */;
        let library = f4x_def::rules::BuildingId::new(16) /* library */;
        let name = |w: &World, b| w.content().rules.buildings.get(b).id.clone();
        let sale = |w: &World| next_sale(&PlayerView::new(w, P0)).map(|(_, b)| name(w, b));
        assert_eq!(sale(&w).as_deref(), Some("library"));
        // The stables need the smithy: the smithy is no longer on offer, the library still is.
        crate::testworld::build(&mut w, pos, &[9 /* stables */]);
        assert!(w.economy().sale_price(city, smithy).is_err());
        assert_eq!(sale(&w).as_deref(), Some("library"));
        // Without the library nothing else is both dispensable and free to sell.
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
        // Four gold of upkeep against one: three must go, the hero stays.
        assert_eq!(choose_troops(&short), vec![e[3], e[2], e[1]]);
    }
}
