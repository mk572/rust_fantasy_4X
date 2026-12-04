//! The battle matrix and its cut (`docs/f4x-battle-test-design.md`, "The battle matrix"), and the
//! played battles every class checks: each case played at random with the checker after every
//! command.

use f4x_battle::battle::Battle;
use f4x_battle::battlemagic::field::Field;
use f4x_battle::testutil::{
    battle_problems, content, every_unit, random_play, step_problems, Case, Ground, Problem, Step,
    StubWorld,
};
use f4x_battle::Side;
use f4x_def::settings::MeleeVsFliers;
use f4x_def::testdir::{deep, sample, spread};
use rand::seq::SliceRandom;
use rand::SeedableRng;
use rand_pcg::Pcg64Mcg;
use strum::IntoEnumIterator;

/// The seeds of the normal run: the ends and a few between.
pub fn seeds() -> Vec<u64> {
    let all = [0, 1, 2, 3, 0x5eed, u64::MAX / 3, u64::MAX];
    if deep() {
        all.to_vec()
    } else {
        vec![0, 1, u64::MAX]
    }
}

/// `n` units of the content picked by `rng`.
pub fn picked(rng: &mut Pcg64Mcg, n: usize) -> Vec<u16> {
    let all = every_unit();
    (0..n).map(|_| *all.choose(rng).expect("units")).collect()
}

/// The cases of the matrix for this run. The normal run: every unit once on each side against
/// another, every ground with two seeds, each field spell once, the settings at their ends, a full
/// stack against a full stack, wounded units. The deep run: every unit against every other on more
/// seeds, every ground with every seed.
pub fn matrix() -> Vec<Case> {
    let mut cases = Vec::new();
    let units = every_unit();
    let side = Case::new(&[], &[], 0).settings.max_battle_side;
    // Every unit on each side, against the unit some places on.
    let stride = if deep() { 1 } else { units.len() / 2 + 1 };
    for (i, &u) in units.iter().enumerate() {
        for k in (1..units.len()).step_by(stride.max(1)) {
            let other = units[(i + k) % units.len()];
            let seed = (i * 31 + k) as u64;
            let (a, d) = if k % 2 == 1 { (u, other) } else { (other, u) };
            cases.push(Case::new(&[a], &[d], seed));
        }
    }
    let mut rng = Pcg64Mcg::seed_from_u64(866);
    // Every ground, with mixed stacks.
    for ground in Ground::all() {
        let n = if deep() { seeds().len() } else { 2 };
        for &seed in seeds().iter().take(n) {
            let mut case = Case::new(&picked(&mut rng, 4), &picked(&mut rng, 4), seed).on(ground);
            if ground.is_city() {
                case.wall_of_fire = seed % 2 == 0;
                case.wall_of_darkness = seed % 2 == 1;
                case.breaches = (seed % 3) as usize;
            }
            if ground == Ground::Sea {
                // Ships of the content carry the rest.
                case.attackers.insert(0, ship());
                case.defenders.insert(0, ship());
            }
            cases.push(case);
        }
    }
    // The field spells one at a time.
    for (k, field) in Field::iter().enumerate() {
        let mut case = Case::new(&picked(&mut rng, 3), &picked(&mut rng, 3), k as u64);
        let side = if k % 2 == 0 {
            Side::Attacker
        } else {
            Side::Defender
        };
        case.fields.push((side, field));
        cases.push(case);
    }
    // The settings at their ends, one at a time.
    let mut settings = Vec::new();
    for melee in spread(
        [
            MeleeVsFliers::Zero,
            MeleeVsFliers::Half,
            MeleeVsFliers::Full,
        ],
        &Case::new(&[], &[], 0).settings.melee_vs_fliers,
    ) {
        let mut c = Case::new(&[], &[], 0);
        c.settings.melee_vs_fliers = melee;
        settings.push(c);
    }
    for flip in 0..4 {
        let mut c = Case::new(&[], &[], 0);
        match flip {
            0 => c.settings.walls_cover_city = !c.settings.walls_cover_city,
            1 => c.settings.death_immunity_exceptions = !c.settings.death_immunity_exceptions,
            2 => c.settings.magic_immunity_exceptions = !c.settings.magic_immunity_exceptions,
            _ => c.settings.max_battle_side = 1,
        }
        settings.push(c);
    }
    for (k, mut c) in settings.into_iter().enumerate() {
        c.attackers = picked(&mut rng, 3);
        c.defenders = picked(&mut rng, 3);
        c.seed = 100 + k as u64;
        c.ground = Ground::City {
            walled: true,
            fortress: false,
            flying: false,
        };
        cases.push(c);
    }
    // Full stacks, and wounded ones.
    for seed in [7, 8] {
        let mut case = Case::new(&picked(&mut rng, side), &picked(&mut rng, side), seed);
        case.wounded = seed == 8;
        cases.push(case);
    }
    // No wizards.
    let mut case = Case::new(&picked(&mut rng, 3), &picked(&mut rng, 3), 9);
    case.wizards = [false, false];
    cases.push(case);
    // The extra random cases asked for.
    let extra: usize = std::env::var("F4X_BATTLES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let grounds = Ground::all();
    for k in 0..extra {
        let a = (rng_range(&mut rng, side)).max(1);
        let d = (rng_range(&mut rng, side)).max(1);
        let mut case = Case::new(
            &picked(&mut rng, a),
            &picked(&mut rng, d),
            10_000 + k as u64,
        );
        case.ground = *grounds.choose(&mut rng).expect("grounds");
        cases.push(case);
    }
    cases
}

fn rng_range(rng: &mut Pcg64Mcg, n: usize) -> usize {
    use rand::Rng;
    rng.gen_range(1..=n.max(1))
}

/// A ship of the content (the first unit that sails).
pub fn ship() -> u16 {
    let c = content();
    every_unit()
        .into_iter()
        .find(|&n| {
            c.rules.units.get(f4x_battle::testutil::unit_id(n)).movement
                == f4x_def::rules::defs::MovementType::Sailing
        })
        .expect("the content has a ship")
}

/// The most commands a random play gives before the test calls it endless: the turn limit with
/// room for every unit's commands in each turn.
pub fn play_limit(b: &Battle) -> usize {
    (b.rules().turn_limit as usize + 2) * 2 * (b.max_side * 8 + 8)
}

/// Play a case at random and give every problem the checker finds, after every command, with the
/// case to repeat it.
pub fn play_and_check(case: &Case, play_seed: u64) -> Vec<String> {
    let (b, _) = case.build();
    play_battle_and_check(b, &case.describe(), play_seed)
}

/// Play a battle at random and give every problem the checker finds, after every command, each
/// named by `label` and the play.
pub fn play_battle_and_check(mut b: Battle, label: &str, play_seed: u64) -> Vec<String> {
    let world = StubWorld::sourced(&b);
    let mut found: Vec<String> = Vec::new();
    let mut note = |when: String, problems: Vec<Problem>| {
        for p in problems {
            if found.len() < 20 {
                found.push(format!("{label} [{when}] {p}"));
            }
        }
    };
    note("start".into(), battle_problems(&b));
    let limit = play_limit(&b);
    random_play(
        &mut b,
        &world,
        play_seed,
        limit,
        |before, step: &Step, after| {
            let when = format!("play {play_seed}, {:?}", step.command);
            note(
                when.clone(),
                step_problems(before, &step.command, &step.result, after),
            );
            note(when, battle_problems(after));
        },
    );
    found
}

/// How many of the matrix's cases the normal run plays: all of them (each is a battle of a few
/// units), or fewer if `F4X_BATTLE_CUT` asks.
pub fn cut(cases: Vec<Case>) -> Vec<Case> {
    let n = sample(cases.len(), cases.len());
    cases.into_iter().take(n).collect()
}
