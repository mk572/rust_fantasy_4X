//! Class 9: a battle built from facts alone.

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

fn unit(number: u16, side: Side) -> UnitFacts {
    let built = unit_as(number, side);
    UnitFacts {
        sheet: built.sheet().clone(),
        unit_id: built.unit_id.expect("a unit of the content"),
        figures: built.figures_start,
        lost: 0,
        weapon_quality: 0,
        race: None,
        hero_caster: false,
        hero_name: String::new(),
        casting: Default::default(),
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
        war_fields: Vec::new(),
    }
}

fn open_ground() -> GroundFacts {
    GroundFacts {
        ore: None,
        guarded_node: false,
        terrain: Some(TerrainClass::Grassland),
        feature: None,
        roads: [false; 9],
        rivers: [false; 9],
        enchanted_roads: false,
        city: None,
        node_aura: None,
        node_site: None,
        volcano: false,
        corrupted: false,
        frozen: false,
        frozen_by_owner: false,
        climate: 1,
    }
}

pub(crate) fn city() -> CityFacts {
    CityFacts {
        wards: Vec::new(),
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
        counter_magic: 0,
        siege_fields: Vec::new(),
        cover: Vec::new(),
        ground: Vec::new(),
        curses: Vec::new(),
        defenders_cast: None,
    }
}

pub(crate) fn facts(attackers: &[u16], defenders: &[u16]) -> BattleFacts {
    BattleFacts {
        computer_difficulty: None,
        computer_turns_percent: None,
        content: content(),
        settings: f4x_def::settings::GameSettings::default().rules,
        site: SITE,
        seed: 7,
        ground: open_ground(),
        eternal_night: None,
        evil_omens: false,
        evil_omens_sides: [false; 2],
        sky: Default::default(),
        attackers_flee_safely: false,
        taken_units_die: false,
        attackers: side(A, Side::Attacker, attackers),
        defenders: side(D, Side::Defender, defenders),
    }
}

pub(crate) fn numbers() -> Vec<u16> {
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
    let rules = &b.content.rules.battle;
    assert!(
        city_deployment(&rules.deployment, &rules.city_wall, false, 1, false)
            .contains(&b.units[1].cell),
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

#[test]
fn crusade_lifts_the_normal_units_of_its_wizard_but_not_their_undead_nor_the_foe() {
    let n = numbers();
    let rules = &content().rules;
    let cap = |b: &Battle, i: usize| {
        let id = b.units[i].unit_id.expect("a unit of the content");
        let path = rules.units.get(id).level_path.expect("a unit with levels");
        rules.level_paths.get(path).level_count().saturating_sub(1)
    };
    let mut f = facts(&[n[0], n[1]], &[n[2]]);
    f.attackers.units[1].undead = true;
    let plain = Battle::from_facts(&f).battle;
    f.attackers.wizard = WizardSheet {
        globals: vec![spell_id(157 /* crusade */)],
        ..Default::default()
    };
    let held = Battle::from_facts(&f).battle;
    let lift = rules.config.spell_effects.crusade_levels;
    assert!(lift > 0, "Crusade lifts by no level");
    for i in 0..plain.units.len() {
        let fighters = Battle::from_facts(&f).fighters;
        let (which, k) = fighters[i];
        let lifted = which == Side::Attacker && !f.attackers.units[k].undead;
        let kind = rules
            .units
            .get(plain.units[i].unit_id.expect("a unit"))
            .kind;
        let normal = kind.is_normal() || kind == f4x_def::rules::UnitKind::Hero;
        let expected = if lifted && normal {
            (plain.units[i].level() + lift).min(cap(&plain, i))
        } else {
            plain.units[i].level()
        };
        assert_eq!(held.units[i].level(), expected, "unit {i} ({which:?})");
    }
    assert!(
        (0..held.units.len()).any(|i| held.units[i].level() > plain.units[i].level()),
        "no unit of the three was lifted: the test shows nothing"
    );
}

fn levels(f: &BattleFacts) -> Vec<usize> {
    Battle::from_facts(f)
        .battle
        .units
        .iter()
        .map(|u| u.level())
        .collect()
}

fn last_level(f: &BattleFacts, unit: usize) -> usize {
    let rules = &content().rules;
    let id = f.attackers.units[unit].unit_id;
    let path = rules.units.get(id).level_path.expect("a unit with levels");
    rules.level_paths.get(path).level_count().saturating_sub(1)
}

#[test]
fn heroism_lifts_a_low_unit_to_the_level_of_the_rules_and_no_higher_one_down() {
    let n = numbers();
    let rules = &content().rules;
    let lifted = rules.config.renown.heroism_level;
    let mut f = facts(&[n[0]], &[n[2]]);
    let cap = last_level(&f, 0);
    assert!(lifted > 0 && cap > 0, "the rules lift nothing");
    let plain = levels(&f);
    f.attackers.units[0]
        .sheet
        .enchantments
        .push(spell_id(129 /* heroism */));
    assert_eq!(levels(&f)[0], lifted.min(cap), "from level {}", plain[0]);
    f.attackers.units[0].sheet.xp = u32::MAX / 2;
    let high = levels(&f)[0];
    f.attackers.units[0].sheet.enchantments.clear();
    assert_eq!(levels(&f)[0], high);
}

#[test]
fn warlord_lifts_the_units_of_its_wizard_by_a_level_and_no_other() {
    let n = numbers();
    let rules = &content().rules;
    let mut f = facts(&[n[0], n[1]], &[n[2]]);
    f.attackers.units[1].undead = true;
    let plain = levels(&f);
    f.attackers.wizard = WizardSheet {
        retorts: vec![rules.retorts.id_numbered(1 /* warlord */).expect("Warlord")],
        ..Default::default()
    };
    let held = levels(&f);
    for k in 0..2 {
        assert_eq!(held[k], (plain[k] + 1).min(last_level(&f, k)), "unit {k}");
    }
    assert_eq!(held[2], plain[2], "the other side has no Warlord");
}

#[test]
fn evil_omens_raises_what_a_unit_pays_only_for_the_sides_the_facts_name() {
    let n = numbers();
    let mut f = facts(&[n[0]], &[n[2]]);
    f.evil_omens = true;
    f.evil_omens_sides = [false, true];
    let b = Battle::from_facts(&f).battle;
    let rules = &b.content.rules;
    let omened = &rules.config.spell_effects.evil_omens_realms;
    let (_, def) = rules
        .spells
        .iter()
        .find(|(_, d)| d.cost >= 20 && omened.contains(&d.realm))
        .expect("a spell Evil Omens touches");
    assert_eq!(b.unit_spell_cost(def, Side::Attacker), def.cost as i32);
    assert!(b.unit_spell_cost(def, Side::Defender) > def.cost as i32);
}

#[test]
fn a_unit_that_goes_under_in_the_battle_gets_the_gift_and_loses_its_wings() {
    use f4x_def::rules::effects::Effect;
    use f4x_def::rules::unit_flag::UnitFlag;
    use f4x_def::rules::Ability;
    let c = warlord();
    let (mark, gift, lost) = (c.rules.abilities.iter())
        .find_map(|(a, d)| {
            let gift = d.on_ground.clone()?;
            let lost = gift.effects.iter().find_map(|r| match r.effect {
                Effect::RevokeAbility(lost) => Some(lost),
                _ => None,
            })?;
            Some((a, gift, lost))
        })
        .expect("a gift that takes an ability");
    let given: Vec<Ability> = (gift.effects.iter())
        .filter_map(|r| match r.effect {
            Effect::GrantAbility(a) => Some(a),
            _ => None,
        })
        .collect();
    let spell = (c.rules.spells.iter())
        .find(|(_, d)| {
            (d.effects.iter())
                .any(|r| matches!(r.effect, Effect::GrantAbility(a) if gift.with.contains(&a)))
        })
        .map(|(s, _)| s)
        .expect("a spell that takes a unit under");
    let mut f = facts(&[numbers()[0]], &[numbers()[2]]);
    f.content = c.clone();
    f.attackers.units[0].sheet.abilities.extend([mark, lost]);
    let mut battle = Battle::from_facts(&f).battle;
    assert!(battle.units[0].has(lost));
    assert!(battle.units[0].flags.contains(UnitFlag::Flies));
    battle.enchant_unit(0, spell, f4x_def::id::PlayerId(0), &[], &gift.with);
    let under = &battle.units[0];
    assert!(!under.has(lost) && !under.flags.contains(UnitFlag::Flies));
    assert!(given.iter().all(|&a| under.has(a)));
    battle.units[0].lasting_mut().clear();
    assert!(battle.units[0].has(lost), "it comes up again");
}

#[test]
fn a_fate_that_asks_for_more_saves_makes_every_resistance_roll_harder() {
    use f4x_def::rules::effects::Effect;
    use f4x_def::rules::stats::Stat;
    let c = warlord();
    let fate = (c.rules.spells.iter())
        .find(|(_, d)| {
            (d.effects.iter()).any(|r| {
                matches!(
                    r.effect,
                    Effect::Modify {
                        stat: Stat::SaveRolls,
                        ..
                    }
                )
            })
        })
        .map(|(s, _)| s)
        .expect("a spell that asks for more saves");
    let failures = |kept: bool| {
        let mut f = facts(&[numbers()[0]], &[numbers()[2]]);
        f.content = c.clone();
        if kept {
            f.attackers.wizard.globals.push(fate);
        }
        let mut battle = Battle::from_facts(&f).battle;
        let even = c.rules.battle.resistance_die / 2 - battle.units[1].own_resistance;
        (0..2000)
            .filter(|_| battle.resist_fails(1, None, even))
            .count()
    };
    assert!(failures(true) > failures(false) * 5 / 4);
}

fn gift_of(
    ability: &f4x_def::rules::AbilityDef,
) -> (Vec<f4x_def::rules::stats::Modifier>, Vec<u16>) {
    use f4x_def::rules::effects::Effect;
    let gift = ability.on_ground.as_ref().expect("a gift");
    let mods = f4x_def::rules::stats::passive_modifiers(
        &gift.effects,
        f4x_def::rules::stats::Source::Ability(f4x_def::rules::Ability::new(ability.num)),
    );
    let grants = gift
        .effects
        .iter()
        .filter_map(|r| match r.effect {
            Effect::GrantAbility(a) => Some(a.num()),
            _ => None,
        })
        .collect();
    (mods, grants)
}

#[test]
fn an_ability_with_a_ground_gift_gives_it_on_that_ground_only() {
    let c = content();
    let n = numbers();
    for (_, ability) in c
        .rules
        .abilities
        .iter()
        .filter(|(_, a)| a.on_ground.is_some())
    {
        let gift = ability.on_ground.as_ref().expect("a gift");
        let (mods, grants) = gift_of(ability);
        let mark = f4x_def::rules::Ability::new(ability.num);
        let fight = |sea: bool, node: Option<f4x_def::rules::Realm>| {
            let mut f = facts(&[n[0]], &[n[2]]);
            f.attackers.units[0].sheet.abilities.push(mark);
            f.attackers.units[0].fights_at_sea = true;
            f.defenders.units[0].fights_at_sea = true;
            if sea {
                f.ground.terrain = Some(TerrainClass::Ocean);
            }
            f.ground.node_site = node;
            let built = Battle::from_facts(&f);
            built.battle.units[0].standing_sheet().into_owned()
        };
        let plain = fight(false, None);
        let gets = |sheet: &f4x_battle::Sheet| {
            mods.iter().all(|m| sheet.modifiers.contains(m))
                && grants
                    .iter()
                    .all(|&g| sheet.abilities.contains(&f4x_def::rules::Ability::new(g)))
        };
        assert!(
            mods.is_empty() || !gets(&plain),
            "{}: the gift is given on open land",
            ability.id
        );
        if gift.sea {
            assert!(gets(&fight(true, None)), "{}: no gift at sea", ability.id);
        }
        if let Some(realm) = gift.node {
            assert!(
                gets(&fight(false, Some(realm))),
                "{}: no gift at its node",
                ability.id
            );
        }
    }
}

pub(crate) fn warlord() -> std::sync::Arc<f4x_def::content::Content> {
    std::sync::Arc::new(load_warlord())
}

/// Warlord's content with one walking unit stripped of its abilities, for what is told of a unit without any:
/// a mod need not have one.
pub(crate) fn warlord_with_a_bare_unit() -> std::sync::Arc<f4x_def::content::Content> {
    use f4x_def::rules::{MovementType, Stat, UnitKind};
    let mut content = load_warlord();
    let rules = &content.rules;
    let plainest = |u: &f4x_def::rules::UnitDef| {
        u.kind == UnitKind::Normal
            && u.movement == MovementType::Walking
            && u.stats.get(&Stat::Melee).is_some_and(|m| m.floor() > 0)
            && (u.abilities.iter()).all(|&a| rules.abilities.get(a).flags.is_empty())
    };
    let (_, found) = (rules.units.iter())
        .find(|(_, u)| plainest(u))
        .expect("a walking unit whose abilities set no flag");
    let number = found.num;
    let bare = content.rules.units.by_num_mut(number).expect("it is there");
    bare.abilities.clear();
    bare.flags = Default::default();
    std::sync::Arc::new(content)
}

fn load_warlord() -> f4x_def::content::Content {
    f4x_def::testdir::modded("warlord").copy_to_change()
}

#[test]
fn the_buildings_of_a_city_put_up_their_spells_and_cover_for_its_defender() {
    use f4x_def::rules::Ability;
    let content = warlord();
    let n: Vec<u16> = f4x_battle::testutil::every_unit()
        .into_iter()
        .filter(|&u| content.rules.units.id_numbered(u).is_some())
        .take(3)
        .collect();
    let (mut fields, mut everyone, mut inside) = (0, 0, 0);
    for (_, def) in content.rules.buildings.iter() {
        let spells: Vec<SpellId> = def
            .siege_spells
            .iter()
            .copied()
            .filter(|&s| Field::of(content.rules.spells.try_get(s).expect("a spell")).is_some())
            .collect();
        if spells.is_empty() && def.cover.is_empty() {
            continue;
        }
        let mut f = facts(&[n[0]], &[n[1], n[2]]);
        f.content = content.clone();
        f.ground.city = Some(CityFacts {
            siege_fields: spells.clone(),
            cover: def.cover.clone(),
            ..city()
        });
        let mut b = Battle::from_facts(&f).battle;
        for &spell in &spells {
            let field =
                Field::of(content.rules.spells.try_get(spell).expect("a spell")).expect("a field");
            assert!(
                b.dispel_difficulty_of(spell, D) > 0,
                "{} is dispelled with some difficulty",
                def.id
            );
            assert!(b.has_field(Side::Defender, field), "{}", def.id);
            assert!(!b.has_field(Side::Attacker, field), "{}", def.id);
            fields += 1;
        }
        for cover in &def.cover {
            let granted = Ability::new(cover.grant.num());
            if !cover.inside {
                for u in b.units.iter().filter(|u| u.side == Side::Defender) {
                    assert!(u.has(granted), "{}", def.id);
                }
                assert!(!b.units[0].has(granted), "{}", def.id);
                everyone += 1;
                continue;
            }
            let (home, away) = (1, 0);
            assert!(b.map.in_city_area(b.units[home].cell), "{}", def.id);
            assert!(!b.map.in_city_area(b.units[away].cell), "{}", def.id);
            assert!(b.city_cover_abilities(away).is_empty());
            assert_eq!(b.city_cover_abilities(home), vec![granted], "{}", def.id);
            let mut with = b.units[home].sheet().abilities.clone();
            with.push(granted);
            let theirs = f4x_def::rules::immunity::Immunities::of(&with, &[], &content.rules);
            assert_eq!(b.shot_of(away, home).1.immunities, theirs, "{}", def.id);
            let outside = b.units[away].cell;
            let inner = std::mem::replace(&mut b.units[home].cell, outside);
            assert!(b.city_cover_abilities(home).is_empty(), "{}", def.id);
            b.units[home].cell = inner;
            if let Some((has, then)) = cover.instead {
                b.units[home]
                    .sheet_mut()
                    .abilities
                    .push(Ability::new(has.num()));
                assert_eq!(
                    b.city_cover_abilities(home),
                    vec![Ability::new(then.num())],
                    "{}",
                    def.id
                );
            }
            inside += 1;
        }
    }
    assert!(
        fields > 0 && everyone > 0 && inside > 0,
        "{fields} {everyone} {inside}"
    );
}

#[test]
fn the_ground_of_a_city_battle_is_what_its_buildings_make_of_it() {
    let content = f4x_def::testdir::shipped_base();
    let n: Vec<u16> = f4x_battle::testutil::every_unit()
        .into_iter()
        .filter(|&u| content.rules.units.id_numbered(u).is_some())
        .take(2)
        .collect();
    let mut turned = 0;
    for (_, def) in content.rules.buildings.iter() {
        if def.ground.is_empty() {
            continue;
        }
        let mut f = facts(&[n[0]], &[n[1]]);
        f.ground.city = Some(city());
        let plain = Battle::from_facts(&f).battle;
        f.ground.city = Some(CityFacts {
            ground: def.ground.clone(),
            ..city()
        });
        let b = Battle::from_facts(&f).battle;
        let mut laid = plain.map.clone();
        laid.lay_city_ground(&def.ground);
        let (x0, y0, size) = b.map.city_bounds();
        let squares =
            (y0 - 3..y0 + size + 3).flat_map(|y| (x0 - 3..x0 + size + 3).map(move |x| (x, y)));
        for p in squares {
            assert_eq!(
                (b.map.is_cliff(p), b.map.is_flooded(p)),
                (laid.is_cliff(p), laid.is_flooded(p)),
                "{} {p:?}",
                def.id
            );
            turned += usize::from(b.map.is_cliff(p) || b.map.is_flooded(p));
        }
    }
    assert!(turned > 0, "the content turns some ground");
}

#[test]
fn a_unit_whose_ability_is_taken_away_loses_its_flags_too() {
    use f4x_def::rules::effects::Effect;
    use f4x_def::rules::MovementType;
    let content = warlord_with_a_bare_unit();
    let rules = &content.rules;
    let (bare, _) = (rules.units.iter())
        .find(|(_, u)| u.abilities.is_empty() && u.movement == MovementType::Walking)
        .expect("a unit without abilities");
    let mut taken = 0;
    for (spell, def) in rules.spells.iter() {
        for rule in &def.effects {
            let Effect::RevokeAbility(ability) = rule.effect else {
                continue;
            };
            for &flag in &rules.abilities.get(ability).flags {
                let mut f = facts(&[bare.num()], &[bare.num()]);
                f.content = content.clone();
                let mut b = Battle::from_facts(&f).battle;
                b.units[0].grant(ability);
                assert!(b.units[0].flag(flag), "{flag:?} is given");
                b.units[0].lasting_mut().push(f4x_battle::unit::Lasting {
                    spell,
                    caster: D,
                    mods: Vec::new(),
                    grants: Vec::new(),
                });
                assert!(!b.units[0].flag(flag), "{} takes {flag:?} away", def.id);
                taken += 1;
            }
        }
    }
    assert!(taken > 0);
}

#[test]
fn a_shot_that_needs_the_ground_is_thrown_without_ammunition_elsewhere() {
    use f4x_def::rules::damage_type::RangedKind;
    use f4x_def::rules::{Ability, Stat};
    let c = warlord();
    let (mark, gift) = (c.rules.abilities.iter())
        .find_map(|(a, d)| {
            Some((
                a,
                d.on_ground.clone().filter(|g| g.shots_need_it.is_some())?,
            ))
        })
        .expect("an ability whose shots need the ground");
    let def = (c.rules.units.defs().iter())
        .find(|u| u.abilities.contains(&mark))
        .expect("a unit with it");
    let fight = |sea: bool, more: Option<Ability>| {
        let mut f = facts(&[numbers()[0]], &[numbers()[2]]);
        f.content = c.clone();
        for (i, side) in [&mut f.attackers, &mut f.defenders].into_iter().enumerate() {
            let which = if i == 0 {
                Side::Attacker
            } else {
                Side::Defender
            };
            let id = c.rules.units.id_numbered(def.num).expect("the unit");
            let built = f4x_battle::BattleUnit::from_def(&c.rules, id, which);
            side.units[0].unit_id = id;
            side.units[0].figures = built.figures_start;
            side.units[0].sheet = built.sheet().clone();
            side.units[0].sheet.abilities.extend(more);
            side.units[0].fights_at_sea = true;
        }
        if sea {
            f.ground.terrain = Some(TerrainClass::Ocean);
        }
        Battle::from_facts(&f).battle.units[0].clone()
    };
    let shot = def.stat(Stat::Ranged) as i32;
    assert!(shot > 0);
    let with = Ability::new(gift.with[0].num());
    for under_water in [fight(true, None), fight(false, Some(with))] {
        assert_ne!(under_water.ranged_kind, RangedKind::None);
        assert_eq!(under_water.standing_sheet().number(Stat::Ranged), shot);
        assert!(under_water.ammo > 0);
    }
    let above = fight(false, None);
    assert_eq!(above.ranged_kind, RangedKind::None);
    assert_eq!((above.own_ranged, above.ammo), (0, 0));
    assert_eq!(
        above.standing_sheet().number(Stat::Thrown),
        def.stat(Stat::Thrown) as i32 + shot
    );
    assert!(above
        .thrown_combatant(&c.rules, false, f4x_battle::FieldBonus::default())
        .is_some());
}

#[test]
fn a_cover_of_a_city_brings_the_numbers_of_its_ability_too() {
    use f4x_def::rules::stats::{compute, Stat};
    use f4x_def::rules::weapon::ability_modifiers;
    use f4x_def::rules::Ability;
    let content = f4x_def::testdir::modded("more_stuff").clone();
    let rules = &content.rules;
    let throws = 45 /* barbarian_berserkers */;
    let throws_not = 104 /* high_men_spearmen */;
    let of = |cover: Vec<_>, unit: u16| {
        let mut f = facts(&[throws_not], &[unit]);
        f.content = content.clone();
        f.ground.city = Some(CityFacts { cover, ..city() });
        let b = Battle::from_facts(&f).battle;
        let u = b.units.iter().find(|u| u.side == Side::Defender);
        let u = u.expect("the defender");
        [u.own_melee, u.own_defense, u.own_thrown]
    };
    let mut seen = 0;
    for (_, def) in rules.buildings.iter() {
        for cover in def.cover.iter().filter(|c| !c.inside) {
            let granted = Ability::new(cover.grant.num());
            for unit in [throws, throws_not] {
                let bearer = &rules.units.by_num(unit).expect("it is there").abilities;
                let mods = ability_modifiers(granted, bearer, rules);
                seen += mods.len();
                let mut expected = of(Vec::new(), unit);
                for (n, stat) in expected
                    .iter_mut()
                    .zip([Stat::Melee, Stat::Defense, Stat::Thrown])
                {
                    *n += compute(stat, 0, &mods);
                }
                assert_eq!(of(vec![cover.clone()], unit), expected, "{} {unit}", def.id);
            }
        }
    }
    assert!(seen > 0, "a cover with numbers");
}
