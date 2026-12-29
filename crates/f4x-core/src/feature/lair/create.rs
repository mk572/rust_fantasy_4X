//! Guards and treasure from a budget (`Create_Lair`).

use rand_pcg::Pcg64Mcg;

use super::Lair;
use crate::feature::def::FeatureKind;
use crate::map::Plane;
use crate::rules::lair::{GuardPairs, HoardKind, LairRules, LairStyle, Roll};
use crate::rules::unit_flag::UnitFlag;
use crate::rules::{Realm, UnitId};
use crate::world::rng::random;
use f4x_def::content::Content;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteType {
    Tower,
    Node(Realm),
    Holy,
    Wild,
}

pub fn site_type(def: &crate::feature::def::FeatureDef) -> SiteType {
    match def.kind {
        FeatureKind::Tower => SiteType::Tower,
        FeatureKind::Node => def.realm.map_or(SiteType::Wild, SiteType::Node),
        _ if def.holy => SiteType::Holy,
        _ => SiteType::Wild,
    }
}

fn guard_realm(
    rng: &mut Pcg64Mcg,
    site: SiteType,
    content: &Content,
    realms_off: crate::rules::lair::RealmsOff,
) -> Option<Realm> {
    let rules = &content.rules.lairs;
    let table = |rng: &mut Pcg64Mcg, weights| {
        let weights = &realms_off.of(weights);
        LairRules::realm_for(
            weights,
            random(rng, LairRules::total(weights) as i32) as u32,
        )
    };
    let realm = match site {
        SiteType::Node(realm) => Some(realm)
            .filter(|r| rules.node_own_realms.contains(r))
            .unwrap_or(rules.node_other),
        SiteType::Tower => table(rng, &rules.tower_realms),
        SiteType::Holy => table(rng, &rules.holy_realms),
        // The original falls through to nature in every case; the intended split is ours (ReMoM marks it a bug).
        SiteType::Wild => table(rng, &rules.wild_realms),
    };
    Some(realm)
}

fn dearest_under(
    list: &[(UnitId, i32)],
    limit: i32,
    not: Option<UnitId>,
) -> Option<&(UnitId, i32)> {
    let mut best: Option<&(UnitId, i32)> = None;
    for c in list {
        if not == Some(c.0) {
            continue;
        }
        if c.1 > best.map_or(0, |b| b.1) && c.1 < limit {
            best = Some(c);
        }
    }
    best
}

fn pick_guards(
    rng: &mut Pcg64Mcg,
    rules: &LairRules,
    style: LairStyle,
    list: &[(UnitId, i32)],
    mut budget: i32,
) -> (Vec<(UnitId, u32)>, i32, i32) {
    // 1.50, note 015.
    let (max_first, first_spread, second_spread) = if style.stronger {
        let p = &rules.patch_150;
        (p.max_first_guards, p.first_spread, p.second_spread)
    } else {
        (
            rules.max_first_guards,
            rules.first_spread,
            rules.second_spread,
        )
    };
    let mut guards: Vec<(UnitId, u32)> = Vec::new();
    let draw = |rng: &mut Pcg64Mcg, budget: i32, spread: i32, not: Option<UnitId>| {
        for _ in 0..200 {
            let limit = budget / random(rng, spread);
            if let Some(c) = dearest_under(list, limit, not) {
                return Some(*c);
            }
        }
        None
    };
    let mut first_value = 0;
    let mut second_value = 0;
    let (mut first_count, mut first_cost) = (0, 0);
    if let Some((id, cost)) = draw(rng, budget, first_spread, None) {
        let mut count = budget / cost;
        if count > 1 && random(rng, 2) == 1 {
            count -= 1;
        }
        count = count.min(max_first);
        budget -= cost * count;
        (first_count, first_cost) = (count, cost);
        first_value = cost * count;
        guards.push((id, count as u32));
    }
    if first_count > 0 {
        let first_id = guards[0].0;
        if let Some((id, cost)) = draw(rng, budget, second_spread - first_count, Some(first_id)) {
            let count = (budget / cost).min(rules.max_guards as i32 - first_count);
            if count > 0 {
                second_value = cost * count;
                guards.push((id, count as u32));
                if rules.dearer_guard_first && cost > first_cost {
                    guards.swap(0, 1);
                    (first_value, second_value) = (second_value, first_value);
                }
            }
        }
    }
    (guards, first_value, second_value)
}

/// Two creatures and numbers of them, worth about the budget; the dearer first, but an invisible one last.
fn draw_pair(
    rng: &mut Pcg64Mcg,
    content: &Content,
    pairs: &GuardPairs,
    tower: bool,
    list: &[(UnitId, i32)],
    budget: i32,
) -> Option<Vec<(UnitId, u32)>> {
    let units = &content.rules.units;
    let traits = |id: UnitId| units.get(id).guard;
    let unseen = |id: UnitId| {
        let flags = content.rules.flags_of(&units.get(id).abilities);
        flags.contains(UnitFlag::Invisible)
    };
    let list: Vec<_> = (list.iter().copied())
        .filter(|&(id, _)| tower || traits(id).least_budget <= budget)
        .collect();
    let most = content.rules.lairs.max_guards as i32;
    let fits = |a: (UnitId, i32), b: (UnitId, i32)| {
        a.0 != b.0
            && !(traits(a.0).not_alone && traits(b.0).no_company)
            && (!tower || a.1.max(b.1) > pairs.tower_dearer_than)
    };
    if !list.iter().any(|&a| list.iter().any(|&b| fits(a, b))) {
        return None;
    }
    let mut within = pairs.within_percent;
    while within <= 100 {
        for _ in 0..pairs.pairs {
            let mut first = list[random(rng, list.len() as i32) as usize - 1];
            let mut second = list[random(rng, list.len() as i32) as usize - 1];
            if unseen(first.0) || (!unseen(second.0) && first.1 < second.1) {
                (first, second) = (second, first);
            }
            if !fits(first, second) {
                continue;
            }
            let kept = traits(first.0).kept_percent;
            if kept.is_some_and(|percent| random(rng, 100) > percent as i32) {
                continue;
            }
            for _ in 0..pairs.numbers {
                let n = random(rng, most + 1 - i32::from(tower)) - i32::from(!tower);
                let m = random(rng, most + 1) - 1;
                let off = (first.1 * n + second.1 * m - budget).abs();
                if n + m > most || off * 100 > budget * within {
                    continue;
                }
                let guards: Vec<_> = [(first.0, n as u32), (second.0, m as u32)]
                    .into_iter()
                    .filter(|&(_, count)| count > 0)
                    .collect();
                if !matches!(guards[..], [(alone, _)] if traits(alone).not_alone) {
                    return (!guards.is_empty()).then_some(guards);
                }
                break;
            }
        }
        within += pairs.loosen_percent.max(1);
    }
    None
}

/// The rarest spell of at most `rarity` that `loot` can pay.
fn payable(rarity: i32, loot: i32, price: impl Fn(i32) -> i32) -> i32 {
    (1..=rarity)
        .rev()
        .find(|&r| price(r) <= loot)
        .unwrap_or_default()
}

/// The rarity and what is left when a spell of `rolled` joins the one of rarity `held` (`spells_fit_hoard`).
fn raise_spell(
    held: i32,
    rolled: i32,
    most: i32,
    loot: i32,
    price: impl Fn(i32) -> i32,
) -> (i32, i32) {
    let whole = loot + price(held);
    if held >= most || price(held + 1) > whole {
        return (held, loot);
    }
    let rarity = payable((held + rolled).min(most), whole, &price);
    (rarity, whole - price(rarity))
}

fn hoard_table(table: &[(HoardKind, u32)], style: LairStyle) -> Vec<(HoardKind, u32)> {
    table
        .iter()
        .copied()
        .filter(|(k, _)| !(style.no_heroes && matches!(k, HoardKind::Item | HoardKind::Prisoner)))
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn fill_hoard(
    rng: &mut Pcg64Mcg,
    rules: &LairRules,
    style: LairStyle,
    lair: &mut Lair,
    site: SiteType,
    plane: Plane,
    guard_value: i32,
    second_value: i32,
    treasure_percent: i32,
) {
    if style.treasure {
        fill_hoard_150(
            rng,
            rules,
            style,
            lair,
            site,
            plane,
            guard_value + second_value * rules.patch_150.second_share / 100,
        );
        return;
    }
    let mut loot = guard_value + second_value * rules.second_share / 100;
    loot = loot * treasure_percent / 100;
    let plane_loot = rules.plane_loot[plane.index()];
    loot = loot * (plane_loot.base + random(rng, plane_loot.rolls)) / 100;
    loot = loot.max(rules.min_loot);
    let whole = loot;
    let mut special = 0i32;
    let spell_price = |rarity: i32| rarity * rarity * rules.spell_cost;
    if site == SiteType::Tower {
        let mut rarity = random(rng, rules.spell_rarities);
        loot += rules.tower_spell_refund;
        if rules.spells_fit_hoard {
            rarity = payable(rarity, loot, spell_price);
        }
        loot -= spell_price(rarity);
        special = rarity;
    }
    let table = hoard_table(&rules.hoard, style);
    let total: i32 = table.iter().map(|(_, w)| *w as i32).sum();
    let coin = |rng: &mut Pcg64Mcg, loot: i32| {
        (random(rng, rules.coin_rolls) * rules.coin_step).min(loot) / 10 * 10
    };
    let mut guard = 0;
    while loot >= rules.min_loot && guard < 2000 {
        guard += 1;
        let mut slot = random(rng, total);
        let kind = table
            .iter()
            .find(|(_, w)| {
                slot -= *w as i32;
                slot <= 0
            })
            .map(|(k, _)| *k);
        match kind {
            Some(HoardKind::Gold) => {
                let price = coin(rng, loot);
                loot -= rules.coin_cost;
                lair.gold += price as u32;
            }
            Some(HoardKind::Mana) => {
                let price = coin(rng, loot);
                loot -= rules.coin_cost;
                lair.mana += price as u32;
            }
            Some(HoardKind::Item) => {
                if lair.items.len() < rules.max_items && loot >= rules.item_min {
                    let price = (rules.item_base + random(rng, rules.item_rolls) * rules.item_step)
                        .min(loot)
                        / 10
                        * 10;
                    loot -= price;
                    lair.items.push(price as u32);
                }
            }
            Some(HoardKind::Prisoner) => {
                if loot >= rules.prisoner_min && !lair.prisoner {
                    lair.prisoner = true;
                    loot -= rules.prisoner_cost;
                }
            }
            Some(HoardKind::Spell) => {
                let rarity = random(rng, rules.spell_rarities);
                if rules.spells_fit_hoard {
                    (special, loot) =
                        raise_spell(special, rarity, rules.spell_total, loot, spell_price);
                } else if spell_price(rarity) <= loot && special < rules.spell_total {
                    loot -= spell_price(rarity);
                    special = (special + rarity).min(rules.spell_total);
                }
            }
            Some(HoardKind::Special) if rules.special_takes_all => {
                if loot >= rules.special_min {
                    let double = whole >= rules.special_double_sure;
                    special = if double { 6 } else { 5 };
                    loot = 0;
                }
            }
            Some(HoardKind::Special) => {
                if random(rng, rules.double_chance) == 1 && loot >= rules.special_double_min
                    || loot >= rules.special_double_sure
                {
                    special = 6;
                    loot -= rules.special_cost;
                } else if loot >= rules.special_min {
                    special = 5;
                    loot -= rules.special_cost;
                }
            }
            None => {}
        }
    }
    if special > rules.spell_total {
        lair.gold = 0;
        lair.mana = 0;
        lair.items.clear();
        lair.prisoner = false;
    }
    lair.special = special as u8;
}

/// 1.50 notes 016 to 025.
fn fill_hoard_150(
    rng: &mut Pcg64Mcg,
    rules: &LairRules,
    style: LairStyle,
    lair: &mut Lair,
    site: SiteType,
    plane: Plane,
    value: i32,
) {
    let p = &rules.patch_150;
    let mut loot = value * p.plane_loot_percent[plane.index()] / 100 + p.bonus;
    let mut special = 0i32;
    let spell_price = |rarity: i32| rarity * rarity * p.spell_cost;
    if site == SiteType::Tower {
        let rarity = random(rng, rules.spell_rarities);
        if rules.spells_fit_hoard {
            loot += rules.tower_spell_refund;
            special = payable(rarity, loot, spell_price);
            loot -= spell_price(special);
        } else if spell_price(rarity) <= loot {
            loot -= spell_price(rarity);
            special = rarity;
        }
    }
    let table = hoard_table(&p.hoard, style);
    let total: i32 = table.iter().map(|(_, w)| *w as i32).sum();
    let coin = |rng: &mut Pcg64Mcg, step: i32, loot: i32| {
        (random(rng, p.coin_rolls) * step).min(loot) / 10 * 10
    };
    let mut guard = 0;
    while loot >= rules.min_loot && guard < 2000 {
        guard += 1;
        let mut slot = random(rng, total);
        let kind = table
            .iter()
            .find(|(_, w)| {
                slot -= *w as i32;
                slot <= 0
            })
            .map(|(k, _)| *k);
        match kind {
            Some(HoardKind::Gold) => {
                let amount = coin(rng, p.gold_step, loot);
                loot -= amount;
                lair.gold += amount as u32;
            }
            Some(HoardKind::Mana) => {
                let amount = coin(rng, p.mana_step, loot);
                loot -= amount;
                lair.mana += amount as u32;
            }
            Some(HoardKind::Item) => {
                if lair.items.len() < rules.max_items && loot >= rules.item_min {
                    let price =
                        (p.item_base + random(rng, p.item_rolls) * p.item_step).min(loot) / 10 * 10;
                    loot -= price;
                    lair.items.push((price * p.item_max_percent / 100) as u32);
                }
            }
            Some(HoardKind::Prisoner) => {
                if loot >= rules.prisoner_min && !lair.prisoner {
                    lair.prisoner = true;
                    loot -= p.prisoner_cost;
                }
            }
            Some(HoardKind::Spell) => {
                let rarity = random(rng, rules.spell_rarities);
                if rules.spells_fit_hoard {
                    (special, loot) =
                        raise_spell(special, rarity, rules.spell_total, loot, spell_price);
                } else if special == 0 && spell_price(rarity) <= loot {
                    loot -= spell_price(rarity);
                    special = rarity;
                }
            }
            Some(HoardKind::Special) => {
                if random(rng, 100) <= p.special_discard_percent {
                    continue;
                }
                if special <= rules.spell_total && loot >= p.special_cost {
                    let double = loot >= p.special_double_sure;
                    special = if double { 6 } else { 5 };
                    let dearer = p.special_double_cost.filter(|_| double);
                    loot -= dearer.unwrap_or(p.special_cost);
                }
            }
            None => {}
        }
    }
    lair.special = special as u8;
}

fn patched_cost(rules: &LairRules, id: UnitId) -> Option<i32> {
    let changed = rules.patch_150.costs.iter().find(|(n, _)| *n == id);
    changed.map(|&(_, cost)| cost)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn restock(
    rng: &mut Pcg64Mcg,
    content: &Content,
    style: LairStyle,
    lair: &mut Lair,
    guards: &[(UnitId, u32)],
    site: SiteType,
    plane: Plane,
    treasure_percent: i32,
) {
    let rules = &content.rules.lairs;
    let values = guards.iter().map(|&(id, count)| {
        let patched = style.stronger.then(|| patched_cost(rules, id)).flatten();
        patched.unwrap_or(super::guard_cost(content.rules.units.get(id))) * count as i32
    });
    let (first, total) = values.fold((0, 0), |(first, total), v| (v.max(first), total + v));
    (lair.gold, lair.mana, lair.prisoner, lair.special) = (0, 0, false, 0);
    lair.spell = 0;
    lair.vial = false;
    lair.items.clear();
    let plane = if site == SiteType::Tower {
        Plane::Arcanus
    } else {
        plane
    };
    fill_hoard(
        rng,
        rules,
        style,
        lair,
        site,
        plane,
        first,
        total - first,
        treasure_percent,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn create(
    rng: &mut Pcg64Mcg,
    content: &Content,
    plane: Plane,
    site: SiteType,
    realm: Option<Realm>,
    budget: i32,
    guard_percent: i32,
    treasure_percent: i32,
    style: LairStyle,
) -> (Lair, Vec<(UnitId, u32)>) {
    let rules = &content.rules.lairs;
    let budget = budget * guard_percent / 100;
    let mut list = realm
        .or_else(|| guard_realm(rng, site, content, style.realms_off))
        .map_or_else(Vec::new, |realm| super::guard_candidates(content, realm));
    if style.stronger {
        for (id, cost) in &mut list {
            *cost = patched_cost(rules, *id).unwrap_or(*cost);
        }
    }
    if let Some((dear, least)) = rules.dear_guards {
        if site != SiteType::Tower && budget <= least {
            list.retain(|&(_, cost)| cost <= dear);
        }
    }
    let tower = site == SiteType::Tower;
    let drawn = (rules.guard_pairs.as_ref())
        .and_then(|pairs| draw_pair(rng, content, pairs, tower, &list, budget));
    let (guards, first, second) = match drawn {
        Some(guards) => {
            let worth = |&(id, count): &(UnitId, u32)| {
                super::guard_cost(content.rules.units.get(id)) * count as i32
            };
            let (first, second) = (guards.first(), guards.get(1));
            let (first, second) = (first.map_or(0, worth), second.map_or(0, worth));
            (guards, first, second)
        }
        None => pick_guards(rng, rules, style, &list, budget),
    };
    let mut lair = Lair {
        intact: true,
        gold: 0,
        mana: 0,
        items: Vec::new(),
        prisoner: false,
        special: 0,
        spell: 0,
        vial: false,
        fought_by: Vec::new(),
        apparent: None,
    };
    fill_hoard(
        rng,
        rules,
        style,
        &mut lair,
        site,
        plane,
        first,
        second,
        treasure_percent,
    );
    (lair, guards)
}

pub fn tower_budget(rng: &mut Pcg64Mcg, content: &Content, style: LairStyle) -> i32 {
    let rules = &content.rules.lairs;
    let b = if style.stronger {
        &rules.patch_150.tower_budget
    } else {
        &rules.tower_budget
    };
    b.base + b.step * random(rng, b.rolls)
}

pub fn node_budget(
    rng: &mut Pcg64Mcg,
    content: &Content,
    plane: Plane,
    power: i32,
    magic_percent: i32,
) -> i32 {
    let rules = &content.rules.lairs;
    if let Some(t) = &rules.node_tiles {
        let size = (power - t.plane_less[plane.index()]).max(0);
        return ((t.base + random(rng, t.rolls)) * size * t.step).min(rules.node_cap);
    }
    (power * power * (rules.node_base + random(rng, rules.node_rolls)) * magic_percent / 100)
        .min(rules.node_cap)
}

pub fn site_budget(
    rng: &mut Pcg64Mcg,
    content: &Content,
    plane: Plane,
    strong: bool,
    style: LairStyle,
) -> i32 {
    let rules = &content.rules.lairs;
    let (strong_rolls, weak_rolls) = if style.stronger {
        (&rules.patch_150.strong_budget, &rules.patch_150.weak_budget)
    } else {
        (&rules.strong_budget, &rules.weak_budget)
    };
    roll_budget(
        rng,
        if strong {
            strong_rolls[plane.index()]
        } else {
            weak_rolls[plane.index()]
        },
    )
}

pub fn roll_budget(rng: &mut Pcg64Mcg, roll: Roll) -> i32 {
    roll.base + random(rng, roll.rolls) * roll.step
}
