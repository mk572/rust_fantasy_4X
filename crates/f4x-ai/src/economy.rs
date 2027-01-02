//! Research, spells and what cities build.

use crate::setting::strategy::EconomyLevers;

use crate::lever::Levered;
use f4x_core::city::autobuild::{BuildPlan, Focus, Mix};
use f4x_core::city::production::ProductionItem;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::world::{Command, Event};
use f4x_def::half_int::HalfInt;

use crate::builder;
use crate::view::is_fighter;
use crate::Ai;
use f4x_master::Seat;

pub fn taxes(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let wanted_net = game.levers().economy.net;
    let max_rate = game.levers().economy.max_tax_rate;
    let me = ai.player;
    let mut best: Option<(HalfInt, u8)> = None;
    let mut chosen = None;
    let view = game.view();
    for rate in 0..=max_rate {
        let net = view.budget_at_tax(rate).net_gold();
        if best.is_none_or(|(n, _)| net > n) {
            best = Some((net, rate));
        }
        if net >= wanted_net {
            chosen = Some(rate);
            break;
        }
    }
    let rate = chosen.or(best.map(|(_, r)| r)).unwrap_or(1);
    ai.order(game, Command::SetTaxRate { player: me, rate }, events);
}

fn ships_wanted(ai: &Ai, view: &PlayerView) -> usize {
    let levers = &view.levers().economy;
    let base = levers.ships;
    let landings = ai.landings().len();
    if landings == 0 {
        return base;
    }
    let fighters = view
        .my_units()
        .into_iter()
        .filter(|&u| is_fighter(view, u))
        .count();
    (base + fighters / levers.fighters_per_ship).min(levers.max_ships * landings)
}

#[derive(Clone, Copy)]
struct Growth {
    free_sites: usize,
    wide: f32,
    /// Whether this city is one the settlers come from.
    settles: bool,
}

#[derive(Clone, Copy, Default)]
struct Roster {
    idle_fighters: usize,
    marching: usize,
    free_places: usize,
    waiting: usize,
}

impl Roster {
    fn of(view: &PlayerView) -> Roster {
        use crate::roles::Role;
        let units = view.my_units();
        let tasks = view.tasks();
        let idle_fighters = units
            .iter()
            .filter(|&&u| {
                is_fighter(view, u) && tasks.roles.is(view.serial_of(u), Role::AwaitingOrders)
            })
            .count();
        let waiting = tasks.roles.waiting_for_ship().len();
        Roster {
            idle_fighters,
            marching: tasks.roles.count(Role::March),
            free_places: units
                .iter()
                .filter(|&&u| tasks.roles.is(view.serial_of(u), Role::TransportFree))
                .map(|&u| view.unit_stat(u, f4x_def::rules::Stat::Transport).max(0) as usize)
                .sum(),
            waiting,
        }
    }

    fn short_of_ships(&self, landing: bool, min_load: usize) -> bool {
        let need = self.waiting + if landing { min_load } else { 0 };
        self.free_places < need
    }

    fn idle_army(&self, surplus: usize) -> bool {
        self.idle_fighters >= surplus
    }
}

fn scout_item(
    view: &PlayerView,
    city: hecs::Entity,
    spare_food: HalfInt,
) -> Option<ProductionItem> {
    let rules = &view.content().rules;
    rules
        .units
        .iter()
        .filter(|(_, d)| {
            d.kind.is_normal()
                && !d.is_settler()
                && d.stats
                    .get(&f4x_def::rules::Stat::Melee)
                    .is_some_and(|m| m.floor() > 0)
                && d.deck.is_none()
                && d.upkeep.food <= spare_food
        })
        .map(|(id, d)| {
            let moves = d
                .stats
                .get(&f4x_def::rules::Stat::Moves)
                .map_or(0, |m| m.floor());
            (std::cmp::Reverse(moves), d.cost, id)
        })
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(|(_, _, id)| ProductionItem::Unit(id))
        .find(|&i| view.can_build(city, i).is_ok())
}

#[derive(Clone, Copy)]
struct Pressure {
    threatened: bool,
    war_force: Option<usize>,
    roster: Roster,
}

/// What the race of a city adds to the growth of every city its settlers found.
fn race_growth(view: &PlayerView, city: hecs::Entity) -> i32 {
    use f4x_def::rules::stats::{compute, passive_modifiers, Source};
    let Some(race) = view.city_race(city) else {
        return 0;
    };
    let effects = &view.content().rules.races.get(race).effects;
    let mods = passive_modifiers(effects, Source::Other);
    compute(f4x_def::rules::Stat::CityGrowth, 0, &mods)
}

/// The cities that leave the settlers to another one: a city is founded by people of its settlers' race, so they
/// come from the race that grows fastest, as long as its city makes them in reasonable time.
fn leave_settling(
    view: &PlayerView,
    mine: &[(hecs::Entity, Position)],
    threatened: &[Position],
) -> Vec<hecs::Entity> {
    let levers = &view.levers().economy;
    let able: Vec<(hecs::Entity, i32, f32)> = mine
        .iter()
        .filter(|(_, p)| !threatened.contains(p))
        .filter_map(|&(c, _)| {
            let e = view.city_economy(c)?;
            (e.figures >= levers.settler_size && settler_item(view, c).is_some())
                .then(|| (c, race_growth(view, c), e.production.as_f32()))
        })
        .collect();
    able.iter()
        .filter(|&&(_, growth, makes)| {
            able.iter().any(|&(_, other, other_makes)| {
                other > growth && other_makes >= makes * levers.settler_origin_share
            })
        })
        .map(|&(c, _, _)| c)
        .collect()
}

fn more_settlers(levers: &EconomyLevers, wide: f32) -> usize {
    if wide <= levers.tall_below {
        0
    } else if wide >= levers.wide_above {
        levers.settlers_wide
    } else {
        levers.settlers_middle
    }
}

pub fn cities(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let (mine, mut settlers_planned) = {
        let view = game.view();
        let mut mine = view.my_cities();
        mine.sort_by_key(|(e, _)| view.serial_of(*e));
        let in_production = mine
            .iter()
            .filter(|(e, _)| {
                matches!(
                    view.city_production(*e).item,
                    Some(ProductionItem::Unit(u)) if is_settler_def(&view, u)
                )
            })
            .count();
        let planned = settlers_alive(&view) + in_production;
        (mine, planned)
    };
    let (free_sites, room) = {
        let view = game.view();
        let taken = view.tasks().roles.targets(crate::roles::Role::Settle);
        let list = ai.sites.refreshed(&view);
        (
            crate::city_site::free_sites(list, &taken, &view),
            !list.is_empty(),
        )
    };
    let wide = crate::phase::width(&game.view(), room);
    let leaves = { leave_settling(&game.view(), &mine, &ai.threatened) };
    let war_force = ai.campaign.map(|target| {
        let view = game.view();
        let strength = crate::war_plan::strength_wanted(&view, &ai.city_memory, target);
        crate::war_plan::units_for(&view, strength)
    });
    let empire = Empire::of(&game.view());
    let roster = Roster::of(&game.view());
    let scouts = {
        let view = game.view();
        crate::scout::search_scouts(ai, &view).len()
    };
    let scout_city = (scouts < crate::scout::wanted_now(&game.view(), mine.len(), true)
        && roster.idle_fighters == 0
        && crate::phase::phase(&game.view()) == crate::phase::Phase::Build)
        .then(|| {
            let view = game.view();
            mine.iter()
                .map(|&(c, p)| (c, p))
                .find(|&(c, p)| {
                    view.city_economy(c).is_some_and(|e| e.figures > 0)
                        && view.garrison(p).len() < view.max_tile()
                        && scout_item(&view, c, builder::spare_food(&view)).is_some()
                })
                .map(|(c, _)| c)
        })
        .flatten();
    let (elite, forges) = {
        let view = game.view();
        (crate::forge::active(&view), crate::forge::forges(&view))
    };
    game.kept_budget(|game| {
        let mut queued_food = {
            let view = game.view();
            mine.iter()
                .filter_map(|&(c, _)| match view.city_production(c).item {
                    Some(ProductionItem::Unit(u)) => {
                        Some(view.content().rules.units.get(u).upkeep.food)
                    }
                    _ => None,
                })
                .sum::<HalfInt>()
        };
        for (city, pos) in mine {
            let port_item = {
                let view = game.view();
                let current = view.city_production(city).item;
                if matches!(current, Some(ProductionItem::Unit(u)) if is_settler_def(&view, u)) {
                    settlers_planned = settlers_planned.saturating_sub(1);
                }
                let size = view.city_economy(city).map_or(0, |e| e.figures);
                if size == 0 {
                    if current != Some(ProductionItem::Housing) {
                        ai.order(
                            game,
                            Command::SetProduction {
                                city,
                                item: ProductionItem::Housing,
                            },
                            events,
                        );
                    }
                    continue;
                }
                let rescue_port = (roster.waiting > 0
                    && roster.short_of_ships(false, view.levers().transport.min_load))
                .then(|| rescue_port(&view))
                .flatten();
                let landings = ai.landings();
                let port = landings
                    .iter()
                    .map(|p| p.port)
                    .find(|&p| p == pos)
                    .or(landings.first().map(|p| p.port))
                    .or(ai.sea_port)
                    .or(rescue_port);
                let broke = empire.broke();
                let port_item = (port == Some(pos)
                    && !broke
                    && !matches!(current, Some(ProductionItem::Building(_))))
                .then(|| crate::naval::port_item(&view, city, ai.naval.is_some()))
                .flatten()
                .filter(|_| {
                    roster.short_of_ships(ai.naval.is_some(), view.levers().transport.min_load)
                })
                .filter(|&item| {
                    let needed = if crate::naval::is_trireme(&view, item) {
                        1
                    } else {
                        view.levers().transport.min_load as i32
                    };
                    view.my_units()
                        .iter()
                        .filter(|&&u| crate::view::is_ship(&view, u))
                        .filter(|&&u| view.unit_stat(u, f4x_def::rules::Stat::Transport) >= needed)
                        .count()
                        < ships_wanted(ai, &view)
                });
                let threatened = ai.threatened.contains(&pos);
                // A city in danger drops what it builds for soldiers: what is stored in it stays.
                let soldier = matches!(current, Some(ProductionItem::Unit(u))
                    if view.content().rules.units.get(u).is_fighter());
                let open = builder::is_open(current) || (threatened && !soldier);
                let mut plan = open.then(|| {
                    plan_for(
                        &view,
                        &empire,
                        city,
                        pos,
                        Pressure {
                            threatened,
                            war_force,
                            roster,
                        },
                        &mut settlers_planned,
                        Growth {
                            free_sites,
                            wide,
                            settles: !leaves.contains(&city),
                        },
                    )
                });
                let mut port_item = port_item;
                if port_item.is_none() && scout_city == Some(city) && !broke {
                    port_item = scout_item(&view, city, empire.spare_food - queued_food);
                }
                if let Some(plan) = plan.as_mut() {
                    plan.elite_units |= elite;
                }
                if forges.contains(&city)
                    && !threatened
                    && !broke
                    && port_item.is_none()
                    && view.garrison(pos).len() < view.max_tile()
                {
                    match crate::forge::step(&view, city) {
                        crate::forge::Step::Ready(_) => {
                            if let Some(plan) = plan.as_mut() {
                                plan.mix = Mix::Units;
                                plan.primary = Focus::Offense;
                            }
                        }
                        crate::forge::Step::Build(b) => {
                            if !matches!(current, Some(ProductionItem::Building(_))) {
                                port_item = Some(ProductionItem::Building(b));
                            }
                        }
                        crate::forge::Step::Wait => {}
                    }
                }
                if current == Some(ProductionItem::TradeGoods) {
                    if let Some(plan) = plan.as_mut().filter(|p| p.mix != Mix::Units) {
                        plan.primary = Focus::Balanced;
                        plan.secondary = None;
                    }
                }
                let item = port_item.or_else(|| {
                    plan.map(|plan| {
                        let rival_near = empire.known.iter().any(|&(_, o, p)| {
                            view.is_diplomat(o)
                                && view
                                    .distance(pos, p)
                                    .is_some_and(|d| d <= view.levers().shared.rival_range)
                        });
                        let defenders = view
                            .garrison(pos)
                            .into_iter()
                            .filter(|&u| is_fighter(&view, u))
                            .count() as u32;
                        builder::next_item(
                            &view,
                            city,
                            &plan,
                            builder::Need {
                                net_gold: empire.net,
                                rival_near,
                                garrison_cap: quiet_cap(&view, pos),
                                weak: crate::garrison::is_weak(&view, pos),
                                settler_first: empire.cities <= 1,
                                spare_food: empire.spare_food - queued_food,
                            },
                            defenders,
                        )
                    })
                });
                item
            };
            if let Some(ProductionItem::Unit(u)) = port_item {
                if game.view().city_production(city).item != port_item {
                    queued_food += game.content().rules.units.get(u).upkeep.food;
                }
            }
            if let Some(item) = port_item {
                if game.view().city_production(city).item != Some(item) {
                    ai.order(game, Command::SetProduction { city, item }, events);
                }
            }
        }
    });
    spend_gold(ai, game, events);
}

fn quiet_cap(view: &PlayerView, pos: Position) -> u32 {
    let share = crate::garrison::wanted_share(view, pos);
    if share < crate::view::garrison_wanted(view, pos) as f32 {
        share.ceil() as u32
    } else {
        u32::MAX
    }
}

fn rescue_port(view: &PlayerView) -> Option<Position> {
    let waiting = view
        .tasks()
        .roles
        .waiting_for_ship()
        .into_iter()
        .filter_map(|(s, _)| view.my_unit(s).and_then(|u| view.own_position(u)))
        .min_by_key(|t| (t.plane as u8, t.y, t.x))?;
    view.my_cities()
        .into_iter()
        .filter(|&(c, p)| {
            p.plane == waiting.plane
                && crate::view::is_coastal(view, p)
                && view.city_economy(c).is_some_and(|e| e.figures > 0)
        })
        .min_by_key(|&(_, p)| (view.distance(p, waiting).unwrap_or(u32::MAX), p.y, p.x))
        .map(|(_, p)| p)
}

struct Empire {
    gold: i32,
    net: HalfInt,
    poor_gold: i32,
    spare_food: HalfInt,
    fighters: usize,
    cities: usize,
    home_guard: usize,
    traits: crate::objective::Traits,
    temper: i32,
    known: Vec<(hecs::Entity, f4x_core::player::PlayerId, Position)>,
}

impl Empire {
    fn of(view: &PlayerView) -> Empire {
        let gold = view.treasury().gold.floor();
        let budget = view.budget();
        let my_cities = view.my_cities();
        Empire {
            gold,
            net: budget.net_gold() + (gold / view.levers().economy.gold_spread_turns).max(0),
            poor_gold: view.levers().economy.poor_gold,
            spare_food: builder::spare_food(view),
            fighters: view
                .my_units()
                .into_iter()
                .filter(|&u| is_fighter(view, u))
                .count(),
            cities: my_cities.len(),
            home_guard: my_cities
                .iter()
                .map(|&(_, p)| crate::garrison::wanted_share(view, p))
                .sum::<f32>()
                .ceil() as usize,
            traits: crate::objective::traits(view),
            temper: view.wizard().map_or(0, |w| {
                crate::objective::army_bias(view.levers(), w.personality(), view.difficulty())
            }),
            known: view.known_cities(),
        }
    }

    fn broke(&self) -> bool {
        self.net < 0 && self.gold < self.poor_gold
    }
}

fn plan_for(
    view: &PlayerView,
    empire: &Empire,
    city: hecs::Entity,
    pos: Position,
    pressure: Pressure,
    settlers_planned: &mut usize,
    growth: Growth,
) -> BuildPlan {
    let Pressure {
        threatened,
        war_force,
        roster,
    } = pressure;
    let broke = empire.broke();
    let Empire {
        gold,
        net: _,
        poor_gold: _,
        spare_food,
        fighters,
        cities: all,
        home_guard,
        ref traits,
        temper,
        ref known,
    } = *empire;
    let Growth {
        free_sites,
        wide,
        settles,
    } = growth;
    let room = free_sites > 0;
    let size = view.city_economy(city).map_or(0, |e| e.figures);
    let garrison = view
        .garrison(pos)
        .into_iter()
        .filter(|&u| is_fighter(view, u))
        .count();
    let levers = &view.levers().economy;
    let treasury_ok = empire.net >= 1 && spare_food >= HalfInt::from_int(1);
    let strike = war_force
        .unwrap_or_else(|| traits.strike_base.max(1) + all / levers.cities_per_strike_fighter);
    let strike = (strike as i32 + temper).max(1) as usize;
    let army_short = if threatened {
        true
    } else if roster.idle_army(levers.idle_surplus)
        || crate::phase::phase(view) == crate::phase::Phase::Build
    {
        false
    } else {
        (fighters < home_guard + strike || (war_force.is_some() && roster.marching == 0))
            && treasury_ok
    };
    let expanding = all + *settlers_planned < traits.cities_wanted
        || (room && *settlers_planned < more_settlers(levers, wide));
    let rival_near = known.iter().any(|&(_, o, p)| {
        view.is_diplomat(o)
            && view
                .distance(pos, p)
                .is_some_and(|d| d <= view.levers().shared.rival_range)
    });
    let (primary, secondary) = if rival_near {
        (Focus::Offense, Some(Focus::Defense))
    } else if (expanding && wide > levers.tall_below) || wide >= levers.wide_above {
        traits.expanding
    } else {
        match traits.variety {
            Some((other, every)) if view.serial_of(city).0.is_multiple_of(every) => other,
            _ => traits.settled,
        }
    };
    let full = view.garrison(pos).len() >= view.max_tile();
    let mix = if full {
        Mix::Buildings
    } else if spare_food < HalfInt::from_int(1) && !threatened {
        // An unfed unit starves: build only until there is food to spare.
        Mix::Buildings
    } else if army_short {
        Mix::Units
    } else if roster.idle_army(levers.most_idle) && garrison >= 1 && !threatened {
        Mix::Buildings
    } else if gold >= levers.rich_gold {
        // Gold with nothing to buy.
        Mix::Units
    } else if wide <= levers.tall_below && garrison >= 1 {
        // A tall wizard builds up its cities.
        Mix::Buildings
    } else if broke && garrison >= 1 {
        Mix::Buildings
    } else {
        Mix::Both
    };
    let wanted = traits.cities_wanted;
    let cap = if free_sites == 0 {
        usize::from(all <= 1 && all + *settlers_planned < wanted)
    } else if all + *settlers_planned < wanted {
        free_sites
    } else {
        free_sites.min(more_settlers(&view.levers().economy, wide).max(1))
    };
    let settlers = settles
        && !threatened
        && *settlers_planned < cap
        && size >= levers.settler_size
        && !broke
        && spare_food >= HalfInt::ZERO
        && settler_item(view, city).is_some();
    if settlers {
        *settlers_planned += 1;
    }
    BuildPlan {
        mix,
        primary,
        secondary,
        settlers,
        min_settler_pop: levers.settler_size,
        event_prompt: false,
        eager_settlers: true,
        elite_units: crate::phase::phase(view) == crate::phase::Phase::Win,
    }
}

pub(crate) fn gold_reserve(view: &PlayerView) -> i32 {
    let net = view.budget().net_gold().floor().max(0);
    let levers = &view.levers().economy;
    levers.gold_reserve_base + levers.gold_reserve_income * net
}

/// Settlers first, then soldiers where they are needed at once, whatever they cost; anything else waits
/// until it costs the least for each production, and then what saves the most turns comes first.
fn spend_gold(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let reserve = gold_reserve(&game.view());
    let wanted = {
        let view = game.view();
        let factors = view.content().rules.config.city.buy_factor;
        let least = factors.iter().copied().min().unwrap_or(1) as i32;
        let mut wanted: Vec<(u32, u32, HalfInt, hecs::Entity)> = Vec::new();
        for (city, pos) in view.my_cities() {
            let Some(item) = view.city_production(city).item else {
                continue;
            };
            let bare = view.garrison(pos).is_empty()
                || ai.threatened.contains(&pos)
                || crate::garrison::is_weak(&view, pos);
            let rank = match item {
                ProductionItem::Unit(u) if is_settler_def(&view, u) => 0,
                ProductionItem::Unit(_) if bare => 1,
                ProductionItem::Building(_) => 2,
                ProductionItem::Unit(_) => 3,
                _ => continue,
            };
            let Some(cost) = view.buy_cost(city) else {
                continue;
            };
            let left = view.production_remaining(city);
            let made = view
                .city_economy(city)
                .map_or(HalfInt::ZERO, |e| e.production)
                .max(HalfInt::from_int(1));
            let turns = (left.as_f32() / made.as_f32()).ceil() as u32;
            if turns > 1 && (rank < 2 || cost <= left * least) {
                wanted.push((rank, turns, cost, city));
            }
        }
        wanted.sort_by_key(|&(rank, turns, cost, city)| {
            (rank, std::cmp::Reverse(turns), cost, view.serial_of(city))
        });
        wanted
    };
    for (_, _, cost, city) in wanted {
        let gold = game.view().treasury().gold;
        if gold - cost >= HalfInt::from_int(reserve) {
            ai.order(game, Command::BuyProduction { city }, events);
        }
    }
}

fn settlers_alive(view: &PlayerView) -> usize {
    view.my_units()
        .into_iter()
        .filter(|&u| view.unit_is_settler(u))
        .count()
}

fn is_settler_def(view: &PlayerView, unit: f4x_def::rules::UnitId) -> bool {
    view.content().rules.units.get(unit).is_settler()
}

fn settler_item(view: &PlayerView, city: hecs::Entity) -> Option<ProductionItem> {
    let rules = &view.content().rules;
    rules
        .units
        .iter()
        .filter(|(_, d)| d.is_settler() /* create_outpost */)
        .map(|(id, _)| ProductionItem::Unit(id))
        .find(|&i| view.can_build(city, i).is_ok())
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{game, COAST_CITY, P0};
    use f4x_core::world::World;
    use f4x_master::Game;
    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn capital(w: &World) -> Result<hecs::Entity, &'static str> {
        w.economy()
            .city_at(crate::testworld::at(COAST_CITY.0, COAST_CITY.1))
            .ok_or("player 0 has a city on the coast")
    }

    fn plan_of(w: &Game, ai: &Ai, city: hecs::Entity) -> Result<BuildPlan, &'static str> {
        let view = PlayerView::new(w, P0);
        let pos = w.city_position(city).ok_or("the city has a position")?;
        let empire = Empire::of(&view);
        let mut planned = settlers_alive(&view);
        Ok(plan_for(
            &view,
            &empire,
            city,
            pos,
            Pressure {
                threatened: false,
                war_force: None,
                roster: Roster::of(&view),
            },
            &mut planned,
            Growth {
                free_sites: crate::city_site::free_sites(
                    &crate::city_site::scan(&view),
                    &ai.tasks(w).roles.targets(crate::roles::Role::Settle),
                    &view,
                ),
                wide: crate::phase::width(&view, crate::city_site::has_sites(&view)),
                settles: true,
            },
        ))
    }

    #[test]
    fn a_young_wizard_plans_for_growth_and_the_city_builds_by_the_plan() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.explore(P0, crate::testworld::at(7, 6), HalfInt::from_int(4));
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        let city = capital(&w)?;
        let plan = plan_of(&w, &ai, city)?;
        assert_eq!(plan.primary, Focus::Production, "room for more cities");
        assert_eq!(plan.secondary, Some(Focus::Population));
        assert!(plan.settlers && plan.eager_settlers);
        assert_eq!(plan.min_settler_pop, w.levers().economy.settler_size);
        cities(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        let item = w.economy().city_production(city).item;
        assert!(!builder::is_open(item), "{item:?}");
        cities(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(w.economy().city_production(city).item, item);
        assert!(
            w.autobuild_of(city).is_none(),
            "the AI does not use the helper"
        );
        Ok(())
    }

    #[test]
    fn a_port_that_can_only_build_triremes_builds_one_and_counts_it_as_its_ship() -> TestResult {
        use crate::testworld::{at, build, spawn, ENEMY_CITY};
        let enemy = at(ENEMY_CITY.0, ENEMY_CITY.1);
        let builds_trireme = |w: &World| -> Result<bool, &'static str> {
            let item = w.economy().city_production(capital(w)?).item;
            let rules = &w.content().rules;
            Ok(matches!(item, Some(ProductionItem::Unit(u))
                if rules.units.get(u).id == "trireme"))
        };
        let mut w = game(COAST_CITY, 1 /* beastmen */);
        build(
            &mut w,
            at(COAST_CITY.0, COAST_CITY.1),
            &[9 /* ship_wrights_guild */],
        );
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        ai.unreachable.push(enemy);
        crate::naval::run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(ai.naval.is_some(), "a landing is planned");
        cities(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(
            builds_trireme(&w)?,
            "no ship yet: the port builds the trireme"
        );
        spawn(
            &mut w,
            P0,
            at(COAST_CITY.0, COAST_CITY.1),
            35, /* trireme */
            1,
        );
        let city = capital(&w)?;
        let _ = w.set_production(city, ProductionItem::Housing);
        cities(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(!builds_trireme(&w)?, "one trireme is the ship");
        Ok(())
    }

    #[test]
    fn a_city_in_danger_drops_a_building_for_soldiers_and_plans_no_settlers() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let city = capital(&w)?;
        let building = w
            .content()
            .rules
            .buildings
            .iter()
            .map(|(b, _)| ProductionItem::Building(b))
            .find(|&b| w.economy().can_build(city, b).is_ok())
            .ok_or("a building to begin")?;
        w.set_production(city, building)
            .map_err(|e| format!("{e:?}"))?;
        let mut ai = Ai::new(P0);
        cities(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(w.economy().city_production(city).item, Some(building));
        ai.threatened = vec![crate::testworld::at(COAST_CITY.0, COAST_CITY.1)];
        cities(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let item = w.economy().city_production(city).item;
        assert!(
            matches!(item, Some(ProductionItem::Unit(u))
                if w.content().rules.units.get(u).is_fighter()),
            "{item:?}"
        );
        Ok(())
    }

    #[test]
    fn gold_buys_a_settler_at_once_and_a_building_only_at_its_lowest_price() -> TestResult {
        let rich = |w: &mut Game| -> TestResult {
            w.treasury_mut(P0).ok_or("a treasury")?.gold = HalfInt::from_int(50_000);
            Ok(())
        };
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let city = capital(&w)?;
        let settler = settler_item(&PlayerView::new(&w, P0), city).ok_or("a settler")?;
        w.set_production(city, settler)
            .map_err(|e| format!("{e:?}"))?;
        rich(&mut w)?;
        let mut ai = Ai::new(P0);
        spend_gold(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(w.economy().production_remaining(city), HalfInt::ZERO);

        let mut w = game(COAST_CITY, 8 /* high_men */);
        let city = capital(&w)?;
        let dearest = w
            .content()
            .rules
            .buildings
            .iter()
            .map(|(b, _)| ProductionItem::Building(b))
            .filter(|&b| w.economy().can_build(city, b).is_ok())
            .max_by_key(|&b| w.economy().item_cost(city, b))
            .ok_or("a building to begin")?;
        w.set_production(city, dearest)
            .map_err(|e| format!("{e:?}"))?;
        let least = w.content().rules.config.city.buy_factor;
        let least = least.into_iter().min().ok_or("a price")? as i32;
        while w.economy().city_production(city).item == Some(dearest) {
            rich(&mut w)?;
            let left = w.economy().production_remaining(city);
            let cheap = w
                .economy()
                .buy_cost(city)
                .is_some_and(|c| c <= left * least);
            spend_gold(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
            if w.economy().production_remaining(city) != left {
                assert!(cheap, "bought at a high price with {left:?} left");
                return Ok(());
            }
            w.play_round();
        }
        Err("the building was never bought".into())
    }

    #[test]
    fn a_wizard_with_nobody_scouting_builds_a_unit_that_can() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let mut ai = Ai::new(P0);
        cities(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let item = w.economy().city_production(capital(&w)?).item;
        assert!(
            matches!(item, Some(ProductionItem::Unit(_))),
            "a unit for the scouting: {item:?}"
        );
        w.reveal_map(P0);
        let city = capital(&w)?;
        let _ = w.set_production(city, ProductionItem::Housing);
        cities(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(!matches!(
            w.economy().city_production(city).item,
            Some(ProductionItem::Unit(u)) if w.content().rules.units.get(u).id == "high_men_cavalry"
        ));
        Ok(())
    }

    #[test]
    fn units_awaiting_transport_and_no_ship_make_the_nearest_port_build_one() -> TestResult {
        use crate::testworld::{at, build, spawn};
        let port = at(COAST_CITY.0, COAST_CITY.1);
        let mut w = game(COAST_CITY, 8 /* high_men */);
        build(
            &mut w,
            port,
            &[
                9,  /* ship_wrights_guild */
                12, /* sawmill */
                10, /* ship_yard */
            ],
        );
        let stranded = spawn(&mut w, P0, at(9, 9), 104 /* high_men_spearmen */, 2);
        let mut ai = Ai::new(P0);
        w.reveal_map(P0);
        let serials: Vec<_> = {
            let view = PlayerView::new(&w, P0);
            stranded.iter().map(|&u| view.serial_of(u)).collect()
        };
        for s in &serials {
            let _ = ai.write(&mut Seat::new(&mut w, P0)).claim(
                *s,
                crate::roles::Role::Reinforce,
                Some(port),
            );
            ai.write(&mut Seat::new(&mut w, P0))
                .set_crossing(*s, Some(crate::roles::Crossing::Sea));
        }
        cities(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let item = w.economy().city_production(capital(&w)?).item;
        let rules = &w.content().rules;
        assert!(
            matches!(item, Some(ProductionItem::Unit(u)) if rules.units.get(u).id == "galley"),
            "{item:?}"
        );
        Ok(())
    }

    #[test]
    fn an_idle_trireme_is_a_fleet_only_for_as_many_units_as_it_holds() -> TestResult {
        use crate::testworld::{at, build, spawn};
        let holds = f4x_def::testdir::shipped()
            .rules
            .units
            .by_num(35 /* trireme */)
            .and_then(|d| d.stats.get(&f4x_core::rules::Stat::Transport))
            .ok_or("a trireme carries")?
            .floor() as usize;
        // A trireme that takes a whole load counts as the port's ship.
        let small = holds < crate::testworld::levers().transport.min_load;
        for (waiting, builds_galley) in [(holds, false), (holds + 1, small)] {
            let port = at(COAST_CITY.0, COAST_CITY.1);
            let mut w = game(COAST_CITY, 8 /* high_men */);
            build(
                &mut w,
                port,
                &[
                    9,  /* ship_wrights_guild */
                    12, /* sawmill */
                    10, /* ship_yard */
                ],
            );
            spawn(&mut w, P0, port, 35 /* trireme */, 1);
            let stranded = spawn(
                &mut w,
                P0,
                at(9, 9),
                104, /* high_men_spearmen */
                waiting,
            );
            let mut ai = Ai::new(P0);
            w.reveal_map(P0);
            crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
            let serials: Vec<_> = {
                let view = PlayerView::new(&w, P0);
                stranded.iter().map(|&u| view.serial_of(u)).collect()
            };
            for s in &serials {
                let _ = ai.write(&mut Seat::new(&mut w, P0)).claim(
                    *s,
                    crate::roles::Role::Reinforce,
                    Some(port),
                );
                ai.write(&mut Seat::new(&mut w, P0))
                    .set_crossing(*s, Some(crate::roles::Crossing::Sea));
            }
            cities(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
            let item = w.economy().city_production(capital(&w)?).item;
            let rules = &w.content().rules;
            let galley =
                matches!(item, Some(ProductionItem::Unit(u)) if rules.units.get(u).id == "galley");
            assert_eq!(galley, builds_galley, "{waiting} waiting: {item:?}");
        }
        Ok(())
    }

    #[test]
    fn soldiers_awaiting_orders_are_enough_and_no_more_are_built() -> TestResult {
        use crate::testworld::{at, spawn};
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, at(9, 9), 104 /* high_men_spearmen */, 6);
        let mut ai = Ai::new(P0);
        w.reveal_map(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let roster = Roster::of(&PlayerView::new(&w, P0));
        assert!(
            roster.idle_army(w.levers().economy.idle_surplus),
            "{}",
            roster.idle_fighters
        );
        let plan = plan_of(&w, &ai, capital(&w)?)?;
        assert_ne!(plan.mix, Mix::Units);
        Ok(())
    }

    #[test]
    fn a_city_that_cannot_feed_settlers_or_has_no_room_plans_without_them() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let ai = Ai::new(P0);
        crate::testworld::spawn(
            &mut w,
            P0,
            crate::testworld::at(10, 6),
            111, /* high_men_settlers */
            6,
        );
        let plan = plan_of(&w, &ai, capital(&w)?)?;
        assert!(!plan.settlers);
        assert_eq!(plan.primary, Focus::Balanced);
        Ok(())
    }

    #[test]
    fn a_wizard_that_builds_up_still_has_one_settler_on_the_way_while_there_is_room() -> TestResult
    {
        let w = game(COAST_CITY, 8 /* high_men */);
        let city = capital(&w)?;
        let view = PlayerView::new(&w, P0);
        let pos = w.city_position(city).ok_or("the city has a position")?;
        let mut empire = Empire::of(&view);
        empire.traits.cities_wanted = 0;
        let plan_with = |planned: usize| {
            let mut planned = planned;
            plan_for(
                &view,
                &empire,
                city,
                pos,
                Pressure {
                    threatened: false,
                    war_force: None,
                    roster: Roster::of(&view),
                },
                &mut planned,
                Growth {
                    free_sites: 1,
                    wide: 0.0,
                    settles: true,
                },
            )
        };
        assert!(plan_with(0).settlers, "room and no settler on the way");
        assert!(!plan_with(1).settlers, "one is on the way");
        Ok(())
    }

    fn plan_with_sites(
        free: usize,
        planned: usize,
    ) -> Result<BuildPlan, Box<dyn std::error::Error>> {
        let w = game(COAST_CITY, 8 /* high_men */);
        let city = capital(&w)?;
        let view = PlayerView::new(&w, P0);
        let pos = w.city_position(city).ok_or("the city has a position")?;
        let mut empire = Empire::of(&view);
        empire.traits.cities_wanted = 0;
        let mut planned = planned;
        Ok(plan_for(
            &view,
            &empire,
            city,
            pos,
            Pressure {
                threatened: false,
                war_force: None,
                roster: Roster::of(&view),
            },
            &mut planned,
            Growth {
                free_sites: free,
                wide: 1.0,
                settles: true,
            },
        ))
    }

    #[test]
    fn settlers_come_from_the_race_that_grows_fastest_unless_its_city_is_slow_or_in_danger(
    ) -> TestResult {
        let races = &crate::testworld::content().rules.races;
        let growth = |r: f4x_def::rules::RaceId| {
            use f4x_def::rules::stats::{compute, passive_modifiers, Source};
            let mods = passive_modifiers(&races.get(r).effects, Source::Other);
            compute(f4x_def::rules::Stat::CityGrowth, 0, &mods)
        };
        let all = || races.iter().map(|(r, _)| r);
        let slow = all().min_by_key(|&r| growth(r)).ok_or("races")?;
        let fast = all().max_by_key(|&r| growth(r)).ok_or("races")?;
        assert!(growth(fast) > growth(slow));
        let mut w = game(COAST_CITY, slow.num());
        let (home, other_at) = (capital(&w)?, crate::testworld::at(6, 9));
        let other = w.scenario_found_city(P0, other_at, "Other", Some(fast), 8);
        w.balance_farmers(P0);
        let leaves = |w: &World, threatened: &[Position]| {
            let view = PlayerView::new(w, P0);
            leave_settling(&view, &view.my_cities(), threatened)
        };
        assert_eq!(leaves(&w, &[]), vec![home]);
        assert!(leaves(&w, &[other_at]).is_empty(), "the other is in danger");
        let size = w.levers().economy.settler_size;
        w.scenario_set_citizens(other, size - 1);
        assert!(leaves(&w, &[]).is_empty(), "the other is too small");
        w.scenario_set_citizens(other, size);
        let made = |w: &World, c| {
            w.economy()
                .city_economy(c)
                .map_or(0.0, |e| e.production.as_f32())
        };
        let enough = made(&w, other) >= made(&w, home) * w.levers().economy.settler_origin_share;
        assert_eq!(
            !leaves(&w, &[]).is_empty(),
            enough,
            "by what the other makes"
        );
        Ok(())
    }

    #[test]
    fn no_settler_is_planned_for_a_wizard_that_knows_no_place_for_a_city() -> TestResult {
        assert!(!plan_with_sites(0, 0)?.settlers);
        Ok(())
    }

    #[test]
    fn a_settler_is_planned_only_while_places_are_left_that_no_settler_has_taken() -> TestResult {
        assert!(
            plan_with_sites(3, 2)?.settlers,
            "three places, two settlers"
        );
        assert!(!plan_with_sites(3, 3)?.settlers, "a settler for each place");
        assert!(!plan_with_sites(1, 1)?.settlers, "the one place is taken");
        Ok(())
    }

    #[test]
    fn a_wizard_with_many_free_places_plans_more_than_one_settler() -> TestResult {
        assert!(
            plan_with_sites(8, 1)?.settlers,
            "one on the way, eight places"
        );
        Ok(())
    }

    #[test]
    fn a_militarist_that_has_settled_builds_for_offence() -> TestResult {
        use f4x_core::wizard::objective::Objective;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.wizard_mut(P0)
            .ok_or("player 0 is a wizard")?
            .put(Some(Objective::Militarist));
        crate::testworld::spawn(
            &mut w,
            P0,
            crate::testworld::at(10, 6),
            111, /* high_men_settlers */
            6,
        );
        let plan = plan_of(&w, &Ai::new(P0), capital(&w)?)?;
        assert_eq!(plan.primary, Focus::Offense);
        assert_eq!(plan.secondary, Some(Focus::Production));
        Ok(())
    }

    #[test]
    fn a_city_on_trade_goods_looks_at_every_building_it_can_build() -> TestResult {
        use f4x_core::wizard::objective::Objective;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.wizard_mut(P0)
            .ok_or("player 0 is a wizard")?
            .put(Some(Objective::Militarist));
        crate::testworld::spawn(
            &mut w,
            P0,
            crate::testworld::at(10, 6),
            111, /* high_men_settlers */
            6,
        );
        let city = capital(&w)?;
        crate::testworld::spawn(
            &mut w,
            P0,
            crate::testworld::at(COAST_CITY.0, COAST_CITY.1),
            104, /* high_men_spearmen */
            2,
        );
        crate::testworld::spawn(&mut w, P0, crate::testworld::at(9, 9), 104, 4);
        w.command(Command::SetProduction {
            city,
            item: ProductionItem::TradeGoods,
        });
        let mut ai = Ai::new(P0);
        w.reveal_map(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        cities(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let item = w.economy().city_production(city).item;
        assert!(
            matches!(item, Some(ProductionItem::Building(_))),
            "{item:?}"
        );
        Ok(())
    }
}
