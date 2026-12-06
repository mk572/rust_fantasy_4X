//! Class 9: a battle built from facts alone (task 938). Handmade facts give a battle with every
//! unit on a square of its side, the ground the facts name, the enchantments the city and the world
//! put up, the wizards, and the units that stay out of a sea fight; the same facts, the same battle.

use f4x_battle::battle::facts::{
    BattleFacts, CasterFacts, CityFacts, GroundFacts, Revival, SideFacts, UnitFacts,
};
use f4x_battle::battle::Battle;
use f4x_battle::battlemagic::field::Field;
use f4x_battle::map::{city_deployment, deployment};
use f4x_battle::testutil::{content, spell_id, unit_as, A, D};
use f4x_battle::{Side, WizardSheet};
use f4x_def::half_int::HalfInt;
use f4x_def::map::{Plane, Position, TerrainClass};
use f4x_def::rules::SpellId;

const SITE: Position = Position {
    x: 5,
    y: 6,
    plane: Plane::Arcanus,
};

/// The unit `number` of the content as the world would give it: what it is and nothing more.
fn unit(number: u16, side: Side) -> UnitFacts {
    let built = unit_as(number, side);
    UnitFacts {
        sheet: built.sheet().clone(),
        unit_id: built.unit_id.expect("a unit of the content"),
        figures: built.figures_start,
        lost: 0,
        weapon_quality: 0,
        hero_caster: false,
        hero_name: String::new(),
        casting: Default::default(),
        sails: false,
        swims: false,
        in_stasis: false,
        realm: None,
        undead: false,
        heroism: Vec::new(),
        carrier: None,
        deck: None,
        wind_walking: false,
        fights_at_sea: false,
        landlocked_ship: false,
        revival: None,
        overland: None,
    }
}

fn side(player: f4x_def::id::PlayerId, which: Side, numbers: &[u16]) -> SideFacts {
    SideFacts {
        player,
        units: numbers.iter().map(|&n| unit(n, which)).collect(),
        wizard: WizardSheet::default(),
        magic: Default::default(),
        summon_circles: Vec::new(),
        caster: None,
    }
}

fn open_ground() -> GroundFacts {
    GroundFacts {
        terrain: Some(TerrainClass::Grassland),
        feature: None,
        roads: [false; 9],
        rivers: [false; 9],
        enchanted_roads: false,
        city: None,
        node_aura: None,
        node_site: None,
    }
}

fn city() -> CityFacts {
    CityFacts {
        population: 5,
        walled: true,
        fortress: false,
        flying_fortress: false,
        house_type: 0,
        wall_of_fire: false,
        wall_of_darkness: false,
        warded_realms: Vec::new(),
        cloud_of_shadow: None,
        heavenly_light: None,
    }
}

/// Two of the first and one of the second on open grass.
fn facts(attackers: &[u16], defenders: &[u16]) -> BattleFacts {
    BattleFacts {
        content: content(),
        settings: f4x_def::settings::GameSettings::default().rules,
        site: SITE,
        seed: 7,
        ground: open_ground(),
        eternal_night: None,
        evil_omens: false,
        attackers: side(A, Side::Attacker, attackers),
        defenders: side(D, Side::Defender, defenders),
    }
}

/// The first unit of the content with no flying, shooting or the like is any: take the first three.
fn numbers() -> Vec<u16> {
    f4x_battle::testutil::every_unit()
        .into_iter()
        .take(3)
        .collect()
}

#[test]
fn every_unit_of_the_facts_stands_on_a_square_of_its_side_and_the_attacker_moves_first() {
    let n = numbers();
    let f = facts(&[n[0], n[1]], &[n[2]]);
    let built = Battle::from_facts(&f);
    let b = &built.battle;
    assert_eq!(b.units.len(), 3);
    assert_eq!(
        built.fighters,
        vec![
            (Side::Attacker, 0),
            (Side::Attacker, 1),
            (Side::Defender, 0)
        ]
    );
    assert!(built.left_out.is_empty());
    let rules = &b.content.rules.battle.deployment;
    for (i, u) in b.units.iter().enumerate() {
        let (which, _) = built.fighters[i];
        assert_eq!(u.side, which);
        assert_eq!(u.source, Some(i), "a unit says which of the facts it is");
        let cells = deployment(rules, which == Side::Attacker, 2);
        assert!(
            cells.contains(&u.cell)
                || deployment(rules, which == Side::Attacker, 9).contains(&u.cell),
            "unit {i} stands on {:?}, which is no square of its side",
            u.cell
        );
    }
    let mut cells: Vec<_> = b.units.iter().map(|u| u.cell).collect();
    cells.sort();
    cells.dedup();
    assert_eq!(cells.len(), 3, "two units on one square");
    assert_eq!((b.attacker, b.defender), (A, D));
    assert_eq!(b.site, Some(SITE));
    assert_eq!(b.active, Side::Attacker);
}

#[test]
fn the_same_facts_give_the_same_battle() {
    let n = numbers();
    let f = facts(&[n[0], n[1]], &[n[2]]);
    assert_eq!(Battle::from_facts(&f).battle, Battle::from_facts(&f).battle);
    let mut other = f.clone();
    other.seed += 1;
    assert_ne!(
        Battle::from_facts(&f).battle.rng,
        Battle::from_facts(&other).battle.rng,
        "the seed is the facts' own"
    );
}

#[test]
fn a_city_in_the_facts_is_the_field_and_its_enchantments_are_the_battles() {
    let n = numbers();
    let mut f = facts(&[n[0]], &[n[2]]);
    let mut c = city();
    c.wall_of_fire = true;
    c.wall_of_darkness = true;
    c.warded_realms = vec![f4x_def::rules::Realm::Nature];
    f.ground.city = Some(c);
    let b = Battle::from_facts(&f).battle;
    assert!(b.map.is_city() && b.wall_of_fire && b.wall_of_darkness);
    assert_eq!(b.warded_realms.len(), 1);
    let rules = &b.content.rules.battle.deployment;
    assert!(
        city_deployment(rules, false, 1, false).contains(&b.units[1].cell),
        "the defender stands in the city"
    );
    let open = Battle::from_facts(&facts(&[n[0]], &[n[2]])).battle;
    assert!(!open.map.is_city() && !open.wall_of_fire);
}

#[test]
fn a_cloud_of_shadow_and_a_heavenly_light_and_an_eternal_night_put_up_what_they_say() {
    let n = numbers();
    let spell: SpellId = spell_id(1);
    let mut f = facts(&[n[0]], &[n[2]]);
    f.ground.city = Some(CityFacts {
        cloud_of_shadow: Some(spell),
        ..city()
    });
    let b = Battle::from_facts(&f).battle;
    assert!(b.has_field(Side::Defender, Field::Darkness));
    assert!(!b.has_field(Side::Attacker, Field::Darkness));

    f.ground.city = Some(CityFacts {
        heavenly_light: Some(spell),
        ..city()
    });
    f.eternal_night = Some(spell);
    let b = Battle::from_facts(&f).battle;
    assert!(b.has_field(Side::Defender, Field::TrueLight));
    assert!(
        !b.has_field(Side::Defender, Field::Darkness),
        "a city with Heavenly Light keeps the night out"
    );

    f.ground.city = Some(city());
    assert!(Battle::from_facts(&f)
        .battle
        .has_field(Side::Defender, Field::Darkness));
    f.ground.city = None;
    assert!(Battle::from_facts(&f)
        .battle
        .has_field(Side::Defender, Field::Darkness));
    f.eternal_night = None;
    assert!(!Battle::from_facts(&f)
        .battle
        .has_field(Side::Defender, Field::Darkness));
}

#[test]
fn a_wizard_of_the_facts_casts_with_what_the_facts_give_and_a_side_with_none_does_not() {
    let n = numbers();
    let mut f = facts(&[n[0]], &[n[2]]);
    f.attackers.caster = Some(CasterFacts {
        skill: 12,
        mana: HalfInt::from_int(40),
        range: 15,
        upkeep: HalfInt::from_int(0),
    });
    let b = Battle::from_facts(&f).battle;
    let caster = b.caster(Side::Attacker).expect("a wizard");
    assert_eq!(
        (caster.skill_left, caster.mana, caster.range),
        (12, HalfInt::from_int(40), 15)
    );
    assert!(b.caster(Side::Defender).is_none());
}

#[test]
fn on_the_sea_a_land_unit_with_no_ship_stays_out_and_the_fight_goes_on_without_it() {
    let n = numbers();
    let mut f = facts(&[n[0], n[1]], &[n[2]]);
    f.ground.terrain = Some(TerrainClass::Ocean);
    f.attackers.units[0].fights_at_sea = true;
    f.defenders.units[0].fights_at_sea = true;
    let built = Battle::from_facts(&f);
    assert_eq!(built.left_out, vec![(Side::Attacker, 1)]);
    assert_eq!(
        built.fighters,
        vec![(Side::Attacker, 0), (Side::Defender, 0)]
    );
    assert_eq!(built.battle.units.len(), 2);
}

#[test]
fn a_ship_that_cannot_move_on_land_is_no_fighter_there() {
    let n = numbers();
    let mut f = facts(&[n[0], n[1]], &[n[2]]);
    f.attackers.units[1].landlocked_ship = true;
    let built = Battle::from_facts(&f);
    assert_eq!(built.left_out, vec![(Side::Attacker, 1)]);
    assert_eq!(built.battle.units.len(), 2);
}

/// A unit of the facts that came back from the dead was made from what the facts kept for it, not
/// from the dead unit: whole, on a free square of its side, and the outcome says how.
#[test]
fn a_dead_unit_comes_back_as_the_facts_kept_for_it() {
    use f4x_battle::battlemagic::caster::SpellAim;
    use f4x_battle::battlemagic::wizard_cast::KnownSpell;
    use f4x_battle::Resurrection;
    let rules = &content().rules;
    let n = numbers();
    for (name, animated) in [("Raise Dead", false), ("Animate Dead", true)] {
        let spell = f4x_battle::testutil::battle_spells()
            .into_iter()
            .find(|&s| {
                use f4x_battle::battlemagic::spell_type::SpellType;
                let kind = SpellType::of(s, rules.spells.get(s));
                if animated {
                    matches!(kind, Some(SpellType::Animate))
                } else {
                    matches!(kind, Some(SpellType::Raise))
                }
            })
            .expect(name);
        let mut f = facts(&[104 /* high_men_spearmen */, n[1]], &[n[2]]);
        let mut made_undead = unit(104, Side::Attacker);
        made_undead.undead = true;
        f.attackers.units[0].revival = Some(Box::new(Revival {
            raised: unit(104, Side::Attacker),
            animated: made_undead,
        }));
        f.attackers.magic.spells = vec![KnownSpell {
            spell,
            cost: 1,
            cut: 0,
        }];
        f.attackers.caster = Some(CasterFacts {
            skill: 100,
            mana: HalfInt::from_int(1000),
            range: 10,
            upkeep: HalfInt::from_int(0),
        });
        let mut b = Battle::from_facts(&f).battle;
        b.start();
        let start = b.units[0].figures_start;
        {
            let u = &mut b.units[0];
            u.set_figures(0);
            u.status = f4x_battle::Status::Dead;
            u.damage_kinds = [4, 0, 0];
        }
        let casting = b.cast(spell, SpellAim::Unit(0), 0).expect(name);
        let _ = casting;
        let u = &b.units[0];
        assert_eq!(u.status, f4x_battle::Status::Active, "{name}");
        assert_eq!(u.undead, animated, "{name}");
        assert_eq!(
            u.figures,
            if animated {
                start
            } else {
                (start * rules.battle.spells.raise_dead_figures_percent).div_ceil(100)
            },
            "{name}"
        );
        let how = if animated {
            Resurrection::Animated
        } else {
            Resurrection::Raised
        };
        assert_eq!(u.resurrected, Some(how), "{name}");
        let out = b.outcome(rules);
        assert_eq!(out.unit(0).expect(name).resurrected, Some(how), "{name}");
    }
}
