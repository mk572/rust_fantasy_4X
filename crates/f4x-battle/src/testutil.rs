//! Battles for tests, with no game behind them (`docs/f4x-battle-test-design.md`): the shipped
//! content, the cases of the battle matrix built the way the game builds a battle (`case`), a
//! stub of the world for spells (`stub`), the two players of the tests (`drive`), the
//! independent checker of a battle's state (`check`) and a generator of chosen dice (`dice`).
//! It is public behind the `testutil` feature so that core and the duel harness use the same.
//!
//! Tests: the checker's negative tests are in `tests/it/c2_invariant.rs`; the rest is test
//! support. `f4x-core`'s tests compare what it builds with what a game builds
//! (`a_unit_the_game_builds_equals_the_one_built_from_its_definition_for_every_shipped_unit` and
//! `a_battle_the_game_starts_has_the_rules_of_the_one_built_for_the_tests`).

pub mod case;
pub mod check;
pub mod dice;
pub mod drive;
pub mod stub;

use std::sync::{Arc, OnceLock};

use f4x_def::content::Content;
use f4x_def::half_int::HalfInt;
use f4x_def::id::PlayerId;
use f4x_def::rules::{SpellId, UnitId};

use crate::battle::Battle;
use crate::battlemagic::caster::{range_percent, BattleCaster};
use crate::map::{BattleMap, Pos};
use crate::rng::GameRng;
use crate::side::Side;
use crate::unit::BattleUnit;

pub use case::{Case, Ground};
pub use check::{battle_problems, step_problems, Problem};
pub use drive::{act, random_play, scripted, Play, Step};
pub use stub::StubWorld;

/// The attacker of a test battle.
pub const A: PlayerId = PlayerId(0);
/// The defender of a test battle.
pub const D: PlayerId = PlayerId(1);

/// The shipped content, loaded once per test process and shared by every battle.
pub fn content() -> Arc<Content> {
    static CONTENT: OnceLock<Arc<Content>> = OnceLock::new();
    Arc::clone(CONTENT.get_or_init(|| Arc::new(f4x_def::testdir::shipped().clone())))
}

/// The id of the unit `number` of the content.
pub fn unit_id(number: u16) -> UnitId {
    content()
        .rules
        .units
        .id_numbered(number)
        .expect("a unit of the content")
}

/// The id of the spell `number` of the content.
pub fn spell_id(number: u16) -> SpellId {
    content()
        .rules
        .spells
        .id_numbered(number)
        .expect("a spell of the content")
}

/// The unit `number` of the content, as a battle makes it from its definition alone, for a side to
/// add. It is on no square (`(0, 0)`).
pub fn unit_as(number: u16, side: Side) -> BattleUnit {
    let content = content();
    let mut unit = BattleUnit::from_def(&content.rules, unit_id(number), side);
    unit.bind(&content);
    unit
}

/// A field with nothing in the way, crossed at the shipped costs.
pub fn open_map() -> BattleMap {
    BattleMap::open(content().rules.battle.movement)
}

/// A wizard for a side: casting skill and mana to spare (what a test wants of a wizard is that
/// it can cast), at the range factor of a caster at its fortress.
pub fn rich_caster() -> BattleCaster {
    let range = range_percent(&content().rules.config.casting_range, None, |d| d);
    BattleCaster::with_mana(1000, HalfInt::from_int(10_000), range)
}

/// A battle of shipped units on an open field, numbered in the order of the lists (ours first):
/// `ours` of player [`A`] (the attacker) and `theirs` of player [`D`], each a unit number of the
/// content and its square. Each side has a wizard ([`rich_caster`]); the first turn has begun.
pub fn battle_of(ours: &[(u16, Pos)], theirs: &[(u16, Pos)], seed: u64) -> Battle {
    let mut units = Vec::new();
    for (side, list) in [(Side::Attacker, ours), (Side::Defender, theirs)] {
        for &(number, cell) in list {
            units.push(unit_as(number, side).at(cell));
        }
    }
    let mut battle = Battle::new(content(), A, D, open_map(), units, seed);
    for side in [Side::Attacker, Side::Defender] {
        battle.set_caster(side, rich_caster());
    }
    let _ = battle.start();
    battle
}

/// Two units of the content face to face on an open field: ours at `(10, 10)`, theirs next to
/// it at `(11, 10)`.
pub fn face_to_face(ours: u16, theirs: u16, seed: u64) -> Battle {
    battle_of(&[(ours, (10, 10))], &[(theirs, (11, 10))], seed)
}

/// The same battle with its dice started from `seed`.
pub fn reseeded(b: &Battle, seed: u64) -> Battle {
    let mut c = b.clone();
    c.rng = GameRng::new(seed);
    c
}

/// Every unit number of the shipped content, in order.
pub fn every_unit() -> Vec<u16> {
    let c = content();
    let mut all: Vec<u16> = c.rules.units.iter().map(|(id, _)| id.num()).collect();
    all.sort_unstable();
    all
}

/// Every spell of the content that a battle can play (`SpellType::of`), in order.
pub fn battle_spells() -> Vec<SpellId> {
    let c = content();
    let mut all: Vec<SpellId> = c
        .rules
        .spells
        .iter()
        .filter(|(id, def)| crate::battlemagic::spell_type::SpellType::of(*id, def).is_some())
        .map(|(id, _)| id)
        .collect();
    all.sort_unstable_by_key(|s| s.num());
    all
}
