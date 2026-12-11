//! Class 6 (`docs/f4x-ai-test-design.md`): plans that never end, and units left without a task.
//!
//! [`plan_problems`] is the independent checker: it reads the plans of an AI as the text a save
//! keeps (`Ai::to_text`, not its fields) and the game as the host sees it, and says what the plans
//! cannot mean. Each rule has a negative test that breaks a plan on purpose. The checker runs
//! after every round of the games of the cut.

use std::collections::BTreeMap;

use serde::Deserialize;

use f4x_ai::Ai;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::unit::task::Role;
use f4x_def::id::Serial;
use f4x_master::Game;

use std::cell::RefCell;
use std::rc::Rc;

use f4x_ai::{computer_ais, AiController};
use f4x_core::world::Event;
use f4x_master::{Controller, Master, Pass, PlayerSeat, Seat, Status, Until};

use crate::support::{cut, play, rounds, start, Spec};

/// A position or nothing, as the plans write it.
type Square = Option<Position>;

/// The parts of an AI's plans the checker reads, as the save text has them.
#[derive(Debug, Clone, Deserialize)]
struct Plans {
    player: PlayerId,
    campaign: Square,
    march_target: Square,
    #[serde(default)]
    sites: Sites,
    naval: Option<Landing>,
    #[serde(default)]
    threatened: Vec<Position>,
    war_plan: WarPlan,
    clock: Clock,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Sites {
    /// How many cities there were, own and known, when the book was made.
    #[serde(default)]
    cities: usize,
    #[serde(default)]
    list: Vec<Site>,
}

#[derive(Debug, Clone, Deserialize)]
struct Site {
    at: Position,
}

#[derive(Debug, Clone, Deserialize)]
struct Landing {
    target: Position,
}

#[derive(Debug, Clone, Deserialize)]
struct WarPlan {
    goal: Square,
    next: Square,
}

/// The plan clock: the kind of each standing plan (by the name of its variant) and the round it
/// began.
#[derive(Debug, Clone, Deserialize)]
struct Clock {
    started: Vec<(Kind, (u64, u64), u32)>,
}

/// The kinds of plan the clock watches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
enum Kind {
    Campaign,
    Landing,
    Raid,
    Scout,
    SeaScout,
    Planar,
}

/// What the ledger holds of one unit.
#[derive(Debug, Clone, Deserialize)]
struct Assignment {
    role: Role,
    since: u32,
    #[serde(default)]
    planned: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Registry {
    map: BTreeMap<Serial, Assignment>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Tasks {
    roles: Registry,
}

/// What the checker knows of a unit the player has.
#[derive(Debug, Clone, Default)]
struct Owned {
    /// Its type, for the messages.
    kind: String,
    /// Whether it founds cities: a settler whose site went to another waits for the next (task 986).
    settler: bool,
    /// Whether it stands in a city of its own: the spare a city keeps on purpose (`garrison.late_spare`)
    /// waits there, and `garrison::thin_out` decides when it goes (task 971).
    in_city: bool,
    /// The land square it stands on; `None` at sea.
    at: Option<Position>,
    /// Whether it stays where it is: no order, and no ship it waits for.
    stays: bool,
}

/// What the host sees of the game when it checks.
struct Facts<'a> {
    round: u32,
    /// Whether the player is at war with a foe of which it knows a city: at peace a unit with no
    /// job may wait as long as the peace lasts (task 986; a city that wants a defender gets one by
    /// `reinforce.rs`), and in a war with foes it has not found, until they are found (task 987).
    at_war: bool,
    /// The most units a square holds.
    max_tile: usize,
    plan_timeout: u32,
    scout_timeout: u32,
    /// The units the player has.
    /// With the type of each, for the messages.
    owned: BTreeMap<Serial, Owned>,
    /// Whether the player has explored a square.
    explored: &'a dyn Fn(Position) -> bool,
    own_cities: Vec<Position>,
    /// Every city the player knows of, its own included.
    cities: Vec<Position>,
}

/// The rounds a plan of this kind may stand: the clock's limit for it.
fn limit(kind: Kind, facts: &Facts) -> u32 {
    match kind {
        Kind::Scout => facts.scout_timeout,
        _ => facts.plan_timeout,
    }
}

/// What is wrong with the plans, as lines of text; nothing when they are sound. Written from what
/// the plans mean, not from how the AI keeps them.
fn check(plans: &Plans, tasks: &Tasks, facts: &Facts) -> Vec<String> {
    let mut found = Vec::new();
    let who = plans.player.0;
    // Every unit in the ledger exists and is the player's.
    for serial in tasks.roles.map.keys() {
        if !facts.owned.contains_key(serial) {
            found.push(format!(
                "player {who}: unit {} is in the ledger and is not its own",
                serial.0
            ));
        }
    }
    // The places the plans go to are places the player has seen.
    let mut targets = vec![
        ("campaign", plans.campaign),
        ("march target", plans.march_target),
        ("war plan goal", plans.war_plan.goal),
        ("war plan next", plans.war_plan.next),
        ("landing", plans.naval.as_ref().map(|n| n.target)),
    ];
    targets.retain(|(_, at)| at.is_some());
    for (name, at) in targets {
        let at = at.expect("kept when set");
        if !(facts.explored)(at) {
            found.push(format!("player {who}: the {name} {at:?} is not explored"));
        }
    }
    // No plan stands past its limit on the plan clock.
    for (kind, _, since) in &plans.clock.started {
        let age = facts.round.saturating_sub(*since);
        if age > limit(*kind, facts) {
            found.push(format!(
                "player {who}: the {kind:?} plan has stood {age} rounds, past its limit {}",
                limit(*kind, facts)
            ));
        }
    }
    for (serial, held) in &tasks.roles.map {
        let kind = match held.role {
            Role::Raid => Kind::Raid,
            Role::Scout => Kind::Scout,
            _ => continue,
        };
        let age = facts.round.saturating_sub(held.planned);
        if age > limit(kind, facts) {
            found.push(format!(
                "player {who}: unit {} has held its {kind:?} plan {age} rounds, past its limit {}",
                serial.0,
                limit(kind, facts)
            ));
        }
    }
    // No city is in the site book: while the book agrees with the world on how many cities there
    // are. A city founded or seen since makes the book old, and the AI makes it anew on its next
    // turn (`SiteBook::refreshed`).
    let current = plans.sites.cities == facts.cities.len();
    for site in plans.sites.list.iter().filter(|_| current) {
        if facts.cities.contains(&site.at) {
            found.push(format!("player {who}: the site {:?} is a city", site.at));
        }
    }
    // A city marked threatened is the player's.
    for at in &plans.threatened {
        if !facts.own_cities.contains(at) {
            found.push(format!(
                "player {who}: {at:?} is marked threatened and is not its city"
            ));
        }
    }
    // At war with a foe of which a city is known, a unit without a task stays so for no longer than
    // a plan may stand: a settler, and a spare in a city, may wait longer.
    for (serial, held) in tasks.roles.map.iter().filter(|_| facts.at_war) {
        let waited = facts.round.saturating_sub(held.since);
        let afield = facts
            .owned
            .get(serial)
            .is_some_and(|o| !o.settler && !o.in_city);
        if held.role == Role::AwaitingOrders && afield && waited > facts.plan_timeout {
            found.push(format!(
                "player {who}: unit {} (type {}) has waited for orders {waited} rounds",
                serial.0,
                facts.owned.get(serial).map_or("?", |o| o.kind.as_str())
            ));
        }
    }
    // A full square holds no unit that awaits orders where it stands: idle units leave room for
    // the walks of the others (task 970, `crowd.rs`). Full is full with the units that stay: one
    // with an order walks on (a unit that came this turn with no move left leaves next turn).
    let mut on: BTreeMap<(u8, i32, i32), Vec<Serial>> = BTreeMap::new();
    for (serial, owned) in facts.owned.iter().filter(|(_, o)| o.stays) {
        if let Some(at) = owned.at {
            on.entry((at.plane as u8, at.y as i32, at.x as i32))
                .or_default()
                .push(*serial);
        }
    }
    for (square, serials) in on.iter().filter(|(_, s)| s.len() >= facts.max_tile) {
        for serial in serials {
            let idle = tasks
                .roles
                .map
                .get(serial)
                .is_some_and(|a| a.role == Role::AwaitingOrders)
                && facts.owned.get(serial).is_some_and(|o| o.stays);
            if idle {
                found.push(format!(
                    "player {who}: unit {} awaits orders on a full square {square:?}",
                    serial.0
                ));
            }
        }
    }
    found
}

/// The plans and tasks as the checker reads them, and what it finds wrong with them.
#[allow(clippy::disallowed_methods)]
pub fn plan_problems(ai: &Ai, game: &Game) -> Vec<String> {
    problems_of(&ai.to_text().expect("plans write as text"), game)
}

/// [`plan_problems`] of plans as the text a save keeps.
#[allow(clippy::disallowed_methods)]
fn problems_of(text: &str, game: &Game) -> Vec<String> {
    let (plans, tasks) = read(text, game);
    let view = PlayerView::new(game, plans.player);
    let planning = &game.content().rules.ai_strategy.planning;
    let explored = |at| view.explored(at);
    let tasks_now = view.tasks();
    let facts = Facts {
        round: game.round(),
        max_tile: view.max_tile(),
        // A war with a foe of which no city is known gives the soldiers no job: they wait for
        // the search (the sea scout) to find one (task 987).
        at_war: {
            let foes = view.foes_at_war();
            view.known_cities().iter().any(|(_, o, _)| foes.contains(o))
        },
        plan_timeout: planning.plan_timeout_turns,
        scout_timeout: planning.scout_timeout_turns,
        owned: view
            .my_units()
            .into_iter()
            .map(|u| {
                (
                    game.units().serial_of(u),
                    Owned {
                        kind: format!("{:?}", game.units().unit_kind_id(u)),
                        settler: view.unit_is_settler(u),
                        in_city: view
                            .own_position(u)
                            .is_some_and(|at| view.city_at(at).is_some()),
                        at: view.own_position(u).filter(|&at| {
                            view.terrain_class(at)
                                .is_some_and(|c| c != f4x_core::map::terrain::TerrainClass::Ocean)
                        }),
                        stays: !view.unit_has_order(u)
                            && tasks_now
                                .roles
                                .crossing_of(game.units().serial_of(u))
                                .is_none(),
                    },
                )
            })
            .collect(),
        explored: &explored,
        own_cities: view.my_cities().into_iter().map(|(_, at)| at).collect(),
        cities: view
            .known_cities()
            .into_iter()
            .map(|(_, _, at)| at)
            .collect(),
    };
    check(&plans, &tasks, &facts)
}

#[allow(clippy::disallowed_methods)]
fn read(text: &str, game: &Game) -> (Plans, Tasks) {
    let plans: Plans = ron::de::from_str(text).expect("the plans read back as text");
    let view = PlayerView::new(game, plans.player);
    let tasks = ron::ser::to_string(&*view.tasks()).expect("the tasks write as text");
    let tasks = ron::de::from_str(&tasks).unwrap_or_else(|e| panic!("{e}: {tasks}"));
    (plans, tasks)
}

/// A controller that checks the plans of the one it hands the turn to, once its turn is over: the
/// plans are the AI's, as its controller gives them for a save.
struct Checked<'a> {
    inner: Box<dyn Controller + 'a>,
    found: Rc<RefCell<Vec<String>>>,
    game: &'static str,
}

impl Controller for Checked<'_> {
    /// The checker is the host's side: it reads the game around the AI's turn.
    #[allow(clippy::disallowed_methods)]
    fn play(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        let status = self.inner.play(seat, events);
        if status == Status::Done {
            let round = seat.game_mut().round();
            for (_, text) in self.inner.plans() {
                for line in problems_of(&text, seat.game_mut()) {
                    self.found
                        .borrow_mut()
                        .push(format!("{}, round {round}: {line}", self.game));
                }
            }
        }
        status
    }

    fn react(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        self.inner.react(seat, events)
    }

    fn defers_fights(&self) -> bool {
        self.inner.defers_fights()
    }

    fn fight(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        self.inner.fight(seat, events)
    }

    fn plans(&self) -> Vec<(PlayerId, String)> {
        self.inner.plans()
    }

    fn notice(&mut self, game: &Game, events: &[Event]) {
        self.inner.notice(game, events);
    }
}

/// `spec` played for [`rounds`], the plans of each AI checked at the end of its turn.
fn play_checked(spec: &Spec) -> Vec<String> {
    let mut game = start(spec);
    let mut ais = computer_ais(&game);
    let found = Rc::new(RefCell::new(Vec::new()));
    for _ in 0..rounds() {
        if game.game_over().is_some() {
            break;
        }
        let mut by_player: std::collections::BTreeMap<PlayerId, &mut Ai> =
            ais.iter_mut().map(|ai| (ai.player, ai)).collect();
        let seats: Vec<PlayerSeat> = game
            .turn_players()
            .iter()
            .map(|&p| {
                let inner: Box<dyn Controller> = match by_player.remove(&p) {
                    Some(ai) => Box::new(AiController(ai)),
                    None => Box::new(Pass),
                };
                let checked = Checked {
                    inner,
                    found: Rc::clone(&found),
                    game: spec.name,
                };
                PlayerSeat::new(p, Box::new(checked))
            })
            .collect();
        Master::new(seats).run(&mut game, Until::Rounds(1));
    }
    let found = found.borrow().clone();
    found
}

/// The games of the cut: the plans are sound at the end of every turn.
#[test]
fn the_plans_are_sound_after_every_turn() {
    let specs = cut();
    std::thread::scope(|s| {
        let threads: Vec<_> = specs
            .iter()
            .map(|spec| s.spawn(|| play_checked(spec)))
            .collect();
        let found: Vec<String> = threads
            .into_iter()
            .flat_map(|t| t.join().expect("a game played"))
            .collect();
        // Each problem once, from the round it began (a unit that waits is found every round).
        let mut first: Vec<String> = Vec::new();
        for line in &found {
            let (game, rest) = line.split_once(", round ").unwrap_or(("", line));
            let rest = rest.split_once(": ").map_or(rest, |(_, r)| r);
            let key = rest.split(" has waited").next().unwrap_or(rest);
            if !first.iter().any(|f| f.contains(key) && f.starts_with(game)) {
                first.push(line.clone());
            }
        }
        assert!(
            found.is_empty(),
            "{} problems, {} distinct: {:#?}",
            found.len(),
            first.len(),
            &first[..first.len().min(25)]
        );
    });
}

/// The negative tests: a sound set of plans, and each rule broken on purpose.
mod negative {
    use super::*;
    use f4x_core::map::Plane;

    fn at(x: u8, y: u8) -> Position {
        Position {
            plane: Plane::Arcanus,
            x: x.into(),
            y: y.into(),
        }
    }

    const ROUND: u32 = 100;

    /// Plans with a campaign, a landing, a war plan and a plan on the clock, a ledger of two units.
    fn sound() -> (Plans, Tasks) {
        let plans = ron::de::from_str(
            "(player:(0),campaign:Some((plane:Arcanus,x:5,y:5)),march_target:None,\
             sites:(cities:2,list:[(at:(plane:Arcanus,x:9,y:9))]),\
             naval:Some((target:(plane:Arcanus,x:5,y:5))),\
             threatened:[(plane:Arcanus,x:1,y:1)],\
             war_plan:(goal:Some((plane:Arcanus,x:5,y:5)),next:None),\
             clock:(started:[(Campaign,(0,1),95)]))",
        )
        .expect("plans");
        let tasks = ron::de::from_str(
            "(roles:(map:{(1):(role:Raid,since:90,planned:95),\
             (2):(role:AwaitingOrders,since:99,planned:99)}))",
        )
        .expect("tasks");
        (plans, tasks)
    }

    fn facts<'a>(explored: &'a dyn Fn(Position) -> bool) -> Facts<'a> {
        Facts {
            round: ROUND,
            max_tile: 9,
            at_war: true,
            plan_timeout: 20,
            scout_timeout: 10,
            owned: [(Serial(1), Owned::default()), (Serial(2), Owned::default())].into(),
            explored,
            own_cities: vec![at(1, 1)],
            cities: vec![at(1, 1), at(5, 5)],
        }
    }

    /// The problems of `sound` after `broken` has had its way with it.
    fn broken(
        how: impl FnOnce(&mut Plans, &mut Tasks, &mut Facts),
        explored: &dyn Fn(Position) -> bool,
    ) -> Vec<String> {
        let (mut plans, mut tasks) = sound();
        let mut facts = facts(explored);
        how(&mut plans, &mut tasks, &mut facts);
        check(&plans, &tasks, &facts)
    }

    fn all(_: Position) -> bool {
        true
    }

    #[test]
    fn sound_plans_have_no_problem() {
        assert_eq!(broken(|_, _, _| {}, &all), Vec::<String>::new());
    }

    #[test]
    fn a_unit_in_the_ledger_that_is_not_the_players_is_found() {
        let found = broken(
            |_, _, f| f.owned.remove(&Serial(1)).map(|_| ()).unwrap(),
            &all,
        );
        assert!(
            found.iter().any(|l| l.contains("unit 1 is in the ledger")),
            "{found:?}"
        );
    }

    #[test]
    fn a_target_the_player_has_not_seen_is_found() {
        let unseen = |p: Position| p != at(5, 5);
        let found = broken(|_, _, _| {}, &unseen);
        for name in ["campaign", "war plan goal", "landing"] {
            assert!(
                found
                    .iter()
                    .any(|l| l.contains(name) && l.contains("not explored")),
                "{name}: {found:?}"
            );
        }
    }

    #[test]
    fn a_plan_on_the_clock_past_its_limit_is_found() {
        let found = broken(|_, _, f| f.round = 95 + 21, &all);
        assert!(
            found
                .iter()
                .any(|l| l.contains("Campaign plan has stood 21")),
            "{found:?}"
        );
        let found = broken(|_, _, f| f.round = 95 + 20, &all);
        assert!(!found.iter().any(|l| l.contains("Campaign")), "{found:?}");
    }

    #[test]
    fn a_unit_plan_past_its_limit_is_found() {
        let found = broken(|_, _, f| f.round = 95 + 21, &all);
        assert!(
            found
                .iter()
                .any(|l| l.contains("unit 1 has held its Raid plan")),
            "{found:?}"
        );
    }

    #[test]
    fn a_scout_has_the_shorter_limit() {
        // 15 rounds old: past a scout's limit of 10, within a raid's of 20.
        let scout = |_: &mut Plans, t: &mut Tasks, f: &mut Facts| {
            f.round = 95 + 15;
            t.roles.map.get_mut(&Serial(1)).unwrap().role = Role::Scout;
        };
        let found = broken(scout, &all);
        assert!(found.iter().any(|l| l.contains("Scout plan")), "{found:?}");
        let found = broken(|_, _, f| f.round = 95 + 15, &all);
        assert!(!found.iter().any(|l| l.contains("Raid plan")), "{found:?}");
    }

    #[test]
    fn a_city_in_the_site_book_is_found() {
        let found = broken(
            |p, _, f| {
                f.cities.push(at(9, 9));
                p.sites.cities = 3;
            },
            &all,
        );
        assert!(found.iter().any(|l| l.contains("is a city")), "{found:?}");
        // A book made when there were fewer cities is old, and is made anew on the next turn.
        let found = broken(
            |p, _, f| {
                f.cities.push(at(9, 9));
                p.sites.cities = 1;
            },
            &all,
        );
        assert!(!found.iter().any(|l| l.contains("is a city")), "{found:?}");
    }

    #[test]
    fn a_threatened_city_that_is_not_the_players_is_found() {
        let found = broken(|_, _, f| f.own_cities.clear(), &all);
        assert!(
            found.iter().any(|l| l.contains("marked threatened")),
            "{found:?}"
        );
    }

    #[test]
    fn a_unit_without_a_task_for_too_long_is_found() {
        let found = broken(|_, _, f| f.round = 99 + 21, &all);
        assert!(found.iter().any(|l| l.contains("unit 2 (")), "{found:?}");
        let found = broken(|_, _, f| f.round = 99 + 20, &all);
        assert!(!found.iter().any(|l| l.contains("waited")), "{found:?}");
        // A settler waits for a site as long as it takes, and at peace any unit may wait (task 986).
        let found = broken(
            |_, _, f| {
                f.round = 99 + 21;
                f.owned.get_mut(&Serial(2)).unwrap().settler = true;
            },
            &all,
        );
        assert!(!found.iter().any(|l| l.contains("waited")), "{found:?}");
        let found = broken(
            |_, _, f| {
                f.round = 99 + 21;
                f.at_war = false;
            },
            &all,
        );
        assert!(!found.iter().any(|l| l.contains("waited")), "{found:?}");
        // A soldier in a city is the city's spare, not adrift (task 971).
        let found = broken(
            |_, _, f| {
                f.round = 99 + 21;
                f.owned.get_mut(&Serial(2)).unwrap().in_city = true;
            },
            &all,
        );
        assert!(!found.iter().any(|l| l.contains("waited")), "{found:?}");
    }

    /// Idle units that fill a square are found; a full stack with a task, or one on its way, is not.
    #[test]
    fn an_idle_unit_on_a_full_square_is_found() {
        let crowd = |stays: bool| {
            move |_: &mut Plans, _: &mut Tasks, f: &mut Facts| {
                f.max_tile = 2;
                for owned in f.owned.values_mut() {
                    owned.at = Some(at(3, 3));
                    owned.stays = stays;
                }
            }
        };
        let found = broken(crowd(true), &all);
        assert!(
            found
                .iter()
                .any(|l| l.contains("unit 2 awaits orders on a full square")),
            "{found:?}"
        );
        // Unit 1 raids: it may stand in a full stack.
        assert!(
            !found.iter().any(|l| l.contains("unit 1 awaits")),
            "{found:?}"
        );
        let found = broken(crowd(false), &all);
        assert!(
            !found.iter().any(|l| l.contains("full square")),
            "{found:?}"
        );
        let found = broken(
            |p, t, f| {
                crowd(true)(p, t, f);
                f.max_tile = 3;
            },
            &all,
        );
        assert!(
            !found.iter().any(|l| l.contains("full square")),
            "{found:?}"
        );
    }

    /// The path from an AI to the checker: plans of an AI of a played game, broken in their text.
    #[test]
    fn the_checker_reads_the_plans_of_an_ai() {
        let mut seen = false;
        play(&cut()[0], |game, ais| {
            if seen || game.round() < 5 {
                return;
            }
            seen = true;
            for ai in ais.iter_mut() {
                assert_eq!(plan_problems(ai, game), Vec::<String>::new());
                let text = ai.to_text().expect("text");
                let bent = text.replace("threatened:[]", "threatened:[(plane:Arcanus,x:0,y:0)]");
                assert_ne!(text, bent, "a plan with a threatened list to break");
                let bent = Ai::from_text(&bent).expect("plans");
                assert!(
                    plan_problems(&bent, game)
                        .iter()
                        .any(|l| l.contains("marked threatened")),
                    "the broken text is found"
                );
            }
        });
        assert!(seen);
    }
}
