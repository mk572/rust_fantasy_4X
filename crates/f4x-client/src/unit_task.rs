//! The tasks the player gives units: the tags of the army ledger the computer player uses
//! (`unit/task.rs`), walked by the movement helper (`unit/task_walk.rs`). The Order menu sets a
//! task and has the helper walk the units; the helper looks the tasks over at the start of the
//! human's turn; a unit the player moves or puts to work by hand loses its task. A ship is given
//! the transport role only after the player has agreed (`docs/game-flow.md` 3.2).
//!
//! Tests: below.

use crate::frame::Layout;
use crate::input::Input;
use crate::modal::{keep, kind, Modal};
use crate::text::Args;
use crate::view::{App, HUMAN};
use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::unit::pathing::failure::NoPath;
use f4x_core::unit::task::{Change, Crossing, Role};
use f4x_core::unit::task_walk::Check;
use f4x_core::unit::voyage::{plan_group, Plan};
use f4x_core::unit::Standby;
use f4x_core::world::serial::Serial;
use f4x_core::world::{Command, Event, Rejection};
use f4x_master::Game;

/// What the player sends units to do.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Mission {
    /// A task with a square of its own.
    To(Role, Position),
    /// Go with this unit.
    Escort(hecs::Entity),
}

/// A ship offered to carry units that cannot walk to their target: it waits for the answer.
pub(crate) struct ShipAsk {
    units: Vec<hecs::Entity>,
    role: Role,
    to: Position,
    plan: Plan,
}

impl Modal for ShipAsk {
    fn kind(&self) -> &'static str {
        kind::SHIP_ASK
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        let mut args = Args::new();
        if let Some(def) = app.game.units().unit_def(self.plan.ship) {
            args = args.term("ship", app.names.unit_term(def.num));
        }
        let text = app.text_with("order.ask_ship", &args);
        match app.confirmation_box(&Layout::new(), &text, input) {
            Some(yes) => {
                app.answer_ship(*self, yes);
                None
            }
            None => keep(Some(*self)),
        }
    }
}

fn change(game: &mut Game, change: Change) {
    let player = HUMAN;
    game.apply(HUMAN, Command::Task { player, change });
}

fn check(game: &mut Game, check: Check) -> Vec<Event> {
    let command = Command::CheckTasks {
        player: HUMAN,
        check,
        door: None,
    };
    game.apply(HUMAN, command)
}

fn refused(events: &[Event]) -> bool {
    events.iter().any(|e| matches!(e, Event::Rejected(_)))
}

/// Take their tasks from the units. A ship that fetches units takes the voyage from them as well:
/// they lose their tasks and stop walking to it. A bridge ship leaves its post.
fn release_tasks(game: &mut Game, serials: &[Serial]) {
    for &serial in serials {
        let (role, booked) = {
            let tasks = game.player_tasks(HUMAN);
            let role = tasks.roles.role_of(serial).filter(|r| !r.is_base());
            let mut booked = tasks.roles.tied_with(serial);
            booked.retain(|&s| tasks.roles.boarding_of(s).is_some());
            (role, booked)
        };
        let Some(role) = role else {
            continue;
        };
        change(game, Change::ReleaseAny { serial });
        let parked = game
            .units()
            .entity_of_serial(serial)
            .filter(|&u| role == Role::Bridge && game.economy().is_bridge(u));
        if let Some(unit) = parked {
            game.apply(HUMAN, Command::SetBridge { unit, on: false });
        }
        if !role.is_transport() {
            continue;
        }
        for passenger in booked.into_iter().filter(|s| !serials.contains(s)) {
            change(game, Change::ReleaseAny { serial: passenger });
            let walking = game
                .units()
                .entity_of_serial(passenger)
                .filter(|&u| game.unit_has_order(u));
            if let Some(unit) = walking {
                game.apply(HUMAN, Command::ClearOrders { units: vec![unit] });
            }
        }
    }
}

fn serials(game: &Game, units: &[hecs::Entity]) -> Vec<Serial> {
    units.iter().map(|&u| game.units().serial_of(u)).collect()
}

/// Take back all the units were told: their orders, standby and tasks.
fn clear(game: &mut Game, units: &[hecs::Entity]) {
    let ordered: Vec<_> = units
        .iter()
        .copied()
        .filter(|&u| game.unit_has_order(u))
        .collect();
    if !ordered.is_empty() {
        game.apply(HUMAN, Command::ClearOrders { units: ordered });
    }
    let standing: Vec<_> = units
        .iter()
        .copied()
        .filter(|&u| game.units().unit_standby(u).is_some())
        .collect();
    if !standing.is_empty() {
        let units = standing;
        let standby = None;
        game.apply(HUMAN, Command::SetStandby { units, standby });
    }
    let serials = serials(game, units);
    release_tasks(game, &serials);
}

impl App {
    /// The task the unit holds, if any.
    pub(crate) fn unit_task(&self, unit: hecs::Entity) -> Option<Role> {
        let serial = self.game.units().serial_of(unit);
        let tasks = self.game.player_tasks(HUMAN);
        tasks.roles.role_of(serial).filter(|r| !r.is_base())
    }

    /// Whether the unit has been told something: an order, standby or a task.
    pub(crate) fn unit_told(&self, unit: hecs::Entity) -> bool {
        self.game.unit_has_order(unit)
            || self.game.units().unit_standby(unit).is_some()
            || self.unit_task(unit).is_some()
    }

    /// Take back what the units were told, so that they await orders again.
    pub(crate) fn wake(&mut self, units: Vec<hecs::Entity>) {
        let units: Vec<_> = units.into_iter().filter(|&u| self.unit_told(u)).collect();
        if !units.is_empty() {
            self.game.as_one_step(|game| clear(game, &units));
        }
    }

    /// Done or Patrol for the units. A patrol takes the place of a task, as of an order.
    pub(crate) fn set_standby(&mut self, units: Vec<hecs::Entity>, standby: Standby) {
        let serials = serials(&self.game, &units);
        self.game.as_one_step(|game| {
            let standby = Some(standby);
            let events = game.apply(HUMAN, Command::SetStandby { units, standby });
            if standby == Some(Standby::Patrol) && !refused(&events) {
                release_tasks(game, &serials);
            }
        });
    }

    /// Send a command by which the player moves units or puts them to work: once it is carried
    /// out they hold their tasks no longer, so that the helper does not call them back.
    pub(crate) fn command_by_hand(&mut self, command: Command) -> Vec<Event> {
        let units = match &command {
            Command::MoveStack { units, .. }
            | Command::GoTo { units, .. }
            | Command::EarthGate { units, .. }
            | Command::ShiftPlane { units }
            | Command::Meld { units }
            | Command::Purify { units }
            | Command::BuildRoad { units, .. } => units.clone(),
            Command::SettleOutpost { unit, .. } => vec![*unit],
            _ => Vec::new(),
        };
        // Read first: a command may use the unit up.
        let serials = serials(&self.game, &units);
        self.game.as_one_step(|game| {
            let events = game.apply(HUMAN, command);
            if !refused(&events) {
                release_tasks(game, &serials);
            }
            events
        })
    }

    /// Send the first ship of the selection to bridge at the sea square `to`; what it carries
    /// goes with it.
    pub(crate) fn give_bridge(&mut self, to: Position) {
        let sea = PlayerView::new(&self.game, HUMAN).terrain_class(to) == Some(TerrainClass::Ocean);
        if !sea {
            self.log.push(self.text("order.needs_sea"));
            return;
        }
        self.give_task(Mission::To(Role::Bridge, to));
    }

    /// Give the selected units a task and have the movement helper walk them to it. When no way
    /// leads there over land, offer a ship. A bridge is the task of one ship.
    pub(crate) fn give_task(&mut self, mission: Mission) {
        let mut units = self.selection.clone();
        if matches!(mission, Mission::To(Role::Bridge, _)) {
            units.retain(|&u| self.game.economy().is_ship(u));
            units.truncate(1);
        }
        let (role, to) = match mission {
            Mission::To(role, to) => (role, Some(to)),
            Mission::Escort(_) => (Role::Escort, None),
        };
        // A task starts no war: that is asked of a walk by hand only.
        if to.is_some_and(|to| self.war_to_declare(to).is_some()) {
            self.log.push(self.text("order.not_given"));
            return;
        }
        let serials = serials(&self.game, &units);
        let events = self.game.as_one_step(|game| {
            clear(game, &units);
            for &serial in &serials {
                change(game, Change::Claim { serial, role, to });
            }
            if let Mission::Escort(charge) = mission {
                let with = Some(game.units().serial_of(charge));
                let party = game.player_tasks(HUMAN).roles.new_party();
                let group = Change::Group {
                    serials: serials.clone(),
                    role,
                    party,
                    with,
                };
                change(game, group);
            }
            let walk = Command::WalkTasks {
                player: HUMAN,
                units: units.clone(),
                door: None,
            };
            let mut events = game.apply(HUMAN, walk);
            if refused(&events) {
                release_tasks(game, &serials);
            } else if role == Role::Bridge {
                // A ship that is on its square is a bridge at once.
                events.extend(check(game, Check::Bridges));
            }
            events
        });
        let cut_off = events
            .iter()
            .any(|e| matches!(e, Event::Rejected(Rejection::NoPath(NoPath::CutOff { .. }))));
        let walkers = units.iter().all(|&u| self.game.economy().is_walker(u));
        match to {
            Some(to) if cut_off && walkers => self.offer_ship(units, role, to),
            _ => {
                self.note(events);
                self.leave_if_told();
            }
        }
    }

    /// Ask whether a free ship is to carry the units to `to`.
    fn offer_ship(&mut self, units: Vec<hecs::Entity>, role: Role, to: Position) {
        match self.ship_offer(units, role, to) {
            Some(ask) => self.modals.open(ask),
            None => self.log.push(self.text("order.no_ship")),
        }
    }

    /// The free ship that could carry the units to `to`, the one the computer player would
    /// choose (`unit/voyage.rs`). A free ship has no task, order or passengers and is not on
    /// patrol.
    fn ship_offer(&self, units: Vec<hecs::Entity>, role: Role, to: Position) -> Option<ShipAsk> {
        let plan = {
            let view = PlayerView::new(&self.game, HUMAN);
            let ships: Vec<(hecs::Entity, usize)> = view
                .my_units()
                .into_iter()
                .filter(|&u| {
                    self.game.economy().is_ship(u)
                        && self.unit_task(u).is_none()
                        && !self.game.unit_has_order(u)
                        && self.game.units().unit_standby(u) != Some(Standby::Patrol)
                        && view.passengers_of(u).is_empty()
                })
                .map(|u| (u, self.game.economy().ship_room(u) as usize))
                .collect();
            let settings = &self.game.content().rules.ai_strategy.transport;
            plan_group(&view, &units, &units, to, &ships, settings)
        }?;
        Some(ShipAsk {
            units,
            role,
            to,
            plan,
        })
    }

    /// The answer to the offer: on yes the ship is booked, on no nobody is told anything.
    fn answer_ship(&mut self, ask: ShipAsk, yes: bool) {
        if yes {
            self.book_ship(ask);
        } else {
            self.log.push(self.text("order.not_given"));
        }
    }

    /// Book the units on the ship of the offer, with the tags the computer player sets, and have
    /// the helper start the voyage.
    fn book_ship(&mut self, ask: ShipAsk) {
        let ShipAsk {
            units,
            role,
            to,
            plan,
        } = ask;
        let passengers = serials(&self.game, &plan.units);
        let ship = self.game.units().serial_of(plan.ship);
        let capacity = self.game.economy().ship_room(plan.ship).max(1);
        let events = self.game.as_one_step(|game| {
            for &serial in &passengers {
                let to = Some(to);
                change(game, Change::Claim { serial, role, to });
                let crossing = Some(Crossing::Sea);
                change(game, Change::SetCrossing { serial, crossing });
            }
            let plan_ship = Change::PlanShip {
                ship,
                planned: passengers.len() as u32,
                capacity,
                to: plan.sea,
                dest: Some(to),
            };
            change(game, plan_ship);
            let (ship_role, party) = {
                let tasks = game.player_tasks(HUMAN);
                (tasks.roles.role_of(ship), tasks.roles.new_party())
            };
            if let Some(role) = ship_role {
                let group = Change::Group {
                    serials: vec![ship],
                    role,
                    party,
                    with: None,
                };
                change(game, group);
            }
            for &serial in &passengers {
                let tile = plan.tile;
                change(game, Change::BoardAt { serial, ship, tile });
            }
            let mut events = check(game, Check::Boarding);
            events.extend(check(game, Check::Voyages));
            events
        });
        self.note(events);
        let left = units.len() - plan.units.len();
        if left > 0 {
            let args = Args::new().count("n", left as u32);
            self.log.push(self.text_with("order.left_behind", &args));
        }
        self.leave_if_told();
    }

    /// The start of the human's turn: the movement helper looks the tasks over and walks the
    /// units, with the checks and in the order of the computer player's turn
    /// (`docs/ai-unit-registry.md`).
    pub(crate) fn check_unit_tasks(&mut self) -> Vec<Event> {
        let checks = [
            Check::Passengers,
            Check::Missions {
                unfit_sites: Vec::new(),
            },
            Check::Escorts,
            Check::Bridges,
            Check::Passengers,
            Check::Boarding,
            Check::Voyages,
        ];
        checks
            .into_iter()
            .flat_map(|c| check(&mut self.game, c))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::order_menu::Choice;
    use f4x_def::half_int::HalfInt;
    use f4x_def::testdir::TestResult;

    type Fixture<T> = Result<T, Box<dyn std::error::Error>>;

    /// With no moves left nothing walks, so nothing is animated and the camera stays: both need
    /// a window.
    fn still(app: &mut App) {
        for u in app.game.units().player_units(HUMAN) {
            app.game.scenario_set_moves_left(u, HalfInt::ZERO);
        }
    }

    /// The human's first stack selected.
    fn selected() -> Fixture<(App, Position)> {
        let mut app = App::for_test();
        let first = *app
            .game
            .units()
            .player_units(HUMAN)
            .first()
            .ok_or("the human has no unit")?;
        let at = app.game.units().unit_position(first).ok_or("a position")?;
        app.select_at(at);
        still(&mut app);
        Ok((app, at))
    }

    /// An unexplored square the selection walks to, further than it sees from where it stands.
    fn unseen(app: &App, at: Position) -> Fixture<Position> {
        let map = app.game.map().ok_or("a map")?;
        (0..map.height())
            .flat_map(|y| (0..map.width()).map(move |x| Position { x, y, ..at }))
            .find(|&p| {
                !app.game.is_explored(HUMAN, p) && app.game.find_path(&app.selection, p).is_some()
            })
            .ok_or_else(|| "no unexplored square to walk to".into())
    }

    fn click(app: &mut App, choice: Choice, to: Position) {
        app.choose_order(choice);
        assert!(app.order_target_click(to));
    }

    #[test]
    fn a_task_from_the_menu_tags_the_units_and_sends_them_to_its_square() -> TestResult {
        let (mut app, at) = selected()?;
        let units = app.selection.clone();
        let to = unseen(&app, at)?;
        click(&mut app, Choice::Scout, to);
        for u in units {
            assert_eq!(app.unit_task(u), Some(Role::Scout));
            assert_eq!(app.game.unit_destination(u), Some(to));
        }
        Ok(())
    }

    #[test]
    fn a_walk_by_hand_a_patrol_and_waking_take_the_task_away_and_done_does_not() -> TestResult {
        let (mut app, at) = selected()?;
        let units = app.selection.clone();
        let to = unseen(&app, at)?;
        let tasked = |app: &App| units.iter().all(|&u| app.unit_task(u) == Some(Role::Scout));
        let free = |app: &App| units.iter().all(|&u| app.unit_task(u).is_none());

        click(&mut app, Choice::Scout, to);
        app.selection = units.clone();
        app.set_standby(units.clone(), Standby::Done);
        assert!(tasked(&app), "done is for this turn only");
        app.set_standby(units.clone(), Standby::Patrol);
        assert!(free(&app), "patrol");

        app.selection = units.clone();
        click(&mut app, Choice::Scout, to);
        app.selection = units.clone();
        app.send_go_to(units.clone(), to);
        assert!(free(&app), "a walk by hand");
        assert!(units.iter().all(|&u| app.game.unit_has_order(u)));

        app.selection = units.clone();
        click(&mut app, Choice::Scout, to);
        app.wake(units.clone());
        assert!(free(&app), "woken");
        assert!(units.iter().all(|&u| !app.game.unit_has_order(u)));
        Ok(())
    }

    #[test]
    fn one_undo_takes_back_a_task_with_its_walk() -> TestResult {
        let (mut app, at) = selected()?;
        let units = serials(&app.game, &app.selection);
        let to = unseen(&app, at)?;
        app.game.set_undo(true);
        click(&mut app, Choice::Scout, to);
        app.game.undo().map_err(|e| format!("{e:?}"))?;
        for serial in units {
            let u = app.game.units().entity_of_serial(serial).ok_or("a unit")?;
            assert_eq!(app.unit_task(u), None);
            assert!(!app.game.unit_has_order(u));
        }
        assert!(!app.game.can_undo(), "one step");
        Ok(())
    }

    #[test]
    fn at_the_start_of_a_turn_a_tagged_unit_is_sent_on_until_its_task_is_over() -> TestResult {
        let (mut app, at) = selected()?;
        let units = app.selection.clone();
        let to = unseen(&app, at)?;
        click(&mut app, Choice::Scout, to);
        let clear = Command::ClearOrders {
            units: units.clone(),
        };
        app.game.apply(HUMAN, clear);
        app.check_unit_tasks();
        for &u in &units {
            assert_eq!(app.game.unit_destination(u), Some(to), "sent on");
        }
        app.game.world_mut().reveal_map(HUMAN);
        app.check_unit_tasks();
        for &u in &units {
            assert_eq!(app.unit_task(u), None, "the square has been seen");
            assert!(!app.game.unit_has_order(u));
        }
        Ok(())
    }

    #[test]
    fn an_escort_waits_on_its_task_and_follows_its_charge_at_the_start_of_a_turn() -> TestResult {
        let (mut app, at) = selected()?;
        let units = app.selection.clone();
        let &[guard, charge, ..] = units.as_slice() else {
            return Err("the human's first stack has one unit".into());
        };
        let to = unseen(&app, at)?;
        app.selection = vec![guard];
        app.give_task(Mission::Escort(charge));
        assert_eq!(app.unit_task(guard), Some(Role::Escort));
        assert_eq!(app.unit_task(charge), None);
        assert!(!app.game.unit_has_order(guard));
        app.game.scenario_set_moves_left(guard, HalfInt::HALF);
        assert!(!app.game.unit_is_idle(guard), "it waits for its charge");
        app.game.scenario_set_moves_left(guard, HalfInt::ZERO);
        app.game.world_mut().cheat_move_unit(charge, to);
        app.check_unit_tasks();
        assert_eq!(app.game.unit_destination(guard), Some(to));
        Ok(())
    }

    /// The human's first stack beside a channel that leads to an island, with a galley in the
    /// channel: the app, with the stack selected, the ship and the island.
    fn by_the_sea() -> Fixture<(App, hecs::Entity, Position)> {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (mut app, at) = selected()?;
            app.game.world_mut().reveal_map(HUMAN);
            let step = |app: &App, n: i32, side: i32| {
                let view = PlayerView::new(&app.game, HUMAN);
                view.shift(at, n * dx + side * dy, n * dy + side * dx)
            };
            let content = app.game.content().clone();
            let ocean = content.terrains.id_numbered(8 /* ocean */);
            let land = content.terrains.id_numbered(4 /* grassland */);
            let (Some(ocean), Some(land)) = (ocean, land) else {
                return Err("no ocean or grassland".into());
            };
            // A ring of sea round the island, four squares off, and the channel to it.
            let mut sea = vec![(1, 0), (2, 0)];
            for n in 3..=5 {
                for side in -1..=1 {
                    if (n, side) != (4, 0) {
                        sea.push((n, side));
                    }
                }
            }
            let (Some(island), Some(berth)) = (step(&app, 4, 0), step(&app, 2, 0)) else {
                continue;
            };
            let Some(sea) = sea
                .into_iter()
                .map(|(n, side)| step(&app, n, side))
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            for p in sea {
                app.game.world_mut().cheat_set_terrain(p, ocean);
            }
            app.game.world_mut().cheat_set_terrain(island, land);
            let galley = content.rules.units.id_numbered(36 /* galley */);
            let galley = galley.ok_or("no galley")?;
            let ship = app.game.spawn_unit(HUMAN, berth, galley);
            still(&mut app);
            let units = app.selection.clone();
            let offer = app.ship_offer(units, Role::Scout, island);
            if app.game.find_path(&app.selection, island).is_none() && offer.is_some() {
                return Ok((app, ship, island));
            }
        }
        Err("no side of the city takes a channel and an island".into())
    }

    #[test]
    fn a_ship_takes_the_transport_task_only_when_the_player_agrees() -> TestResult {
        let (mut app, ship, island) = by_the_sea()?;
        let units = app.selection.clone();
        app.give_task(Mission::To(Role::Scout, island));
        assert!(app.modals.has(kind::SHIP_ASK));
        let untold = |app: &App| {
            units
                .iter()
                .chain([&ship])
                .all(|&u| app.unit_task(u).is_none())
        };
        assert!(untold(&app), "asked first");
        let ask = app
            .ship_offer(units.clone(), Role::Scout, island)
            .ok_or("an offer")?;
        app.answer_ship(ask, false);
        assert!(untold(&app), "declined");

        let ask = app
            .ship_offer(units.clone(), Role::Scout, island)
            .ok_or("an offer")?;
        app.answer_ship(ask, true);
        assert!(app.unit_task(ship).is_some_and(Role::is_transport));
        let tasks = app.game.player_tasks(HUMAN);
        for &u in &units {
            let serial = app.game.units().serial_of(u);
            assert_eq!(tasks.roles.role_of(serial), Some(Role::Scout));
            assert_eq!(tasks.roles.crossing_of(serial), Some(Crossing::Sea));
            assert!(tasks.roles.boarding_of(serial).is_some());
        }
        drop(tasks);
        app.game.scenario_set_moves_left(ship, HalfInt::HALF);
        app.game
            .apply(HUMAN, Command::ClearOrders { units: vec![ship] });
        assert!(!app.game.unit_is_idle(ship), "a booked ship waits");
        Ok(())
    }

    #[test]
    fn a_ship_told_to_bridge_parks_on_its_square_until_the_task_is_taken_back() -> TestResult {
        let (mut app, ship, island) = by_the_sea()?;
        let berth = app.game.units().unit_position(ship).ok_or("a position")?;
        app.selection = vec![ship];
        click(&mut app, Choice::Bridge, island);
        assert_eq!(app.unit_task(ship), None, "land takes no bridge");

        app.selection = vec![ship];
        click(&mut app, Choice::Bridge, berth);
        assert_eq!(app.unit_task(ship), Some(Role::Bridge));
        assert!(app.game.economy().is_bridge(ship));
        app.game.scenario_set_moves_left(ship, HalfInt::HALF);
        assert!(!app.game.unit_is_idle(ship), "a bridge waits");

        app.wake(vec![ship]);
        assert_eq!(app.unit_task(ship), None);
        assert!(!app.game.economy().is_bridge(ship));
        Ok(())
    }

    #[test]
    fn a_ship_that_reaches_its_post_parks_at_the_start_of_a_turn() -> TestResult {
        let (mut app, ship, _) = by_the_sea()?;
        let berth = app.game.units().unit_position(ship).ok_or("a position")?;
        let view = PlayerView::new(&app.game, HUMAN);
        let post = (-1..=1)
            .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
            .filter_map(|(dx, dy)| view.shift(berth, dx, dy))
            .find(|&p| p != berth && view.terrain_class(p) == Some(TerrainClass::Ocean))
            .ok_or("no sea beside the berth")?;
        app.selection = vec![ship];
        click(&mut app, Choice::Bridge, post);
        assert_eq!(app.game.unit_destination(ship), Some(post));
        assert!(!app.game.economy().is_bridge(ship), "not there yet");
        app.game.world_mut().cheat_move_unit(ship, post);
        app.check_unit_tasks();
        assert!(app.game.economy().is_bridge(ship));
        Ok(())
    }

    #[test]
    fn a_ship_moved_by_hand_gives_up_its_voyage_and_its_passengers() -> TestResult {
        let (mut app, ship, island) = by_the_sea()?;
        let units = app.selection.clone();
        let ask = app
            .ship_offer(units.clone(), Role::Scout, island)
            .ok_or("an offer")?;
        app.answer_ship(ask, true);
        app.set_standby(vec![ship], Standby::Patrol);
        assert_eq!(app.unit_task(ship), None);
        for u in units {
            assert_eq!(app.unit_task(u), None);
            assert!(!app.game.unit_has_order(u));
        }
        Ok(())
    }
}
