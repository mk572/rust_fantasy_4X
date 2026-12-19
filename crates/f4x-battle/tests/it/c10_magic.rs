//! Class 10: battle magic (`docs/combat.md` sections 8 and 9). Every battle spell of the content is cast
//! by the wizard in battles of the matrix and at points of their play, at the aims the battle accepts, and
//! does what its kind in the content says, with classes 2 and 3 holding; the casts of units pay and end
//! the unit's turn; Counter Magic and a node stop spells as often as their dispel says and drain as the
//! rule says; the Spell Ward stops the attacker's spells of its realms only; vortices are made on free
//! squares and steered once a turn to a neighbour on the field; summons stop at the side's limit.
//! (Dispel, Call Chaos, Chaos Channels, Animate and Raise Dead are carried out by `f4x-core`: here they
//! are aimed and paid for only.)

use std::collections::{BTreeMap, BTreeSet};

use f4x_battle::battle::{Battle, BattleCommand, BattleError, BattleEvent, SpellAim, SpellError};
use f4x_battle::battlemagic::spell_type::{CityWall, SpellType};
use f4x_battle::testutil::drive::{aim_candidates, check_wizard_spell, wizard_aims};
use f4x_battle::testutil::{
    act, battle_problems, battle_spells, content, random_play, step_problems, Case, Ground,
    StubWorld, A, D,
};
use f4x_battle::Side;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::resistance::dispel_chance;
use f4x_def::rules::SpellId;
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg64Mcg;

use crate::support::{cut, matrix, play_limit};

/// The square a spell is aimed at.
fn tile(aim: SpellAim) -> Option<f4x_battle::map::Pos> {
    match aim {
        SpellAim::Tile(cell) => Some(cell),
        _ => None,
    }
}

/// The hit points a unit has left.
fn hp(b: &Battle, id: usize) -> i32 {
    b.units.get(id).map_or(0, |u| u.hit_points())
}

/// What is wrong with the effect of `spell` of `kind`, cast by `side` at `aim`, that turned `before`
/// into `after` and told `events` (a cast that got through).
fn effect_problems(
    kind: &SpellType,
    spell: SpellId,
    side: Side,
    aim: SpellAim,
    before: &Battle,
    events: &[BattleEvent],
    after: &Battle,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut fail = |s: String| out.push(s);
    let target = match aim {
        SpellAim::Unit(t) | SpellAim::UnitTo(t, _) => Some(t),
        _ => None,
    };
    let enchanted = |t: usize| {
        events
            .iter()
            .any(|e| matches!(e, BattleEvent::SpellEnchanted { unit, spell: s } if *unit == t && *s == spell))
    };
    let refused = |t: usize| {
        events.iter().any(|e| {
            matches!(e, BattleEvent::SpellImmune { unit, .. } | BattleEvent::SpellResisted { unit } if *unit == t)
        })
    };
    let units = 0..before.units.len();
    // A cast that ends the battle destroys every unit still taken (Possession, Creature Binding)
    // by the winner (`check_winner`, ReMoM `End_Of_Combat`; task 976): that is the end's doing.
    let ended_taken = |u: usize| {
        let (was, now) = (&before.units[u], &after.units[u]);
        was.is_active()
            && was.bound_from.is_some()
            && after.winner == Some(was.turned_from.unwrap_or(was.side))
            && now.status == f4x_battle::unit::Status::Dead
    };
    match kind {
        SpellType::Damage { all, .. } | SpellType::Slay { all, .. } => {
            let targets: BTreeSet<usize> = if *all {
                before.active_units(side.other()).map(|u| u.id).collect()
            } else {
                target.into_iter().collect()
            };
            for u in units {
                let (was, now) = (hp(before, u), hp(after, u));
                if targets.contains(&u) && now > was {
                    fail(format!("unit {u} gained {} hit points", now - was));
                }
                if !targets.contains(&u) && now != was && !ended_taken(u) {
                    fail(format!("unit {u}, not a target, went from {was} to {now}"));
                }
            }
            if let SpellType::Slay { .. } = kind {
                for e in events {
                    if let BattleEvent::SpellSlew { unit, kills } = e {
                        let lost = before.units[*unit].figures - after.units[*unit].figures;
                        if lost != *kills {
                            fail(format!("unit {unit}: {kills} slain, {lost} figures lost"));
                        }
                    }
                }
            }
        }
        SpellType::Heal { all, .. } => {
            for u in units {
                let (was, now) = (hp(before, u), hp(after, u));
                let targeted = if *all {
                    before.units[u].side == side && before.units[u].is_active()
                } else {
                    target == Some(u)
                };
                if now < was || (!targeted && now != was) {
                    fail(format!(
                        "unit {u} (a target {targeted}) went from {was} to {now}"
                    ));
                }
            }
        }
        SpellType::Summon(_) => {
            let made: Vec<usize> = events
                .iter()
                .filter_map(|e| match e {
                    BattleEvent::Summoned { unit } => Some(*unit),
                    _ => None,
                })
                .collect();
            if made != [before.units.len()] || after.units.len() != before.units.len() + 1 {
                fail(format!(
                    "summoned {made:?}, units {} to {}",
                    before.units.len(),
                    after.units.len()
                ));
            } else {
                let u = &after.units[made[0]];
                if u.side != side || Some(u.cell) != tile(aim) || before.is_occupied(u.cell) {
                    fail(format!(
                        "the summoned unit stands on {:?} for {:?}",
                        u.cell, u.side
                    ));
                }
                if after.active_units(side).count() > after.max_side {
                    fail("a summon past the side's limit".to_string());
                }
            }
        }
        SpellType::Enchant { .. } | SpellType::Warp { .. } => {
            let t = target.expect("a unit");
            let count = |b: &Battle| {
                b.units[t]
                    .enchantments
                    .iter()
                    .filter(|&&s| s == spell)
                    .count()
            };
            if enchanted(t) {
                if count(after) != 1 {
                    fail(format!("unit {t} has the spell {} times", count(after)));
                }
            } else if !refused(t) || count(after) != count(before) {
                fail(format!("unit {t}: neither enchanted nor told why not"));
            }
        }
        SpellType::Turn { .. } => {
            let t = target.expect("a unit");
            if enchanted(t) {
                // Taking a side's last unit ends the battle, and the taken unit is destroyed
                // with its owner's side restored (ReMoM `End_Of_Combat`).
                let returned =
                    after.winner.is_some() && after.units[t].side == before.units[t].side;
                if after.units[t].side != side && !returned {
                    fail(format!(
                        "unit {t} turned but fights for {:?}",
                        after.units[t].side
                    ));
                }
            } else if !refused(t) || after.units[t].side != before.units[t].side {
                fail(format!("unit {t}: neither turned nor told why not"));
            }
        }
        SpellType::CounterMagic => {
            if after.counter_magic[side.index()] == 0 {
                fail("no Counter Magic raised".to_string());
            }
        }
        SpellType::Field(field) => {
            let n = after.fields[side.index()]
                .iter()
                .filter(|(f, _)| f == field)
                .count();
            if n != 1 {
                fail(format!("{field:?} is raised {n} times"));
            }
        }
        SpellType::Vortex => {
            let cell = tile(aim).expect("a square");
            if after.vortices.len() != before.vortices.len() + 1
                || after
                    .vortices
                    .last()
                    .is_none_or(|v| v.cell != cell || v.owner != side)
                || before.is_occupied(cell)
            {
                fail(format!("no vortex of {side:?} made on the free {cell:?}"));
            }
        }
        SpellType::EarthToMud => {
            let (cx, cy) = tile(aim).expect("a square");
            let radius = before.rules().spells.mud_radius;
            for y in 0..f4x_battle::map::GRID_H {
                for x in 0..f4x_battle::map::GRID_W {
                    let inside = (x - cx).abs() <= radius && (y - cy).abs() <= radius;
                    let open = before.map.get((x, y)) == Some(f4x_battle::map::Cell::Open);
                    let want = before.map.is_mud((x, y)) || (inside && open);
                    if after.map.is_mud((x, y)) != want {
                        fail(format!("mud on {:?} is {}", (x, y), !want));
                    }
                }
            }
        }
        SpellType::CityWall(wall) => {
            let raised = match wall {
                CityWall::Stone => !after.map.standing_walls().is_empty(),
                CityWall::Fire => after.wall_of_fire,
                CityWall::Darkness => after.wall_of_darkness,
            };
            if !raised || side != Side::Defender {
                fail(format!("{wall:?} raised {raised} by {side:?}"));
            }
        }
        SpellType::Disrupt => {
            let cell = tile(aim).expect("a square");
            if !before.map.has_wall(cell) || after.map.has_wall(cell) {
                fail(format!("the wall on {cell:?} was not broken"));
            }
        }
        SpellType::CracksCall => {
            let cell = tile(aim).expect("a square");
            if !events
                .iter()
                .any(|e| matches!(e, BattleEvent::FissureOpened { cell: c } if *c == cell))
            {
                fail(format!("no fissure on {cell:?}"));
            }
        }
        SpellType::Recall { .. } => {
            let t = target.expect("a unit");
            if after.units[t].is_active() || before.units[t].side != side {
                fail(format!(
                    "unit {t} of {:?} was not recalled",
                    before.units[t].side
                ));
            }
        }
        SpellType::WarpWood => {
            let t = target.expect("a unit");
            if after.units[t].ammo != 0 || before.units[t].ammo == 0 {
                fail(format!(
                    "unit {t}'s ammunition {} to {}",
                    before.units[t].ammo, after.units[t].ammo
                ));
            }
        }
        SpellType::LifeDrain => {
            let t = target.expect("a unit");
            if hp(after, t) > hp(before, t) {
                fail(format!("unit {t} gained from Life Drain"));
            }
        }
        SpellType::Dispel { .. } => {
            let t = target.expect("a unit");
            let said: Vec<_> = events
                .iter()
                .filter_map(|e| match e {
                    BattleEvent::SpellDispelled {
                        unit,
                        removed,
                        spells,
                    } if *unit == t => Some((*removed, spells.len())),
                    _ => None,
                })
                .collect();
            if said.len() != 1 || said[0].0 as usize != said[0].1 {
                fail(format!("unit {t}: {said:?}"));
            }
        }
        SpellType::Channel => {
            let t = target.expect("a unit");
            let mutated = events
                .iter()
                .any(|e| matches!(e, BattleEvent::SpellEnchanted { unit, .. } if *unit == t));
            if mutated != after.units[t].mutation.is_some()
                || (mutated && after.units[t].realm != Some(f4x_def::rules::realm::Realm::Chaos))
            {
                fail(format!(
                    "unit {t}: mutated {mutated}, as {:?}",
                    after.units[t].mutation
                ));
            }
        }
        SpellType::CallChaos | SpellType::Apocalypse => {
            let called = events
                .iter()
                .filter(|e| matches!(e, BattleEvent::ChaosCalled { .. }))
                .count();
            if called != before.active_units(side.other()).count() {
                fail(format!("{called} enemies called"));
            }
        }
        // Only the other side is hurt.
        SpellType::WaveOfDespair => {
            for u in units {
                let (was, now) = (hp(before, u), hp(after, u));
                if now > was || (before.units[u].side == side && now != was && !ended_taken(u)) {
                    fail(format!("unit {u} went from {was} to {now}"));
                }
            }
        }
        SpellType::Animate | SpellType::Raise => {
            let t = target.expect("a unit");
            let kind = if matches!(kind, SpellType::Animate) {
                f4x_battle::Resurrection::Animated
            } else {
                f4x_battle::Resurrection::Raised
            };
            if after.units[t].status != f4x_battle::Status::Active
                || after.units[t].resurrected != Some(kind)
            {
                fail(format!(
                    "unit {t} did not come back: {:?}",
                    after.units[t].status
                ));
            }
        }
        SpellType::Stasis => {}
        // Only a unit casts it (`unit_only`): the wizard's checks refuse it.
        SpellType::InstallTrap
        | SpellType::Bud(_)
        | SpellType::SappingWall
        | SpellType::BigRedButton
        | SpellType::TacticalRetreat => fail("a wizard cast a unit spell".into()),
    }
    out
}

/// The battles the spells are cast in: those of the matrix at their start, on the defender's first
/// turn and at a few points of their play.
fn situations() -> Vec<(String, Battle, StubWorld)> {
    let mut out = Vec::new();
    for case in cut(matrix()).into_iter().step_by(4) {
        let (mut b, _) = case.build();
        let mut world = StubWorld::sourced(&b);
        // Each wizard has a summoning circle away from the battle, for the recalls.
        for (k, player) in [A, D].into_iter().enumerate() {
            let circle = f4x_def::map::Position {
                plane: f4x_def::map::Plane::Arcanus,
                x: 1 + k as u32,
                y: 1,
            };
            world.circles.insert(player, vec![circle]);
        }
        out.push((
            format!("{} at the start", case.describe()),
            b.clone(),
            world.clone(),
        ));
        // The defender's first turn too, so that what only a defender casts (a city's walls) has its
        // situation whatever the dice of the plays below.
        let mut theirs = b.clone();
        if act(&mut theirs, &world, BattleCommand::EndTurn).is_ok() && theirs.winner.is_none() {
            out.push((
                format!("{} on the defender's first turn", case.describe()),
                theirs,
                world.clone(),
            ));
        }
        let limit = play_limit(&b);
        let mut n = 0;
        let mut later = Vec::new();
        random_play(&mut b, &world, case.seed ^ 0x10, limit, |_, _, after| {
            n += 1;
            if n % 40 == 0 && after.winner.is_none() && later.len() < 2 {
                later.push((
                    format!("{} after {n} commands", case.describe()),
                    after.clone(),
                ));
            }
        });
        out.extend(later.into_iter().map(|(what, b)| (what, b, world.clone())));
    }
    out
}

/// Spells that no situation of the matrix lets a wizard cast, and why. A spell leaves this list when
/// a situation is added for it.
const NEVER_ACCEPTED: &[(u16, &str)] = &[];

#[test]
fn every_battle_spell_does_what_its_kind_says_at_every_aim_the_battle_accepts() {
    let c = content();
    let spells = battle_spells();
    let mut accepted: BTreeMap<SpellId, usize> = BTreeMap::new();
    let mut found = Vec::new();
    let mut rng = Pcg64Mcg::seed_from_u64(10);
    for (what, b, world) in situations() {
        for &spell in &spells {
            let aims = wizard_aims(&b, &world, spell);
            let Ok((kind, _)) = check_wizard_spell(&b, spell, 0) else {
                continue;
            };
            let picked: Vec<SpellAim> = (0..aims.len().min(2))
                .map(|_| aims[rng.random_range(0..aims.len())])
                .collect();
            for aim in picked {
                let mut after = b.clone();
                let command = BattleCommand::Cast {
                    spell,
                    aim,
                    mana: 0,
                };
                let result = act(&mut after, &world, command.clone());
                let mut problems: Vec<String> = step_problems(&b, &command, &result, &after)
                    .into_iter()
                    .chain(battle_problems(&after))
                    .map(|p| p.to_string())
                    .collect();

                match &result {
                    Err(e) => problems.push(format!("refused an aim it gave: {e:?}")),
                    Ok(events)
                        if events
                            .iter()
                            .any(|e| matches!(e, BattleEvent::SpellCountered { .. })) => {}
                    Ok(events) => {
                        *accepted.entry(spell).or_default() += 1;
                        problems.extend(effect_problems(
                            &kind, spell, b.active, aim, &b, events, &after,
                        ));
                    }
                }
                let name = &c.rules.spells.get(spell).id;
                found.extend(
                    problems
                        .into_iter()
                        .map(|p| format!("{what}: {name} at {aim:?}: {p}")),
                );
            }
        }
    }
    found.truncate(40);
    assert!(found.is_empty(), "{}", found.join("\n"));
    let missing: Vec<String> = spells
        .iter()
        .filter(|s| !accepted.contains_key(s))
        .map(|&s| c.rules.spells.get(s))
        .filter(|d| !NEVER_ACCEPTED.iter().any(|&(n, _)| n == d.num))
        .map(|d| format!("{} ({})", d.id, d.num))
        .collect();
    assert!(
        missing.is_empty(),
        "no situation lets these be cast: {}",
        missing.join(", ")
    );
}

#[test]
fn counter_magic_stops_a_units_charge_cast_unless_the_unit_cannot_be_countered() {
    let c = content();
    let immune = c
        .rules
        .abilities
        .iter()
        .find(|(_, a)| a.uncounterable)
        .map(|(_, a)| f4x_def::rules::Ability::new(a.num))
        .expect("an ability that cannot be countered");
    let stops = |events: &[BattleEvent]| {
        events
            .iter()
            .any(|e| matches!(e, BattleEvent::SpellCountered { .. }))
    };
    let mut stopped_plain = 0;
    for (what, b, _world) in situations() {
        for u in b.active_units(b.active) {
            for ability in u.casting.abilities.iter().filter(|a| a.left > 0) {
                for aim in aim_candidates(&b) {
                    let mut plain = b.clone();
                    plain.counter_magic[b.active.other().index()] = 1_000_000;
                    let mut spared = plain.clone();
                    spared.units[u.id].sheet_mut().abilities.push(immune);
                    let Ok(first) = plain.unit_cast(u.id, ability.spell, aim, 0) else {
                        continue;
                    };
                    let second = spared
                        .unit_cast(u.id, ability.spell, aim, 0)
                        .expect("the same cast of the immune unit");
                    if stops(&first.events) {
                        stopped_plain += 1;
                        assert!(!stops(&second.events), "{what}: countered anyway");
                    }
                    break;
                }
            }
        }
    }
    assert!(
        stopped_plain > 0,
        "no situation had a countered charge cast"
    );
}

#[test]
fn a_units_cast_pays_and_ends_its_turn() {
    let mut found = Vec::new();
    let mut casts = 0;
    for (what, b, world) in situations() {
        for u in b.active_units(b.active) {
            let spells: Vec<SpellId> = u
                .casting
                .abilities
                .iter()
                .map(|a| a.spell)
                .chain(
                    u.casting
                        .item_charges
                        .iter()
                        .filter(|c| c.charges > 0)
                        .map(|c| c.spell),
                )
                .chain(u.casting.innate.iter().copied())
                .collect();
            for spell in spells {
                for aim in aim_candidates(&b) {
                    let command = BattleCommand::UnitCast {
                        unit: u.id,
                        spell,
                        aim,
                        mana: 0,
                    };
                    let mut after = b.clone();
                    let Ok(events) = act(&mut after, &world, command.clone()) else {
                        continue;
                    };
                    casts += 1;
                    let (was, now) = (&b.units[u.id], &after.units[u.id]);
                    let charges = |x: &f4x_battle::BattleUnit| -> i64 {
                        x.casting
                            .item_charges
                            .iter()
                            .map(|c| i64::from(c.charges))
                            .sum()
                    };
                    let left = |x: &f4x_battle::BattleUnit| -> u32 {
                        x.casting.abilities.iter().map(|a| a.left).sum()
                    };
                    let paid =
                        now.mana < was.mana || charges(now) < charges(was) || left(now) < left(was);
                    if !paid {
                        found.push(format!("{what}: unit {} cast {spell:?} for nothing", u.id));
                    }
                    if now.is_active() && now.moves_left > f4x_def::half_int::HalfInt::ZERO {
                        found.push(format!("{what}: unit {} has moves after casting", u.id));
                    }
                    found.extend(
                        step_problems(&b, &command, &Ok(events), &after)
                            .into_iter()
                            .chain(battle_problems(&after))
                            .map(|p| format!("{what}: {p}")),
                    );
                    break;
                }
            }
        }
    }
    assert!(casts > 0, "no unit cast anything");
    found.truncate(30);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The share of `tries` battles in which `stops` says yes, each battle with its own dice.
fn rate(b: &Battle, tries: u64, mut stops: impl FnMut(&mut Battle) -> bool) -> f64 {
    let hits = (0..tries)
        .filter(|&k| stops(&mut f4x_battle::testutil::reseeded(b, k)))
        .count();
    hits as f64 / tries as f64
}

fn near(rate: f64, chance: f32, tries: u64) -> bool {
    let p = f64::from(chance);
    (rate - p).abs() <= 5.0 * (p * (1.0 - p) / tries as f64).sqrt() + 1e-9
}

#[test]
fn counter_magic_stops_spells_as_often_as_its_dispel_says_and_drains_by_the_rule() {
    let (b, _) = Case::new(
        &[104 /* high_men_spearmen */],
        &[104 /* high_men_spearmen */],
        1,
    )
    .build();
    let r = b.rules().clone();
    let tries = f4x_def::testdir::sample(4000, 800) as u64;
    for strength in [0, 1, r.counter_magic_drain, 50, 200, 1000] {
        for difficulty in [1, 20, 100, 500] {
            let mut cm = b.clone();
            cm.cast_counter_magic(Side::Defender, strength);
            let got = rate(&cm, tries, |x| {
                x.counter_magic_stops(Side::Attacker, difficulty)
            });
            let want = dispel_chance(&r, strength, difficulty);
            assert!(
                near(got, want, tries),
                "{strength} against {difficulty}: {got}, the rule {want}"
            );
            // Every attempt drains the reserve, stopped or not; it never goes below nothing.
            let mut x = cm.clone();
            for k in 1..=3 {
                x.counter_magic_stops(Side::Attacker, difficulty);
                let left = strength.saturating_sub(k * r.counter_magic_drain);
                assert_eq!(x.counter_magic[Side::Defender.index()], left);
            }
            // A side's own Counter Magic does not stop its spells.
            let mut own = cm.clone();
            own.active = Side::Defender;
            assert!(
                !(0..20).any(|_| own.counter_magic_stops(Side::Defender, difficulty))
                    || r.counter_magic_drain == 0
            );
        }
    }
}

#[test]
fn a_node_stops_the_spells_of_other_realms_as_often_as_its_dispel_says_and_never_its_own() {
    let tries = f4x_def::testdir::sample(4000, 800) as u64;
    for &node in Realm::ALL.iter() {
        let Some(realm) = (match node {
            Realm::Sorcery | Realm::Chaos | Realm::Nature => Some(node),
            _ => None,
        }) else {
            continue;
        };
        let (b, _) = Case::new(
            &[104 /* high_men_spearmen */],
            &[104 /* high_men_spearmen */],
            2,
        )
        .on(Ground::Node(realm))
        .build();
        let r = b.rules().clone();
        for &other in Realm::ALL.iter() {
            for difficulty in [5, 50, 300] {
                let got = rate(&b, tries, |x| x.node_stops(Some(other), difficulty));
                let want = if other == realm {
                    0.0
                } else {
                    dispel_chance(&r, r.node_counter_strength, difficulty)
                };
                assert!(
                    near(got, want, tries),
                    "a {realm:?} node against {other:?} at {difficulty}: {got}, {want}"
                );
            }
        }
    }
}

#[test]
fn the_spell_ward_stops_the_attackers_spells_of_its_realms_only() {
    let (b, _) = Case::new(
        &[104 /* high_men_spearmen */],
        &[104 /* high_men_spearmen */],
        3,
    )
    .build();
    let c = content();
    for &warded in Realm::ALL.iter() {
        let mut w = b.clone();
        w.warded_realms = vec![warded];
        for side in [Side::Attacker, Side::Defender] {
            w.active = side;
            for spell in battle_spells() {
                let realm = c.rules.spells.get(spell).realm;
                let refused = matches!(
                    check_wizard_spell(&w, spell, 0),
                    Err(BattleError::Spell(SpellError::Warded))
                );
                assert_eq!(
                    refused,
                    side == Side::Attacker && realm == warded,
                    "{side:?}, {realm:?} under a {warded:?} ward"
                );
            }
        }
    }
}

#[test]
fn vortices_are_made_on_free_squares_and_steered_once_a_turn_to_a_neighbour_on_the_field() {
    let (mut b, _) = Case::new(
        &[104 /* high_men_spearmen */],
        &[104 /* high_men_spearmen */],
        4,
    )
    .build();
    let world = StubWorld::sourced(&b);
    let vortex = battle_spells()
        .into_iter()
        .find(|&s| matches!(check_wizard_spell(&b, s, 0), Ok((SpellType::Vortex, _))))
        .expect("the content has a vortex spell");
    let aims = wizard_aims(&b, &world, vortex);
    assert!(!aims.is_empty());
    for aim in &aims {
        let cell = tile(*aim).expect("a vortex is aimed at a square");
        assert!(b.map.is_playable(cell) && !b.is_occupied(cell), "{cell:?}");
    }
    let occupied = SpellAim::Tile(b.units[0].cell);
    assert!(act(
        &mut b.clone(),
        &world,
        BattleCommand::Cast {
            spell: vortex,
            aim: occupied,
            mana: 0
        }
    )
    .is_err());
    let cell = tile(aims[aims.len() / 2]).expect("a square");
    act(
        &mut b,
        &world,
        BattleCommand::Cast {
            spell: vortex,
            aim: SpellAim::Tile(cell),
            mana: 0,
        },
    )
    .expect("made");
    let index = b.vortices.len() - 1;
    let mut rng = Pcg64Mcg::seed_from_u64(4);
    for _ in 0..f4x_def::testdir::sample(60, 12) {
        if b.winner.is_some() {
            break;
        }
        let from = b.vortices[index].cell;
        let far = (from.0 + 2, from.1);
        assert!(
            b.apply(BattleCommand::MoveVortex { index, to: far })
                .is_err(),
            "two squares"
        );
        let to = (
            from.0 + rng.random_range(-1..=1),
            from.1 + rng.random_range(-1..=1),
        );
        let mine = b.active == b.vortices[index].owner;
        let result = b.apply(BattleCommand::MoveVortex { index, to });
        let fits = mine
            && to != from
            && b.map.is_playable(to)
            && b.vortex_at(to).is_none_or(|v| v == index);
        if result.is_ok() {
            assert!(fits, "steered to {to:?} from {from:?}, owner's turn {mine}");
            assert!(
                b.apply(BattleCommand::MoveVortex { index, to: from })
                    .is_err(),
                "twice in a turn"
            );
        }
        b.apply(BattleCommand::EndTurn).expect("the turn ends");
        for v in &b.vortices {
            assert!(
                b.map.is_playable(v.cell),
                "a vortex off the field at {:?}",
                v.cell
            );
        }
    }
}

#[test]
fn a_side_full_to_its_limit_summons_nothing_more() {
    let (b, _) = Case::new(
        &[104 /* high_men_spearmen */],
        &[104 /* high_men_spearmen */],
        5,
    )
    .build();
    let world = StubWorld::sourced(&b);
    let summon = battle_spells()
        .into_iter()
        .find(|&s| matches!(check_wizard_spell(&b, s, 0), Ok((SpellType::Summon(_), _))))
        .expect("the content has a battle summon");
    let mut b = b;
    let mut made = 0;
    loop {
        let aims = wizard_aims(&b, &world, summon);
        let Some(&aim) = aims.first() else { break };
        b.casters[A.0 as usize]
            .as_mut()
            .expect("a caster")
            .skill_left = i32::MAX / 2;
        act(
            &mut b,
            &world,
            BattleCommand::Cast {
                spell: summon,
                aim,
                mana: 0,
            },
        )
        .expect("summoned");
        made += 1;
        // A wizard casts once a turn.
        for _ in 0..2 {
            b.apply(BattleCommand::EndTurn).expect("the turn ends");
        }
        assert!(made <= b.max_side, "more summons than the side may hold");
    }
    assert_eq!(b.active_units(Side::Attacker).count(), b.max_side);
}
