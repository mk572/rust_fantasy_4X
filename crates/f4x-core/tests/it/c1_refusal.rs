//! Class 1: a command the game refuses changes nothing. Not a coin, not a unit, not a draw of the
//! random generator, not a line of the saved text.
//!
//! The commands are made from what the game itself holds (its units, cities, players, squares, spells,
//! buildings) in every pairing that makes sense and some that do not, so most of them are refused, and
//! each refusal is checked against the text of the game from before. Commands the caster confirmed
//! (`Command::Anyway`) are among them. The orders of a battle have a sweep of their own, with a
//! battle going, which checks the battle on the table too.

use crate::support::{commands, state, worlds};
use f4x_core::world::Event;

/// Try every command of the sweep on each world and check each refusal. Returns how many commands
/// were tried and how many were refused.
fn sweep(every: usize) -> (usize, usize) {
    let mut tried = 0;
    let mut refused = 0;
    // The item commands: (refused, accepted).
    let mut item = (0usize, 0usize);
    for (name, mut w) in worlds().into_iter().step_by(every) {
        // Something in the vaults, so that the item commands are refused for what they ask and not
        // for an empty place.
        let items: Vec<_> = w
            .content()
            .rules
            .items
            .defs()
            .iter()
            .step_by(37)
            .take(3)
            .map(f4x_core::item::Item::from_def)
            .collect();
        for p in w.wizards() {
            for item in &items {
                w.give_item(p, item.clone());
            }
        }
        // The game goes on changing as commands are accepted (a unit is dismissed, a city founded), so
        // later commands name things that are gone: a stale handle is one more kind of bad input.
        for command in commands(&w) {
            let label = format!("{command:?}");
            let before = state(&w);
            let events =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.apply(command)))
                    .unwrap_or_else(|_| panic!("{name}: {label} panicked"));
            tried += 1;
            let rejected = events.iter().any(|e| matches!(e, Event::Rejected(_)));
            if ["MoveItem", "ScrapItem", "SellItem", "CraftItem"]
                .iter()
                .any(|n| label.starts_with(n))
            {
                if rejected {
                    item.0 += 1;
                } else {
                    item.1 += 1;
                }
            }
            if rejected {
                refused += 1;
                assert_eq!(
                    state(&w),
                    before,
                    "{name}: {label} was refused, and changed the game"
                );
            }
        }
    }
    assert!(
        item.0 > 0 && item.1 > 0,
        "the item commands were refused {} times and accepted {} times: the sweep needs both",
        item.0,
        item.1
    );
    (tried, refused)
}

#[test]
fn a_refused_command_changes_nothing() {
    // One of the four worlds in the normal run, all four in the deep one.
    let every = if f4x_def::testdir::deep() { 1 } else { 4 };
    let (tried, refused) = sweep(every);
    assert!(
        refused > tried / 4,
        "only {refused} of {tried} commands were refused: the sweep is not reaching the refusals"
    );
}

/// The commands the sweep of the world does not make, and why. `Battle` has a sweep of its own,
/// with a battle going ([`a_refused_battle_order_changes_neither_the_battle_nor_the_world`]).
const NOT_TRIED: &[(&str, &str)] = &[("Battle", "needs a battle going: its own sweep below")];

/// The spells the battle orders cast: a sample of the content, which both wizards of the battle
/// know.
fn battle_spells(w: &f4x_core::world::World) -> Vec<f4x_core::rules::SpellId> {
    w.content()
        .rules
        .spells
        .defs()
        .iter()
        .step_by(7)
        .map(|d| f4x_core::rules::SpellId::new(d.num))
        .collect()
}

/// Two mixed stacks of the first two wizards, beside the first one's fortress, in battle, and both
/// wizards with mana to cast and the spells of [`battle_spells`]. None when the world has no room
/// for them.
fn battle_going(w: &mut f4x_core::world::testutil::Table) -> Option<()> {
    use crate::support::around;
    use f4x_core::map::terrain::TerrainClass;
    use f4x_core::rules::UnitId;
    use f4x_core::world::Command;
    let ids = w.wizards();
    let (a, b) = (ids[0], ids[1]);
    let open = |w: &f4x_core::world::World, q| {
        w.economy()
            .terrain_class_at(q)
            .is_some_and(|c| c != TerrainClass::Ocean)
            && w.units().units_at(q).is_empty()
            && w.economy().city_at(q).is_none()
            && w.economy().feature_entity_at(q).is_none()
    };
    let home = w.wizard(a)?.fortress()?;
    let at = around(w, home).into_iter().find(|&q| open(w, q))?;
    let to = around(w, at)
        .into_iter()
        .find(|&q| q != home && open(w, q))?;
    let stack = |w: &mut f4x_core::world::testutil::Table, owner, pos, kinds: [u16; 3]| {
        for unit in kinds {
            w.apply(Command::CreateUnit {
                owner,
                pos,
                unit: UnitId::new(unit),
            });
        }
        w.units().units_at(pos)
    };
    let attackers = stack(
        w,
        a,
        at,
        [
            104, /* high_men_spearmen */
            106, /* high_men_bowmen */
            109, /* high_men_magicians */
        ],
    );
    let defenders = stack(
        w,
        b,
        to,
        [
            104, /* high_men_spearmen */
            106, /* high_men_bowmen */
            108, /* high_men_priests */
        ],
    );
    for p in [a, b] {
        w.treasury_mut(p)?.mana = f4x_def::half_int::HalfInt::from_int(200);
        for spell in battle_spells(w) {
            w.cheat_learn_spell(p, spell);
        }
    }
    w.start_battle(&attackers, &defenders).ok()?;
    Some(())
}

/// The orders made from the battle as it stands: every unit (and one past the last) moved to
/// where the units stand, beside them and off the field, attacking and shooting each unit,
/// striking the wall, casting spells of the content at nothing, at each unit and at a square,
/// confirmed and not.
fn battle_orders(w: &f4x_core::world::testutil::Table) -> Vec<f4x_core::world::Command> {
    use f4x_battle::battle::BattleCommand as B;
    use f4x_battle::battlemagic::caster::SpellAim;
    use f4x_core::world::Command;
    let battle = w.battle().expect("a battle");
    let n = battle.units.len();
    let mut cells: Vec<(i32, i32)> = vec![(-1, -1), (f4x_battle::map::GRID_W, 0)];
    for u in &battle.units {
        let (x, y) = u.cell;
        cells.extend([(x, y), (x + 1, y)]);
    }
    let spells = battle_spells(w);
    let mut out = Vec::new();
    // What spends a unit's turn or the wizard's cast comes first, so that it is tried while it
    // can still be accepted, and refused for what it asks after.
    for &spell in &spells {
        let aims = [0, n - 1, n]
            .map(SpellAim::Unit)
            .into_iter()
            .chain([SpellAim::Tile(cells[2]), SpellAim::None]);
        for aim in aims {
            out.push(B::Cast {
                spell,
                aim,
                mana: 10,
            });
        }
    }
    for unit in 0..=n {
        for target in 0..=n {
            out.push(B::Shoot { unit, target });
            out.push(B::Attack { unit, target });
        }
    }
    for unit in 0..=n {
        for &to in &cells {
            out.push(B::Move { unit, to });
            out.push(B::AttackWall { unit, cell: to });
            out.push(B::ShootWall { unit, cell: to });
            out.push(B::Surface { unit, to });
        }
        out.push(B::SummonDemon { unit });
        out.push(B::Merge { unit });
        for &spell in spells.iter().step_by(3) {
            out.push(B::UnitCast {
                unit,
                spell,
                aim: SpellAim::Unit((unit + 1) % (n + 1)),
                mana: 10,
            });
        }
    }
    out.push(B::MoveVortex {
        index: 0,
        to: cells[2],
    });
    let mut commands: Vec<Command> = out.iter().cloned().map(Command::Battle).collect();
    commands.extend(
        out.into_iter()
            .filter(|c| matches!(c, B::Cast { .. } | B::UnitCast { .. }))
            .map(|c| Command::Anyway(Box::new(Command::Battle(c)))),
    );
    // The last unit's turn given up, then the side's: the orders of the next turn are refused for
    // the other side's units.
    for unit in 0..n {
        commands.push(Command::Battle(B::Done { unit }));
    }
    commands.push(Command::Battle(B::EndTurn));
    commands
}

/// A refused order of the battle being fought changes nothing: not the battle (its dice
/// included), not the world, not a draw of the game's generator. The orders are tried on each
/// side's turn.
#[test]
fn a_refused_battle_order_changes_neither_the_battle_nor_the_world() {
    let every = if f4x_def::testdir::deep() { 1 } else { 4 };
    let (mut tried, mut refused) = (0, 0);
    for (name, mut w) in worlds().into_iter().step_by(every) {
        if battle_going(&mut w).is_none() {
            continue;
        }
        for turn in 0..2 {
            for command in battle_orders(&w) {
                if !w.in_battle() {
                    break;
                }
                let label = format!("{command:?}");
                let before = (w.snapshot().to_text().expect("a text"), w.draws());
                let events =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.apply(command)))
                        .unwrap_or_else(|_| panic!("{name}: {label} panicked"));
                tried += 1;
                if events.iter().any(|e| matches!(e, Event::Rejected(_))) {
                    refused += 1;
                    let after = (w.snapshot().to_text().expect("a text"), w.draws());
                    let diff: Vec<_> = before
                        .0
                        .lines()
                        .zip(after.0.lines())
                        .filter(|(a, b)| a != b)
                        .take(3)
                        .collect();
                    assert!(
                        after == before,
                        "{name}, turn {turn}: {label} was refused, and changed the game: {diff:?}, draws {} to {}",
                        before.1,
                        after.1
                    );
                }
            }
        }
    }
    assert!(
        refused > tried / 2 && refused < tried,
        "{refused} of {tried} battle orders were refused: the sweep needs both"
    );
}

/// The variants of `Command`, read from its source.
fn command_names() -> Vec<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/world/command.rs");
    let source = std::fs::read_to_string(path).expect("the command source");
    let body = source.split("pub enum Command {").nth(1).expect("the enum");
    body.lines()
        .take_while(|l| !l.starts_with('}'))
        .filter(|l| l.starts_with("    ") && !l.starts_with("     "))
        .filter_map(|l| {
            let word: String = l
                .trim()
                .chars()
                .take_while(|c| c.is_alphanumeric())
                .collect();
            word.chars()
                .next()
                .filter(|c| c.is_uppercase())
                .map(|_| word)
        })
        .collect()
}

#[test]
fn every_command_is_in_the_sweep_or_named_as_missing() {
    let (_, w) = worlds().remove(0);
    let tried: std::collections::HashSet<String> = commands(&w)
        .iter()
        .map(|c| {
            format!("{c:?}")
                .chars()
                .take_while(|c| c.is_alphanumeric())
                .collect()
        })
        .collect();
    let named: std::collections::HashSet<&str> = NOT_TRIED.iter().map(|n| n.0).collect();
    let names = command_names();
    assert!(
        names.len() > 40,
        "the command source was not read: {names:?}"
    );
    for name in &names {
        assert!(
            tried.contains(name) != named.contains(name.as_str()),
            "{name}: it is {} in the sweep and {} on the list of missing ones",
            if tried.contains(name) { "" } else { "not" },
            if named.contains(name.as_str()) {
                ""
            } else {
                "not"
            }
        );
    }
    let gone: Vec<_> = named
        .iter()
        .filter(|n| !names.iter().any(|x| x == *n))
        .collect();
    assert!(
        gone.is_empty(),
        "{gone:?} are on the list of missing commands but are no commands"
    );
}

#[test]
fn a_refused_move_leaves_the_standby_of_the_unit() {
    use crate::support::around;
    use f4x_core::unit::Standby;
    let mut refused = 0;
    for (name, mut w) in worlds() {
        for u in w.units().all_units().into_iter().take(40) {
            let Some(at) = w.units().unit_position(u) else {
                continue;
            };
            for to in around(&w, at) {
                w.apply(f4x_core::world::Command::SetStandby {
                    units: vec![u],
                    standby: Some(Standby::Done),
                });
                let before = state(&w);
                let events = w.apply(f4x_core::world::Command::MoveStack { units: vec![u], to });
                if events.iter().any(|e| matches!(e, Event::Rejected(_))) {
                    refused += 1;
                    assert_eq!(state(&w), before, "{name}: a refused move to {to:?}");
                }
            }
        }
    }
    assert!(refused > 20, "only {refused} moves were refused");
}
