//! Class 9, what the events going on in the world change in a battle (`Battle::sky`): the Bad
//! Moon's resistance, the Nature Conjunction's creatures and the Chaos Conjunction's stronger
//! damage spells. The amounts are made up here: the shipped rules give none, a mod does.

use f4x_battle::battle::Battle;
use f4x_battle::testutil::face_to_face;
use f4x_def::rules::EventSky;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn bonus(battle: &Battle, unit: usize) -> (i32, i32) {
    let b = battle.field_bonus_for(&battle.units[unit]);
    (b.defense, b.resistance)
}

#[test]
fn the_sky_takes_resistance_from_all_and_gives_to_the_creatures_not_of_death() {
    let sky = EventSky {
        resistance_loss: 2,
        creature_bonus: 3,
        ..EventSky::default()
    };
    // A normal unit, a creature of Nature and one of Death.
    for (unit, given) in [
        (104 /* high_men_spearmen */, 0),
        (184 /* stone_giant */, sky.creature_bonus),
        (165 /* skeletons */, 0),
    ] {
        let plain = face_to_face(unit, 104, 1);
        let mut under = plain.clone();
        under.sky = sky;
        let (defence, resistance) = bonus(&plain, 0);
        let want = (defence + given, resistance + given - sky.resistance_loss);
        assert_eq!(bonus(&under, 0), want, "unit {unit}");
    }
}

#[test]
fn a_stronger_sky_makes_damage_spells_hurt_more() -> TestResult {
    let plain = face_to_face(104, 104, 1);
    let mut under = plain.clone();
    under.sky.damage_percent = 100;
    let spells = plain.content.rules.spells.iter();
    let bolt = spells
        .filter(|(_, d)| d.id == "fire_bolt")
        .map(|(id, _)| id)
        .next()
        .ok_or("no fire bolt")?;
    let mean = |b: &Battle| b.preview_spell_damage(bolt, 1, 0).map(|o| o.mean);
    assert!(mean(&under) > mean(&plain), "{:?}", mean(&under));
    Ok(())
}
