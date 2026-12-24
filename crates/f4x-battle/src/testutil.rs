//! Battles for tests, with no game behind them (`docs/f4x-battle-test-design.md`).

pub mod case;
pub mod check;
pub mod dice;
pub mod drive;
pub mod matrix;
pub mod stub;

use std::sync::{Arc, OnceLock};

use f4x_def::content::Content;
use f4x_def::half_int::HalfInt;
use f4x_def::id::PlayerId;
use f4x_def::rules::attack_nature::Mode;
use f4x_def::rules::{Ability, SpellId, UnitId};

use crate::attack::{Combatant, DefenderState};
use crate::battle::Battle;
use crate::battlemagic::caster::{range_percent, BattleCaster};
use crate::map::{BattleMap, Pos};
use crate::side::Side;
use crate::unit::BattleUnit;
use f4x_def::rng::GameRng;

pub use case::{Case, Ground};
pub use check::{battle_problems, step_problems, Problem};
pub use drive::{act, end_turns, random_play, scripted, spell_for, Play, Step};
pub use stub::StubWorld;

pub const A: PlayerId = PlayerId(0);
pub const D: PlayerId = PlayerId(1);

pub fn content() -> Arc<Content> {
    static CONTENT: OnceLock<Arc<Content>> = OnceLock::new();
    Arc::clone(CONTENT.get_or_init(|| Arc::new(f4x_def::testdir::shipped().clone())))
}

pub fn unit_id(number: u16) -> UnitId {
    content()
        .rules
        .units
        .id_numbered(number)
        .expect("a unit of the content")
}

pub fn spell_id(number: u16) -> SpellId {
    content()
        .rules
        .spells
        .id_numbered(number)
        .expect("a spell of the content")
}

pub fn unit_as(number: u16, side: Side) -> BattleUnit {
    let content = content();
    let mut unit = BattleUnit::from_def(&content.rules, unit_id(number), side);
    unit.bind(&content);
    unit
}

pub fn open_map() -> BattleMap {
    BattleMap::open(content().rules.battle.movement)
}

pub fn rich_caster() -> BattleCaster {
    let range = range_percent(&content().rules.config.casting_range, None, |d| d);
    BattleCaster::with_mana(1000, HalfInt::from_int(10_000), range)
}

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

pub fn face_to_face(ours: u16, theirs: u16, seed: u64) -> Battle {
    battle_of(&[(ours, (10, 10))], &[(theirs, (11, 10))], seed)
}

pub fn reseeded(b: &Battle, seed: u64) -> Battle {
    let mut c = b.clone();
    c.rng = GameRng::new(seed);
    c
}

pub fn every_unit() -> Vec<u16> {
    let c = content();
    let mut all: Vec<u16> = c.rules.units.iter().map(|(id, _)| id.num()).collect();
    all.sort_unstable();
    all
}

pub fn battle_spells() -> Vec<SpellId> {
    let c = content();
    let mut all: Vec<SpellId> = c
        .rules
        .spells
        .iter()
        .filter(|(id, def)| {
            crate::battlemagic::spell_type::SpellType::of(*id, def).is_some_and(|k| !k.unit_only())
        })
        .map(|(id, _)| id)
        .collect();
    all.sort_unstable_by_key(|s| s.num());
    all
}

pub fn rules() -> f4x_def::rules::BattleRules {
    content().rules.battle.clone()
}

pub fn movement() -> f4x_def::rules::battle_number::MovementRules {
    content().rules.battle.movement
}

pub fn without(b: &Battle, unit: usize, number: u16) -> Battle {
    let mut c = b.clone();
    c.units[unit].strip(Ability::new(number));
    c
}

pub fn unit_of(b: &Battle, number: u16) -> BattleUnit {
    let kind = Some(unit_id(number));
    b.units
        .iter()
        .find(|u| u.unit_id == kind)
        .expect("the battle has the unit")
        .clone()
}

pub fn target(figures: u32, hits: i32, defense: i32) -> DefenderState {
    DefenderState {
        hits,
        defense,
        figures,
        figures_max: figures,
        ..Default::default()
    }
}

pub fn bolt(strength: i32) -> Combatant {
    Combatant {
        strength,
        to_hit: 0,
        mode: Mode::Ranged,
        ..Default::default()
    }
}

pub struct Was {
    pub melee: i32,
    pub ranged: i32,
    pub defense: i32,
    pub resistance: i32,
    pub to_hit: i32,
}

pub fn was(b: &Battle, i: usize) -> Was {
    let n = b.now(i).expect("the unit is there");
    Was {
        melee: n.melee(),
        ranged: n.ranged(),
        defense: n.defense(),
        resistance: n.resistance(),
        to_hit: n.to_hit(),
    }
}
