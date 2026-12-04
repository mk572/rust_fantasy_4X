//! Class 4 over played rounds: a game rebuilt from text loses nothing. What a world alone writes and
//! reads is in core (`c4_persist.rs`). A game saved in a battle goes on from there (task 867).

use f4x_battle::battle::{BattleCommand, SpellAim};
use f4x_battle::map::{distance, Pos};
use f4x_battle::{BattleUnit, Side};
use f4x_core::player::PlayerId;
use f4x_core::world::save::{ContentCheck, Snapshot};
use f4x_core::world::{Command, Event, World};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::SpellId;
use f4x_def::testdir::deep;
use f4x_master::{Game, SaveFile};

use crate::support::{busy_round, content, field, games, shape, state, text, Field};

fn restored(w: &World) -> World {
    Snapshot::from_text(&text(w))
        .expect("the text reads")
        .restore(content())
        .expect("the game restores")
}

#[test]
fn a_game_written_and_read_is_the_same_game() {
    for (name, mut w) in games() {
        for round in 0..12 {
            let back = restored(&w);
            assert_eq!(text(&back), text(&w), "{name}, round {round}");
            busy_round(&mut w, 6);
        }
    }
}

#[test]
fn a_loaded_game_goes_on_as_the_saved_one_would_have() {
    for (name, mut live) in games() {
        for _ in 0..8 {
            busy_round(&mut live, 6);
        }
        let saved = live.save_file(Vec::new()).to_text().expect("saves");
        let mut loaded = SaveFile::from_text(&saved)
            .expect("reads")
            .restore(content(), ContentCheck::Strict)
            .expect("restores")
            .game;
        for round in 0..15 {
            let a = shape(&busy_round(&mut live, 6));
            let b = shape(&busy_round(&mut loaded, 6));
            assert_eq!(a, b, "{name}, round {round}: the events differ");
            assert_eq!(state(&live), state(&loaded), "{name}, round {round}");
        }
    }
}

/// The spells the attacking wizard casts in [`next_order`]: a field spell and one at a unit.
const PRAYER: u16 = 140 /* prayer */;
const FIRE_BOLT: u16 = 83 /* fire_bolt */;

fn spell(game: &Game, number: u16) -> SpellId {
    game.content()
        .rules
        .spells
        .id_numbered(number)
        .expect("a spell")
}

/// What a spell costs at the least.
fn cost(game: &Game, number: u16) -> u32 {
    game.content().rules.spells.get(spell(game, number)).cost
}

/// The attacker's wizard of [`field`], who knows Prayer and Fire Bolt and has the skill and the
/// mana for both, and the battle begun: the human defends in person.
fn battle_field() -> Field {
    let mut f = field();
    let mut need = 0;
    for number in [PRAYER, FIRE_BOLT] {
        let id = spell(&f.game, number);
        assert!(f.game.world_mut().cheat_learn_spell(f.a, id));
        need += cost(&f.game, number);
    }
    let need = i32::try_from(need).expect("a cost");
    f.game.world_mut().scenario_set_casting_skill(f.a, need);
    let attack = Command::AutoResolve {
        attackers: f.attackers.clone(),
        defenders: f.defenders.clone(),
        mana_budget: None,
    };
    let defend = Command::Defend {
        attackers: f.attackers.clone(),
        fighters: f.defenders.clone(),
        auto: false,
        mana: None,
    };
    for (player, command) in [(f.a, attack), (f.b, defend)] {
        let events = f.game.apply(player, command);
        assert!(!refused(&events), "{events:?}");
    }
    assert!(f.game.in_battle());
    // The reserve pays the skill times the cost of the distance from the fortress.
    let range = f
        .game
        .battle()
        .and_then(|b| b.caster(Side::Attacker))
        .expect("the attacker casts")
        .range;
    let mana = HalfInt::from_int((need * range + 9) / 10);
    f.game.world_mut().scenario_edit_battle(|b| {
        if let Some(c) = b.casters[Side::Attacker.index()].as_mut() {
            c.mana = mana;
        }
    });
    f.game
        .world_mut()
        .treasury_mut(f.a)
        .expect("a treasury")
        .mana = mana;
    f
}

fn refused(events: &[Event]) -> bool {
    events.iter().any(|e| matches!(e, Event::Rejected(_)))
}

/// The next order of the battle, from the battle alone, so two games that are the same give the
/// same one: the attacking wizard casts Prayer in its first turn and Fire Bolt in its second; then
/// the first unit that can strikes a foe beside it, or steps to the free square nearest to one;
/// else the side ends its turn.
fn next_order(game: &Game, a: PlayerId) -> (PlayerId, BattleCommand) {
    let battle = game.battle().expect("a battle");
    let side = battle.active;
    let player = battle.player_of(side);
    let foes: Vec<&BattleUnit> = battle.active_units(side.other()).collect();
    if player == a && battle.caster(side).is_some_and(|c| !c.cast_this_turn) {
        let cast = match battle.turn {
            1 => Some((PRAYER, SpellAim::None)),
            2 => foes.first().map(|foe| (FIRE_BOLT, SpellAim::Unit(foe.id))),
            _ => None,
        };
        if let Some((number, aim)) = cast {
            let order = BattleCommand::Cast {
                spell: spell(game, number),
                aim,
                mana: cost(game, number),
            };
            return (player, order);
        }
    }
    let nearest = |at: Pos| foes.iter().map(|e| distance(at, e.cell)).min();
    for u in battle.active_units(side).filter(|u| u.moves_left > 0) {
        if u.can_attack() {
            if let Some(foe) = foes.iter().find(|e| distance(u.cell, e.cell) == 1) {
                let order = BattleCommand::Attack {
                    unit: u.id,
                    target: foe.id,
                };
                return (player, order);
            }
        }
        let mut steps: Vec<Pos> = battle.reachable(u.id).into_keys().collect();
        steps.sort();
        let best = steps.into_iter().min_by_key(|&at| nearest(at));
        if let Some(to) = best.filter(|&to| nearest(to) < nearest(u.cell)) {
            return (player, BattleCommand::Move { unit: u.id, to });
        }
    }
    (player, BattleCommand::EndTurn)
}

/// Play the battle to its end by [`next_order`], with the orders' kinds and the events.
fn fight(game: &mut Game, a: PlayerId) -> Vec<(BattleCommand, Vec<Event>)> {
    let mut played = Vec::new();
    while game.in_battle() {
        assert!(played.len() < 2_000, "the battle does not end");
        let (player, order) = next_order(game, a);
        let events = game.apply(player, Command::Battle(order.clone()));
        assert!(!refused(&events), "{order:?}: {events:?}");
        played.push((order, events));
    }
    played
}

/// Task 867: a game saved in a battle, after a move, a strike, a cast, a field spell and an end of
/// turn (after every order in the deep run), loads and goes on as the game that was not saved:
/// the same orders give the same events, the same battle and, after it, the same rounds.
#[test]
fn a_game_saved_in_a_battle_goes_on_as_the_saved_one_would_have() {
    let a = battle_field().a;
    let whole = fight(&mut battle_field().game, a);
    let kinds = |order: &BattleCommand| -> &'static str {
        match order {
            BattleCommand::Move { .. } => "move",
            BattleCommand::Attack { .. } => "strike",
            BattleCommand::Cast {
                aim: SpellAim::None,
                ..
            } => "field spell",
            BattleCommand::Cast { .. } => "cast",
            BattleCommand::EndTurn => "end of turn",
            _ => "other",
        }
    };
    // Where to save: after the first order of each kind, or after every order.
    let mut points = Vec::new();
    for (i, (order, _)) in whole.iter().enumerate().take(whole.len() - 1) {
        let first = !points
            .iter()
            .any(|&p: &usize| kinds(&whole[p].0) == kinds(order));
        if deep() || first {
            points.push(i);
        }
    }
    for kind in ["move", "strike", "cast", "field spell", "end of turn"] {
        assert!(
            points.iter().any(|&p| kinds(&whole[p].0) == kind),
            "the battle has no {kind} before its last order"
        );
    }
    for point in points {
        let what = format!("saved after order {point} ({:?})", whole[point].0);
        let mut live = battle_field();
        for (order, _) in &whole[..=point] {
            let (player, _) = next_order(&live.game, a);
            live.game.apply(player, Command::Battle(order.clone()));
        }
        let saved = live.game.save_file(Vec::new()).to_text().expect("saves");
        let mut loaded = SaveFile::from_text(&saved)
            .expect("reads")
            .restore(content(), ContentCheck::Strict)
            .expect("restores")
            .game;
        assert!(loaded.in_battle(), "{what}: the battle is back");
        assert_eq!(state(&loaded), state(&live.game), "{what}: as loaded");
        while live.game.in_battle() {
            let (player, order) = next_order(&live.game, a);
            assert_eq!(next_order(&loaded, a), (player, order.clone()), "{what}");
            let one = live.game.apply(player, Command::Battle(order.clone()));
            let other = loaded.apply(player, Command::Battle(order.clone()));
            assert_eq!(shape(&one), shape(&other), "{what}, then {order:?}");
        }
        assert!(!loaded.in_battle(), "{what}: the battle ended in both");
        assert_eq!(
            state(&loaded),
            state(&live.game),
            "{what}: after the battle"
        );
        for round in 0..2 {
            let one = shape(&busy_round(&mut live.game, 6));
            let other = shape(&busy_round(&mut loaded, 6));
            assert_eq!(one, other, "{what}, round {round}: the events differ");
            assert_eq!(state(&loaded), state(&live.game), "{what}, round {round}");
        }
    }
}
