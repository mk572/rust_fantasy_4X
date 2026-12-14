//! Class 11: the end of a battle (`docs/combat.md` sections 3 and 4, the rules of `battle/spoils.rs` and
//! `battle/undead.rs`). Over the end of every random play of the matrix: the units are settled (the
//! winner's merged come up, the loser's slip away, a creature still bound is destroyed, every lent unit
//! goes home); the spoils follow the renown rules of the content (experience by the fallen, fled ones not
//! counted, fame up for the winner and down for the loser, nothing for monsters) and more fallen never
//! give less; a unit is revived or raised only under its rule.

use f4x_battle::battle::spoils::Spoils;
use f4x_battle::battle::Battle;
use f4x_battle::testutil::{battle_of, content, random_play, unit_id, StubWorld};
use f4x_battle::unit::{Fate, Status};
use f4x_battle::Side;
use f4x_def::id::MONSTERS;
use f4x_def::rules::damage_type::DamageType;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::UnitKind;

use crate::support::{cut, matrix, play_limit};

/// Every random play of the matrix, the battle just before its last command and at its end.
fn ends() -> Vec<(String, Battle, Battle)> {
    let mut out = Vec::new();
    for case in cut(matrix()) {
        let (mut b, _) = case.build();
        let world = StubWorld::sourced(&b);
        let limit = play_limit(&b);
        let mut last = None;
        random_play(
            &mut b,
            &world,
            case.seed ^ 0x11,
            limit,
            |before, _, after| {
                if before.winner.is_none() && after.winner.is_some() {
                    last = Some((before.clone(), after.clone()));
                }
            },
        );
        if let Some((before, after)) = last {
            out.push((case.describe(), before, after));
        }
    }
    out
}

#[test]
fn at_the_end_every_unit_is_settled_as_the_rules_say() {
    let ends = ends();
    assert!(
        ends.len() > matrix().len() / 2,
        "most plays end ({} of {})",
        ends.len(),
        matrix().len()
    );
    let mut wrong = Vec::new();
    for (what, before, after) in &ends {
        let won = after.winner.expect("over");
        for (u, v) in before.units.iter().zip(&after.units) {
            let mut fail = |s: &str| wrong.push(format!("{what}: unit {}: {s}", u.id));
            if v.status == Status::Merged {
                fail("still under the ground");
            }
            if v.turned_from.is_some() || v.bound_from.is_some() {
                fail("still lent");
            }
            // Its owner: the side that took it is not, nor the side Confusion lent it to.
            let owner = u.bound_from.or(u.turned_from).unwrap_or(u.side);
            if v.side != owner {
                fail("not back with its owner");
            }
            if u.status == Status::Merged {
                let came_up = v.status == Status::Active && u.side == won;
                let slipped = v.status == Status::Fled && v.slipped && u.side != won;
                if !came_up && !slipped {
                    fail("merged, and neither came up for the winner nor slipped away");
                }
            }
            // Taken by Possession or Creature Binding: destroyed if its taker won (home if not:
            // the case made by hand below, as one taken by the loser may fall or flee in the last command).
            let taken = u.is_active() && u.bound_from.is_some();
            let taker = u.turned_from.unwrap_or(u.side);
            if taken && taker == won && v.status != Status::Dead {
                fail("still taken by the winner at the end and not destroyed");
            }
        }
    }
    wrong.truncate(30);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The spoils of an ended battle as the rules of the content state them: two points of fame at most,
/// each for a count of fallen enemies or a very rare one; experience for each fallen enemy; heroes
/// cost the loser more.
fn spoils_problems(b: &Battle) -> Vec<String> {
    let rules = &content().rules;
    let renown = &rules.config.renown;
    let s: Spoils = b.spoils(rules);
    let mut out = Vec::new();
    let Some(won) = b.winner else {
        return vec!["not over".to_string()];
    };
    if b.player_of(won) == MONSTERS {
        if (s.experience, s.winner_fame, s.loser_fame) != (0, 0, 0) {
            out.push(format!("monsters won and got {s:?}"));
        }
        return out;
    }
    let fallen: Vec<_> = b
        .units
        .iter()
        .filter(|u| u.side != won && u.status == Status::Dead)
        .collect();
    if s.experience != fallen.len() as u32 * renown.xp_per_kill {
        out.push(format!(
            "{} fallen give {} experience",
            fallen.len(),
            s.experience
        ));
    }
    let rare = fallen.iter().any(|u| {
        u.unit_id.is_some_and(|id| {
            let d = rules.units.get(id);
            d.kind == UnitKind::Summoned && d.cost >= renown.rare_foe_cost
        })
    });
    let points = i32::from(fallen.len() >= renown.fame_kills) + i32::from(rare);
    if s.winner_fame != points {
        out.push(format!(
            "the winner's fame {} for {} fallen, rare {rare}",
            s.winner_fame,
            fallen.len()
        ));
    }
    if s.loser_fame > -points {
        out.push(format!(
            "the loser's fame {} is above {}",
            s.loser_fame, -points
        ));
    }
    let heroes = fallen.iter().any(|u| {
        u.source.is_some()
            && u.unit_id
                .is_some_and(|id| rules.units.get(id).kind == UnitKind::Hero)
    });
    if !heroes && s.loser_fame != -points {
        out.push(format!(
            "the loser's fame {} with no hero lost, {} for the points",
            s.loser_fame, -points
        ));
    }
    out
}

#[test]
fn the_spoils_of_every_end_follow_the_renown_rules() {
    let mut wrong = Vec::new();
    for (what, _, after) in ends() {
        wrong.extend(
            spoils_problems(&after)
                .into_iter()
                .map(|p| format!("{what}: {p}")),
        );
        // The same battle won by monsters gives nothing.
        let mut monsters = after.clone();
        match after.winner {
            Some(Side::Attacker) => monsters.attacker = MONSTERS,
            _ => monsters.defender = MONSTERS,
        }
        wrong.extend(
            spoils_problems(&monsters)
                .into_iter()
                .map(|p| format!("{what}, monsters: {p}")),
        );
    }
    wrong.truncate(30);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn one_more_fallen_enemy_never_gives_less_and_one_that_fled_gives_nothing() {
    let rules = &content().rules;
    for (what, _, after) in ends() {
        let won = after.winner.expect("over");
        let base = after.spoils(rules);
        for id in 0..after.units.len() {
            let u = &after.units[id];
            if u.side == won {
                continue;
            }
            let mut more = after.clone();
            more.units[id].status = Status::Dead;
            let s = more.spoils(rules);
            assert!(
                s.experience >= base.experience
                    && s.winner_fame >= base.winner_fame
                    && s.loser_fame <= base.loser_fame,
                "{what}: unit {id} fallen: {s:?} against {base:?}"
            );
            let mut fled = after.clone();
            fled.units[id].status = Status::Fled;
            let s = fled.spoils(rules);
            assert!(
                s.experience <= base.experience && s.winner_fame <= base.winner_fame,
                "{what}: unit {id} fled: {s:?} against {base:?}"
            );
        }
        let mut not_over = after.clone();
        not_over.winner = None;
        let s = not_over.spoils(rules);
        assert_eq!(
            (s.experience, s.winner_fame, s.loser_fame),
            (0, 0, 0),
            "{what}: spoils before the end"
        );
    }
}

#[test]
fn a_unit_is_revived_or_raised_only_under_its_rule() {
    let rules = &content().rules;
    for (what, _, after) in ends() {
        let won = after.winner.expect("over");
        for u in &after.units {
            if after.revived(u) {
                assert!(
                    u.status == Status::Dead
                        && u.regenerates(&f4x_battle::testutil::content().rules)
                        && u.side == won
                        && u.fate() == Fate::Slain,
                    "{what}: unit {} revived",
                    u.id
                );
            }
            for kind in [
                UnitKind::Normal,
                UnitKind::Hero,
                UnitKind::Summoned,
                UnitKind::Construct,
                UnitKind::Ship,
            ] {
                for mastery in [false, true] {
                    let death_proof = u.is_immune_to(&[DamageType::Death], rules);
                    if after.is_zombified(u, Some(kind), mastery, rules) {
                        assert!(
                            mastery
                                && kind.is_normal()
                                && kind != UnitKind::Ship
                                && u.fate() != Fate::Gone
                                && !death_proof,
                            "{what}: unit {} a zombie",
                            u.id
                        );
                    }
                    if after.is_raised_by(u, Some(kind), mastery, rules)
                        && !after.is_zombified(u, Some(kind), mastery, rules)
                    {
                        assert!(
                            u.side != won
                                && u.fate() == Fate::Drained
                                && u.realm != Some(Realm::Death)
                                && kind != UnitKind::Hero
                                && !death_proof,
                            "{what}: unit {} raised",
                            u.id
                        );
                    }
                }
            }
        }
        let mut open = after.clone();
        open.winner = None;
        assert!(open.units.iter().all(
            |u| !open.revived(u) && !open.is_raised_by(u, Some(UnitKind::Normal), true, rules)
        ));
    }
}

/// The random plays seldom end with a unit under the ground or lent: those ends, made by hand.
#[test]
fn merged_and_lent_units_at_an_end_made_by_hand_are_settled_too() {
    let wyrm = 189; /* great_wyrm */
    let spearmen = 104; /* high_men_spearmen */
    let (b, _) = f4x_battle::testutil::Case::new(&[wyrm, spearmen], &[wyrm, spearmen], 3).build();
    // Both wyrms under the ground; the defender's spearmen fall: the defender has only a merged unit.
    let mut m = b.clone();
    for id in [0, 2] {
        m.units[id].status = Status::Merged;
    }
    m.units[3].kill();
    m.units[3].status = Status::Dead;
    m.check_winner();
    assert_eq!(m.winner, Some(Side::Attacker));
    assert_eq!(
        m.units[0].status,
        Status::Active,
        "the winner's wyrm comes up"
    );
    assert!(
        m.units[2].status == Status::Fled && m.units[2].slipped,
        "the loser's slips away"
    );
    // A defender's unit lent to the attacker (confused) counts for the defender: the attacker's own
    // fall, the defender wins, and the lent unit goes home.
    let (b, _) =
        f4x_battle::testutil::Case::new(&[spearmen, spearmen], &[spearmen, spearmen, spearmen], 3)
            .build();
    let mut l = b.clone();
    l.units[2].turned_from = Some(Side::Defender);
    l.units[2].side = Side::Attacker;
    for id in [0, 1] {
        l.units[id].kill();
        l.units[id].status = Status::Dead;
    }
    l.check_winner();
    assert_eq!(l.winner, Some(Side::Defender));
    // A possessed unit counts for the side it fights on: the defender's others fall, the attacker
    // wins with it, and it is destroyed (ReMoM `End_Of_Combat`).
    let mut p = b.clone();
    p.units[2].bound_from = Some(Side::Defender);
    p.units[2].side = Side::Attacker;
    for id in [3, 4] {
        p.units[id].kill();
        p.units[id].status = Status::Dead;
    }
    let events = p.check_winner();
    assert_eq!(p.winner, Some(Side::Attacker));
    let u = &p.units[2];
    assert!(
        u.status == Status::Dead
            && u.fate() == Fate::Gone
            && u.side == Side::Defender
            && u.bound_from.is_none()
    );
    assert!(events.contains(&f4x_battle::battle::BattleEvent::UnitDied { unit: 2 }));
    // Taken by the side that loses (at the turn limit: it counts for its taker): it goes home standing.
    let mut q = b.clone();
    q.units[2].bound_from = Some(Side::Defender);
    q.units[2].side = Side::Attacker;
    q.turn = q.rules().turn_limit + 1;
    q.check_winner();
    assert_eq!(q.winner, Some(Side::Defender));
    // Taken by the attacker and lent back to its owner by Confusion for this turn: still the
    // attacker's. The attacker wins: it is destroyed; the attacker loses (the turn limit): it goes
    // home standing.
    let lent_back = |mut t: Battle| {
        t.units[2].bound_from = Some(Side::Defender);
        t.units[2].turned_from = Some(Side::Attacker);
        t.units[2].side = Side::Defender;
        t
    };
    let mut r = lent_back(b.clone());
    for id in [3, 4] {
        r.units[id].kill();
        r.units[id].status = Status::Dead;
    }
    r.check_winner();
    assert_eq!(r.winner, Some(Side::Attacker));
    let u = &r.units[2];
    assert!(
        u.status == Status::Dead
            && u.side == Side::Defender
            && u.turned_from.is_none()
            && u.bound_from.is_none(),
        "{u:?}"
    );
    // The binding dispelled while it is lent back: it is home and stays there.
    let mut d = lent_back(b.clone());
    d.return_unit(2);
    let u = &d.units[2];
    assert!(
        u.side == Side::Defender && u.turned_from.is_none() && u.bound_from.is_none(),
        "{u:?}"
    );
    let mut s = lent_back(b.clone());
    s.turn = s.rules().turn_limit + 1;
    s.check_winner();
    assert_eq!(s.winner, Some(Side::Defender));
    for b in [&l, &q, &s] {
        let u = &b.units[2];
        assert!(
            u.is_active()
                && u.side == Side::Defender
                && u.turned_from.is_none()
                && u.bound_from.is_none()
        );
    }
}

/// The attacker's `ours` against the defender's `theirs`, every defender fallen and the attacker the
/// winner.
fn won_against(ours: &[u16], theirs: &[u16]) -> Battle {
    let at = |side: i32, k: usize| (if side == 0 { 5 } else { 15 }, 6 + 2 * k as i32);
    let ours: Vec<_> = ours
        .iter()
        .enumerate()
        .map(|(k, &n)| (n, at(0, k)))
        .collect();
    let theirs: Vec<_> = theirs
        .iter()
        .enumerate()
        .map(|(k, &n)| (n, at(1, k)))
        .collect();
    let mut b = battle_of(&ours, &theirs, 1);
    for u in b.units.iter_mut().filter(|u| u.side == Side::Defender) {
        u.kill();
        u.status = Status::Dead;
    }
    b.check_winner();
    assert_eq!(b.winner, Some(Side::Attacker));
    b
}

#[test]
fn a_fallen_hero_costs_its_owner_fame_by_its_level_and_another_fallen_unit_nothing_more() {
    let rules = &content().rules;
    let per = rules.config.renown.hero_levels_per_fame.max(1) as usize;
    let def = rules.units.get(unit_id(0 /* dwarf */));
    let path = rules
        .level_paths
        .get(def.level_path.expect("a hero has levels"));
    let spearmen = 104; /* high_men_spearmen */
    let base = won_against(&[spearmen], &[0 /* dwarf */, spearmen]);
    let plain = base.spoils(rules);
    // A fallen unit of the world that is no hero costs nothing more.
    let mut sourced = base.clone();
    sourced.units[2].source = Some(2);
    let s = sourced.spoils(rules);
    assert_eq!(
        (s.loser_fame, s.winner_fame, s.experience),
        (plain.loser_fame, plain.winner_fame, plain.experience)
    );
    for (level, step) in path.levels.iter().enumerate() {
        let mut b = sourced.clone();
        b.units[1].source = Some(1);
        b.units[1].sheet_mut().xp = step.xp;
        let s = b.spoils(rules);
        assert_eq!(
            plain.loser_fame - s.loser_fame,
            level.div_ceil(per) as i32,
            "a hero of level {level}"
        );
        assert_eq!(
            (s.winner_fame, s.experience),
            (plain.winner_fame, plain.experience)
        );
    }
}

#[test]
fn a_slain_regenerating_unit_of_the_winner_comes_back_and_a_drained_or_lost_one_does_not() {
    let demons = 171; /* shadow_demons */
    let mut b = won_against(
        &[demons, 104 /* high_men_spearmen */],
        &[104 /* high_men_spearmen */],
    );
    b.units[0].kill();
    b.units[0].status = Status::Dead;
    assert!(b.units[0].regenerates(&b.content.rules));
    assert_eq!(b.units[0].fate(), Fate::Slain);
    assert!(b.revived(&b.units[0]), "slain on the winning side");
    for kind in [1, 2] {
        let mut lost = b.clone();
        lost.units[0].damage_kinds[kind] = lost.units[0].damage_kinds[0] + 1;
        assert!(!lost.revived(&lost.units[0]), "{:?}", lost.units[0].fate());
    }
    // The loser's does not come back.
    let lost = won_against(&[104 /* high_men_spearmen */], &[demons]);
    assert!(!lost.revived(&lost.units[1]));
}

#[test]
fn a_side_with_only_some_units_lent_keeps_them_and_fights_on() {
    let spearmen = 104; /* high_men_spearmen */
    let mut b = battle_of(
        &[(spearmen, (5, 10)), (spearmen, (5, 12))],
        &[(spearmen, (15, 10))],
        1,
    );
    b.units[1].turned_from = Some(Side::Attacker);
    b.units[1].side = Side::Defender;
    let events = b.check_winner();
    assert_eq!(b.winner, None, "{events:?}");
    assert!(b.units[1].is_active() && b.units[1].turned_from == Some(Side::Attacker));
}

/// The battle with every unit said to be copied from a unit of the world (the matrix builds none).
fn sourced(mut b: Battle) -> Battle {
    for (i, u) in b.units.iter_mut().enumerate() {
        u.source = Some(i);
    }
    b
}

/// The outcome of every end says what the battle holds (task 939): the winner, the spoils, the
/// mana, and for each unit copied from the world what became of it, in the order of the battle and
/// with no summoned unit among them.
#[test]
fn the_outcome_of_every_end_says_what_the_battle_holds() {
    use f4x_battle::battle::outcome::Raised;
    let rules = &content().rules;
    let mut seen = 0;
    for (what, _, after) in ends() {
        let after = &sourced(after);
        let out = after.outcome(rules);
        assert_eq!(out.winner, after.winner, "{what}");
        assert_eq!(
            (out.attacker, out.defender, out.site, out.city_damage),
            (
                after.attacker,
                after.defender,
                after.site,
                after.city_damage
            ),
            "{what}"
        );
        let spoils = after.spoils(rules);
        assert_eq!(
            (
                out.spoils.experience,
                out.spoils.winner_fame,
                out.spoils.loser_fame
            ),
            (spoils.experience, spoils.winner_fame, spoils.loser_fame),
            "{what}"
        );
        for side in [Side::Attacker, Side::Defender] {
            assert_eq!(
                out.mana[side.index()],
                after.caster(side).map(|c| c.mana),
                "{what}"
            );
        }
        let sourced: Vec<_> = after.units.iter().filter(|u| u.source.is_some()).collect();
        assert_eq!(out.units.len(), sourced.len(), "{what}");
        for (got, u) in out.units.iter().zip(sourced) {
            seen += 1;
            assert_eq!(Some(got.source), u.source, "{what}");
            assert_eq!(
                (got.side, got.status, got.fate),
                (u.side, u.status, u.fate())
            );
            assert_eq!(got.lost, u.lost(), "{what}");
            assert_eq!(
                got.regenerates,
                u.regenerates(&f4x_battle::testutil::content().rules),
                "{what}"
            );
            assert_eq!(got.revived, after.revived(u), "{what}");
            assert_eq!(got.settler, u.is_settler(), "{what}");
            assert_eq!(got.fled, u.status == Status::Fled && !u.slipped, "{what}");
            assert_ne!(got.raised, Raised::Zombie, "{what}: no mastery is held");
            let kind = u.unit_id.map(|id| rules.units.get(id).kind);
            assert_eq!(got.hero, kind == Some(UnitKind::Hero), "{what}");
            assert_eq!(
                got.raised == Raised::Undead,
                u.status == Status::Dead && after.is_raised_by(u, kind, false, rules),
                "{what}: unit {} raised",
                u.id
            );
            if got.creates_undead {
                assert_eq!(Some(got.side), after.winner, "{what}");
            }
        }
    }
    assert!(seen > 0, "no unit of any end came from the world");
}

/// A winner who holds Zombie Mastery turns the normal units that fell, on either side, into zombies.
#[test]
fn a_winner_with_zombie_mastery_has_its_zombies_in_the_outcome() {
    use f4x_battle::battle::outcome::Raised;
    let rules = &content().rules;
    let mastery = rules
        .spells
        .iter()
        .find(|(_, s)| f4x_def::rules::global_effect::GlobalEffect::ZombieMastery.is_in(s))
        .map(|(id, _)| id)
        .expect("a spell with Zombie Mastery");
    let mut zombies = 0;
    for (what, _, after) in ends() {
        let after = sourced(after);
        let Some(winner) = after.winner else { continue };
        let plain = after.outcome(rules);
        let mut held = after.clone();
        held.set_wizard(
            winner,
            f4x_battle::WizardSheet {
                globals: vec![mastery],
                ..Default::default()
            },
        );
        let with = held.outcome(rules);
        for (a, b) in plain.units.iter().zip(&with.units) {
            if b.raised == Raised::Zombie {
                zombies += 1;
                assert_eq!(b.status, Status::Dead, "{what}");
            } else {
                assert_eq!(a.raised, b.raised, "{what}: mastery changes only zombies");
            }
        }
    }
    assert!(zombies > 0, "no end had a normal unit fall");
}
