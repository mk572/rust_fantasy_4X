//! Class 11: how much work a turn of an AI game is, against the limits in `tests/pins/ai_work.txt`.
//!
//! The other tests see that the game plays the same; this one sees that it does not play the same slower.
//! It counts memory allocations and not time: the count is the same on every machine and every run, and
//! work done for nothing (a list copied to look at one entry, a value worked out for units that have no
//! use for it) nearly always allocates. The count is for each unit on the map and round, so a busier
//! game is not a slower one.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::BTreeMap;

use f4x_ai::{computer_ais, play_round};
use f4x_master::Game;
use f4x_newgame::setup::{new_game, NewGame};

struct Counting;

thread_local! {
    static COUNT: Cell<u64> = const { Cell::new(0) };
}

fn count() {
    // A thread that ends frees after its own values are gone: nothing to count there.
    let _ = COUNT.try_with(|c| c.set(c.get() + 1));
}

// SAFETY: every call goes to the system's allocator unchanged; the count is a plain cell of the thread.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(at, layout, size) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

const LIMITS: &str = "tests/pins/ai_work.txt";
const REFRESH: &str = "F4X_REFRESH_WORK=1 cargo test -p f4x-ai --test it c11_";
/// How much more than its record a game may take, in percent: play that moves a little moves the count.
const SLACK: u64 = 15;
const ROUNDS: u32 = 60;
const GAMES: [(&str, u64, u8); 2] = [("2wizards", 5, 2), ("4wizards", 9, 4)];

/// Allocations for each unit and round of the game.
fn work(seed: u64, wizards: u8) -> u64 {
    let mut spec = NewGame::with_wizards(wizards);
    spec.seed = seed;
    spec.all_ai = true;
    let mut game = Game::from(new_game(f4x_def::testdir::shipped(), &spec).expect("a new game"));
    game.set_battle_brain(Some(f4x_ai::battle::brain()));
    let mut ais = computer_ais(&game);
    let (mut allocations, mut units) = (0, 0);
    for _ in 1..=ROUNDS {
        let before = COUNT.with(Cell::get);
        play_round(&mut game, &mut ais);
        allocations += COUNT.with(Cell::get) - before;
        units += game.units().all_units().len() as u64;
    }
    allocations / units.max(1)
}

#[test]
fn a_round_of_an_ai_game_takes_no_more_work_than_it_did() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(LIMITS);
    let now: BTreeMap<&str, u64> = GAMES.iter().map(|&(n, s, w)| (n, work(s, w))).collect();
    if std::env::var_os("F4X_REFRESH_WORK").is_some() {
        let mut out = format!(
            "# Allocations for each unit and round of the AI games of tests/it/c11_work.rs.\n\
             # Lower them after a speedup; raise them only for a reason that is worth the time. Regenerate:\n\
             # {REFRESH}\n"
        );
        for (name, n) in &now {
            out.push_str(&format!("{name}: {n}\n"));
        }
        std::fs::write(&file, out).expect("the limits are written");
        return;
    }
    let text = std::fs::read_to_string(&file).expect("tests/pins/ai_work.txt");
    let records: BTreeMap<&str, u64> = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once(": "))
        .map(|(name, n)| (name, n.parse().expect("a count")))
        .collect();
    for (name, n) in now {
        let record = *records.get(name).expect("a record of the game");
        assert!(
            n * 100 <= record * (100 + SLACK),
            "{name}: {n} allocations for each unit and round, {record} on record: something works harder for the \
             same game. Profile it (docs/KNOWLEDGE.md, \"Speed and caches\"); if it is worth it: {REFRESH}"
        );
    }
}
