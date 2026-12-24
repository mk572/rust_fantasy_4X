//! Where each side's units stand, and the game settings that change the fight.

use f4x_def::rules::stats::{ModOp, Modifier, Source, Stat};
use f4x_def::settings::RuleSettings;

use super::Battle;
use crate::map::{deployment_order, layout, Pos};
use crate::unit::BattleUnit;
use f4x_def::rules::DeploymentRules;

pub struct Placement<'a> {
    pub cells: Vec<Pos>,
    pub decks: &'a [(usize, Vec<Pos>)],
    pub carried_by: &'a [Option<usize>],
    pub hull_cells: &'a [Pos],
    pub occupied: &'a [Pos],
    pub rules: &'a DeploymentRules,
}

pub fn place_side(units: &mut [BattleUnit], placement: Placement) -> Vec<bool> {
    let Placement {
        cells,
        decks,
        carried_by,
        hull_cells,
        occupied,
        rules,
    } = placement;
    let order = deployment_order(units, rules);
    let mut placed = vec![false; units.len()];
    let mut taken: Vec<Pos> = occupied.to_vec();
    let mut room: Vec<Pos> = Vec::new();
    for (ship, deck) in decks {
        units[*ship].cell = deck[0];
        units[*ship].sheet_mut().modifiers.push(Modifier::new(
            Stat::Moves,
            ModOp::Set,
            0,
            Source::Other,
        ));
        placed[*ship] = true;
        taken.push(deck[0]);
        let centre = (
            deck.iter().map(|c| c.0).sum::<i32>() / deck.len() as i32,
            deck.iter().map(|c| c.1).sum::<i32>() / deck.len() as i32,
        );
        let mut rest: Vec<Pos> = deck[1..].to_vec();
        rest.sort_by_key(|c| (c.0 - centre.0).abs() + (c.1 - centre.1).abs());
        let mut rest = rest.into_iter();
        for (i, carrier) in carried_by.iter().enumerate() {
            if *carrier == Some(*ship) {
                if let Some(cell) = rest.next() {
                    units[i].cell = cell;
                    placed[i] = true;
                    taken.push(cell);
                }
            }
        }
        room.extend(rest);
    }
    let mut room = room.into_iter();
    for (i, carrier) in carried_by.iter().enumerate() {
        if carrier.is_some() && !placed[i] {
            if let Some(cell) = room.next() {
                units[i].cell = cell;
                placed[i] = true;
                taken.push(cell);
            }
        }
    }
    let spare = if hull_cells.is_empty() {
        Vec::new()
    } else {
        nearest_first(&cells)
    };
    let beside = |c: &Pos| {
        hull_cells
            .iter()
            .any(|h| (h.0 - c.0).abs().max((h.1 - c.1).abs()) <= 1)
    };
    for &i in &order {
        if !placed[i] {
            let open = || {
                cells
                    .iter()
                    .chain(&spare)
                    .copied()
                    .filter(|c| !taken.contains(c) && !hull_cells.contains(c))
            };
            let free = open().find(|c| !beside(c)).or_else(|| open().next());
            if let Some(cell) = free {
                units[i].cell = cell;
                placed[i] = true;
                taken.push(cell);
            }
        }
    }
    placed
}

pub fn hull_cells(deck: &[Pos]) -> Vec<Pos> {
    let span = |of: fn(&Pos) -> i32| {
        let low = deck.iter().map(of).min().unwrap_or(0);
        low..deck.iter().map(of).max().map_or(low, |high| high + 1)
    };
    let columns = span(|c| c.0);
    span(|c| c.1)
        .flat_map(|y| columns.clone().map(move |x| (x, y)))
        .collect()
}

fn nearest_first(cells: &[Pos]) -> Vec<Pos> {
    let mut all: Vec<Pos> = (0..layout::H)
        .flat_map(|y| (0..layout::W).map(move |x| (x, y)))
        .filter(|&(x, y)| layout::in_band(layout::W - 1 - x, y))
        .collect();
    all.sort_by_key(|&(x, y)| {
        let away = cells
            .iter()
            .map(|c| (c.0 - x).abs().max((c.1 - y).abs()))
            .min()
            .unwrap_or(0);
        (away, y, x)
    });
    all
}

impl Battle {
    pub fn apply_settings(&mut self, rules: &RuleSettings) {
        self.melee_vs_fliers = rules.melee_vs_fliers;
        self.walls_cover_city = rules.walls_cover_city;
        self.death_immunity_exceptions = rules.death_immunity_exceptions;
        self.magic_immunity_exceptions = rules.magic_immunity_exceptions;
        self.max_side = rules.max_battle_side;
        self.illusion_immunity_protects = rules.illusion_immunity_protects;
    }
}
