//! The three values for each other wizard ([`Regard`], `docs/ai-diplomacy-b.md`), the weariness of
//! each war, and **one peace score** ([`peace_wish`]) that decides both when the wizard offers peace
//! and whether it accepts one.
//!
//! * **Friendship**: the wizard's own feeling and lasting regard for the other, which makes it
//!   overlook faults.
//! * **Fear**: how near, strong and ruthless the other is. It does not push one way: the one that is
//!   outclassed begs, the stronger one finishes the other off.
//! * **Strategic**: a weak, reachable neighbour is prey; the more dangerous of two fronts is worth a peace.
//! * **Weariness** (`Memory`): up for a battle or a city lost, down for one won or taken, up a little every
//!   turn without a clash, never below 0.
//!
//! Every number is in the `diplomacy_b` levers (`AIS_DIPLO_B_<NAME>`). Tests: below.

use crate::known;
use crate::lever::Levered;
use f4x_core::diplomacy::Treaty;
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;

use crate::memory::Memory;
use crate::statecraft::Scene;
use crate::Ai;

/// What a wizard feels about another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Regard {
    /// The feeling and the lasting regard: how likeable the other is.
    pub friendship: i32,
    /// 0 to 100: near, and strong or ruthless against us.
    pub fear: i32,
    /// The power politics of the pair: prey is a minus, the more dangerous front a plus.
    pub strategic: i32,
}

/// The weariness of the war with `other` now: what the battles and cities moved it by, and a little
/// more for every turn since the last clash or the start of the war. Nothing at peace.
pub(crate) fn weariness(
    view: &PlayerView,
    me: PlayerId,
    other: PlayerId,
    memory: &Memory,
    round: u32,
) -> i32 {
    let k = view.levers().diplomacy_b;
    let Some(age) = view.war_age(me, other) else {
        return 0;
    };
    let since = round.saturating_sub(age);
    let d = memory.with(other).filter(|d| d.war_since == since);
    let (events, clash) = d.map_or((0, 0), |d| (d.weary, d.last_clash));
    let quiet = round.saturating_sub(clash.max(since));
    events + (quiet as i32).saturating_mul(k.drift_per_ten) / 10
}

/// How `me` regards `other`.
pub(crate) fn regard(
    view: &PlayerView,
    me: PlayerId,
    other: PlayerId,
    scene: &Scene,
    memory: &Memory,
    round: u32,
) -> Regard {
    let k = view.levers().diplomacy_b;
    let opinion = memory.opinion(view, me, other);
    let friendship = opinion.hidden + opinion.friendship;
    let (mine, theirs) = (scene.power(me), scene.power(other));
    let (m, t) = (mine.score().max(1), theirs.score());
    let distance = nearest(view, scene, me, other);
    let near = distance.map_or(0, |d| (100 - k.near_per_square * d as i32).clamp(0, 100));
    let might = (t * 100 / m - k.might_floor).clamp(0, 100);
    // Ruthlessness is felt in proportion to how near the ruthless one is.
    let ruth = memory
        .ruthlessness(other, round, k.ruth_half)
        .min(k.ruth_cap);
    let fear = (near * might / 100 + near * ruth / 100).clamp(0, 100);
    let mut strategic = 0;
    // The wizard that is about to win by the Spell of Mastery must be stopped; and with a leader
    // in the game the weaker make peace among themselves and keep the war on the leader.
    if view
        .rival_mastery_casters()
        .iter()
        .any(|&(p, _)| p == other)
    {
        strategic -= k.mastery;
    }
    match crate::statecraft::leader_of(view, me) {
        Some(leader) if leader == other => strategic -= k.leader,
        Some(leader) if known::treaty(view, me, leader) == Treaty::War => strategic += k.leader,
        _ => {}
    }
    if distance.is_some_and(|d| d <= k.prey_distance) && m * 100 >= k.prey_pct * t.max(1) {
        strategic -= k.prey;
    }
    let wars: Vec<PlayerId> = scene
        .others
        .iter()
        .copied()
        .filter(|&p| known::treaty(view, me, p) == Treaty::War)
        .collect();
    if wars.len() >= 2 {
        let danger = wars
            .iter()
            .copied()
            .max_by_key(|&w| (scene.power(w).score(), std::cmp::Reverse(w.0)));
        if danger == Some(other) {
            strategic += k.two_fronts;
        }
    }
    Regard {
        friendship,
        fear,
        strategic,
    }
}

/// The squares between the nearest cities of the two, as the viewer knows them (`scene` is
/// `me`'s, `Scene::of`).
fn nearest(view: &PlayerView, scene: &Scene, _me: PlayerId, other: PlayerId) -> Option<u32> {
    scene
        .mine
        .iter()
        .flat_map(|&a| scene.cities_of(other).into_iter().map(move |b| (a, b)))
        .filter_map(|(a, b)| view.distance(a, b))
        .min()
}

/// How much `me` wants peace with `other`: the weariness of the war plus the gap in strength, the
/// fear, the friendship, the strategic value, the temper, less a young war. At `offer` it asks, at
/// `accept` it says yes.
pub(crate) fn peace_wish(
    view: &PlayerView,
    me: PlayerId,
    other: PlayerId,
    memory: &Memory,
    round: u32,
) -> i32 {
    let k = view.levers().diplomacy_b;
    let scene = Scene::of(view, me);
    let r = regard(view, me, other, &scene, memory, round);
    let (m, t) = (scene.power(me).score().max(1), scene.power(other).score());
    // Losing is a wish for peace, far ahead is not.
    let gap = (t - m) * k.gap / t.max(m);
    // The outclassed begs; the stronger finishes the other off.
    let fear = if t >= m {
        r.fear * k.fear_pct / 100
    } else {
        -r.fear * k.fear_pct / (100 * k.strong_fear_divisor)
    };
    let mood = crate::objective::temper(known::personality(view, me), view.difficulty()).modifier();
    let young = match view.war_age(me, other) {
        Some(age) if age < k.young_age => k.young,
        _ => 0,
    };
    weariness(view, me, other, memory, round)
        + gap
        + fear
        + r.friendship * k.friend_pct / 100
        + r.strategic
        + mood / k.mood_div
        - young
}

/// Whether `ai` asks `other` for peace now: at war, the wish is at the offer's mark and it has not
/// asked lately.
pub(crate) fn offer_due(ai: &Ai, view: &PlayerView, other: PlayerId, round: u32) -> bool {
    let k = view.levers().diplomacy_b;
    let memory = ai.memory.get();
    known::treaty(view, ai.player, other) == Treaty::War
        && memory
            .with(other)
            .is_none_or(|d| d.offered == 0 || round >= d.offered + k.cool)
        && peace_wish(view, ai.player, other, &memory, round) >= k.offer
}

#[cfg(test)]
#[allow(clippy::disallowed_types)] // a test builds the world, then plays through a seat (task 906)
mod tests {
    use super::*;
    use crate::diplo_b_talk::shortfall;
    use crate::testworld::levers;
    use crate::testworld::{at, game, spawn, COAST_CITY, P0, P1};
    use f4x_core::diplomacy::{Deal, DiplomacyCommand, ProposalKind};
    use f4x_core::rules::Realm;
    use f4x_core::world::{Command, Event};
    use f4x_def::half_int::HalfInt;
    use f4x_master::Game;
    use f4x_master::Seat;

    /// Where the east wizard has a city on the west island.
    const RIVAL: (u32, u32) = (3, 8);

    fn found(w: &mut Game, owner: PlayerId, x: u32, y: u32) {
        let race = w.content().rules.races.id_numbered(8);
        w.command(Command::FoundCity {
            owner,
            pos: at(x, y),
            name: format!("City{x}x{y}"),
            race,
            population: 5,
        });
    }

    /// P0 and P1 are at war since turn 100, with armies of these sizes, each with two cities (P1's
    /// nearer one on P0's island) and it is turn `turn`.
    fn war(army0: usize, army1: usize, turn: u32) -> Game {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        found(&mut w, P0, 10, 10);
        found(&mut w, P1, RIVAL.0, RIVAL.1);
        for p in [P0, P1] {
            w.init_wizard(p, &[(Realm::Life, 3)], &[], None)
                .expect("a wizard");
        }
        spawn(
            &mut w,
            P0,
            at(COAST_CITY.0, COAST_CITY.1),
            95, /* high_elf_spearmen */
            army0,
        );
        spawn(&mut w, P1, at(RIVAL.0, RIVAL.1), 95, army1);
        w.make_contact(P0, P1);
        w.explore(P0, at(RIVAL.0, RIVAL.1), HalfInt::from_raw(3));
        w.explore(P1, at(COAST_CITY.0, COAST_CITY.1), HalfInt::from_raw(3));
        w.set_round(100);
        let events = w.command(Command::Diplomacy(DiplomacyCommand::DeclareWar {
            player: P0,
            on: P1,
        }));
        assert!(!events.iter().any(|e| matches!(e, Event::Rejected(_))));
        w.set_round(turn);
        w
    }

    fn battle_lost() -> Event {
        Event::BattleEnded {
            winner: P1,
            loser: P0,
        }
    }

    fn battle_won() -> Event {
        Event::BattleEnded {
            winner: P0,
            loser: P1,
        }
    }

    fn city_lost() -> Event {
        Event::CityCaptured {
            city: hecs::Entity::DANGLING,
            from: P0,
            to: P1,
        }
    }

    fn city_taken() -> Event {
        Event::CityCaptured {
            city: hecs::Entity::DANGLING,
            from: P1,
            to: P0,
        }
    }

    fn told(w: &Game, events: &[Event]) -> Memory {
        let mut m = Memory::default();
        m.notice(P0, &PlayerView::new(w, P0), w.round(), events);
        m
    }

    #[test]
    fn weariness_rises_with_losses_falls_with_wins_and_is_never_below_zero() {
        let w = war(8, 8, 110);
        let m = told(&w, &[battle_lost(), battle_lost(), city_lost()]);
        let lost = weariness(&PlayerView::new(&w, P0), P0, P1, &m, w.round());
        assert!(lost > 0, "losses wear it down");
        let m = told(
            &w,
            &[battle_lost(), battle_won(), battle_won(), city_taken()],
        );
        assert_eq!(
            weariness(&PlayerView::new(&w, P0), P0, P1, &m, w.round()),
            0,
            "wins bring it down to 0 and no lower"
        );
        let m = told(&w, &[city_lost(), city_taken(), battle_lost()]);
        let after_wins = weariness(&PlayerView::new(&w, P0), P0, P1, &m, w.round());
        assert!(after_wins < lost, "a city and a battle won ease it");
    }

    #[test]
    fn a_quiet_war_wears_down_and_a_clash_starts_the_count_again() {
        let mut w = war(8, 8, 110);
        let empty = Memory::default();
        let w10 = weariness(&PlayerView::new(&w, P0), P0, P1, &empty, w.round());
        w.set_round(160);
        let w60 = weariness(&PlayerView::new(&w, P0), P0, P1, &empty, w.round());
        assert!(w60 > w10, "{w10} then {w60}");
        // A battle at turn 160 puts the quiet back to zero; only what it moved remains.
        let m = told(&w, &[battle_lost()]);
        assert!(
            weariness(&PlayerView::new(&w, P0), P0, P1, &m, w.round()) < w60,
            "a clash starts the count again"
        );
        // A memory of an earlier war does not count in a new one.
        let peace = told(&w, &[city_lost()]);
        w.declare_peace(P0, P1);
        assert_eq!(
            weariness(&PlayerView::new(&w, P0), P0, P1, &peace, w.round()),
            0,
            "no war, no weariness"
        );
        w.set_round(170);
        w.command(Command::Diplomacy(DiplomacyCommand::DeclareWar {
            player: P0,
            on: P1,
        }));
        w.set_round(175);
        assert!(
            weariness(&PlayerView::new(&w, P0), P0, P1, &peace, w.round()) < w10,
            "the new war starts at nothing, not at the old city lost"
        );
    }

    #[test]
    fn the_wizard_that_is_losing_wants_peace_more_than_the_one_that_is_winning() {
        let w = war(1, 30, 140);
        let m0 = told(&w, &[battle_lost(), city_lost()]);
        let m1 = Memory::default();
        let loser = peace_wish(&PlayerView::new(&w, P0), P0, P1, &m0, w.round());
        let winner = peace_wish(&PlayerView::new(&w, P1), P1, P0, &m1, w.round());
        assert!(loser > winner, "loser {loser}, winner {winner}");
        assert!(winner < 0, "the winner does not want it: {winner}");
    }

    #[test]
    fn fear_is_for_the_one_outclassed_and_makes_the_stronger_side_hold_out() {
        let w = war(1, 30, 140);
        let scene0 = Scene::new(&PlayerView::new(&w, P0));
        let scene1 = Scene::new(&PlayerView::new(&w, P1));
        let weak = regard(
            &PlayerView::new(&w, P0),
            P0,
            P1,
            &scene0,
            &Memory::default(),
            w.round(),
        );
        let strong = regard(
            &PlayerView::new(&w, P1),
            P1,
            P0,
            &scene1,
            &Memory::default(),
            w.round(),
        );
        assert!(weak.fear > 0, "near and strong: {weak:?}");
        assert_eq!(strong.fear, 0, "a weak neighbour is no fear: {strong:?}");
        // The same wizard with nothing to fear wants the peace less.
        let even = war(30, 30, 140);
        let calm = peace_wish(
            &PlayerView::new(&even, P0),
            P0,
            P1,
            &Memory::default(),
            w.round(),
        );
        let afraid = peace_wish(
            &PlayerView::new(&w, P0),
            P0,
            P1,
            &Memory::default(),
            w.round(),
        );
        assert!(afraid > calm, "afraid {afraid}, calm {calm}");
    }

    #[test]
    fn a_stalled_war_between_equals_drifts_to_an_offer_and_the_cool_down_holds() {
        let k = levers().diplomacy_b;
        let mut w = war(10, 10, 110);
        let ai = Ai::new(P0);
        let mut turn = 110;
        // Until the wish reaches the mark nothing is offered.
        while peace_wish(
            &PlayerView::new(&w, P0),
            P0,
            P1,
            &ai.memory.get(),
            w.round(),
        ) < k.offer
        {
            assert!(!offer_due(
                &ai,
                &PlayerView::new(&w, ai.player),
                P1,
                w.round()
            ));
            turn += 5;
            w.set_round(turn);
            assert!(turn < 2000, "a quiet war reaches the mark in the end");
        }
        assert!(offer_due(
            &ai,
            &PlayerView::new(&w, ai.player),
            P1,
            w.round()
        ));
        let mut events = Vec::new();
        crate::diplo_b_talk::approach(&ai, &mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(ai.memory.get().with(P1).map(|d| d.offered), Some(turn));
        // It does not ask again at once, and asks again when the cool-down is over.
        w.set_round(turn + 1);
        assert!(
            !offer_due(&ai, &PlayerView::new(&w, ai.player), P1, w.round()),
            "cool-down"
        );
        w.set_round(turn + k.cool);
        assert!(
            offer_due(&ai, &PlayerView::new(&w, ai.player), P1, w.round())
                || w.treaty(P0, P1) != Treaty::War
        );
    }

    #[test]
    fn a_war_that_is_going_well_is_not_offered_peace_and_a_losing_one_is_accepted() {
        let w = war(1, 30, 160);
        let m = told(
            &w,
            &[battle_lost(), city_lost(), city_lost(), battle_lost()],
        );
        // Whether `judge`, which remembers `memory`, takes a peace the other offers.
        let accepts = |w: &Game, judge: PlayerId, asker: PlayerId, memory: &Memory| {
            let ai = Ai::new(judge);
            *ai.memory.put() = memory.clone();
            shortfall(
                &PlayerView::new(w, ai.player),
                asker,
                judge,
                Deal::Peace,
                &ai.minds(),
                w.round(),
            ) <= 0
        };
        assert!(accepts(&w, P0, P1, &m), "the loser says yes");
        let winner = Memory::default();
        assert!(!accepts(&w, P1, P0, &winner), "the winner says no");
        // And at peace everyone accepts what is not a war's peace.
        let mut at_peace = war(1, 30, 160);
        at_peace.declare_peace(P0, P1);
        assert!(accepts(&at_peace, P1, P0, &winner));
    }

    fn razed() -> Event {
        Event::CityRazed {
            player: P1,
            gold: 0,
            fame_lost: 0,
        }
    }

    #[test]
    fn what_a_wizard_met_does_is_noted_as_ruthlessness_and_fades() {
        use f4x_core::diplomacy::DiplomacyEvent;
        let k = levers().diplomacy_b;
        let w = war(8, 8, 110);
        let mut m = Memory::default();
        m.notice(
            P0,
            &PlayerView::new(&w, P0),
            w.round(),
            &[
                razed(),
                Event::Diplomacy(DiplomacyEvent::WarDeclared {
                    attacker: P1,
                    defender: f4x_core::player::MONSTERS,
                }),
                Event::Diplomacy(DiplomacyEvent::TreatyBroken {
                    breaker: P1,
                    victim: f4x_core::player::MONSTERS,
                    treaty: Treaty::Pact,
                }),
            ],
        );
        let now = m.ruthlessness(P1, 110, k.ruth_half);
        assert!(now > 0);
        let later = m.ruthlessness(P1, 110 + k.ruth_half, k.ruth_half);
        assert!(0 < later && later < now, "it fades");
        assert!(m.ruthlessness(P1, 110 + 40 * k.ruth_half, k.ruth_half) <= 1);
        // The acts of a wizard that has not been met are not its business.
        let stranger = game(COAST_CITY, 8 /* high_men */);
        let mut m = Memory::default();
        m.notice(
            P0,
            &PlayerView::new(&stranger, P0),
            stranger.round(),
            &[razed()],
        );
        assert_eq!(m.ruthlessness(P1, stranger.round(), k.ruth_half), 0);
    }

    #[test]
    fn a_ruthless_neighbour_is_feared_more() {
        let w = war(10, 10, 140);
        let scene = Scene::new(&PlayerView::new(&w, P0));
        let calm = regard(
            &PlayerView::new(&w, P0),
            P0,
            P1,
            &scene,
            &Memory::default(),
            w.round(),
        );
        let mut m = Memory::default();
        m.notice(P0, &PlayerView::new(&w, P0), w.round(), &[razed(), razed()]);
        let ruthless = regard(&PlayerView::new(&w, P0), P0, P1, &scene, &m, w.round());
        assert!(ruthless.fear > calm.fear, "{ruthless:?} against {calm:?}");
    }

    /// `asker` proposes peace to the player of `judge`, which answers by its own AI; whether the
    /// war is over.
    fn asked_for_peace(w: &mut Game, asker: PlayerId, judge: &Ai) -> bool {
        w.command(Command::Diplomacy(DiplomacyCommand::Propose {
            from: asker,
            to: judge.player,
            kind: ProposalKind::Peace,
        }));
        judge.answer_in(w);
        w.treaty(asker, judge.player) != Treaty::War
    }

    #[test]
    fn a_peace_is_answered_by_the_judges_system_and_memory() {
        // P0 is far behind, P1 far ahead.
        // A judge on system B that is winning answers by the score and says no.
        let mut b = war(1, 30, 160);
        assert!(!asked_for_peace(&mut b, P0, &Ai::new(P1)), "B says no");
        // And P1 asking P0, which has lost a lot and is on B, is taken.
        let mut c = war(1, 30, 160);
        let mut p0 = Ai::new(P0);
        p0.notice(
            &PlayerView::new(&c, P0),
            c.round(),
            &[battle_lost(), city_lost(), city_lost(), battle_lost()],
        );
        assert!(asked_for_peace(&mut c, P1, &p0), "the loser on B says yes");
    }

    #[test]
    fn a_wizard_at_the_mark_offers_peace_at_the_end_of_its_turn() {
        let k = levers().diplomacy_b;
        let mut w = war(1, 30, 200);
        let mut ai = Ai::new(P0);
        ai.notice(
            &PlayerView::new(&w, P0),
            w.round(),
            &[battle_lost(), city_lost(), city_lost(), battle_lost()],
        );
        assert!(
            peace_wish(
                &PlayerView::new(&w, P0),
                P0,
                P1,
                &ai.memory.get(),
                w.round()
            ) >= k.offer
        );
        let mut events = Vec::new();
        crate::diplo_b_talk::approach(&ai, &mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(
            ai.memory.get().with(P1).map(|d| d.offered),
            Some(200),
            "it asked"
        );
    }

    #[test]
    fn the_detail_note_names_the_system_the_enemy_and_what_was_seen() {
        let w = war(8, 8, 110);
        let mut ai = Ai::new(P0);
        let first = ai.diplomacy_note(&PlayerView::new(&w, P0), w.round());
        assert!(
            first.starts_with("diplomacy B, enemy -, weary [], seen [], regard ["),
            "{first}"
        );
        assert!(
            first.contains("p1 friendship")
                && first.contains("fear")
                && first.contains("strategic"),
            "the regard names the three values: {first}"
        );
        ai.notice(&PlayerView::new(&w, P0), w.round(), &[razed()]);
        ai.memory.put().enemy = Some((P1, 100));
        let note = ai.diplomacy_note(&PlayerView::new(&w, P0), w.round());
        assert!(
            note.starts_with("diplomacy B, enemy p1 since 100"),
            "{note}"
        );
        assert!(note.contains("p1 razed 1"), "{note}");
    }
}
