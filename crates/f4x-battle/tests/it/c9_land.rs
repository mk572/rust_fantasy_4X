//! Class 9: the land a battle is fought on (`battle.ron`, `ground`), as Warlord sets it.

use std::sync::{Arc, OnceLock};

use f4x_battle::battle::facts::{BattleFacts, CityFacts};
use f4x_battle::battle::{Battle, BattleCommand};
use f4x_battle::battlemagic::field::Field;
use f4x_battle::map::{Mover, Pos, GRID_H, GRID_W, STRUCTURE};
use f4x_battle::{BattleUnit, Side};
use f4x_def::content::Content;
use f4x_def::half_int::HalfInt;
use f4x_def::map::TerrainClass;
use f4x_def::rules::battle_ground::{
    CurseKind, GroundRules, Harm, Laid, LandScenery, Scenery, SceneryLay, SiegeCurse, SiegeCurses,
    SiteIs, SiteLand, Spares,
};
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::{BattleGround, CityGround, GroundKind, UnitId, UnitKind};
use strum::IntoEnumIterator;

use crate::c9_facts::{city, facts, warlord_with_a_bare_unit};

const HERE: Pos = (9, 6);

pub(crate) fn content() -> Arc<Content> {
    static CONTENT: OnceLock<Arc<Content>> = OnceLock::new();
    CONTENT.get_or_init(warlord_with_a_bare_unit).clone()
}

fn ground() -> GroundRules {
    content().rules.battle.ground.clone()
}

/// The numbers of units of the content for which this holds.
pub(crate) fn units(wanted: impl Fn(&BattleUnit) -> bool) -> Vec<u16> {
    let content = content();
    let all = content.rules.units.iter();
    all.filter(|(_, d)| d.kind != UnitKind::Hero && d.kind != UnitKind::Ship)
        .filter(|&(id, _)| {
            let mut u = BattleUnit::from_def(&content.rules, id, Side::Attacker);
            u.bind(&content);
            wanted(&u)
        })
        .map(|(_, d)| d.num)
        .collect()
}

pub(crate) fn plain() -> u16 {
    let flags: Vec<UnitFlag> = UnitFlag::iter().collect();
    units(|u| u.own_melee > 0 && !flags.iter().any(|&f| u.flag(f)) && u.abilities.is_empty())[0]
}

/// The facts with the units of Warlord's own content.
pub(crate) fn warlord_facts(attackers: &[u16], defenders: &[u16]) -> BattleFacts {
    let content = content();
    let base = crate::c9_facts::numbers();
    let stand_ins = |n: &[u16]| vec![base[0]; n.len()];
    let mut f = facts(&stand_ins(attackers), &stand_ins(defenders));
    for (side, numbers) in [(&mut f.attackers, attackers), (&mut f.defenders, defenders)] {
        for (u, &number) in side.units.iter_mut().zip(numbers) {
            let id: UnitId = content.rules.units.id_numbered(number).expect("a unit");
            let built = BattleUnit::from_def(&content.rules, id, Side::Attacker);
            u.sheet = built.sheet().clone();
            u.unit_id = id;
            u.figures = built.figures_start;
            u.realm = built.realm;
        }
    }
    f.content = content;
    f
}

pub(crate) fn on(land: SiteLand, seed: u64) -> BattleFacts {
    let mut f = warlord_facts(&[plain()], &[plain()]);
    f.seed = seed;
    f.ground.terrain = land.class;
    f.ground.volcano = land.volcano;
    f.ground.rivers[4] = land.river;
    f.ground.corrupted = land.corrupted;
    f.ground.frozen = land.frozen;
    f.ground.frozen_by_owner = land.frozen_by_owner;
    f.ground.climate = land.climate;
    if land.city {
        let moats = f.content.rules.buildings.iter().find_map(|(_, d)| {
            let wet = |g: &CityGround| g.kind == GroundKind::Water;
            d.ground.iter().any(wet).then(|| d.ground.clone())
        });
        f.ground.city = Some(CityFacts {
            ground: moats.expect("a building with a moat"),
            ..city()
        });
    }
    f
}

/// A land the rule is about.
fn land_of(at: &SiteIs) -> SiteLand {
    let classes = [
        TerrainClass::Ocean,
        TerrainClass::Grassland,
        TerrainClass::Forest,
        TerrainClass::Hills,
        TerrainClass::Mountains,
        TerrainClass::Swamp,
        TerrainClass::Desert,
        TerrainClass::Tundra,
        TerrainClass::SorceryNode,
        TerrainClass::NatureNode,
        TerrainClass::ChaosNode,
    ];
    let class = classes
        .into_iter()
        .find(|c| {
            (at.class.is_empty() && *c != TerrainClass::Ocean || at.class.contains(c))
                && !at.not_class.contains(c)
        })
        .expect("a class");
    let land = SiteLand {
        class: Some(class),
        volcano: at.volcano.unwrap_or(false),
        river: at.river.unwrap_or(false),
        corrupted: at.corrupted.unwrap_or(false),
        city: at.city.unwrap_or(false),
        frozen: at.frozen.unwrap_or(false),
        frozen_by_owner: at.frozen_by_owner.unwrap_or(false),
        climate: at.climate.first().copied().unwrap_or(0),
    };
    assert!(at.holds(&land), "{at:?} {land:?}");
    land
}

fn squares() -> impl Iterator<Item = Pos> {
    (0..GRID_H).flat_map(|y| (0..GRID_W).map(move |x| (x, y)))
}

fn laid(b: &Battle) -> Vec<(Pos, Laid)> {
    squares()
        .filter_map(|p| Some((p, b.map.laid(p)?)))
        .collect()
}

#[test]
fn every_change_of_the_ground_shows_on_the_land_it_is_about_and_spares_what_it_says() {
    let rules = ground();
    assert!(!rules.turns.is_empty());
    for turn in &rules.turns {
        let land = land_of(&turn.at);
        // What a later rule makes of the square again is that rule's.
        let mut seen = 0;
        for seed in 0..6 {
            let b = Battle::from_facts(&on(land, seed)).battle;
            for (p, kind) in laid(&b) {
                assert!(!b.map.is_ship_deck(p));
                if Some(kind) == turn.to {
                    seen += 1;
                }
                if turn.spares != Spares::Nothing && Some(kind) == turn.to {
                    let others = rules.turns.iter().any(|t| {
                        t.to == turn.to && t.spares == Spares::Nothing && t.at.holds(&land)
                    });
                    assert!(others || p != STRUCTURE, "{turn:?}");
                }
                if turn.spares == Spares::Start && Some(kind) == turn.to {
                    assert!(b.units.iter().all(|u| u.cell != p), "{turn:?}");
                }
            }
        }
        let undone = rules
            .turns
            .iter()
            .any(|t| t.at.holds(&land) && t.percent == 100 && t.to != turn.to);
        assert!(seen > 0 || undone, "{turn:?} shows nowhere");
    }
}

#[test]
fn a_land_no_rule_is_about_stays_as_it_is_laid_out() {
    let rules = ground();
    let land = SiteLand {
        class: Some(TerrainClass::Desert),
        ..SiteLand::default()
    };
    if rules.turns.iter().any(|t| t.at.holds(&land)) {
        return;
    }
    assert!(laid(&Battle::from_facts(&on(land, 1)).battle).is_empty());
}

/// A battle with a unit of each number on `HERE`, which is made of this ground.
fn standing_on(number: u16, land: SiteLand, kind: Option<Laid>, seed: u64) -> Battle {
    let mut f = on(land, seed);
    let own = warlord_facts(&[number], &[plain()]);
    f.attackers = own.attackers;
    let mut b = Battle::from_facts(&f).battle;
    b.units[0].cell = HERE;
    b.map.lay(HERE, None);
    b.map.lay(HERE, kind);
    b.note_invisibility();
    b
}

fn laid_as(ground: BattleGround) -> Option<Laid> {
    match ground {
        BattleGround::Rocks => Some(Laid::Rocks),
        BattleGround::Ice => Some(Laid::Ice),
        BattleGround::Swamp => Some(Laid::Bog),
        BattleGround::Sand => Some(Laid::Sand),
        _ => None,
    }
}

pub(crate) fn end_turn(b: &mut Battle) {
    b.apply(BattleCommand::EndTurn).expect("a turn ends");
}

pub(crate) fn desert() -> SiteLand {
    SiteLand {
        class: Some(TerrainClass::Grassland),
        ..SiteLand::default()
    }
}

#[test]
fn a_unit_on_ground_it_knows_fights_better_and_one_of_a_tactician_better_still() {
    let content = content();
    let rules = ground();
    let tactician = content
        .rules
        .retorts
        .iter()
        .find_map(|(r, d)| Some((r, d.tactics.clone()?)))
        .expect("a retort with tactics");
    let mut checked = 0;
    for home in &rules.home {
        for &on_it in &home.on {
            let Some(kind) = laid_as(on_it) else { continue };
            let number = units(|u| u.flag(home.flag) && !u.flag(UnitFlag::Flies))[0];
            let mut b = standing_on(number, desert(), Some(kind), 1);
            let here = b.field_bonus_for(&b.units[0]);
            let mut away = b.clone();
            away.map.lay(HERE, None);
            let there = away.field_bonus_for(&away.units[0]);
            assert_eq!(here.defense - there.defense, rules.home_bonus.defense);
            assert_eq!(here.to_hit - there.to_hit, rules.home_bonus.hit_percent);
            b.wizards[Side::Attacker.index()].retorts.push(tactician.0);
            b.note_invisibility();
            let better = b.field_bonus_for(&b.units[0]);
            assert_eq!(
                better.defense - there.defense,
                tactician.1.home_bonus.defense
            );
            for &flag in &tactician.1.home_gives {
                assert!(b.units[0].flag(flag), "{flag:?} on {on_it:?}");
            }
            checked += 1;
        }
    }
    assert!(checked > 0);
    for &(with, gives) in &tactician.1.gives {
        let Some(&number) = units(|u| u.flag(with) && !u.flag(gives)).first() else {
            continue;
        };
        let mut b = standing_on(number, desert(), None, 1);
        assert!(!b.units[0].flag(gives));
        b.wizards[Side::Attacker.index()].retorts.push(tactician.0);
        b.note_invisibility();
        assert!(b.units[0].flag(gives), "{with:?} gives {gives:?}");
    }
}

#[test]
fn a_tactician_costs_the_defenders_their_first_turn_unless_they_are_warned() {
    let content = content();
    let (retort, tactics) = content
        .rules
        .retorts
        .iter()
        .find_map(|(r, d)| Some((r, d.tactics.clone()?)))
        .expect("a retort with tactics");
    let first_turn = |change: &dyn Fn(&mut BattleFacts)| {
        let mut f = on(desert(), 3);
        f.attackers.wizard.retorts.push(retort);
        change(&mut f);
        let mut b = Battle::from_facts(&f).battle;
        end_turn(&mut b);
        assert_eq!(b.active, Side::Defender);
        let lost = b.units[1].moves_left == 0;
        end_turn(&mut b);
        end_turn(&mut b);
        assert!(b.units[1].moves_left > 0, "only the first turn is lost");
        lost
    };
    assert!(first_turn(&|_| {}));
    assert!(!first_turn(&|f| f.attackers.wizard.retorts.clear()));
    assert!(!first_turn(&|f| f.defenders.wizard.retorts.push(retort)));
    assert!(!first_turn(&|f| f.ground.guarded_node = true));
    assert!(!first_turn(&|f| {
        f.ground.city = Some(CityFacts {
            fortress: true,
            ..city()
        })
    }));
    for &spell in &tactics.spells_warn {
        assert!(!first_turn(&|f| f.defenders.units[0]
            .sheet
            .enchantments
            .push(spell)));
    }
    if let Some(most) = tactics.power_warns_above {
        for (a, def) in content.rules.abilities.iter().filter(|(_, d)| d.power > 0) {
            let lost = first_turn(&|f| f.defenders.units[0].sheet.abilities.push(a));
            assert_eq!(lost, def.power <= most, "{}", def.id);
        }
    }
}

#[test]
fn harmful_ground_hurts_who_ends_a_turn_on_it_but_not_who_is_proof_against_it() {
    let rules = ground();
    let mut kinds = 0;
    for hazard in &rules.hazards {
        if matches!(hazard.harm, Harm::Lost { .. }) {
            continue;
        }
        let land = land_of(&hazard.at);
        let kind = hazard
            .laid
            .or_else(|| hazard.ground.iter().find_map(|&g| laid_as(g)));
        let hurt = |number: u16| {
            (0..40)
                .filter(|&seed| {
                    let mut b = standing_on(number, land, kind, seed);
                    end_turn(&mut b);
                    b.units[0].lost() > 0 || !b.units[0].is_active()
                })
                .count()
        };
        assert!(hurt(plain()) > 0, "{hazard:?}");
        let proof = |f: UnitFlag| units(|u| u.flag(f) && u.own_melee > 0);
        for &flag in &hazard.spares {
            let number = proof(flag)[0];
            let others: Vec<_> = rules
                .hazards
                .iter()
                .filter(|h| h.laid == hazard.laid && h.at == hazard.at)
                .collect();
            if others.iter().all(|h| h.spares.contains(&flag)) {
                assert_eq!(hurt(number), 0, "{flag:?} {hazard:?}");
            }
        }
        kinds += 1;
    }
    assert!(kinds > 0);
}

#[test]
fn a_maze_holds_who_ends_a_turn_in_its_woods_and_lets_it_go_again() {
    let rules = ground();
    let (hazard, percent, out) = rules
        .hazards
        .iter()
        .find_map(|h| match h.harm {
            Harm::Lost {
                percent,
                out_percent,
            } => Some((h, percent, out_percent)),
            _ => None,
        })
        .expect("a maze");
    let land = land_of(&hazard.at);
    let tries = 300;
    let (mut held, mut freed) = (0, 0);
    for seed in 0..tries {
        let mut b = Battle::from_facts(&on(land, seed)).battle;
        let Some(woods) = squares().find(|&p| hazard.ground.contains(&b.ground_at(p))) else {
            continue;
        };
        b.units[0].cell = woods;
        end_turn(&mut b);
        if !b.units[0].lost_in_woods {
            continue;
        }
        held += 1;
        end_turn(&mut b);
        if b.units[0].lost_in_woods {
            assert_eq!(b.units[0].moves_left, 0, "it cannot leave");
        } else {
            assert!(b.units[0].moves_left > 0);
            freed += 1;
        }
    }
    let share = |n: u32, of: u32| n as f32 * 100.0 / of as f32;
    let near = |got: f32, want: u32| (got - want as f32).abs() < 15.0;
    assert!(near(share(held, tries as u32), percent), "{held} held");
    assert!(near(share(freed, held), out), "{freed} of {held} freed");
}

#[test]
fn creatures_of_the_water_mend_on_wet_ground() {
    let content = content();
    let mut checked = 0;
    for spring in &ground().springs {
        for &unit in &spring.units {
            let number = content.rules.units.get(unit).num;
            for on in spring.on.iter().filter(|o| o.at == SiteIs::default()) {
                let Some(kind) = laid_as(on.ground) else {
                    continue;
                };
                let mut b = standing_on(number, desert(), Some(kind), 1);
                let hurt = on.heals + 2;
                b.units[0].set_lost(hurt);
                end_turn(&mut b);
                end_turn(&mut b);
                assert_eq!(b.units[0].lost(), hurt - on.heals, "{on:?}");
                checked += 1;
            }
        }
    }
    assert!(checked > 0);
}

#[test]
fn the_curses_of_a_city_fall_on_its_attackers_as_often_as_the_building_says() {
    let content = content();
    let battles = 60;
    let army = 6;
    let mut checked = 0;
    for (_, def) in content.rules.buildings.iter() {
        let Some(curses) = &def.siege_curses else {
            continue;
        };
        let number = plain();
        let mut touched = 0;
        for seed in 0..battles {
            let mut f = warlord_facts(&vec![number; army], &[number]);
            f.seed = seed;
            let clean = Battle::from_facts(&{
                let mut f = f.clone();
                f.ground.city = Some(city());
                f
            })
            .battle;
            f.ground.city = Some(CityFacts {
                curses: vec![curses.clone()],
                ..city()
            });
            let b = Battle::from_facts(&f).battle;
            for (now, before) in b.units.iter().zip(&clean.units) {
                let cursed = now.enchantments != before.enchantments
                    || now.in_stasis
                    || now.side != before.side;
                assert!(
                    before.side == Side::Attacker || !cursed,
                    "{} curses its own defenders",
                    def.id
                );
                touched += u32::from(cursed);
            }
        }
        let want: u32 = curses.curses.iter().map(|c| c.percent).sum();
        let got = touched as f32 * 100.0 / (battles as f32 * army as f32);
        assert!(
            (got - want as f32).abs() < 10.0,
            "{}: {got} percent, the building says {want}",
            def.id
        );
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn a_stopped_time_holds_defenders_only_and_only_for_who_attacks() {
    let content = content();
    let (spell, _) = content
        .rules
        .spells
        .iter()
        .find(|(_, d)| d.stops_defenders.is_some())
        .expect("a spell that stops the defenders");
    let held = |attacks: bool| {
        (0..30)
            .map(|seed| {
                let mut f = on(desert(), seed);
                let side = if attacks {
                    &mut f.attackers
                } else {
                    &mut f.defenders
                };
                side.wizard.globals.push(spell);
                let b = Battle::from_facts(&f).battle;
                assert!(!b.units[0].in_stasis);
                u32::from(b.units[1].in_stasis)
            })
            .sum::<u32>()
    };
    assert!(held(true) > 0);
    assert_eq!(held(false), 0);
}

#[test]
fn a_storm_breaks_over_both_sides_about_as_often_as_the_land_says() {
    let content = content();
    let battles = 300;
    for storm in &ground().storms {
        let land = land_of(&storm.at);
        for &(spell, percent) in &storm.spells {
            let field = Field::of(content.rules.spells.get(spell)).expect("a field");
            let raised = (0..battles)
                .filter(|&seed| {
                    let b = Battle::from_facts(&on(land, seed)).battle;
                    let sides = [Side::Attacker, Side::Defender].map(|s| b.has_field(s, field));
                    assert_eq!(sides[0], sides[1]);
                    sides[0]
                })
                .count();
            let got = raised as f32 * 100.0 / battles as f32;
            assert!((got - percent as f32).abs() < 8.0, "{field:?} {got}");
        }
    }
}

#[test]
fn a_sick_city_weakens_its_defenders() {
    let content = content();
    let spell = content
        .rules
        .config
        .events
        .plague_siege_spell
        .expect("the spell of a plague");
    let mut f = on(desert(), 1);
    f.ground.city = Some(CityFacts {
        siege_fields: vec![spell],
        ..city()
    });
    let sick = Battle::from_facts(&f).battle;
    f.ground.city = Some(city());
    let well = Battle::from_facts(&f).battle;
    let plague = content.rules.battle.fields.plague;
    let of = |b: &Battle, i: usize| b.field_bonus_for(&b.units[i]);
    let (now, before) = (of(&sick, 1), of(&well, 1));
    assert_eq!(now.defense - before.defense, plague.defense);
    assert_eq!(now.resistance - before.resistance, plague.resistance);
    assert_eq!(now.to_hit - before.to_hit, plague.to_hit);
    assert_eq!(of(&sick, 0), of(&well, 0));
}

#[test]
fn who_knows_the_ground_crosses_it_at_the_cost_of_open_ground() {
    let content = content();
    let cost = content.rules.battle.movement;
    for (kind, flag, price) in [
        (Laid::Rocks, UnitFlag::Mountaineer, cost.rocks),
        (Laid::Bog, UnitFlag::WaterWalking, cost.swamp),
    ] {
        let Some(price) = price else { continue };
        let walker = standing_on(plain(), desert(), Some(kind), 1);
        let mover = walker.units[0].mover();
        assert_eq!(walker.map.enter_cost_as(HERE, mover), Some(price));
        let knows = units(|u| u.flag(flag) && !u.flag(UnitFlag::Flies))[0];
        let b = standing_on(knows, desert(), Some(kind), 1);
        let mover = b.units[0].mover();
        assert_eq!(b.map.enter_cost_as(HERE, mover), Some(cost.open));
    }
    let hole = standing_on(plain(), desert(), Some(Laid::Well), 1);
    assert_eq!(hole.map.enter_cost_as(HERE, hole.units[0].mover()), None);
}

#[test]
fn the_ground_of_a_shifting_land_changes_from_turn_to_turn() {
    for shift in &ground().shifts {
        let mut b = Battle::from_facts(&on(land_of(&shift.at), 1)).battle;
        let before = laid(&b);
        for _ in 0..4 {
            end_turn(&mut b);
        }
        assert_ne!(laid(&b), before, "{shift:?}");
        assert!(b.units.iter().all(|u| b.is_well_placed(u)));
    }
}

/// The contents of the mods that lay out fields of their own, and the lands they do it for.
fn laid_out() -> Vec<(Arc<Content>, LandScenery)> {
    let both = [content(), f4x_def::testdir::modded("caster_of_magic_2")];
    both.into_iter()
        .flat_map(|c| {
            let lands = c.rules.battle.scenery.lands.clone();
            lands.into_iter().map(move |l| (c.clone(), l))
        })
        .collect()
}

/// Battles on this land at different places, without what the land's rules turn later.
fn fields(content: &Arc<Content>, class: TerrainClass) -> impl Iterator<Item = Battle> {
    let mut bare = content.copy_to_change();
    bare.rules.battle.ground = GroundRules::default();
    let bare = Arc::new(bare);
    (0..40).map(move |n| {
        let mut f = on(
            SiteLand {
                class: Some(class),
                ..SiteLand::default()
            },
            1,
        );
        f.content = bare.clone();
        (f.site.x, f.site.y) = (n + 1, 2 * n + 3);
        Battle::from_facts(&f).battle
    })
}

#[test]
fn a_field_is_laid_out_as_its_land_says() {
    let lands = laid_out();
    assert!(!lands.is_empty());
    for (content, land) in lands {
        for &class in &land.class {
            let made = |what: Scenery| {
                land.lays.iter().any(|l| match l {
                    SceneryLay::Squares { what: w, percent } => *w == what && *percent > 0,
                    SceneryLay::Blocks { what: w, .. } => *w == Some(what),
                })
            };
            let mut seen = [0usize; 4];
            let mut all = 0;
            for b in fields(&content, class) {
                all += squares().count();
                for p in squares() {
                    let look = b.map.look().expect("a look");
                    let on_it = |props: &[f4x_battle::map::layout::Prop]| {
                        props.iter().any(|x| x.cell == f4x_battle::map::cg_of(p))
                    };
                    seen[0] += usize::from(on_it(&look.trees));
                    seen[1] += usize::from(on_it(&look.rocks));
                    seen[2] += usize::from(b.map.laid(p) == Some(Laid::Bog));
                    seen[3] += usize::from(b.map.laid(p) == Some(Laid::Peak));
                }
            }
            let kinds = [
                Scenery::Woods,
                Scenery::Rocks,
                Scenery::Swamp,
                Scenery::Peaks,
            ];
            for (kind, seen) in kinds.into_iter().zip(seen) {
                assert_eq!(
                    seen > 0,
                    made(kind),
                    "{class:?}: {kind:?} on {seen} squares"
                );
            }
            if let [SceneryLay::Squares { percent, .. }] = land.lays[..] {
                let share = seen.iter().sum::<usize>() as f32 * 100.0 / all as f32;
                assert!((share - percent as f32).abs() < 4.0, "{class:?}: {share}");
            }
        }
    }
}

#[test]
fn mountains_never_part_the_armies_and_shut_out_all_but_the_bodiless() {
    let mut peaks = 0;
    for (content, land) in laid_out() {
        for &class in &land.class {
            for b in fields(&content, class) {
                let (from, to) = (b.units[0].cell, b.units[1].cell);
                let far = HalfInt::from_int(5_000);
                let ways = b.map.reachable_as(from, far, Mover::walker(), &|_| false);
                assert!(ways.contains_key(&to), "{class:?}: no way across");
                let flier = Mover {
                    flying: true,
                    ..Mover::default()
                };
                let ghost = Mover {
                    passes_rock: true,
                    ..Mover::default()
                };
                let peak = |p: &Pos| b.map.laid(*p) == Some(Laid::Peak) && b.map.is_playable(*p);
                for p in squares().filter(peak) {
                    peaks += 1;
                    assert_eq!(b.map.enter_cost_as(p, flier), None);
                    assert_eq!(b.map.enter_cost_as(p, Mover::walker()), None);
                    assert_eq!(b.map.enter_cost_as(p, ghost), Some(b.map.movement().open));
                    assert!(b.free_squares().iter().all(|&free| free != p));
                }
            }
        }
    }
    assert!(peaks > 0);
}

#[test]
fn a_unit_that_gets_its_body_back_on_a_mountain_comes_down() {
    let (content, land) = laid_out()
        .into_iter()
        .find(|(_, l)| {
            let peaks = Some(Scenery::Peaks);
            let blocks =
                |l: &SceneryLay| matches!(l, SceneryLay::Blocks { what, .. } if *what == peaks);
            l.lays.iter().any(blocks)
        })
        .expect("a land with mountains");
    for mut b in fields(&content, land.class[0]) {
        let Some(peak) = squares().find(|&p| b.map.laid(p) == Some(Laid::Peak)) else {
            continue;
        };
        b.units[0].cell = peak;
        b.settle();
        assert!(b.is_well_placed(&b.units[0]));
    }
}

/// The battle of six units of a kind against one in a city with these curses.
fn cursed(number: u16, curse: SiegeCurse, one_roll: bool, seed: u64) -> Battle {
    let mut f = warlord_facts(&[number; 6], &[number]);
    f.seed = seed;
    let curses = vec![SiegeCurses {
        magic_immune_spared: false,
        one_roll,
        curses: vec![curse],
    }];
    f.ground.city = Some(CityFacts { curses, ..city() });
    Battle::from_facts(&f).battle
}

fn curse(percent: u32, kind: CurseKind) -> SiegeCurse {
    SiegeCurse {
        percent,
        kind,
        spares_heroes: false,
        types: Vec::new(),
        resistance_below: None,
        only_flying: false,
        spares_fantastic: false,
        spares_abilities: Vec::new(),
        spares_races: Vec::new(),
    }
}

#[test]
fn a_city_can_freeze_its_attackers_or_take_their_ammunition() {
    let shooter = units(|u| u.has_ranged_attack() && u.ammo > 0)[0];
    for (kind, struck) in [
        (
            CurseKind::Frozen(1),
            (|u| u.frozen > 0) as fn(&BattleUnit) -> bool,
        ),
        (CurseKind::NoAmmo, |u| u.ammo == 0),
    ] {
        let b = cursed(shooter, curse(100, kind), false, 1);
        for u in &b.units {
            assert_eq!(struck(u), u.side == Side::Attacker, "{kind:?}");
        }
        let of = &b.units[0];
        let mut spared = curse(100, kind);
        spared.spares_races.extend(of.race());
        if of.race().is_some() {
            let b = cursed(shooter, spared, false, 1);
            assert!(!b.units.iter().any(struck), "{kind:?} spares the race");
        }
    }
}

#[test]
fn one_roll_curses_all_attackers_or_none() {
    let shooter = units(|u| u.has_ranged_attack() && u.ammo > 0)[0];
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..40 {
        let b = cursed(shooter, curse(50, CurseKind::NoAmmo), true, seed);
        let out = b.units.iter().filter(|u| u.ammo == 0).count();
        seen.insert(out);
    }
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), [0, 6]);
}
