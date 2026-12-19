//! Class 6: the same inputs give another battle, or a saved one goes on differently. The same case and
//! commands give the same battle, twice, beside another battle and on another thread; a battle saved
//! at random points of a play (as the game saves it, RON) and read back goes on exactly as the one
//! that was not saved; a damaged save is refused, never a panic; the generator resumes its stream.

use std::panic::{catch_unwind, AssertUnwindSafe};

use f4x_battle::battle::content_ref::ContentRef;
use f4x_battle::battle::load::BattleLoadError;
use f4x_battle::battle::{Battle, BattleCommand, BattleEvent};
use f4x_battle::testutil::{content, random_play, reseeded, scripted, spell_id, Case, StubWorld};
use f4x_def::rng::GameRng;
use f4x_def::rules::SpellId;
use f4x_def::settings::MeleeVsFliers;
use rand::{Rng, RngExt, SeedableRng};
use rand_pcg::Pcg64Mcg;

use crate::support::{cut, matrix, play_limit};

/// A played battle: the commands given, in order, and the battle before each.
struct Played {
    commands: Vec<BattleCommand>,
    before: Vec<Battle>,
    end: Battle,
}

fn play(case: &Case, seed: u64) -> Played {
    let (mut b, _) = case.build();
    let world = StubWorld::sourced(&b);
    let mut commands = Vec::new();
    let mut before = Vec::new();
    let limit = play_limit(&b);
    random_play(&mut b, &world, seed, limit, |was, step, _| {
        before.push(was.clone());
        commands.push(step.command.clone());
    });
    Played {
        commands,
        before,
        end: b,
    }
}

/// A battle as the game saves it and reads it back: the text, the content attached again, the units
/// bound, the checks made.
fn saved_and_loaded(b: &Battle) -> Battle {
    let text = ron::to_string(b).expect("a battle is written");
    load(&text).expect("a battle that was written loads")
}

fn load(text: &str) -> Result<Battle, String> {
    let mut b: Battle = ron::from_str(text).map_err(|e| e.to_string())?;
    b.content = ContentRef::new(content());
    b.bind_units();
    b.check_spells(&content().rules)
        .map_err(|e| format!("{e:?}"))?;
    b.check_shape().map_err(|e| format!("{e:?}"))?;
    Ok(b)
}

/// Play `commands` on `b`: every result, and the battle at the end.
fn replay(
    mut b: Battle,
    commands: &[BattleCommand],
) -> (Vec<Result<Vec<BattleEvent>, String>>, Battle) {
    let world = StubWorld::sourced(&b);
    let results = scripted(&mut b, &world, commands)
        .into_iter()
        .map(|r| r.map_err(|e| format!("{e:?}")))
        .collect();
    (results, b)
}

#[test]
fn the_same_case_and_commands_give_the_same_battle_twice_beside_another_and_on_another_thread() {
    for case in cut(matrix()).into_iter().step_by(5) {
        let first = play(&case, 1);
        let (b, _) = case.build();
        let (results, end) = replay(b.clone(), &first.commands);
        assert!(
            end == first.end,
            "{}: a second play differs",
            case.describe()
        );
        // Interleaved with another battle that draws its own dice.
        let other = Case::new(
            &[104 /* high_men_spearmen */],
            &[106 /* high_men_bowmen */],
            9,
        );
        let (mut o, _) = other.build();
        let world = StubWorld::sourced(&b);
        let mut a = b.clone();
        world.install(&mut a);
        let mut mixed = Vec::new();
        for c in &first.commands {
            mixed.push(
                f4x_battle::testutil::act(&mut a, &world, c.clone()).map_err(|e| format!("{e:?}")),
            );
            let _ = o.apply(BattleCommand::EndTurn);
        }
        assert!(
            a == end && mixed == results,
            "{}: another battle beside it changed it",
            case.describe()
        );
        // On another thread.
        let commands = first.commands.clone();
        let (thread_results, thread_end) = std::thread::spawn(move || replay(b, &commands))
            .join()
            .expect("the thread plays");
        assert!(
            thread_end == end && thread_results == results,
            "{}: another thread differs",
            case.describe()
        );
    }
}

#[test]
fn a_battle_saved_at_any_point_goes_on_as_the_one_that_was_not() {
    let mut rng = Pcg64Mcg::seed_from_u64(6);
    let cases: Vec<Case> = cut(matrix()).into_iter().step_by(2).collect();
    // The cases play on every core (`par_map`), a chunk at a time (each play keeps the battle at
    // every step); the save points are drawn from the one generator in the order of the cases.
    let chunk = 4 * std::thread::available_parallelism().map_or(1, |n| n.get());
    for cases in cases.chunks(chunk) {
        let played = f4x_def::testdir::par_map(cases, |case| play(case, 6));
        let mut checks = Vec::new();
        for (case, played) in cases.iter().zip(&played) {
            if played.before.is_empty() {
                continue;
            }
            let points = f4x_def::testdir::sample(played.before.len(), 3);
            for _ in 0..points {
                checks.push((case, played, rng.random_range(0..played.before.len())));
            }
        }
        f4x_def::testdir::par_map(&checks, |&(case, played, k)| {
            let kept = played.before[k].clone();
            let loaded = saved_and_loaded(&kept);
            assert!(
                loaded == kept,
                "{} step {k}: the battle read back differs",
                case.describe()
            );
            let rest = &played.commands[k..];
            let (a, a_end) = replay(kept, rest);
            let (b, b_end) = replay(loaded, rest);
            assert_eq!(
                a,
                b,
                "{} step {k}: the events differ after a load",
                case.describe()
            );
            assert!(
                a_end == b_end,
                "{} step {k}: the battles differ after a load",
                case.describe()
            );
            assert!(
                a_end == played.end,
                "{} step {k}: the replay is not the play",
                case.describe()
            );
        });
    }
}

#[test]
fn a_battle_resumed_with_other_dice_is_seen_to_differ() {
    // The comparison above can fail: the same battle with another seed goes another way.
    let case = Case::new(
        &[104 /* high_men_spearmen */, 104],
        &[106 /* high_men_bowmen */, 106],
        3,
    );
    let played = play(&case, 3);
    let (start, _) = case.build();
    let (a, _) = replay(start.clone(), &played.commands);
    let differs = (1..20).any(|seed| replay(reseeded(&start, seed), &played.commands).0 != a);
    assert!(differs, "no seed changed the battle");
}

#[test]
fn every_setting_of_a_battle_is_kept_by_a_save() {
    let (b, _) = Case::new(
        &[104 /* high_men_spearmen */],
        &[106 /* high_men_bowmen */],
        1,
    )
    .build();
    let mut changed = b.clone();
    changed.melee_vs_fliers = MeleeVsFliers::Full;
    changed.walls_cover_city = !b.walls_cover_city;
    changed.death_immunity_exceptions = !b.death_immunity_exceptions;
    changed.magic_immunity_exceptions = !b.magic_immunity_exceptions;
    changed.max_side = b.max_side + 3;
    for (name, differs) in [
        (
            "melee_vs_fliers",
            changed.melee_vs_fliers != b.melee_vs_fliers,
        ),
        (
            "walls_cover_city",
            changed.walls_cover_city != b.walls_cover_city,
        ),
        (
            "death_immunity_exceptions",
            changed.death_immunity_exceptions != b.death_immunity_exceptions,
        ),
        (
            "magic_immunity_exceptions",
            changed.magic_immunity_exceptions != b.magic_immunity_exceptions,
        ),
        ("max_side", changed.max_side != b.max_side),
    ] {
        assert!(differs, "{name} is at its default in the changed battle");
    }
    assert!(saved_and_loaded(&changed) == changed);
}

#[test]
fn a_save_that_breaks_the_battle_rules_is_refused() {
    let (b, _) = Case::new(
        &[104 /* high_men_spearmen */],
        &[106 /* high_men_bowmen */],
        1,
    )
    .build();
    let refused = |c: &Battle| (c.check_spells(&content().rules), c.check_shape());
    let mut one_player = b.clone();
    one_player.defender = one_player.attacker;
    assert_eq!(
        refused(&one_player).1,
        Err(BattleLoadError::OnePlayerOnBothSides)
    );
    let mut out_of_order = b.clone();
    out_of_order.units.swap(0, 1);
    assert_eq!(
        refused(&out_of_order).1,
        Err(BattleLoadError::UnitsOutOfOrder)
    );
    let unknown = SpellId::new(u16::MAX);
    let mut field = b.clone();
    field.fields[0].push((f4x_battle::battlemagic::field::Field::Darkness, unknown));
    assert_eq!(
        refused(&field).0,
        Err(BattleLoadError::UnknownSpell(u16::MAX))
    );
    let mut innate = b.clone();
    innate.units[0].casting.innate.push(unknown);
    assert_eq!(
        refused(&innate).0,
        Err(BattleLoadError::UnknownSpell(u16::MAX))
    );
    let mut ability = b.clone();
    ability.units[1]
        .casting
        .abilities
        .push(f4x_battle::unit::AbilityCast::once(unknown));
    assert_eq!(
        refused(&ability).0,
        Err(BattleLoadError::UnknownSpell(u16::MAX))
    );
    let mut charge = b.clone();
    charge.units[0]
        .casting
        .item_charges
        .push(f4x_battle::ItemCharge {
            item: hecs::Entity::DANGLING,
            serial: f4x_def::id::Serial(1),
            spell: unknown,
            charges: 1,
        });
    assert_eq!(
        refused(&charge).0,
        Err(BattleLoadError::UnknownSpell(u16::MAX))
    );
    let mut enchanted = b.clone();
    enchanted.units[0].sheet_mut().enchantments.push(unknown);
    assert_eq!(
        refused(&enchanted).0,
        Err(BattleLoadError::UnknownSpell(u16::MAX))
    );
    // A spell the rules have passes.
    let mut known = b.clone();
    known.units[0]
        .casting
        .innate
        .push(spell_id(82 /* fire_bolt */));
    assert_eq!(refused(&known), (Ok(()), Ok(())));
}

#[test]
fn a_cut_or_edited_save_is_refused_or_read_and_never_panics() {
    let played = play(
        &Case::new(&[189 /* great_wyrm */, 106], &[37 /* catapult */, 104], 4),
        4,
    );
    let text = ron::to_string(&played.before[played.before.len() / 2]).expect("written");
    let mut rng = Pcg64Mcg::seed_from_u64(4);
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut panics = Vec::new();
    let cuts = f4x_def::testdir::sample(text.len(), 200);
    let mut texts: Vec<String> = (0..cuts)
        .map(|k| text[..text.len() * k / cuts.max(1)].to_string())
        .filter(|t| text.is_char_boundary(t.len()))
        .collect();
    // Numbers changed to others, among them the ends of their types.
    let digits: Vec<usize> = text
        .match_indices(|c: char| c.is_ascii_digit())
        .map(|(i, _)| i)
        .collect();
    for _ in 0..f4x_def::testdir::sample(5000, 300) {
        let at = digits[rng.random_range(0..digits.len())];
        let end = text[at..]
            .find(|c: char| !c.is_ascii_digit())
            .map_or(text.len(), |e| at + e);
        let with = [
            "0",
            "1",
            "9",
            "65535",
            "4294967295",
            "18446744073709551615",
            "99999999999",
        ];
        texts.push(format!(
            "{}{}{}",
            &text[..at],
            with[rng.random_range(0..with.len())],
            &text[end..]
        ));
    }
    for t in texts {
        if catch_unwind(AssertUnwindSafe(|| load(&t))).is_err() {
            panics.push(t);
        }
    }
    std::panic::set_hook(quiet);
    assert!(
        panics.is_empty(),
        "{} damaged saves panicked; the first:\n{}",
        panics.len(),
        panics.first().map_or("", |t| t.as_str())
    );
}

#[test]
fn the_generator_resumes_its_stream_from_its_seed_and_draws() {
    for seed in [0, 1, 0x5eed, u64::MAX] {
        for draws in [0usize, 1, 7, 1000] {
            let mut rng = GameRng::new(seed);
            // Every way the battle draws: whole values, halves, ranges.
            for k in 0..draws {
                match k % 3 {
                    0 => {
                        rng.next_u64();
                    }
                    1 => {
                        rng.next_u32();
                    }
                    _ => {
                        rng.random_range(1..=10);
                    }
                }
            }
            let mut resumed = GameRng::resume(seed, rng.draws());
            assert_eq!(resumed, rng, "seed {seed}, {draws} draws");
            for _ in 0..10 {
                assert_eq!(
                    resumed.next_u64(),
                    rng.next_u64(),
                    "seed {seed}, {draws} draws"
                );
            }
        }
    }
}

#[test]
fn bytes_drawn_from_the_generator_count_as_the_values_they_used() {
    for len in [1, 4, 8, 9, 16, 33] {
        let mut rng = GameRng::new(1);
        let mut buf = vec![0u8; len];
        rng.fill_bytes(&mut buf);
        let mut resumed = GameRng::resume(1, rng.draws());
        assert_eq!(resumed.next_u64(), rng.next_u64(), "after {len} bytes");
    }
}

#[test]
fn bytes_drawn_from_the_generator_are_the_bytes_of_its_inner_stream() {
    for len in [1, 4, 5, 8, 9, 16, 33] {
        let mut rng = GameRng::new(7);
        let mut inner = Pcg64Mcg::seed_from_u64(7);
        let (mut a, mut b) = (vec![0u8; len], vec![0u8; len]);
        rng.fill_bytes(&mut a);
        inner.fill_bytes(&mut b);
        assert_eq!(a, b, "{len} bytes");
        assert_eq!(rng.next_u64(), inner.next_u64(), "after {len} bytes");
    }
}
