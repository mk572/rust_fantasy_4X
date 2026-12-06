//! Class 10 (`docs/f4x-ai-test-design.md`): a few games played by the AIs as a soak plays them are
//! digested at chosen rounds, and the digests are pinned in `tests/pins/ai_drift.txt`: the world cut
//! at the fields of its save, and the plan text of each AI. A change of the core, the content or the
//! AI that moves the play fails here, naming the games and the fields that moved. The pins are no
//! rule: they record what the AI does today. When the move is meant, regenerate them and review the
//! diff of the file:
//!
//! `F4X_REFRESH_PINS=1 cargo test -p f4x-ai --test it c10_`
//!
//! A step of task 906 that only reroutes how the AI reaches the game leaves them equal.

use std::collections::BTreeMap;

use f4x_ai::{computer_ais, play_round, Ai};
use f4x_core::check::digest;
use f4x_def::testdir::pin;
use f4x_master::Game;
use f4x_newgame::setup::{new_game, NewGame};

const PINS: &str = "tests/pins/ai_drift.txt";

/// A game: its name, its seed, how many wizards play, and the rounds at whose end it is digested.
const GAMES: [(&str, u64, u8, &[u32]); 2] = [
    ("2wizards", 5, 2, &[10, 40, 80]),
    ("4wizards", 9, 4, &[10, 40, 80]),
];

/// The hash of a text (FNV-1a), as the digest hashes the fields of the world.
fn hash(text: &str) -> String {
    let h = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{h:016x}")
}

/// The line of a game at a checkpoint: its round, its end and its generator, `field=hash` for each
/// field of the digest of its world, then `plan_N=hash` for the plans of each AI, wizard or race.
fn line(game: &Game, ais: &[Ai]) -> String {
    let over = game.game_over().map_or_else(
        || "none".to_string(),
        |o| format!("{}:{:?}:{}", o.winner.0, o.kind, o.turn),
    );
    let mut parts = vec![
        format!("round={}", game.round()),
        format!("over={over}"),
        format!("seed={}", game.seed()),
        format!("draws={}", game.draws()),
    ];
    parts.extend(digest(game).into_iter().map(|(k, v)| format!("{k}={v}")));
    parts.extend(ais.iter().map(|ai| {
        let text = ai.to_text().expect("the plans write as text");
        format!("plan_{}={}", ai.player.0, hash(&text))
    }));
    parts.join(" ")
}

/// Every checkpoint of every game, as `game seed@round` and its line.
fn today() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (name, seed, wizards, checkpoints) in GAMES {
        let mut spec = NewGame::with_wizards(wizards);
        spec.seed = seed;
        spec.all_ai = true;
        let mut game =
            Game::from(new_game(f4x_def::testdir::shipped(), &spec).expect("a new game"));
        game.set_battle_brain(Some(f4x_ai::battle::brain()));
        // An AI for every wizard and race player, as the soak has them.
        let mut ais = computer_ais(&game);
        let last = *checkpoints.last().expect("a checkpoint");
        for round in 1..=last {
            play_round(&mut game, &mut ais);
            if checkpoints.contains(&round) {
                out.insert(format!("{name} seed{seed}@{round}"), line(&game, &ais));
            }
        }
    }
    out
}

#[test]
fn the_ai_games_end_where_they_ended() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(PINS);
    let header = "# Digests of the AI games of tests/it/c10_drift.rs: `game seed@round: field=hash ...`.\n\
                  # Regenerate on purpose: F4X_REFRESH_PINS=1 cargo test -p f4x-ai --test it c10_\n";
    let refresh = "F4X_REFRESH_PINS=1 cargo test -p f4x-ai --test it c10_";
    pin::check(&file, header, refresh, &today());
}
