//! A recorded game plays again to the same game.

use f4x_battle::battle::BattleCommand;
use f4x_core::player::PlayerId;
use f4x_core::world::save::GAME_VERSION;
use f4x_core::world::{Command, Event};
use f4x_master::{BattleBrain, Entry, Replay, ReplayError};

use crate::support::{all_farm, busy_round, content, field, games, text};

#[test]
fn a_recorded_game_plays_again_to_the_same_game() {
    for (name, mut game) in games() {
        game.start_recording();
        for _ in 0..10 {
            busy_round(&mut game, 6);
        }
        let replay = game.replay_so_far().expect("a recording");
        let replay = Replay::from_text(&replay.to_text().expect("writes")).expect("reads");
        let (played, _) = replay.play(content(), usize::MAX).expect("plays");
        assert_eq!(text(played.world()), text(game.world()), "{name}");
    }
}

#[test]
fn balancing_the_farmers_is_replayed_and_can_be_taken_back() {
    for (name, mut game) in games() {
        all_farm(&mut game);
        let player = game.player_ids()[0];
        game.start_recording();
        game.set_undo(true);
        let before = text(game.world());
        game.command(Command::BalanceFarmers { player });
        let balanced = text(game.world());
        assert_ne!(balanced, before, "{name}: nothing was balanced");
        let replay = game.replay_so_far().expect("a record");
        let (again, _) = replay.play(content(), usize::MAX).expect("plays");
        assert_eq!(text(again.world()), balanced, "{name}");
        game.undo().expect("takes it back");
        assert_eq!(text(game.world()), before, "{name}");
    }
}

#[test]
fn a_replay_stopped_part_way_is_the_game_as_it_was_then() {
    for (name, mut game) in games() {
        game.start_recording();
        let mut states = vec![(0, text(game.world()))];
        for _ in 0..6 {
            busy_round(&mut game, 4);
            let done = game.replay_so_far().expect("a recording").entries.len();
            states.push((done, text(game.world())));
        }
        let replay = game.stop_recording().expect("a recording");
        for (count, state) in states {
            let (part, _) = replay.play(content(), count).expect("plays");
            assert_eq!(text(part.world()), state, "{name}, after {count} commands");
        }
        assert!(!game.is_recording());
    }
}

#[test]
fn a_replay_that_is_no_replay_or_names_nothing_is_refused() {
    assert!(matches!(
        Replay::from_text("nonsense"),
        Err(ReplayError::Load(_))
    ));
    let (_, mut game) = games().remove(0);
    game.start_recording();
    busy_round(&mut game, 3);
    let mut replay = game.stop_recording().expect("recorded");
    let unknown = "MoveStack(units: [999999], to: (x: 0, y: 0, plane: Arcanus))";
    let sender = game.player_ids()[0];
    replay
        .entries
        .insert(0, Entry::Command(sender, unknown.into()));
    assert!(matches!(
        replay.play(content(), usize::MAX),
        Err(ReplayError::Unresolved(0))
    ));
    let (_, untouched) = games().remove(0);
    assert!(matches!(
        untouched.replay_so_far(),
        Err(ReplayError::NotRecording)
    ));
}

#[test]
fn the_units_a_recorded_command_names_are_told_apart() {
    let (_, mut game) = games().remove(0);
    game.start_recording();
    busy_round(&mut game, 6);
    let replay = game.stop_recording().expect("a recording");
    let moves: std::collections::BTreeSet<&str> = replay
        .entries
        .iter()
        .filter_map(|e| match e {
            Entry::Command(_, c) if c.starts_with("MoveStack") => Some(c.as_str()),
            _ => None,
        })
        .collect();
    assert!(moves.len() >= 3, "{moves:?}");
    let units: std::collections::BTreeSet<&str> = moves
        .iter()
        .filter_map(|c| c.split("units:[").nth(1)?.split(']').next())
        .collect();
    assert!(units.len() >= 3, "the moves name too few units: {units:?}");
}

#[test]
fn a_replay_of_a_game_version_this_game_cannot_read_is_refused() {
    let (_, mut game) = games().remove(0);
    game.start_recording();
    busy_round(&mut game, 2);
    let text = game
        .stop_recording()
        .expect("recorded")
        .to_text()
        .expect("writes");
    assert!(Replay::from_text(&text).is_ok());
    let from = format!("game_version: \"{GAME_VERSION}\"");
    assert!(text.contains(&from), "the replay does not say its version");
    for version in ["9999.0.0", "0.0.0", "banana"] {
        let edited = text.replacen(&from, &format!("game_version: \"{version}\""), 1);
        assert!(
            matches!(Replay::from_text(&edited), Err(ReplayError::Load(_))),
            "{version}"
        );
    }
}

struct Fickle {
    waits: Vec<(PlayerId, u32)>,
}

impl BattleBrain for Fickle {
    fn command(&mut self, battle: &f4x_battle::battle::Battle) -> Option<BattleCommand> {
        let player = battle.player_of(battle.active);
        let (_, waits) = self.waits.iter_mut().find(|(p, _)| *p == player)?;
        Some(match waits.checked_sub(1) {
            Some(left) => {
                *waits = left;
                BattleCommand::EndTurn
            }
            None => BattleCommand::Flee,
        })
    }
}

/// The test games have no scripted battle AI; without the brain the attacker would flee first.
#[test]
fn an_auto_resolved_battle_is_replayed_command_by_command_and_with_no_brain() {
    for answered in [false, true] {
        let mut f = field();
        f.game.world_mut().set_human(answered.then_some(f.b));
        let brain = Fickle {
            waits: vec![(f.a, 10), (f.b, 1)],
        };
        f.game.set_battle_brain(Some(Box::new(brain)));
        f.game.start_recording();
        let attack = Command::AutoResolve {
            attackers: f.attackers.clone(),
            defenders: f.defenders.clone(),
            mana_budget: None,
        };
        let mut events = f.game.apply(f.a, attack);
        if answered {
            let defend = Command::Defend {
                attackers: f.attackers.clone(),
                fighters: f.defenders.clone(),
                auto: true,
                mana: None,
            };
            events = f.game.apply(f.b, defend);
        }
        let lost = |e: &Event| matches!(e, Event::BattleEnded { loser, .. } if *loser == f.b);
        assert!(events.iter().any(lost), "{events:?}");

        let replay = f.game.replay_so_far().expect("a recording");
        let mut replay = Replay::from_text(&replay.to_text().expect("writes")).expect("reads");
        let is_battle = |e: &Entry| matches!(e, Entry::Command(_, t) if t.contains("Battle("));
        let given = replay.entries.iter().filter(|e| is_battle(e)).count();
        assert!(
            given > 1,
            "each battle command is an entry: {:?}",
            replay.entries
        );
        assert!(
            matches!(replay.entries.last(), Some(Entry::Command(_, t)) if t.contains("Flee")),
            "{:?}",
            replay.entries.last()
        );
        let (played, _) = replay.play(content(), usize::MAX).expect("plays");
        assert_eq!(text(played.world()), text(f.game.world()));
        let again = played.replay_so_far().expect("a recording");
        assert_eq!(again.entries, replay.entries);

        replay.entries.retain(|e| !is_battle(e));
        let (other, _) = replay.play(content(), usize::MAX).expect("plays");
        assert!(other.in_battle());
        assert!(!f.game.in_battle());
    }
}

/// A replay starts from a loaded game, whose entities are numbered differently, so a released
/// upkeep names its unit by creation number.
#[test]
fn a_released_upkeep_names_its_unit_by_creation_number_and_plays_again() {
    use f4x_core::spell::cast::UpkeepKind;
    use f4x_def::rules::effects::Effect;
    use f4x_def::rules::SpellId;
    for (name, mut game) in games() {
        let p = game.player_ids()[0];
        let bears = game
            .world()
            .content()
            .rules
            .spells
            .get(SpellId::new(5 /* war_bears */))
            .effects
            .iter()
            .find_map(|r| match r.effect {
                Effect::Summon { unit, .. } => Some(unit),
                _ => None,
            })
            .expect("war bears summon a unit");
        let home = game.world().economy().cities_of(p)[0].1;
        let create = |game: &mut f4x_master::Game| {
            game.command(Command::CreateUnit {
                owner: p,
                pos: home,
                unit: bears,
            })
            .iter()
            .find_map(|e| match e {
                Event::UnitCreated { unit, .. } => Some(*unit),
                _ => None,
            })
            .expect("a creature")
        };
        // Dismiss one first, so that entity ids differ from a loaded game's.
        let first = create(&mut game);
        game.command(Command::DismissUnit { unit: first });
        let creature = create(&mut game);
        let serial = game.world().units().serial_of(creature).0;
        game.start_recording();
        let events = game.command(Command::ReleaseUpkeep {
            player: p,
            items: vec![UpkeepKind::Unit(creature)],
        });
        assert!(
            game.units().unit_def(creature).is_none(),
            "{name}: the creature stayed: {events:?}"
        );
        let replay = game.stop_recording().expect("a recording");
        let written: Vec<&str> = replay
            .entries
            .iter()
            .filter_map(|e| match e {
                Entry::Command(_, c) if c.starts_with("ReleaseUpkeep") => Some(c.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            written,
            [format!(
                "ReleaseUpkeep(player:({}),items:[Unit({serial})])",
                p.0
            )],
            "{name}"
        );
        let replay = Replay::from_text(&replay.to_text().expect("writes")).expect("reads");
        let (played, _) = replay.play(content(), usize::MAX).expect("plays");
        assert_eq!(text(played.world()), text(game.world()), "{name}");
    }
}

/// Tries a spell that is refused each time it is asked.
struct Stubborn {
    tries: std::rc::Rc<std::cell::RefCell<Vec<PlayerId>>>,
    waits: u32,
}

impl BattleBrain for Stubborn {
    fn command(&mut self, battle: &f4x_battle::battle::Battle) -> Option<BattleCommand> {
        self.tries
            .borrow_mut()
            .push(battle.player_of(battle.active));
        let spell = battle
            .content
            .rules
            .spells
            .iter()
            .map(|(id, _)| id)
            .next()?;
        Some(BattleCommand::Cast {
            spell,
            aim: f4x_battle::battlemagic::caster::SpellAim::Unit(usize::MAX),
            mana: 0,
        })
    }

    fn plain_command(&mut self, _: &f4x_battle::battle::Battle) -> Option<BattleCommand> {
        let left = self.waits.checked_sub(1);
        self.waits = left.unwrap_or(0);
        Some(match left {
            Some(_) => BattleCommand::EndTurn,
            None => BattleCommand::Flee,
        })
    }
}

#[test]
fn a_side_whose_spell_is_refused_fights_on_and_does_not_try_another() {
    let mut f = field();
    f.game.world_mut().set_human(None);
    let tries = std::rc::Rc::default();
    let waits = 9;
    let brain = Stubborn {
        tries: std::rc::Rc::clone(&tries),
        waits,
    };
    f.game.set_battle_brain(Some(Box::new(brain)));
    f.game.start_recording();
    let attack = Command::AutoResolve {
        attackers: f.attackers.clone(),
        defenders: f.defenders.clone(),
        mana_budget: None,
    };
    let events = f.game.apply(f.a, attack);
    assert!(!f.game.in_battle(), "it was fought out");
    let refused = events.iter().filter(|e| matches!(e, Event::Rejected(_)));
    assert_eq!(refused.count(), 2, "one spell of each side");
    let mut tried = tries.borrow().clone();
    tried.sort_unstable();
    let mut both = vec![f.a, f.b];
    both.sort_unstable();
    assert_eq!(
        tried, both,
        "each side tried once, then went on for its turns"
    );
}
