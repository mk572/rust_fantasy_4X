//! The scripted battle AI must beat its plain baseline (`docs/ai-design.md` section 11).

use f4x_ai::battle::order as ai;
use f4x_core::battle::{BattleCommand, Side};
use f4x_def::content::Content;
use f4x_learn::env::BattleEnv;
use f4x_learn::scenario::generate_raw;

fn fight(content: &Content, seed: u64, side: Side) -> Option<bool> {
    let scenario = generate_raw(content, seed);
    let mut env = BattleEnv::new(content, scenario).ok()?;
    while !env.done() {
        let command: BattleCommand = if env.battle()?.active == side {
            env.world.next_battle_command()?
        } else {
            ai::baseline_command(env.battle()?)
        };
        env.step(command).ok()?;
    }
    env.outcome.winner.map(|w| w == side)
}

#[test]
#[ignore = "fights 300 mirrored battles; run with --ignored when the battle AI changes"]
fn the_smarter_ai_beats_the_plain_one_on_both_sides() {
    let content = f4x_def::testdir::shipped().clone();
    let (mut wins, mut losses) = (0, 0);
    for seed in 0..150u64 {
        for side in [Side::Attacker, Side::Defender] {
            match fight(&content, seed, side) {
                Some(true) => wins += 1,
                Some(false) => losses += 1,
                None => {}
            }
        }
    }
    println!("smarter AI: {wins} wins, {losses} losses");
    assert!(
        wins > losses + 20,
        "the smarter AI won {wins} and lost {losses} of the mirrored fights"
    );
}

fn bolt_scenario(content: &Content, mana: i32) -> f4x_learn::scenario::BattleScenario {
    use f4x_learn::scenario::{Ground, Odds, UnitPick, WizardSpec};
    let unit = |num: u16| UnitPick {
        unit: num,
        xp: 0,
        hurt: 0,
    };
    let _ = content;
    f4x_learn::scenario::BattleScenario {
        seed: 7,
        odds: Odds::Even,
        ground: Ground::Field,
        attackers: vec![unit(6 /* orc_warrior */)],
        defenders: vec![
            unit(105 /* high_men_swordsmen */),
            UnitPick {
                hurt: 8,
                ..unit(6 /* orc_warrior */)
            },
        ],
        attacker_wizard: Some(WizardSpec {
            spells: vec![82 /* fire_bolt */],
            mana,
            skill_points: 100,
        }),
        defender_wizard: None,
    }
}

#[test]
fn a_wizard_with_a_bolt_casts_it_on_the_first_turn() {
    let content = f4x_def::testdir::shipped().clone();
    let env = BattleEnv::new(&content, bolt_scenario(&content, 100)).unwrap();
    let bolt = content.rules.spells.id_numbered(82).unwrap();
    let mut world = env.world;
    match world.next_battle_command() {
        Some(BattleCommand::Cast { spell, .. }) => assert_eq!(spell, bolt),
        other => panic!("expected a cast, got {other:?}"),
    }
}

#[test]
fn a_wizard_without_mana_to_spare_casts_nothing() {
    let content = f4x_def::testdir::shipped().clone();
    let env = BattleEnv::new(&content, bolt_scenario(&content, 0)).unwrap();
    let mut world = env.world;
    assert!(!matches!(
        world.next_battle_command(),
        Some(BattleCommand::Cast { .. })
    ));
}
