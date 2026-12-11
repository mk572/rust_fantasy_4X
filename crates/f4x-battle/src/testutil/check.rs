//! The independent checker of a battle (`docs/f4x-battle-test-design.md`, classes 1 to 3): what
//! must hold of any battle ([`battle_problems`]), and of any command and what it did
//! ([`step_problems`]). Written from the rules (`docs/combat.md`), not from the code under test: it
//! asks the battle and its map only what a square is, never how a rule is worked out.

use std::collections::BTreeMap;

use f4x_def::half_int::HalfInt;
use f4x_def::rules::unit_flag::UnitFlag;

use crate::battle::{Battle, BattleCommand, BattleError, BattleEvent};
use crate::battlemagic::field::Field;
use crate::map::{distance, BattleMap, Pos};
use crate::side::Side;
use crate::unit::{BattleUnit, Status};

/// A rule a battle breaks, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The rule, in a word or two (the negative tests match on it).
    pub rule: &'static str,
    pub detail: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.rule, self.detail)
    }
}

fn problem(out: &mut Vec<Problem>, rule: &'static str, detail: String) {
    out.push(Problem { rule, detail });
}

/// Whether the unit may stand where it stands: a square of the field it could enter as it moves,
/// or a ship's deck, and not a tower the walls shut.
/// A flier a web grounds stays where it was, over water too (an open question of the design).
pub fn may_stand(map: &BattleMap, u: &BattleUnit) -> bool {
    let grounded = u.flag(UnitFlag::Grounds) && map.enter_cost(u.cell, true).is_some();
    BattleMap::in_bounds(u.cell)
        && (map.enter_cost_as(u.cell, u.mover()).is_some() || map.is_ship_deck(u.cell) || grounded)
        && !map.is_shut_tower(u.cell)
}

/// The side a unit fights for, for who has lost: a unit Confusion lent to the enemy still counts
/// for its owner; one bound or possessed counts for the side it fights on (`docs/combat.md`).
fn owner(u: &BattleUnit) -> Side {
    u.turned_from.unwrap_or(u.side)
}

/// Everything the battle breaks of what must always hold.
pub fn battle_problems(b: &Battle) -> Vec<Problem> {
    let mut out = Vec::new();
    let rules = &b.content.rules;
    let mut standing: BTreeMap<Pos, usize> = BTreeMap::new();
    for (i, u) in b.units.iter().enumerate() {
        if u.id != i {
            problem(
                &mut out,
                "numbered",
                format!("unit {i} says it is {}", u.id),
            );
        }
        // A taken unit belongs to its taker, the side it fights on unless Confusion has lent it
        // (back to its owner, too) for this turn.
        let taker = u.turned_from.unwrap_or(u.side);
        for (what, from, of) in [
            ("turned_from", u.turned_from, u.side),
            ("bound_from", u.bound_from, taker),
        ] {
            if from == Some(of) {
                problem(
                    &mut out,
                    "lent",
                    format!("unit {i}'s {what} is its own side"),
                );
            }
        }
        let active = u.status == Status::Active;
        if active {
            if !may_stand(&b.map, u) {
                problem(
                    &mut out,
                    "square",
                    format!("unit {i} stands on {:?}, which it may not", u.cell),
                );
            }
            if let Some(other) = standing.insert(u.cell, i) {
                problem(
                    &mut out,
                    "one per square",
                    format!("units {other} and {i} both stand on {:?}", u.cell),
                );
            }
            if u.figures == 0 {
                problem(
                    &mut out,
                    "figures",
                    format!("active unit {i} has no figure"),
                );
            }
        }
        if u.status == Status::Dead && u.figures > 0 {
            problem(
                &mut out,
                "figures",
                format!("dead unit {i} has {} figures", u.figures),
            );
        }
        if u.figures > u.figures_start {
            problem(
                &mut out,
                "figures",
                format!("unit {i} has {} of {} figures", u.figures, u.figures_start),
            );
        }
        if u.front_damage < 0 || (u.figures > 0 && u.front_damage >= u.per_figure()) {
            problem(
                &mut out,
                "front damage",
                format!(
                    "unit {i}: {} on a figure of {}",
                    u.front_damage,
                    u.per_figure()
                ),
            );
        }
        if u.hit_points() < 0 || u.hit_points() > u.figures_start as i32 * u.per_figure().max(0) {
            problem(
                &mut out,
                "hit points",
                format!("unit {i}: {} of {}", u.hit_points(), u.max_hit_points()),
            );
        }
        if u.moves_left < HalfInt::ZERO || u.moves_left > u.moves.max(HalfInt::ZERO) {
            problem(
                &mut out,
                "moves",
                format!("unit {i}: {} left of {}", u.moves_left, u.moves),
            );
        }
        if u.ammo < 0 || u.mana < 0 {
            problem(
                &mut out,
                "spent",
                format!("unit {i}: ammunition {}, mana {}", u.ammo, u.mana),
            );
        }
        if u.web_hits < 0 {
            problem(&mut out, "web", format!("unit {i}: web of {}", u.web_hits));
        }
    }
    // A unit off the field holds no square.
    for v in &b.vortices {
        if !BattleMap::in_bounds(v.cell) || !b.map.is_playable(v.cell) {
            problem(&mut out, "vortex", format!("a vortex on {:?}", v.cell));
        }
    }
    // The winner.
    let standing_for = |s: Side| {
        b.units
            .iter()
            .filter(|u| u.status == Status::Active && owner(u) == s)
            .count()
    };
    let over_time = b.turn > b.rules().turn_limit;
    let someone_out = standing_for(Side::Attacker) == 0 || standing_for(Side::Defender) == 0;
    match b.winner {
        None if someone_out || over_time => problem(
            &mut out,
            "winner",
            format!(
                "no winner with {} attackers and {} defenders standing in turn {}",
                standing_for(Side::Attacker),
                standing_for(Side::Defender),
                b.turn
            ),
        ),
        Some(won) => {
            if standing_for(won) == 0 && standing_for(won.other()) > 0 && !over_time {
                problem(
                    &mut out,
                    "winner",
                    format!("{won:?} won with no one standing and the other side standing"),
                );
            }
            for u in &b.units {
                if u.turned_from.is_some() || u.bound_from.is_some() {
                    problem(
                        &mut out,
                        "lent",
                        format!("unit {} is still lent or bound after the end", u.id),
                    );
                }
                if u.status == Status::Merged {
                    problem(
                        &mut out,
                        "merged",
                        format!("unit {} is still under the ground after the end", u.id),
                    );
                }
            }
        }
        None => {}
    }
    // The field spells.
    for side in [Side::Attacker, Side::Defender] {
        let fields = &b.fields[side.index()];
        for (k, &(field, spell)) in fields.iter().enumerate() {
            if fields[..k].iter().any(|&(f, _)| f == field) {
                problem(
                    &mut out,
                    "field",
                    format!("{side:?} has {} up twice", field.name()),
                );
            }
            let raises = rules
                .spells
                .id_numbered(spell.num())
                .and_then(|s| Field::of(rules.spells.get(s)));
            if raises != Some(field) {
                problem(
                    &mut out,
                    "field",
                    format!(
                        "{side:?}'s {} was raised by spell {}",
                        field.name(),
                        spell.num()
                    ),
                );
            }
        }
    }
    if let Err(e) = b.check_spells(rules) {
        problem(&mut out, "spells", format!("{e:?}"));
    }
    if let Err(e) = b.check_shape() {
        problem(&mut out, "shape", format!("{e:?}"));
    }
    out
}

/// The battle before and after a command, with what the command returned: a refusal changed
/// nothing; an accepted command moved the battle only forward and its events tell what happened.
pub fn step_problems(
    before: &Battle,
    command: &BattleCommand,
    result: &Result<Vec<BattleEvent>, BattleError>,
    after: &Battle,
) -> Vec<Problem> {
    let mut out = Vec::new();
    let events = match result {
        Err(e) => {
            if before != after {
                problem(
                    &mut out,
                    "refused",
                    format!("{command:?} was refused ({e:?}) and changed the battle"),
                );
            }
            return out;
        }
        Ok(events) => events,
    };
    if before.winner.is_some() {
        problem(
            &mut out,
            "over",
            format!("{command:?} was accepted after the end"),
        );
    }
    // Only forward.
    let order = |b: &Battle| (b.turn, b.active.index());
    if order(after) < order(before) {
        problem(
            &mut out,
            "forward",
            format!("from {:?} back to {:?}", order(before), order(after)),
        );
    }
    if after.city_damage < before.city_damage {
        problem(&mut out, "forward", "the city's damage went down".into());
    }
    if after.vortices.len() < before.vortices.len() {
        problem(&mut out, "forward", "a vortex went away".into());
    }
    let walls_raised = events
        .iter()
        .any(|e| matches!(e, BattleEvent::WallRaised { .. }));
    if !walls_raised {
        for y in 0..crate::map::GRID_H {
            for x in 0..crate::map::GRID_W {
                if !before.map.has_wall((x, y))
                    && after.map.has_wall((x, y))
                    && before.map.is_walled()
                {
                    problem(
                        &mut out,
                        "forward",
                        format!("the wall at {:?} stood up again", (x, y)),
                    );
                }
            }
        }
    }
    event_problems(&mut out, before, command, events, after);
    out
}

/// The events against the change of the battle (class 3).
fn event_problems(
    out: &mut Vec<Problem>,
    before: &Battle,
    command: &BattleCommand,
    events: &[BattleEvent],
    after: &Battle,
) {
    let rules = &after.content.rules;
    // The end.
    let ended: Vec<usize> = events
        .iter()
        .enumerate()
        .filter(|(_, e)| matches!(e, BattleEvent::Ended { .. }))
        .map(|(i, _)| i)
        .collect();
    let won_now = before.winner.is_none() && after.winner.is_some();
    match (won_now, ended.as_slice()) {
        (false, []) => {}
        (true, [i]) if *i == events.len() - 1 => {
            if events[*i]
                != (BattleEvent::Ended {
                    winner: after.winner.expect("won now"),
                })
            {
                problem(
                    out,
                    "ended",
                    format!("{:?} for winner {:?}", events[*i], after.winner),
                );
            }
        }
        _ => problem(
            out,
            "ended",
            format!(
                "winner {:?} -> {:?}, events {events:?}",
                before.winner, after.winner
            ),
        ),
    }
    // A side won now: the loser has no one left on the field, unless the turns ran out or the unit
    // went over to the winner in this command (bound or possessed: it goes back to its owner at the
    // end, an open question of the design) or fought for the winner before it.
    if let (true, Some(won)) = (won_now, after.winner) {
        let changed_sides: Vec<usize> = events
            .iter()
            .filter_map(|e| match e {
                BattleEvent::SpellEnchanted { unit, .. } => Some(*unit),
                _ => None,
            })
            .collect();
        for u in after
            .units
            .iter()
            .filter(|u| u.is_active() && u.side != won)
        {
            let was_winners = before.units.get(u.id).is_some_and(|w| w.side == won);
            if after.turn <= after.rules().turn_limit
                && !was_winners
                && !changed_sides.contains(&u.id)
            {
                problem(
                    out,
                    "winner",
                    format!("{won:?} won with unit {} of the loser on the field", u.id),
                );
            }
        }
    }
    let exhausted_at = events.iter().position(|e| *e == BattleEvent::Exhausted);
    let ran_out = won_now && after.turn > after.rules().turn_limit;
    match exhausted_at {
        Some(i) if ran_out && i + 2 == events.len() => {}
        None if !ran_out => {}
        _ => problem(
            out,
            "exhausted",
            format!(
                "turn {} of {}, events {events:?}",
                after.turn,
                after.rules().turn_limit
            ),
        ),
    }
    // The turn.
    let started: Vec<&BattleEvent> = events
        .iter()
        .filter(|e| matches!(e, BattleEvent::TurnStarted { .. }))
        .collect();
    let want: Vec<BattleEvent> = match command {
        BattleCommand::EndTurn => vec![BattleEvent::TurnStarted {
            side: after.active,
            turn: after.turn,
        }],
        _ => Vec::new(),
    };
    if started.into_iter().cloned().collect::<Vec<_>>() != want {
        problem(out, "turn", format!("{command:?} gave {events:?}"));
    }
    // Who died, who joined, who fled.
    let mut died: Vec<usize> = events
        .iter()
        .filter_map(|e| match e {
            BattleEvent::UnitDied { unit } => Some(*unit),
            _ => None,
        })
        .collect();
    died.sort_unstable();
    let mut turned_dead: Vec<usize> = after
        .units
        .iter()
        .filter(|u| {
            u.status == Status::Dead
                && before
                    .units
                    .get(u.id)
                    .is_some_and(|w| w.status != Status::Dead)
        })
        .map(|u| u.id)
        .collect();
    turned_dead.sort_unstable();
    if died != turned_dead {
        problem(
            out,
            "died",
            format!("{command:?}: UnitDied for {died:?}, dead now {turned_dead:?}"),
        );
    }
    for u in &after.units[before.units.len().min(after.units.len())..] {
        let told = events.iter().any(|e| {
            matches!(e, BattleEvent::Summoned { unit } | BattleEvent::Raised { unit } if *unit == u.id)
        });
        if !told {
            problem(out, "joined", format!("unit {} joined untold", u.id));
        }
    }
    for e in events {
        if let BattleEvent::Fled { side } = e {
            if after.units.iter().any(|u| u.side == *side && u.is_active()) {
                problem(
                    out,
                    "fled",
                    format!("{side:?} fled and has units on the field"),
                );
            }
        }
        if let BattleEvent::Moved { unit, path } = e {
            moved_problems(out, before, after, *unit, path);
        }
        if let BattleEvent::Unharmed { defender, by, .. } = e {
            if !after.units[*defender].is_immune_to(&[*by], rules) {
                problem(
                    out,
                    "unharmed",
                    format!("unit {defender} unharmed by {by:?}, which it is not immune to"),
                );
            }
        }
    }
    hit_point_problems(out, before, command, events, after);
}

/// A `Moved` event: a chain of squares the unit could enter, from beside where it stood to where it
/// stands.
fn moved_problems(
    out: &mut Vec<Problem>,
    before: &Battle,
    after: &Battle,
    unit: usize,
    path: &[Pos],
) {
    let (Some(was), Some(now)) = (before.units.get(unit), after.units.get(unit)) else {
        problem(out, "moved", format!("unit {unit} is not in the battle"));
        return;
    };
    let Some(&last) = path.last() else {
        problem(
            out,
            "moved",
            format!("unit {unit} moved along an empty path"),
        );
        return;
    };
    if last != now.cell {
        problem(
            out,
            "moved",
            format!(
                "unit {unit}'s path ends on {last:?}, it stands on {:?}",
                now.cell
            ),
        );
    }
    if was.moves_instantly() {
        return;
    }
    let mut at = was.cell;
    for &step in path {
        // A walker jumps one square of water from deck to deck.
        let jump =
            distance(at, step) == 2 && before.map.is_ship_deck(at) && before.map.is_ship_deck(step);
        if distance(at, step) != 1 && !jump {
            problem(
                out,
                "moved",
                format!("unit {unit} stepped from {at:?} to {step:?}"),
            );
        }
        if before.map.enter_cost_as(step, was.mover()).is_none() && !before.map.is_ship_deck(step) {
            problem(
                out,
                "moved",
                format!("unit {unit} entered {step:?}, which it may not"),
            );
        }
        at = step;
    }
    if now.moves_left >= was.moves_left && now.is_active() {
        problem(out, "moved", format!("unit {unit} moved for nothing"));
    }
}

/// The hit points each unit lost and gained, against what the events say.
fn hit_point_problems(
    out: &mut Vec<Problem>,
    before: &Battle,
    command: &BattleCommand,
    events: &[BattleEvent],
    after: &Battle,
) {
    let mut told: BTreeMap<usize, i32> = BTreeMap::new();
    // Units whose hit points change in ways the events do not count in points.
    let mut loose: Vec<usize> = Vec::new();
    for e in events {
        match *e {
            BattleEvent::Attacked {
                attacker,
                defender,
                dealt,
                taken,
                ..
            } => {
                *told.entry(defender).or_default() -= dealt;
                *told.entry(attacker).or_default() -= taken;
            }
            BattleEvent::Shot {
                defender, dealt, ..
            } => *told.entry(defender).or_default() -= dealt,
            BattleEvent::SpellDamaged { unit, dealt, .. }
            | BattleEvent::FieldStruck { unit, dealt, .. } => {
                *told.entry(unit).or_default() -= dealt
            }
            BattleEvent::SpellHealed { unit, healed } => *told.entry(unit).or_default() += healed,
            BattleEvent::SpellSlew { unit, .. }
            | BattleEvent::Raised { unit }
            | BattleEvent::Summoned { unit }
            | BattleEvent::SpellEnchanted { unit, .. }
            | BattleEvent::SpellDispelled { unit, .. }
            | BattleEvent::ChaosCalled { unit, .. } => loose.push(unit),
            BattleEvent::LifeDrained { .. } => {
                if let Some(c) = after.spell_caster.or(caster_unit(events)) {
                    loose.push(c);
                }
            }
            _ => {}
        }
    }
    // A unit destroyed outright (lent to the enemy by a side that lost them all, still bound at
    // the end) loses what it had without a blow: its `UnitDied` tells it.
    for e in events {
        if let BattleEvent::UnitDied { unit } = *e {
            if !told.contains_key(&unit) {
                loose.push(unit);
            }
        }
    }
    for (id, u) in after.units.iter().enumerate() {
        let Some(was) = before.units.get(id) else {
            continue;
        };
        if loose.contains(&id) || u.status != was.status && u.status != Status::Dead {
            continue;
        }
        // Life steal heals the striker by what it took, and nothing tells it.
        let steals = u.special_attacks().life_steal;
        let change = u.hit_points() - was.hit_points();
        let said = told.get(&id).copied().unwrap_or(0);
        // A unit destroyed outright after its blows (still bound at the end) loses the rest too.
        let destroyed = u.status == Status::Dead
            && events.contains(&BattleEvent::UnitDied { unit: id })
            && change <= said;
        if change != said && !(steals && change > said) && !destroyed {
            problem(
                out,
                "hit points",
                format!(
                    "{command:?}: unit {id} went from {} to {} hit points, the events say {said:+}",
                    was.hit_points(),
                    u.hit_points()
                ),
            );
        }
    }
}

/// The unit that cast, from the events of its cast.
fn caster_unit(events: &[BattleEvent]) -> Option<usize> {
    events.iter().find_map(|e| match e {
        BattleEvent::UnitSpellCast { unit, .. } => Some(*unit),
        _ => None,
    })
}
