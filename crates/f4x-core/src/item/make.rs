//! Random and prefab items (`ItemMake.c`).

use super::crafting::{self, ItemDesign};
use super::Item;
use crate::rules::ItemId;
use crate::rules::ItemPowerId;
use crate::rules::{ItemKind, ItemPowerDraws, RolledItems, Rules};
use crate::world::rng::GameRng;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grade {
    Any,
    Enchant,
    Artifact,
}

const KINDS: &[ItemKind] = &[
    ItemKind::Sword,
    ItemKind::Mace,
    ItemKind::Axe,
    ItemKind::Bow,
    ItemKind::Staff,
    ItemKind::Wand,
    ItemKind::Misc,
    ItemKind::Shield,
    ItemKind::Chainmail,
    ItemKind::Platemail,
];

pub fn make_item(
    rng: &mut GameRng,
    rules: &Rules,
    grade: Grade,
    value: u32,
    round: u32,
    taken: &mut Vec<ItemId>,
) -> Item {
    let defs = rules.items.defs();
    let rolled = rules.config.item.rolled.as_ref();
    let own = rolled.is_some_and(|r| rng.roll(100) > r.prefab_percent);
    let tries = if own {
        0
    } else {
        rules.config.item.search_tries
    };
    for _ in 0..tries {
        if defs.is_empty() {
            break;
        }
        let def = &defs[rng.roll(defs.len() as u32) as usize - 1];
        let wrong_grade = match grade {
            Grade::Any => false,
            Grade::Enchant => def.flag,
            Grade::Artifact => !def.flag,
        };
        let least = value * rules.config.item.prefab_least_percent / 100;
        let out_of_range = value != 0 && (def.cost > value || least > def.cost);
        let id = ItemId::new(def.num);
        let too_early = rolled.is_some_and(|r| {
            round < r.early_until && def.powers.iter().any(|p| r.late_powers.contains(p))
        });
        if taken.contains(&id) || wrong_grade || out_of_range || too_early {
            continue;
        }
        taken.push(id);
        return Item::from_def(def);
    }
    match rolled {
        Some(roll) if value > 0 => rolled_item(rng, rules, roll, grade, value, round),
        _ => random_item(rng, rules, grade, value),
    }
}

/// An item of `RolledItems`.
fn rolled_item(
    rng: &mut GameRng,
    rules: &Rules,
    roll: &RolledItems,
    grade: Grade,
    value: u32,
    round: u32,
) -> Item {
    let mut kind = drawn(rng, &roll.kinds).unwrap_or(ItemKind::Misc);
    if let Some((below, dear, cheap)) = roll.cheap_kind {
        if value < below && kind == dear {
            kind = cheap;
        }
    }
    let (first, last) = kind.icon_range();
    let mut design = ItemDesign {
        name: String::new(),
        kind,
        icon: first + rng.roll(u32::from(last - first) + 1) as u16 - 1,
        powers: Vec::new(),
        charges: None,
    };
    let early = round < roll.early_until;
    let weights = |weight: fn(&ItemPowerDraws) -> u32| -> Vec<(usize, u32)> {
        (rules.item_powers.defs().iter().enumerate())
            .map(|(i, p)| (i, weight(&p.draws)))
            .collect()
    };
    let (plain, dear) = if early {
        (weights(|d| d.early), weights(|d| d.early_dear))
    } else {
        (weights(|d| d.later), weights(|d| d.later_dear))
    };
    let dear_slots = if value < roll.dear_from {
        0
    } else if early || value >= roll.very_dear_from {
        2
    } else {
        1
    };
    let least = value * rules.config.item.prefab_least_percent / 100;
    for _ in 0..roll.item_tries {
        design.powers.clear();
        for tried in 1..=roll.power_tries {
            let table = if design.powers.len() < dear_slots {
                &dear
            } else {
                &plain
            };
            let Some(power) = drawn(rng, table).map(|i| &rules.item_powers.defs()[i]) else {
                break;
            };
            let barred = grade == Grade::Enchant && power.artifact_only;
            if !barred && power.kinds.contains(&kind) && crafting::fits(&design, power, rules) {
                design.powers.push(ItemPowerId::new(power.num));
                if crafting::cost(&design, rules) > value {
                    design.powers.pop();
                }
            }
            // The longer the search, the less will do.
            let enough = u64::from(value) * u64::from(roll.power_tries - tried);
            let cost = u64::from(crafting::cost(&design, rules));
            if design.powers.len() >= rules.config.item.max_powers
                || cost * u64::from(roll.power_tries) >= enough
            {
                break;
            }
        }
        if (least..=value).contains(&crafting::cost(&design, rules)) {
            break;
        }
    }
    crafting::build(&design, rules)
}

fn drawn<T: Copy>(rng: &mut GameRng, table: &[(T, u32)]) -> Option<T> {
    let total: u32 = table.iter().map(|&(_, weight)| weight).sum();
    if total == 0 {
        return None;
    }
    let mut left = rng.roll(total);
    table.iter().find_map(|&(what, weight)| {
        if left <= weight {
            return Some(what);
        }
        left -= weight;
        None
    })
}

pub fn random_item(rng: &mut GameRng, rules: &Rules, grade: Grade, value: u32) -> Item {
    let item_rules = &rules.config.item;
    let value = if value == 0 {
        item_rules.random_value_base
            + (rng.roll(item_rules.random_value_steps) - 1) * item_rules.random_value_step
    } else {
        value
    };
    let kind = KINDS[rng.roll(10) as usize - 1];
    let (max_cost, max_powers) = match grade {
        Grade::Enchant => (
            crafting::Craft::EnchantItem.max_power_cost(rules),
            item_rules.enchant_random_powers,
        ),
        _ => (
            item_rules.random_max_power_cost,
            if item_rules.many_power_kinds.contains(&kind) {
                item_rules.many_random_powers
            } else {
                item_rules.other_random_powers
            },
        ),
    };
    let plain: Vec<_> = rules
        .item_powers
        .defs()
        .iter()
        .filter(|p| p.bonus.is_some())
        .collect();
    let mut design = ItemDesign {
        name: String::new(),
        kind,
        icon: {
            let (first, last) = kind.icon_range();
            first + rng.roll(u32::from(last - first) + 1) as u16 - 1
        },
        powers: Vec::new(),
        charges: None,
    };
    let mut groups: Vec<u8> = Vec::new();
    let mut tries = 0;
    while !plain.is_empty() {
        tries += 1;
        let power = plain[rng.roll(plain.len() as u32) as usize - 1];
        if power.kinds.contains(&kind) && power.cost <= max_cost && !groups.contains(&power.group) {
            groups.push(power.group);
            design.powers.push(ItemPowerId::new(power.num));
        }
        if !design.powers.is_empty()
            && (design.powers.len() == max_powers
                || crafting::cost(&design, rules) > value
                || tries > item_rules.search_tries)
        {
            break;
        }
        if tries > 20 * item_rules.search_tries {
            break;
        }
    }
    crafting::build(&design, rules)
}
