//! Class 6: plans that never end, and units without a task.

use std::collections::BTreeMap;

use serde::Deserialize;

use f4x_ai::Ai;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::unit::task::Role;
use f4x_def::id::Serial;
use f4x_master::Game;

use crate::support::{cut, play, played};

type Square = Option<Position>;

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

#[derive(Debug, Clone, Deserialize)]
struct Clock {
    started: Vec<(Kind, (u64, u64), u32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
enum Kind {
    Campaign,
    Landing,
    Raid,
    Scout,
    SeaScout,
    Planar,
}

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

#[derive(Debug, Clone, Default)]
struct Owned {
    kind: String,
    settler: bool,
    in_city: bool,
    at: Option<Position>,
    stays: bool,
    /// A square within its reach has room for it: what a unit on a full square needs to leave.
    room: bool,
    /// An enemy city is within its reach: what a soldier has to do in a war.
    prey: bool,
}

struct Facts<'a> {
    round: u32,
    at_war: bool,
    max_tile: usize,
    plan_timeout: u32,
    scout_timeout: u32,
    owned: BTreeMap<Serial, Owned>,
    explored: &'a dyn Fn(Position) -> bool,
    own_cities: Vec<Position>,
    cities: Vec<Position>,
}

fn limit(kind: Kind, facts: &Facts) -> u32 {
    match kind {
        Kind::Scout => facts.scout_timeout,
        _ => facts.plan_timeout,
    }
}

fn check(plans: &Plans, tasks: &Tasks, facts: &Facts) -> Vec<String> {
    let mut found = Vec::new();
    let who = plans.player.0;
    for serial in tasks.roles.map.keys() {
        if !facts.owned.contains_key(serial) {
            found.push(format!(
                "player {who}: unit {} is in the ledger and is not its own",
                serial.0
            ));
        }
    }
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
    let current = plans.sites.cities == facts.cities.len();
    for site in plans.sites.list.iter().filter(|_| current) {
        if facts.cities.contains(&site.at) {
            found.push(format!("player {who}: the site {:?} is a city", site.at));
        }
    }
    for at in &plans.threatened {
        if !facts.own_cities.contains(at) {
            found.push(format!(
                "player {who}: {at:?} is marked threatened and is not its city"
            ));
        }
    }
    for (serial, held) in tasks.roles.map.iter().filter(|_| facts.at_war) {
        let waited = facts.round.saturating_sub(held.since);
        let afield = facts
            .owned
            .get(serial)
            .is_some_and(|o| !o.settler && !o.in_city);
        let prey = facts.owned.get(serial).is_some_and(|o| o.prey);
        if held.role == Role::AwaitingOrders && afield && prey && waited > facts.plan_timeout {
            found.push(format!(
                "player {who}: unit {} (type {}) has waited for orders {waited} rounds",
                serial.0,
                facts.owned.get(serial).map_or("?", |o| o.kind.as_str())
            ));
        }
    }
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
                && facts.owned.get(serial).is_some_and(|o| o.stays && o.room);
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

#[allow(clippy::disallowed_methods)]
pub fn plan_problems(ai: &Ai, game: &Game) -> Vec<String> {
    problems_of(&ai.to_text().expect("plans write as text"), game)
}

#[allow(clippy::disallowed_methods)]
pub(crate) fn problems_of(text: &str, game: &Game) -> Vec<String> {
    let (plans, tasks) = read(text, game);
    let view = PlayerView::new(game, plans.player);
    let planning = &f4x_ai::setting::of(game.content()).strategy.planning;
    let explored = |at| view.explored(at);
    let tasks_now = view.tasks();
    let mut on: BTreeMap<(u8, i32, i32), usize> = BTreeMap::new();
    let key = |p: Position| (p.plane as u8, p.y as i32, p.x as i32);
    for at in view
        .my_units()
        .into_iter()
        .filter_map(|u| view.own_position(u))
    {
        *on.entry(key(at)).or_default() += 1;
    }
    let foes = view.foes_at_war();
    let prey: Vec<Position> = view
        .known_cities()
        .into_iter()
        .filter(|(_, o, _)| foes.contains(o))
        .map(|(_, _, at)| at)
        .collect();
    // Read for the units that wait only: the reach is dear.
    let within_reach = |u| -> (bool, bool) {
        let waits = tasks
            .roles
            .map
            .get(&game.units().serial_of(u))
            .is_some_and(|a| a.role == Role::AwaitingOrders);
        let Some(here) = view.own_position(u).filter(|_| waits) else {
            return (false, false);
        };
        let reach = view.reachable(&[u]);
        let room = reach.iter().any(|&q| {
            q != here
                && on.get(&key(q)).copied().unwrap_or(0) + 1 < view.max_tile()
                && view.city_at(q).is_none()
                && !view.has_lair(q)
                && view
                    .terrain_class(q)
                    .is_some_and(|c| c != f4x_core::map::terrain::TerrainClass::Ocean)
        });
        let near = |&p: &Position| {
            reach
                .iter()
                .any(|&q| view.distance(p, q).is_some_and(|d| d <= 1))
        };
        (room, prey.iter().any(near))
    };
    let facts = Facts {
        round: game.round(),
        max_tile: view.max_tile(),
        at_war: { view.known_cities().iter().any(|(_, o, _)| foes.contains(o)) },
        plan_timeout: planning.plan_timeout_turns,
        scout_timeout: planning.scout_timeout_turns,
        owned: view
            .my_units()
            .into_iter()
            .map(|u| {
                let (room, prey) = within_reach(u);
                (
                    game.units().serial_of(u),
                    Owned {
                        room,
                        prey,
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

/// The lines without the waits that ended soon: a soldier's clock also runs while it has nothing to do, so an enemy
/// city that comes within its reach late finds it waiting. It has as many rounds to be sent as a scout's plan stands.
fn lasting(lines: &[String], grace: u32) -> Vec<&String> {
    let unit = |line: &str| -> Option<String> {
        let (who, _) = line.split_once(" has waited")?;
        let (game, rest) = who.split_once(", round ")?;
        Some(format!("{game}{}", rest.split_once(": ")?.1))
    };
    let mut rounds: BTreeMap<String, u32> = BTreeMap::new();
    for who in lines.iter().filter_map(|l| unit(l)) {
        *rounds.entry(who).or_default() += 1;
    }
    lines
        .iter()
        .filter(|l| unit(l).is_none_or(|who| rounds[&who] > grace))
        .collect()
}

#[test]
fn the_plans_are_sound_after_every_turn() {
    let grace = f4x_ai::setting::of(f4x_def::testdir::shipped())
        .strategy
        .planning
        .scout_timeout_turns;
    let found: Vec<&String> = played()
        .iter()
        .flat_map(|g| lasting(&g.plan_problems, grace))
        .collect();
    let mut first: Vec<&String> = Vec::new();
    for &line in &found {
        let (game, rest) = line.split_once(", round ").unwrap_or(("", line));
        let rest = rest.split_once(": ").map_or(rest, |(_, r)| r);
        let key = rest.split(" has waited").next().unwrap_or(rest);
        if !first.iter().any(|f| f.contains(key) && f.starts_with(game)) {
            first.push(line);
        }
    }
    assert!(
        found.is_empty(),
        "{} problems, {} distinct: {:#?}",
        found.len(),
        first.len(),
        &first[..first.len().min(25)]
    );
}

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
            owned: [Serial(1), Serial(2)]
                .map(|s| {
                    let owned = Owned {
                        room: true,
                        prey: true,
                        ..Owned::default()
                    };
                    (s, owned)
                })
                .into(),
            explored,
            own_cities: vec![at(1, 1)],
            cities: vec![at(1, 1), at(5, 5)],
        }
    }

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
        let found = broken(
            |_, _, f| {
                f.round = 99 + 21;
                f.owned.get_mut(&Serial(2)).unwrap().in_city = true;
            },
            &all,
        );
        assert!(!found.iter().any(|l| l.contains("waited")), "{found:?}");
        let found = broken(
            |_, _, f| {
                f.round = 99 + 21;
                f.owned.get_mut(&Serial(2)).unwrap().prey = false;
            },
            &all,
        );
        assert!(!found.iter().any(|l| l.contains("waited")), "{found:?}");
    }

    #[test]
    fn a_wait_that_ends_soon_is_no_problem_and_a_long_one_is() {
        let lines = |rounds: u32| -> Vec<String> {
            let wait = |r| {
                format!(
                    "a game, round {r}: player 1: unit 2 (type x) has waited for orders {r} rounds"
                )
            };
            let mut all: Vec<String> = (100..100 + rounds).map(wait).collect();
            all.push("a game, round 100: player 1: another problem".into());
            all
        };
        assert_eq!(lasting(&lines(5), 5).len(), 1);
        assert_eq!(lasting(&lines(6), 5).len(), 7);
    }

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
        assert!(
            !found.iter().any(|l| l.contains("unit 1 awaits")),
            "{found:?}"
        );
        let found = broken(
            |p, t, f| {
                crowd(true)(p, t, f);
                f.owned.get_mut(&Serial(2)).unwrap().room = false;
            },
            &all,
        );
        assert!(
            !found.iter().any(|l| l.contains("full square")),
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
