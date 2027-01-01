//! The attack job (`docs/ai-design.md` 4): the one place an AI attacks on the map.

use std::cell::OnceCell;

use f4x_core::diplomacy::{DiplomacyCommand, Treaty};
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::player::{PlayerId, MONSTERS};
use f4x_core::world::serial::Serial;
use f4x_core::world::{Command, Event};

use crate::assault::assault;
use crate::lever::Levered;
use crate::military::{engage, neighbours, stacks};
use crate::roles::{MusterKind, Registry, Role};
use crate::site::{expected_vs, lost_before, unarmed_share};
use crate::statecraft::Scene;
use crate::turn::{After, Flow, Fought, Pass};
use crate::view::{fighting_strength, party, stack_strength};
use crate::Ai;
use f4x_master::Seat;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Claim {
    Site,
    Open,
    Campaign,
    Perimeter,
}

enum Stand {
    Site,
    EmptyCity,
    Defended(Vec<hecs::Entity>, f32),
}

struct Target {
    square: Position,
    owner: PlayerId,
    claim: Claim,
    stand: Stand,
}

fn at_war(view: &PlayerView, owner: PlayerId) -> bool {
    owner == MONSTERS || view.treaty_with(owner) == Treaty::War
}

pub(crate) fn may_declare(view: &PlayerView, owner: PlayerId) -> bool {
    view.is_diplomat(owner)
        && view.treaty_with(owner) == Treaty::None
        && !view.peace_period_with(owner)
        && view.may_start_war_on(owner)
}

pub(crate) fn may_target(view: &PlayerView, owner: PlayerId) -> bool {
    at_war(view, owner) || may_declare(view, owner)
}

fn claim_on_units(
    ai: &Ai,
    view: &PlayerView,
    owner: PlayerId,
    near_city: impl FnOnce() -> bool,
) -> Option<Claim> {
    if at_war(view, owner) {
        return Some(Claim::Open);
    }
    if !may_declare(view, owner) || !near_city() {
        return None;
    }
    let scene = Scene::new(view);
    crate::diplo_b_stance::open_to_war(ai, view, &scene, owner, true).then_some(Claim::Perimeter)
}

pub(crate) fn threat_at(ai: &Ai, view: &PlayerView, square: Position) -> Option<Vec<hecs::Entity>> {
    if view.city_at(square).is_some() || crate::site::open(view, square) {
        return None;
    }
    let units = view.hostile_at(square).filter(|u| !u.is_empty())?;
    let owner = view.owner_of(*units.first()?)?;
    claim_on_units(ai, view, owner, || true).map(|_| units)
}

fn target_at(
    ai: &Ai,
    view: &PlayerView,
    square: Position,
    near_city: impl FnOnce() -> bool,
) -> Option<Target> {
    if let Some(city) = view.city_at(square) {
        let owner = view.city_owner(city).filter(|&o| o != ai.player)?;
        let claim = if at_war(view, owner) {
            Claim::Open
        } else if may_declare(view, owner) {
            Claim::Campaign
        } else {
            return None;
        };
        let defenders = view.hostile_at(square)?;
        let stand = if defenders.is_empty() {
            Stand::EmptyCity
        } else {
            let theirs =
                fighting_strength(view, &defenders) * view.levers().shared.city_defence_factor;
            Stand::Defended(defenders, theirs)
        };
        return Some(Target {
            square,
            owner,
            claim,
            stand,
        });
    }
    let besieged = ai.siege.is_some_and(|s| s.site == square) && crate::site::live(view, square);
    if besieged || crate::site::open(view, square) {
        return Some(Target {
            square,
            owner: MONSTERS,
            claim: Claim::Site,
            stand: Stand::Site,
        });
    }
    let defenders = view.hostile_at(square).filter(|u| !u.is_empty())?;
    let owner = view.owner_of(*defenders.first()?)?;
    let claim = claim_on_units(ai, view, owner, near_city)?;
    let theirs = fighting_strength(view, &defenders);
    Some(Target {
        square,
        owner,
        claim,
        stand: Stand::Defended(defenders, theirs),
    })
}

fn campaigns_against(roles: &Registry, unit: Serial, square: Position) -> bool {
    roles.objective_of(unit, Role::March) == Some(square)
        || roles
            .muster_of(unit)
            .is_some_and(|(_, m)| m.kind == MusterKind::Campaign && m.objective == Some(square))
}

fn sent_against(roles: &Registry, unit: Serial, square: Position) -> bool {
    roles.objective_of(unit, Role::Raid) == Some(square) || campaigns_against(roles, unit, square)
}

fn may_attack(roles: &Registry, unit: Serial, target: &Target) -> bool {
    match target.claim {
        Claim::Site => sent_against(roles, unit, target.square),
        Claim::Campaign => campaigns_against(roles, unit, target.square),
        Claim::Open => {
            sent_against(roles, unit, target.square)
                || roles.is_free(unit)
                || roles.in_muster(unit, MusterKind::Campaign)
                || [
                    Role::March,
                    Role::Perimeter,
                    Role::Reinforce,
                    Role::Garrison,
                ]
                .into_iter()
                .any(|r| roles.is(unit, r))
        }
        Claim::Perimeter => roles.is(unit, Role::Perimeter),
    }
}

fn city_safe_without(view: &PlayerView, pos: Position, target: Position) -> bool {
    view.foes_near(pos, view.levers().shared.near_city_radius)
        .into_iter()
        .all(|(square, _)| square == target)
}

enum Went {
    No,
    Yes,
    Fighting,
}

impl Went {
    fn of(done: bool) -> Self {
        if done {
            Went::Yes
        } else {
            Went::No
        }
    }
}

fn begin_pass(game: &Seat) -> Pass {
    let view = game.view();
    let cities = view.my_cities().into_iter().map(|(_, p)| p).collect();
    let fighters = crate::dispatch::soldiers(&view, |roles, s| {
        roles.is_free(s)
            || roles.in_muster(s, MusterKind::Campaign)
            || [
                Role::Raid,
                Role::March,
                Role::Perimeter,
                Role::Reinforce,
                Role::Garrison,
            ]
            .into_iter()
            .any(|r| roles.is(s, r))
    });
    let rest = stacks(&view, fighters)
        .into_iter()
        .map(|(pos, units)| (pos, units.iter().map(|&u| view.serial_of(u)).collect()))
        .collect();
    Pass { cities, rest }
}

pub(crate) fn run(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) -> Flow {
    for after in std::mem::take(&mut ai.turn.after) {
        after_fight(ai, game, after, None, events);
    }
    let mut pass = ai.turn.pass.take().unwrap_or_else(|| begin_pass(game));
    let own_cities = pass.cities.clone();
    let zone: OnceCell<Vec<Position>> = OnceCell::new();
    while !pass.rest.is_empty() {
        let (pos, serials) = pass.rest.remove(0);
        let units: Vec<hecs::Entity> = {
            let view = game.view();
            serials.iter().filter_map(|&s| view.my_unit(s)).collect()
        };
        if units.is_empty() {
            continue;
        }
        if game.game_over().is_some() {
            return Flow::Done;
        }
        let mut plans: Vec<(bool, Target, Vec<hecs::Entity>)> = {
            let view = game.view();
            let tasks = view.tasks();
            neighbours(&view, pos)
                .into_iter()
                .filter_map(|square| {
                    let near_city = || {
                        zone.get_or_init(|| {
                            own_cities
                                .iter()
                                .flat_map(|&c| crate::perimeter::zone(&view, c))
                                .collect()
                        })
                        .contains(&square)
                    };
                    let target = target_at(ai, &view, square, near_city)?;
                    if view.wild_spares(&units, target.owner) {
                        return None;
                    }
                    let allowed: Vec<hecs::Entity> = units
                        .iter()
                        .copied()
                        .filter(|&u| may_attack(&tasks.roles, view.serial_of(u), &target))
                        .collect();
                    if allowed.is_empty() {
                        return None;
                    }
                    let passing = !allowed
                        .iter()
                        .any(|&u| sent_against(&tasks.roles, view.serial_of(u), square));
                    Some((passing, target, allowed))
                })
                .collect()
        };
        plans.sort_by_key(|&(passing, ..)| passing);
        let at_city = own_cities.contains(&pos);
        for (_, target, allowed) in plans {
            let went = match &target.stand {
                Stand::Site => assault_site(ai, game, &allowed, target.square, events),
                Stand::EmptyCity => Went::of(walk_in(ai, game, &allowed, &target, events)),
                Stand::Defended(defenders, theirs) => {
                    let force = Force {
                        from: pos,
                        at_city,
                        units: &allowed,
                    };
                    fight(ai, game, force, &target, (defenders, *theirs), events)
                }
            };
            let again = ai.siege.is_some_and(|s| s.site == target.square);
            if again && !matches!(went, Went::No) {
                pass.rest.insert(0, (pos, serials.clone()));
            }
            match went {
                Went::No => {}
                Went::Yes => break,
                Went::Fighting => {
                    ai.turn.pass = Some(pass);
                    return Flow::Fighting;
                }
            }
        }
    }
    Flow::Done
}

fn go_to_war(ai: &mut Ai, game: &mut Seat, owner: PlayerId, events: &mut Vec<Event>) -> bool {
    let me = ai.player;
    if owner == MONSTERS || game.view().treaty_with(owner) == Treaty::War {
        return true;
    }
    if game.view().wizard().is_some_and(|w| w.is_banished()) {
        return false;
    }
    let declare = Command::Diplomacy(DiplomacyCommand::DeclareWar {
        player: me,
        on: owner,
    });
    if ai.send(game, declare, events).is_ok() {
        ai.memory.put().enemy = Some((owner, game.view().round()));
    }
    game.view().treaty_with(owner) == Treaty::War
}

fn assault_site(
    ai: &mut Ai,
    game: &mut Seat,
    units: &[hecs::Entity],
    site: Position,
    events: &mut Vec<Event>,
) -> Went {
    let (band, serials, strength, storm) = {
        let view = game.view();
        let storm = crate::siege::storms(ai, &view, site);
        let fresh: Vec<hecs::Entity> = units
            .iter()
            .copied()
            .filter(|&u| view.unit_moves_left(u) > 0)
            .collect();
        let units = if storm { &fresh } else { units };
        if units.is_empty() || units.iter().any(|&u| view.unit_moves_left(u) <= 0) {
            return Went::No;
        }
        let band = party(&view, units);
        let strength = stack_strength(&view, &band) + crate::spellhelper::spell_power(&view);
        let needed = expected_vs(&view, site, unarmed_share(&view, &band))
            * view.levers().attack.attack_force;
        let retry = view.levers().sites.retry_edge;
        if !storm && (strength < needed || lost_before(&ai.site_losses, site, strength, retry)) {
            return Went::No;
        }
        let serials: Vec<Serial> = units.iter().map(|&u| view.serial_of(u)).collect();
        (band, serials, strength, storm)
    };
    let before = events.len();
    if assault(ai, game, &band, site, storm, events).is_some() {
        // The strength `lost_before` compares, spells included: without them the band comes back every round.
        ai.site_losses.retain(|&(p, _)| p != site);
        ai.site_losses.push((site, strength));
        return Went::No;
    }
    let after = After::Assault {
        site,
        force: serials,
        strength,
    };
    if game.fight_is_open() {
        ai.turn.fought = Fought::default();
        ai.turn.after.push(after);
        return Went::Fighting;
    }
    let told = events[before..]
        .iter()
        .fold((false, false), |(lost, cleared), e| match e {
            Event::BattleEnded { loser, .. } if *loser == ai.player => (true, cleared),
            Event::SiteCleared { player, .. } if *player == ai.player => (lost, true),
            _ => (lost, cleared),
        });
    after_fight(ai, game, after, Some(told), events);
    Went::Yes
}

fn after_fight(
    ai: &mut Ai,
    game: &mut Seat,
    after: After,
    told: Option<(bool, bool)>,
    events: &mut Vec<Event>,
) {
    match after {
        After::Assault {
            site,
            force,
            strength,
        } => {
            let (lost, cleared) = told.unwrap_or((ai.turn.fought.lost, ai.turn.fought.cleared));
            if lost && !cleared && ai.siege.is_none_or(|s| s.site != site) {
                ai.site_losses.retain(|&(p, _)| p != site);
                ai.site_losses.push((site, strength));
            }
            if cleared {
                for serial in force {
                    ai.write(game).restart_plan(serial);
                }
            }
        }
        After::Fight { band, from, lent } => {
            let moved: Vec<Serial> = {
                let view = game.view();
                band.iter()
                    .filter(|&&s| {
                        view.my_unit(s)
                            .and_then(|u| view.own_position(u))
                            .is_some_and(|p| p != from)
                    })
                    .copied()
                    .collect()
            };
            for serial in moved {
                ai.write(game).unboard(serial);
            }
            let out: Vec<hecs::Entity> = {
                let view = game.view();
                lent.iter()
                    .filter_map(|&s| view.my_unit(s))
                    .filter(|&u| view.own_position(u).is_some_and(|p| p != from))
                    .collect()
            };
            if !out.is_empty() {
                let posts: Vec<(Serial, Role, Option<Position>)> = {
                    let view = game.view();
                    out.iter()
                        .map(|&u| (view.serial_of(u), Role::Garrison, Some(from)))
                        .collect()
                };
                ai.write(game).set_bases(posts);
                crate::go_on(ai.walk(game, out, events));
            }
        }
    }
}

fn walk_in(
    ai: &mut Ai,
    game: &mut Seat,
    units: &[hecs::Entity],
    target: &Target,
    events: &mut Vec<Event>,
) -> bool {
    let walkers: Vec<hecs::Entity> = {
        let view = game.view();
        let tasks = view.tasks();
        units
            .iter()
            .copied()
            .filter(|&u| {
                view.unit_moves_left(u) > 0 && !tasks.roles.is(view.serial_of(u), Role::Garrison)
            })
            .collect()
    };
    if walkers.is_empty() || !go_to_war(ai, game, target.owner, events) {
        return false;
    }
    let serials: Vec<Serial> = {
        let view = game.view();
        walkers.iter().map(|&u| view.serial_of(u)).collect()
    };
    let walk = Command::MoveStack {
        units: walkers,
        to: target.square,
    };
    if ai.send(game, walk, events).is_err() {
        return false;
    }
    for serial in serials {
        ai.write(game).unboard(serial);
    }
    true
}

struct Force<'a> {
    from: Position,
    at_city: bool,
    units: &'a [hecs::Entity],
}

fn fight(
    ai: &mut Ai,
    game: &mut Seat,
    force: Force,
    target: &Target,
    (defenders, theirs): (&[hecs::Entity], f32),
    events: &mut Vec<Event>,
) -> Went {
    let (band, lent) = {
        let view = game.view();
        let tasks = view.tasks();
        let lend = force.at_city && city_safe_without(&view, force.from, target.square);
        let fit: Vec<hecs::Entity> = force
            .units
            .iter()
            .copied()
            .filter(|&u| {
                view.unit_moves_left(u) > 0
                    && (lend || !tasks.roles.is(view.serial_of(u), Role::Garrison))
            })
            .collect();
        let band = party(&view, &view.attackers_reaching(&fit, target.square));
        let needed = theirs * crate::phase::attack_force(&view);
        if band.is_empty()
            || !game.view().can_attack_onto(&band, target.square)
            || stack_strength(&view, &band) < needed
        {
            return Went::No;
        }
        let lent: Vec<hecs::Entity> = band
            .iter()
            .copied()
            .filter(|&u| tasks.roles.is(view.serial_of(u), Role::Garrison))
            .collect();
        (band, lent)
    };
    if !go_to_war(ai, game, target.owner, events) {
        return Went::No;
    }
    engage(ai, game, band.clone(), defenders.to_vec(), events);
    let after = {
        let view = game.view();
        After::Fight {
            band: band.iter().map(|&u| view.serial_of(u)).collect(),
            from: force.from,
            lent: lent.iter().map(|&u| view.serial_of(u)).collect(),
        }
    };
    if game.fight_is_open() {
        ai.turn.fought = Fought::default();
        ai.turn.after.push(after);
        return Went::Fighting;
    }
    after_fight(ai, game, after, None, events);
    Went::Yes
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn, spawn_site, COAST_CITY, ENEMY_CITY, P0, P1};
    use f4x_core::diplomacy::DiplomacyEvent;
    use f4x_core::map::Plane;
    use f4x_core::player::race_player::race_player_id;
    use f4x_def::half_int::HalfInt;
    use f4x_def::rules::UnitId;
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn independent() -> PlayerId {
        race_player_id(f4x_def::rules::RaceId::new(8 /* high_men */))
    }

    fn zombies(n: u32) -> Vec<(UnitId, u32)> {
        vec![(UnitId::new(174 /* zombies */), n)]
    }

    fn strike(w: &mut Game, ai: &mut Ai) -> Vec<Event> {
        let mut events = Vec::new();
        run(ai, &mut Seat::new(w, P0), &mut events);
        events
    }

    fn tag(ai: &mut Ai, w: &mut Game, units: &[hecs::Entity], role: Role, to: Position) {
        for &u in units {
            let serial = PlayerView::new(w, ai.player).serial_of(u);
            assert!(ai
                .write(&mut Seat::new(w, P0))
                .claim(serial, role, Some(to))
                .is_ok());
        }
    }

    fn whole(w: &Game, units: &[hecs::Entity]) -> bool {
        units.iter().all(|&u| w.units().unit_owner(u).is_some())
    }

    fn field(war: bool) -> (Game, Vec<hecs::Entity>, Vec<hecs::Entity>) {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let ours = spawn(&mut w, P0, at(6, 3), 105 /* high_men_swordsmen */, 6);
        let theirs = spawn(&mut w, P1, at(7, 3), 104 /* high_men_spearmen */, 1);
        w.make_contact(P0, P1);
        if war {
            w.declare_war(P0, P1);
        }
        (w, ours, theirs)
    }

    #[test]
    fn a_stack_attacks_with_a_battle_party_and_leaves_the_rest_on_its_square() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let side = w.max_battle_side();
        let tile = side + 2;
        w.scenario_change_settings(|s| s.rules.max_tile = tile);
        let stack = spawn(
            &mut w,
            P0,
            at(6, 3),
            105, /* high_men_swordsmen */
            tile,
        );
        spawn(&mut w, P1, at(7, 3), 104 /* high_men_spearmen */, 1);
        w.make_contact(P0, P1);
        w.declare_war(P0, P1);
        w.set_human(Some(P1));
        strike(&mut w, &mut Ai::new(P0));
        let attack = w.waiting_attack().ok_or("an attack")?;
        assert_eq!(attack.attackers.len(), side);
        assert!(side < stack.len());
        let view = PlayerView::new(&w, P0);
        let left: Vec<_> = stack
            .iter()
            .filter(|u| !attack.attackers.contains(u))
            .collect();
        assert_eq!(left.len(), tile - side);
        assert!(left
            .iter()
            .all(|&&u| view.own_position(u) == Some(at(6, 3))));
        Ok(())
    }

    #[test]
    fn an_attack_on_the_human_waits_for_its_answer() -> TestResult {
        let (mut w, ours, theirs) = field(true);
        w.set_human(Some(P1));
        let events = strike(&mut w, &mut Ai::new(P0));
        let attack = w.waiting_attack().ok_or("an attack")?;
        assert_eq!(attack.defenders, theirs, "{events:?}");
        assert_eq!(attack.attackers.len(), ours.len());
        assert!(whole(&w, &theirs), "nothing was fought");
        Ok(())
    }

    #[test]
    fn the_next_attack_on_the_human_comes_after_the_first_is_fought() -> TestResult {
        let (mut w, _, theirs) = field(true);
        spawn(&mut w, P0, at(6, 8), 105 /* high_men_swordsmen */, 6);
        let others = spawn(&mut w, P1, at(7, 8), 104 /* high_men_spearmen */, 1);
        w.set_human(Some(P1));
        let mut ai = Ai::new(P0);
        let mut asked = Vec::new();
        loop {
            let mut events = Vec::new();
            let flow = run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            let Some(attack) = w.waiting_attack() else {
                assert!(flow == Flow::Done, "nothing holds the turn");
                break;
            };
            assert!(flow == Flow::Fighting, "the turn waits");
            assert!(asked.len() < 2, "two stacks, two attacks");
            asked.push(attack.defenders.clone());
            w.leave_attack(&attack);
        }
        asked.sort();
        let mut want = vec![theirs, others];
        want.sort();
        assert_eq!(asked, want);
        Ok(())
    }

    #[test]
    fn an_attack_on_a_computer_player_is_fought_at_once() {
        let (mut w, _, theirs) = field(true);
        w.set_human(None);
        let events = strike(&mut w, &mut Ai::new(P0));
        assert_eq!(w.waiting_attack(), None);
        assert!(!whole(&w, &theirs), "the spearman fell: {events:?}");
    }

    #[test]
    fn units_of_a_wizard_not_at_war_are_left_alone_in_the_open() {
        let (mut w, _, theirs) = field(false);
        strike(&mut w, &mut Ai::new(P0));
        assert_eq!(w.waiting_attack(), None);
        assert!(whole(&w, &theirs));
        assert_eq!(w.treaty(P0, P1), Treaty::None);
    }

    #[test]
    fn a_march_beside_its_target_attacks_it() {
        let (mut w, ours, theirs) = field(true);
        let mut ai = Ai::new(P0);
        let target = at(7, 3);
        ai.campaign = Some(target);
        tag(&mut ai, &mut w, &ours, Role::March, target);
        strike(&mut w, &mut ai);
        assert!(!whole(&w, &theirs));
    }

    #[test]
    fn a_force_that_is_too_weak_waits() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let ours = spawn(&mut w, P0, at(6, 3), 104 /* high_men_spearmen */, 1);
        let theirs = spawn(&mut w, P1, at(7, 3), 104 /* high_men_spearmen */, 1);
        w.make_contact(P0, P1);
        w.declare_war(P0, P1);
        assert!(
            w.levers().attack.attack_force > 1.0,
            "an even match is no attack"
        );
        strike(&mut w, &mut Ai::new(P0));
        assert!(whole(&w, &ours) && whole(&w, &theirs));
    }

    #[test]
    fn a_roaming_band_is_struck_and_a_lair_is_not_attacked_in_passing() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, at(6, 3), 105 /* high_men_swordsmen */, 6);
        let band = spawn(
            &mut w,
            MONSTERS,
            at(7, 3),
            104, /* high_men_spearmen */
            1,
        );
        let passing = spawn(&mut w, P0, at(6, 8), 105 /* high_men_swordsmen */, 6);
        spawn_site(&mut w, at(7, 8), zombies(1), Vec::new())?;
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        tag(&mut ai, &mut w, &passing, Role::Raid, at(3, 3));
        let events = strike(&mut w, &mut ai);
        assert!(!whole(&w, &band), "the band fell: {events:?}");
        assert!(w.economy().lair_at(at(7, 8)).is_some(), "the lair stands");
        Ok(())
    }

    #[test]
    fn the_party_sent_against_a_site_clears_it_and_gets_a_fresh_time() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let party = spawn(&mut w, P0, at(6, 3), 113 /* high_men_paladins */, 5);
        let site = at(7, 3);
        spawn_site(&mut w, site, zombies(1), Vec::new())?;
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        tag(&mut ai, &mut w, &party, Role::Raid, site);
        let planning = w.levers().planning;
        ai.drop_stale_plans(&mut Seat::new(&mut w, P0), &planning);
        w.set_round(w.round() + 90);
        let planning = w.levers().planning;
        ai.drop_stale_plans(&mut Seat::new(&mut w, P0), &planning);
        let events = strike(&mut w, &mut ai);
        assert!(events
            .iter()
            .any(|e| matches!(e, Event::SiteCleared { player, .. } if *player == P0)));
        w.set_round(w.round() + 20);
        let planning = w.levers().planning;
        ai.drop_stale_plans(&mut Seat::new(&mut w, P0), &planning);
        w.set_round(w.round() + 20);
        let planning = w.levers().planning;
        ai.drop_stale_plans(&mut Seat::new(&mut w, P0), &planning);
        assert!(ai.tasks(&w).roles.any(Role::Raid), "not dropped");
        assert_eq!(ai.plans_dropped().iter().map(|(_, n)| n).sum::<u32>(), 0);
        Ok(())
    }

    #[test]
    fn the_raid_fights_monsters_on_its_emptied_site() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let party = spawn(&mut w, P0, at(6, 3), 113 /* high_men_paladins */, 5);
        let site = at(7, 3);
        spawn_site(&mut w, site, Vec::new(), Vec::new())?;
        let band = spawn(&mut w, MONSTERS, site, 104 /* high_men_spearmen */, 1);
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        tag(&mut ai, &mut w, &party, Role::Raid, site);
        let events = strike(&mut w, &mut ai);
        assert!(!whole(&w, &band), "the band fell: {events:?}");
        let refused = ai.take_refusals();
        assert!(refused.is_empty(), "{refused:?}");
        Ok(())
    }

    /// A turn that stops at each battle must give the same commands and world as one that does not.
    #[test]
    fn a_turn_that_stops_at_an_attack_plays_as_one_that_does_not() -> TestResult {
        type Scene = fn(&mut Game) -> Result<Vec<hecs::Entity>, Box<dyn std::error::Error>>;
        let scenes: [(&str, Scene); 2] = [
            ("a site", |w| {
                let party = spawn(w, P0, at(6, 3), 113 /* high_men_paladins */, 5);
                spawn_site(w, at(7, 3), zombies(1), Vec::new())?;
                w.reveal_map(P0);
                Ok(party)
            }),
            ("monsters on a site", |w| {
                let party = spawn(w, P0, at(6, 3), 113 /* high_men_paladins */, 5);
                spawn_site(w, at(7, 3), Vec::new(), Vec::new())?;
                spawn(w, MONSTERS, at(7, 3), 104 /* high_men_spearmen */, 1);
                w.reveal_map(P0);
                Ok(party)
            }),
        ];
        for (name, scene) in scenes {
            let mut record = Vec::new();
            for stops in [false, true] {
                let mut w = game(COAST_CITY, 8 /* high_men */);
                let party = scene(&mut w)?;
                let mut ai = Ai::new(P0);
                tag(&mut ai, &mut w, &party, Role::Raid, at(7, 3));
                w.start_recording();
                w.set_defer_fights(stops);
                let mut stopped = 0;
                loop {
                    let mut events = Vec::new();
                    let flow = run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
                    if flow == Flow::Done {
                        break;
                    }
                    stopped += 1;
                    let text = ai.to_text()?;
                    ai = Ai::from_text(&text)?;
                    while w.in_battle() {
                        let fought = w.play_battle_command();
                        ai.notice(&PlayerView::new(&w, P0), &fought);
                    }
                }
                if stops {
                    assert!(stopped > 0, "{name}: the turn stopped at its attack");
                }
                let entries = w.replay_so_far().map_err(|e| format!("{e:?}"))?.entries;
                let world = w
                    .save_file(Vec::new())
                    .to_text()
                    .map_err(|e| e.to_string())?;
                record.push((entries, world));
            }
            assert_eq!(record[0], record[1], "{name}");
        }
        Ok(())
    }

    #[test]
    fn a_party_with_a_tired_unit_waits_before_its_site() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let party = spawn(&mut w, P0, at(6, 3), 113 /* high_men_paladins */, 3);
        let site = at(7, 3);
        spawn_site(&mut w, site, zombies(1), Vec::new())?;
        w.reveal_map(P0);
        w.scenario_set_moves_left(party[0], HalfInt::ZERO);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        tag(&mut ai, &mut w, &party, Role::Raid, site);
        strike(&mut w, &mut ai);
        assert!(w.economy().lair_at(site).is_some(), "it waits");
        assert!(ai.take_refusals().is_empty(), "no refused order");
        let moves = w.units().unit_max_moves(party[0]);
        w.scenario_set_moves_left(party[0], moves);
        strike(&mut w, &mut ai);
        assert!(w.economy().lair_at(site).is_none(), "cleared");
        Ok(())
    }

    #[test]
    fn a_lost_assault_is_remembered_and_not_repeated() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let party = spawn(&mut w, P0, at(6, 3), 105 /* high_men_swordsmen */, 9);
        let site = at(7, 3);
        crate::testworld::spawn_site_looking(
            &mut w,
            site,
            vec![(UnitId::new(164 /* great_drake */), 3)],
            Vec::new(),
            Some(1),
        )?;
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        tag(&mut ai, &mut w, &party, Role::Raid, site);
        strike(&mut w, &mut ai);
        assert_eq!(ai.site_losses.len(), 1, "{:?}", ai.site_losses);
        assert_eq!(ai.site_losses[0].0, site);
        Ok(())
    }

    #[test]
    fn a_declined_assault_is_not_tried_again_by_the_same_band() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let party = spawn(&mut w, P0, at(6, 3), 104 /* high_men_spearmen */, 3);
        let site = at(7, 3);
        spawn_site(&mut w, site, Vec::new(), Vec::new())?;
        spawn(
            &mut w,
            f4x_core::player::MONSTERS,
            site,
            167, /* night_stalker */
            3,
        );
        let battle_spell = w
            .content()
            .rules
            .spells
            .iter()
            .find(|(_, s)| s.contexts.contains(&f4x_def::rules::CastContext::Battle))
            .ok_or("no battle spell")?
            .0;
        w.scenario_learn(P0, battle_spell);
        w.scenario_set_casting_skill(P0, 200);
        w.treasury_mut(P0).ok_or("a treasury")?.mana = HalfInt::from_int(1_000);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        tag(&mut ai, &mut w, &party, Role::Raid, site);
        assert!(crate::spellhelper::spell_power(&PlayerView::new(&w, P0)) > 0.0);
        assert!(matches!(
            assault_site(
                &mut ai,
                &mut Seat::new(&mut w, P0),
                &party,
                site,
                &mut Vec::new()
            ),
            Went::No
        ));
        assert!(!ai.take_refusals().is_empty(), "it was tried");
        assert!(matches!(
            assault_site(
                &mut ai,
                &mut Seat::new(&mut w, P0),
                &party,
                site,
                &mut Vec::new()
            ),
            Went::No
        ));
        assert!(ai.take_refusals().is_empty(), "and not again");
        Ok(())
    }

    fn independent_city(pos: Position) -> Game {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.add_race_players();
        let owner = independent();
        w.command(Command::FoundCity {
            owner,
            pos,
            name: "Greyhold".into(),
            race: w.content().rules.races.id_numbered(8 /* high_men */),
            population: 8,
        });
        w.make_contact(P0, owner);
        w.explore(P0, pos, HalfInt::from_raw(3));
        w
    }

    #[test]
    fn a_city_of_a_player_not_at_war_is_not_attacked_by_a_raid_or_in_passing() {
        let town = Position {
            plane: Plane::Arcanus,
            x: 33,
            y: 6,
        };
        let mut w = independent_city(town);
        let raiders = spawn(&mut w, P0, at(32, 6), 113 /* high_men_paladins */, 3);
        spawn(&mut w, P0, at(32, 7), 113 /* high_men_paladins */, 3);
        let mut ai = Ai::new(P0);
        tag(&mut ai, &mut w, &raiders, Role::Raid, town);
        let events = strike(&mut w, &mut ai);
        assert_eq!(w.treaty(P0, independent()), Treaty::None, "{events:?}");
        let view = PlayerView::new(&w, P0);
        assert!(view.my_cities().into_iter().all(|(_, p)| p != town));
    }

    #[test]
    fn the_campaign_declares_war_before_it_attacks_an_independent_city() {
        let town = at(33, 6);
        let mut w = independent_city(town);
        let army = spawn(&mut w, P0, at(32, 6), 113 /* high_men_paladins */, 3);
        let mut ai = Ai::new(P0);
        tag(&mut ai, &mut w, &army, Role::March, town);
        let events = strike(&mut w, &mut ai);
        let position = |wanted: fn(&Event) -> bool| events.iter().position(wanted);
        let declared = position(|e| {
            matches!(
                e,
                Event::Diplomacy(DiplomacyEvent::WarDeclared { attacker, .. }) if *attacker == P0
            )
        });
        let taken = position(|e| matches!(e, Event::CityCaptured { to, .. } if *to == P0));
        assert!(
            declared.is_some() && taken.is_some() && declared < taken,
            "{events:?}"
        );
    }

    #[test]
    fn a_banished_wizards_campaign_declares_no_war() -> TestResult {
        let town = at(33, 6);
        let mut w = independent_city(town);
        let army = spawn(&mut w, P0, at(32, 6), 113 /* high_men_paladins */, 3);
        w.wizard_mut(P0).ok_or("player 0 is a wizard")?.put(Some(
            f4x_core::wizard::fortress::Banishment { by: Some(P1) },
        ));
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        tag(&mut ai, &mut w, &army, Role::March, town);
        let events = strike(&mut w, &mut ai);
        assert!(events.is_empty(), "{events:?}");
        let refused = ai.take_refusals();
        assert!(refused.is_empty(), "{refused:?}");
        Ok(())
    }

    #[test]
    fn a_treaty_or_a_peace_period_stops_the_campaigns_attack() {
        for treaty in [Some(Treaty::Pact), Some(Treaty::Alliance), None] {
            let mut w = game(COAST_CITY, 8 /* high_men */);
            let town = at(ENEMY_CITY.0, ENEMY_CITY.1);
            let beside = at(ENEMY_CITY.0 - 1, ENEMY_CITY.1);
            let army = spawn(&mut w, P0, beside, 113 /* high_men_paladins */, 3);
            w.make_contact(P0, P1);
            match treaty {
                Some(t) => w.start_treaty(P0, P1, t),
                None => {
                    w.declare_war(P0, P1);
                    w.declare_peace(P0, P1);
                    assert!(PlayerView::new(&w, P0).peace_period_with(P1));
                }
            }
            let before = w.treaty(P0, P1);
            let mut ai = Ai::new(P0);
            tag(&mut ai, &mut w, &army, Role::March, town);
            let events = strike(&mut w, &mut ai);
            assert!(events.is_empty(), "{treaty:?}: {events:?}");
            assert_eq!(w.treaty(P0, P1), before, "{treaty:?}");
            assert!(!may_target(&PlayerView::new(&w, P0), P1), "{treaty:?}");
        }
    }

    fn intruder(turn: u32) -> (Game, Ai, Vec<hecs::Entity>) {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 9);
        let guard = spawn(&mut w, P0, at(7, 6), 113 /* high_men_paladins */, 3);
        let theirs = spawn(&mut w, P1, at(8, 6), 104 /* high_men_spearmen */, 1);
        w.make_contact(P0, P1);
        w.set_round(turn);
        let mut ai = Ai::new(P0);
        tag(&mut ai, &mut w, &guard, Role::Perimeter, at(8, 6));
        (w, ai, theirs)
    }

    #[test]
    fn an_intruder_not_at_war_is_struck_only_when_the_ai_is_open_to_war_on_its_owner() {
        let late = 100;
        let (mut w, mut ai, theirs) = intruder(late);
        let scene = Scene::new(&PlayerView::new(&w, P0));
        assert!(
            crate::diplo_b_stance::open_to_war(
                &ai,
                &PlayerView::new(&w, ai.player),
                &scene,
                P1,
                true
            ),
            "a weak neighbour is prey"
        );
        let events = strike(&mut w, &mut ai);
        assert_eq!(w.treaty(P0, P1), Treaty::War, "{events:?}");
        assert!(!whole(&w, &theirs), "{events:?}");

        let early = w.levers().diplomacy_b.from_turn - 1;
        let (mut w, mut ai, theirs) = intruder(early);
        strike(&mut w, &mut ai);
        assert!(whole(&w, &theirs) && w.treaty(P0, P1) == Treaty::None);

        let (mut w, mut ai, theirs) = intruder(late);
        w.declare_war(P0, P1);
        w.declare_peace(P0, P1);
        strike(&mut w, &mut ai);
        assert!(whole(&w, &theirs) && w.treaty(P0, P1) != Treaty::War);
    }

    #[test]
    fn a_unit_that_wins_a_fight_off_its_boarding_tile_leaves_the_ships_passenger_list() {
        let (mut w, ours, theirs) = field(true);
        w.set_human(None);
        let mut ai = Ai::new(P0);
        tag(&mut ai, &mut w, &ours, Role::Reinforce, at(6, 3));
        let serials: Vec<Serial> = {
            let view = PlayerView::new(&w, P0);
            ours.iter().map(|&u| view.serial_of(u)).collect()
        };
        for &serial in &serials {
            ai.write(&mut Seat::new(&mut w, P0))
                .board_at(serial, serials[0], at(6, 3));
        }
        strike(&mut w, &mut ai);
        assert!(!whole(&w, &theirs), "the fight was won");
        let moved: Vec<_> = ours
            .iter()
            .zip(&serials)
            .filter(|(&u, _)| w.units().unit_position(u).is_some_and(|p| p != at(6, 3)))
            .map(|(_, &s)| s)
            .collect();
        assert!(!moved.is_empty(), "the winners stand on the enemy's square");
        for serial in moved {
            assert_eq!(
                ai.tasks(&w).roles.boarding_of(serial),
                None,
                "{serial:?} off the passenger list"
            );
        }
    }

    #[test]
    fn a_unit_that_walks_into_an_empty_city_leaves_the_ships_passenger_list() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let beside = at(ENEMY_CITY.0 - 1, ENEMY_CITY.1);
        let soldier = spawn(&mut w, P0, beside, 105 /* high_men_swordsmen */, 1);
        w.command(Command::FoundCity {
            owner: P1,
            pos: at(ENEMY_CITY.0, ENEMY_CITY.1 + 4),
            name: "Eastholm".into(),
            race: w.content().rules.races.id_numbered(8 /* high_men */),
            population: 6,
        });
        w.make_contact(P0, P1);
        w.declare_war(P0, P1);
        let mut ai = Ai::new(P0);
        tag(&mut ai, &mut w, &soldier, Role::Reinforce, beside);
        let serial = PlayerView::new(&w, P0).serial_of(soldier[0]);
        ai.write(&mut Seat::new(&mut w, P0))
            .board_at(serial, serial, beside);
        assert!(ai.tasks(&w).roles.boarding_of(serial).is_some());
        strike(&mut w, &mut ai);
        assert_eq!(
            w.units().unit_position(soldier[0]),
            Some(at(ENEMY_CITY.0, ENEMY_CITY.1)),
            "it walked into the city"
        );
        assert_eq!(
            ai.tasks(&w).roles.boarding_of(serial),
            None,
            "off the passenger list"
        );
    }
}
