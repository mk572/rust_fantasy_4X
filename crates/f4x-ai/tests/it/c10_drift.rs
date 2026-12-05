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

use f4x_ai::{Ai, AiSeat, Diplomats, NeutralAi};
use f4x_core::check::digest;
use f4x_core::player::PlayerId;
use f4x_core::world::Event;
use f4x_def::testdir::pin;
use f4x_master::{Controller, Game, Master, Seat, Status, Until};
use f4x_newgame::setup::{new_game, NewGame};

const PINS: &str = "tests/pins/ai_drift.txt";

/// A game: its name, its seed, how many wizards play, and the rounds at whose end it is digested.
const GAMES: [(&str, u64, u8, &[u32]); 2] = [
    ("2wizards", 5, 2, &[10, 40, 80]),
    ("4wizards", 9, 4, &[10, 40, 80]),
];

/// The neutral players, kept across the rounds as the soak keeps them (`NeutralAi` owns the
/// race players' AIs, and a `Seat` takes its controller by value).
struct Neutrals<'a>(&'a mut NeutralAi);

impl Controller for Neutrals<'_> {
    fn play(&mut self, game: &mut Game, player: PlayerId, events: &mut Vec<Event>) -> Status {
        self.0.play(game, player, events)
    }

    fn react(&mut self, game: &mut Game, player: PlayerId, events: &mut Vec<Event>) -> Status {
        Controller::react(self.0, game, player, events)
    }

    fn notice(&mut self, game: &Game, events: &[Event]) {
        Controller::notice(self.0, game, events);
    }
}

/// One round as the soak plays it: a seat for each wizard's AI, one for the players without a
/// wizard, under the master.
fn play_round(game: &mut Game, ais: &mut [Ai], neutrals: &mut NeutralAi) {
    let mut seats: Vec<Seat> = ais
        .iter_mut()
        .map(|ai| Seat::new(ai.player, Box::new(AiSeat(ai))))
        .collect();
    seats.push(Seat::non_wizards(Box::new(Neutrals(neutrals))));
    Master::new(seats).run(game, Until::Rounds(1));
}

/// The hash of a text (FNV-1a), as the digest hashes the fields of the world.
fn hash(text: &str) -> String {
    let h = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{h:016x}")
}

/// The line of a game at a checkpoint: its round, its end and its generator, `field=hash` for each
/// field of the digest of its world, then `plan_N=hash` for the plans of each AI, wizard or race.
fn line(game: &Game, ais: &[Ai], neutrals: &NeutralAi) -> String {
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
    let mut plans: Vec<(PlayerId, String)> = ais
        .iter()
        .map(|ai| (ai.player, ai.to_text().expect("the plans write as text")))
        .collect();
    plans.extend(neutrals.plans());
    plans.sort();
    parts.extend(
        plans
            .iter()
            .map(|(p, text)| format!("plan_{}={}", p.0, hash(text))),
    );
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
        let mut ais: Vec<Ai> = (0..wizards).map(|k| Ai::new(PlayerId(k))).collect();
        let mut neutrals = NeutralAi::default();
        // The wizards' memories of their dealings, shared as the soak shares them.
        let diplomats = Diplomats::new();
        for ai in &mut ais {
            ai.join(&diplomats);
        }
        neutrals.share(&diplomats);
        let last = *checkpoints.last().expect("a checkpoint");
        for round in 1..=last {
            play_round(&mut game, &mut ais, &mut neutrals);
            if checkpoints.contains(&round) {
                out.insert(
                    format!("{name} seed{seed}@{round}"),
                    line(&game, &ais, &neutrals),
                );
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
