//! What Warlord's unit abilities do in a battle (`mods/warlord`, `abilities.ron`). The numbers are
//! read from the mod.

use std::sync::Arc;

use f4x_battle::battle::content_ref::ContentRef;
use f4x_battle::battle::{Battle, BattleCommand, Side};
use f4x_battle::testutil::{battle_of, face_to_face, reseeded};
use f4x_core::rules::Ability;
use f4x_def::content::Content;
use f4x_def::load::load_content_layers;
use f4x_def::modding::{ModList, Part, GAME_VERSION};
use f4x_def::testdir::{mods_dir, shipped_dir};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn warlord() -> Result<Content, Box<dyn std::error::Error>> {
    let list = ModList::load(&[mods_dir().join("warlord")], GAME_VERSION)?;
    let layers = list.layers(Part::Content);
    let shipped = shipped_dir();
    let dirs: Vec<&std::path::Path> = layers
        .iter()
        .map(|p| p.as_path())
        .chain([shipped.as_path()])
        .collect();
    Ok(load_content_layers(&dirs)?)
}

fn playing(mut battle: Battle, content: &Arc<Content>) -> Battle {
    for unit in &mut battle.units {
        unit.bind(content);
    }
    battle.content = ContentRef::new(content.clone());
    battle
}

fn ability(content: &Content, id: &str) -> Result<Ability, String> {
    let found = content.rules.abilities.defs().iter().find(|a| a.id == id);
    found
        .map(|a| Ability::new(a.num))
        .ok_or_else(|| format!("no ability {id}"))
}

#[test]
fn a_bloodsuckers_blow_that_hurts_takes_more_and_gives_back() -> TestResult {
    let content = Arc::new(warlord()?);
    let sucker = ability(&content, "bloodsucker")?;
    let plain = playing(
        face_to_face(
            104, /* high_men_spearmen */
            104, /* high_men_spearmen */
            1,
        ),
        &content,
    );
    let mut with = plain.clone();
    with.units[0].grant(sucker);
    // Over many dice: the same blows, and the sucker's side does better.
    let (mut taken, mut taken_with) = (0, 0);
    for seed in 0..40 {
        for (battle, sum) in [(&plain, &mut taken), (&with, &mut taken_with)] {
            let mut b = reseeded(battle, seed);
            b.apply(BattleCommand::Attack { unit: 0, target: 1 })
                .map_err(|e| format!("{e:?}"))?;
            *sum += b.units[1].max_hit_points() - b.units[1].hit_points();
        }
    }
    assert!(taken_with > taken, "{taken_with} {taken}");
    Ok(())
}

#[test]
fn a_healing_aura_mends_the_normal_units_of_its_side_each_turn() -> TestResult {
    let content = Arc::new(warlord()?);
    let aura = ability(&content, "healing_aura")?;
    let points = content.rules.abilities.get(aura).side_healing;
    let mut battle = playing(
        battle_of(
            &[(104 /* high_men_spearmen */, (10, 10)), (104, (10, 12))],
            &[(104, (14, 10))],
            1,
        ),
        &content,
    );
    assert_eq!(battle.active, Side::Attacker);
    let hurt = 4;
    battle.units[1].set_front_damage(hurt);
    let before = battle.units[1].hit_points();
    battle.begin_side_turn();
    assert_eq!(battle.units[1].hit_points(), before, "no aura yet");
    battle.units[0].grant(aura);
    battle.begin_side_turn();
    assert_eq!(battle.units[1].hit_points(), before + hurt.min(points));
    Ok(())
}

#[test]
fn a_mechanical_expert_helps_the_machines_of_its_side_once() -> TestResult {
    let content = Arc::new(warlord()?);
    let mark = ability(&content, "mechanical")?;
    let expert = ability(&content, "mechanical_expert")?;
    let skill = content.rules.abilities.get(expert).side_skill;
    let skill = skill.ok_or("the expert gives no skill")?;
    let battle = playing(
        battle_of(
            &[
                (104 /* high_men_spearmen */, (10, 10)),
                (104, (10, 12)),
                (104, (12, 12)),
            ],
            &[(104, (14, 10))],
            1,
        ),
        &content,
    );
    let gain = |b: &Battle, unit: usize| {
        let bonus = b.field_bonus_for(&b.units[unit]);
        (bonus.to_hit, bonus.to_block)
    };
    let mut with = battle.clone();
    with.units[0].grant(mark);
    let none = gain(&with, 0);
    with.units[1].grant(expert);
    let one = (none.0 + skill.to_hit, none.1 + skill.to_block);
    assert_eq!(gain(&with, 0), one);
    with.units[2].grant(expert);
    assert_eq!(gain(&with, 0), one, "a second expert adds nothing");
    // Without the mark, or on the other side, nothing.
    assert_eq!(gain(&with, 1), gain(&battle, 1));
    with.units[3].grant(mark);
    assert_eq!(gain(&with, 3), gain(&battle, 3));
    Ok(())
}
