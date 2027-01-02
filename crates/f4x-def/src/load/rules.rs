//! Loading and cross-reference validation of the rules.

use crate::rules::{MakerGive, MakerNeed, PriceCause, PricedSpell};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use crate::rules::effects::{Effect, EffectRule, Trigger};
use crate::rules::{
    AbilityDef, AbilityId, BuildingDef, Def, Discount, Duration, HeroTemplate, ItemDef,
    ItemPowerDef, LevelPathDef, PickGain, RaceDef, Realm, RealmDef, Registry, RetortDef, Rules,
    RulesConfig, SpellDef, Stat, UnitDef, UnitKind, WizardDef,
};

use super::patch::{merge_keyed, merge_table, Keying, Merged};
use super::{id_problem, ContentError};
use crate::issue::{ContentIssue, Element, IssueKind, Issues};

fn find(dirs: &[&Path], name: &str) -> Option<std::path::PathBuf> {
    dirs.iter().map(|d| d.join(name)).find(|p| is_there(p))
}

pub(super) fn is_there(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

fn parse<T: serde::de::DeserializeOwned>(dirs: &[&Path], name: &str) -> Result<T, ContentError> {
    let text = super::patch::read_record(
        dirs,
        name,
        |t| ron::from_str::<T>(t).map(|_| ()),
        ContentError::parse,
    )?;
    ron::from_str(&text).map_err(|e| ContentError::parse(name, &text, &e))
}

fn table<T: Def>(file: &str, defs: Vec<T>, off: &[u16], problems: &mut Issues) -> Registry<T> {
    Registry::try_new_with_off(defs, |n| off.binary_search(&n).is_ok()).unwrap_or_else(|e| {
        problems.duplicate(file, "", "the number of a row (rows must rise)", e);
        Registry::default()
    })
}

fn parse_into<T: serde::de::DeserializeOwned>(
    dirs: &[&Path],
    name: &str,
    issues: &mut Issues,
) -> Option<T> {
    match parse(dirs, name) {
        Ok(v) => Some(v),
        Err(e) => {
            issues.extend_error(e);
            None
        }
    }
}

const TABLE_FILES: [&str; 10] = [
    "races.ron",
    "wizards.ron",
    "units.ron",
    "abilities.ron",
    "buildings.ron",
    "retorts.ron",
    "spells.ron",
    "items.ron",
    "item_powers.ron",
    "level_paths.ron",
];

type Merges = std::collections::HashMap<&'static str, Merged>;

fn merge_tables(dirs: &[&Path], issues: &mut Issues) -> Merges {
    let mut out = Merges::new();
    for name in TABLE_FILES {
        if name == "wizards.ron" && find(dirs, name).is_none() {
            out.insert(name, Merged::empty());
            continue;
        }
        match merge_table(dirs, name) {
            Ok(m) => {
                out.insert(name, m);
            }
            Err(e) => issues.extend_error(e),
        }
    }
    out
}

fn merge_keyed_tables(dirs: &[&Path], merges: &mut Merges, issues: &mut Issues) {
    let unit = |t: &str| t.trim().parse::<u16>().ok().map(|n| n.to_string());
    let realm = |t: &str| -> Option<String> {
        let t = t.trim();
        (!t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
            .then(|| t.to_string())
    };
    let by_unit = Keying {
        field: "unit",
        numbered: false,
        canon: &unit,
    };
    let by_realm = Keying {
        field: "realm",
        numbered: false,
        canon: &realm,
    };
    for (name, keying, optional) in [
        ("heroes.ron", &by_unit, true),
        ("realms.ron", &by_realm, false),
    ] {
        if optional && find(dirs, name).is_none() {
            merges.insert(name, Merged::empty());
            continue;
        }
        match merge_keyed(dirs, name, keying) {
            Ok(m) => {
                merges.insert(name, m);
            }
            Err(e) => issues.extend_error(e),
        }
    }
}

fn table_into<T: serde::de::DeserializeOwned>(
    merges: &Merges,
    name: &str,
    issues: &mut Issues,
) -> Option<Vec<T>> {
    let merged = merges.get(name)?;
    let parsed = merged.check::<T>().and_then(|()| {
        ron::from_str(&merged.text).map_err(|e| ContentError::parse(name, &merged.text, &e))
    });
    match parsed {
        Ok(v) => Some(v),
        Err(e) => {
            issues.extend_error(e);
            None
        }
    }
}

pub fn load_rules(dirs: &[&Path]) -> Result<Rules, ContentError> {
    let dir = dirs;
    let mut issues = Issues::new();
    let mut merges = merge_tables(dir, &mut issues);
    merge_keyed_tables(dir, &mut merges, &mut issues);
    let races = table_into::<RaceDef>(&merges, "races.ron", &mut issues);
    let hero_templates = table_into::<HeroTemplate>(&merges, "heroes.ron", &mut issues);
    let wizards = table_into::<WizardDef>(&merges, "wizards.ron", &mut issues);
    let units = table_into::<UnitDef>(&merges, "units.ron", &mut issues);
    let abilities = table_into::<AbilityDef>(&merges, "abilities.ron", &mut issues);
    let buildings = table_into::<BuildingDef>(&merges, "buildings.ron", &mut issues);
    let realms = table_into::<RealmDef>(&merges, "realms.ron", &mut issues);
    let retorts = table_into::<RetortDef>(&merges, "retorts.ron", &mut issues);
    let spells = table_into::<SpellDef>(&merges, "spells.ron", &mut issues);
    let items = table_into::<ItemDef>(&merges, "items.ron", &mut issues);
    let item_powers = table_into::<ItemPowerDef>(&merges, "item_powers.ron", &mut issues);
    let level_paths = table_into::<LevelPathDef>(&merges, "level_paths.ron", &mut issues);
    let config = parse_into::<RulesConfig>(dir, "rules.ron", &mut issues);
    let estimate = parse_into::<crate::rules::unit_estimate::UnitEstimate>(
        dir,
        "unit_estimate.ron",
        &mut issues,
    );
    let battle = parse_into::<crate::rules::BattleRules>(dir, "battle.ron", &mut issues);
    let lairs = parse_into::<crate::rules::lair::LairRules>(dir, "lairs.ron", &mut issues);
    if let Some(range) = config.as_ref().map(|c| &c.casting_range) {
        if range.beyond.windows(2).any(|w| w[0] >= w[1])
            || range.beyond.last().is_some_and(|&l| l >= range.far)
        {
            issues.conflict(
                "rules.ron",
                "casting_range",
                "beyond must rise and end below `far`",
            );
        }
    }
    let (
        Some(config),
        Some(races),
        Some(units),
        Some(abilities),
        Some(buildings),
        Some(realms),
        Some(spells),
        Some(items),
        Some(item_powers),
        Some(level_paths),
        Some(retorts),
        Some(battle),
        Some(lairs),
        Some(estimate),
    ) = (
        config,
        races,
        units,
        abilities,
        buildings,
        realms,
        spells,
        items,
        item_powers,
        level_paths,
        retorts,
        battle,
        lairs,
        estimate,
    )
    else {
        return Err(ContentError::new(issues.into_vec()));
    };
    if !issues.is_empty() {
        return Err(ContentError::new(issues.into_vec()));
    }
    let off = merges
        .iter()
        .filter(|(_, m)| !m.disabled.is_empty())
        .map(|(name, m)| (*name, m.disabled.clone()))
        .collect();
    let parts = Parts {
        off,
        config,
        races,
        units,
        abilities,
        buildings,
        realms,
        spells,
        items,
        item_powers,
        level_paths,
        wizards: wizards.unwrap_or_default(),
        retorts,
        hero_templates: hero_templates.unwrap_or_default(),
        estimate,
        battle,
        lairs,
    };
    assemble(parts)
}

struct Parts {
    off: std::collections::HashMap<&'static str, Vec<u16>>,
    config: RulesConfig,
    races: Vec<RaceDef>,
    units: Vec<UnitDef>,
    abilities: Vec<AbilityDef>,
    buildings: Vec<BuildingDef>,
    realms: Vec<RealmDef>,
    spells: Vec<SpellDef>,
    items: Vec<ItemDef>,
    item_powers: Vec<ItemPowerDef>,
    level_paths: Vec<LevelPathDef>,
    wizards: Vec<WizardDef>,
    retorts: Vec<RetortDef>,
    hero_templates: Vec<HeroTemplate>,
    estimate: crate::rules::unit_estimate::UnitEstimate,
    battle: crate::rules::BattleRules,
    lairs: crate::rules::lair::LairRules,
}

fn element_of(file: &str) -> Option<Element> {
    match file {
        "wizards.ron" => Some(Element::Wizard),
        "items.ron" => Some(Element::Item),
        _ => None,
    }
}

fn out_of_order<T>(
    file: &str,
    element: Element,
    rows: &mut Vec<T>,
    num: impl Fn(&T) -> u16,
    degraded: &mut Vec<ContentIssue>,
) {
    let nums: Vec<u16> = rows.iter().map(&num).collect();
    let mut tails: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; nums.len()];
    for (i, &n) in nums.iter().enumerate() {
        let k = tails.partition_point(|&t| nums[t] < n);
        before[i] = k.checked_sub(1).map(|k| tails[k]);
        if k == tails.len() {
            tails.push(i);
        } else {
            tails[k] = i;
        }
    }
    let mut stays = vec![false; nums.len()];
    let mut at = tails.last().copied();
    while let Some(i) = at {
        stays[i] = true;
        at = before[i];
    }
    for (i, &n) in nums.iter().enumerate().filter(|(i, _)| !stays[*i]) {
        degraded.push(
            ContentIssue::new(
                file,
                format!("row {} (numbered {n})", i + 1),
                IssueKind::Duplicate,
            )
            .with([
                "the number of a row (rows must rise)".to_string(),
                n.to_string(),
            ])
            .about_row(n)
            .degrading(element),
        );
    }
    let mut i = 0;
    rows.retain(|_| {
        i += 1;
        stays[i - 1]
    });
}

fn cascade(p: &mut Parts) -> Vec<ContentIssue> {
    use std::collections::BTreeSet;
    let set = |p: &Parts, file: &str| -> BTreeSet<u16> {
        p.off.get(file).into_iter().flatten().copied().collect()
    };
    let races = set(p, "races.ron");
    let mut units = set(p, "units.ron");
    let mut buildings = set(p, "buildings.ron");
    loop {
        let before = (races.len(), units.len(), buildings.len());
        for b in &p.buildings {
            if b.requires.iter().any(|r| buildings.contains(&r.num())) {
                buildings.insert(b.num);
            }
        }
        for u in &p.units {
            let race_off = u.race.is_some_and(|r| races.contains(&r.num()));
            if race_off || u.requires.iter().any(|r| buildings.contains(&r.num())) {
                units.insert(u.num);
            }
        }
        if before == (races.len(), units.len(), buildings.len()) {
            break;
        }
    }
    let mut problems = Issues::new();
    for r in p.races.iter_mut().filter(|r| !races.contains(&r.num)) {
        let had = r.units.len();
        r.units.retain(|u| !units.contains(&u.num()));
        r.start_army.retain(|u| !units.contains(&u.num()));
        r.buildings.retain(|b| !buildings.contains(&b.num()));
        r.builds.retain(|b| !buildings.contains(&b.num()));
        r.without.retain(|u| !units.contains(&u.num()));
        r.neutral_buildings
            .retain(|(_, b)| !buildings.contains(&b.num()));
        if had > 0 && r.units.is_empty() {
            problems.conflict(
                "races.ron",
                format!("race {:?}", r.id),
                "every unit the race can build is switched off",
            );
        }
    }
    for b in &mut p.buildings {
        b.races.retain(|r| !races.contains(&r.num()));
    }
    p.hero_templates.retain(|t| !units.contains(&t.unit.num()));
    let spells = set(p, "spells.ron");
    let abilities = set(p, "abilities.ron");
    let retorts = set(p, "retorts.ron");
    let mut powers = set(p, "item_powers.ron");
    let mut items = set(p, "items.ron");
    for power in &p.item_powers {
        let spell_off = power.spell.is_some_and(|s| spells.contains(&s.num()));
        let attack_off = power.attack.is_some_and(|a| abilities.contains(&a.num()));
        if spell_off || attack_off {
            powers.insert(power.num);
        }
    }
    for item in &p.items {
        let power_off = item.powers.iter().any(|x| powers.contains(&x.num()));
        let charges_off = item.charges.is_some_and(|(s, _)| spells.contains(&s.num()));
        if power_off || charges_off {
            items.insert(item.num);
        }
    }
    for power in &mut p.item_powers {
        power.clashes.retain(|x| !powers.contains(&x.num()));
        power.abilities.retain(|a| !abilities.contains(&a.num()));
    }
    for a in &mut p.abilities {
        a.casts = a.casts.filter(|s| !spells.contains(&s.num()));
    }
    for u in &mut p.units {
        u.abilities.retain(|a| !abilities.contains(&a.num()));
    }
    for s in &mut p.spells {
        s.not_with.retain(|x| !spells.contains(&x.num()));
        s.already_able.retain(|x| !abilities.contains(&x.num()));
    }
    for r in &mut p.retorts {
        r.excludes.retain(|x| !retorts.contains(x));
    }
    for t in &mut p.hero_templates {
        t.abilities.retain(|a| !abilities.contains(&a.num()));
        t.spells.retain(|s| !spells.contains(&s.num()));
    }
    for r in &mut p.realms {
        r.default_spells.retain(|s| !spells.contains(&s.num()));
    }
    for w in &mut p.wizards {
        w.retorts.retain(|r| !retorts.contains(&r.num()));
        if let Some(load) = &mut w.without_heroes {
            load.retorts.retain(|r| !retorts.contains(&r.num()));
        }
    }
    for b in &mut p.buildings {
        b.discounts.retain(|d| match d {
            Discount::Race(r, _) => !races.contains(&r.num()),
            Discount::Retort(r, _) => !retorts.contains(&r.num()),
        });
        if let Some(hall) = &mut b.garrison_hall {
            hall.races.retain(|r| !races.contains(&r.num()));
            hall.retorts.retain(|r| !retorts.contains(&r.num()));
        }
        if b.replaces.is_some_and(|x| buildings.contains(&x.num())) {
            b.replaces = None;
        }
        for s in &mut b.scaled {
            if s.needs.is_some_and(|x| buildings.contains(&x.num())) {
                s.needs = None;
            }
            if s.better_with
                .is_some_and(|(x, _, _)| buildings.contains(&x.num()))
            {
                s.better_with = None;
            }
        }
    }
    p.lairs
        .patch_150
        .costs
        .retain(|(u, _)| !units.contains(&u.num()));
    let c = &mut p.config;
    let ab = &mut c.abilities;
    ab.mobility.retain(|(a, _)| !abilities.contains(&a.num()));
    ab.stack_carriers.retain(|a| !abilities.contains(&a.num()));
    ab.undead_immunities
        .retain(|a| !abilities.contains(&a.num()));
    ab.magic_ranged.retain(|a| !abilities.contains(&a.num()));
    c.outpost
        .spell_growth
        .retain(|(s, _)| !spells.contains(&s.num()));
    c.outpost
        .curse_shrink
        .retain(|(s, _)| !spells.contains(&s.num()));
    c.outpost
        .buildings
        .retain(|b| !buildings.contains(&b.num()));
    c.threat
        .sea_raid
        .ships
        .retain(|(_, u)| !units.contains(&u.num()));
    c.limited_ai_races.retain(|r| !races.contains(&r.num()));
    for w in &mut c.fallback_wizards {
        w.retorts.retain(|r| !retorts.contains(&r.num()));
    }
    let sw = &mut c.scratch_wizards;
    let on = |r: &crate::rules::Id<RetortDef>| !retorts.contains(&r.num());
    for shape in [&mut sw.focused, &mut sw.paired] {
        if shape.lead.as_ref().is_some_and(|l| !on(&l.retort)) {
            shape.lead = None;
        }
        for o in &mut shape.options {
            o.first = o.first.filter(on);
            o.second = o.second.filter(on);
        }
    }
    sw.lottery.retain(on);
    sw.two_pick_only.retain(on);
    for step in &mut sw.rank_steps {
        step.lottery_more.retain(on);
    }
    if let Some(finish) = &mut sw.finish {
        finish.never_focused.retain(|(r, _)| on(r));
        finish.focused_retort = finish.focused_retort.take().filter(|f| on(&f.retort));
        finish.many_realms = finish.many_realms.take().filter(|m| on(&m.retort));
    }
    sw.vetoes.retain(|v| on(&v.retort));
    sw.vetoes.retain_mut(|v| {
        let asked = !v.holding.is_empty();
        v.holding.retain(on);
        !(asked && v.holding.is_empty())
    });
    let mutation = &c.abilities.mutation;
    let one = |set: &BTreeSet<u16>, label: &str, num: u16, problems: &mut Issues| {
        if set.contains(&num) {
            problems.conflict(
                "rules.ron",
                label.to_string(),
                "names a row that is switched off",
            );
        }
    };
    for (label, num) in [
        ("targets alchemy_retort", c.targets.alchemy_retort.num()),
        ("targets myrran_retort", c.targets.myrran_retort.num()),
    ] {
        one(&retorts, label, num, &mut problems);
    }
    for (label, num) in [
        ("spell_effects werewolves", c.spell_effects.werewolves.num()),
        (
            "spell_effects floating_island",
            c.spell_effects.floating_island.num(),
        ),
        ("targets trireme_unit", c.targets.trireme_unit.num()),
        ("targets galley_unit", c.targets.galley_unit.num()),
        ("wizard start_spirit", c.wizard.start_spirit.num()),
        ("wizard start_ship", c.wizard.start_ship.num()),
    ] {
        one(&units, label, num, &mut problems);
    }
    for (label, num) in [
        ("spell_effects city_walls", c.spell_effects.city_walls.num()),
        ("targets miners_guild", c.targets.miners_guild.num()),
    ] {
        one(&buildings, label, num, &mut problems);
    }
    for (label, num) in [
        ("abilities armsmaster", c.abilities.armsmaster.num()),
        (
            "abilities super_armsmaster",
            c.abilities.super_armsmaster.num(),
        ),
        ("abilities mutation mutated", mutation.mutated.num()),
        (
            "abilities mutation armor_marker",
            mutation.armor_marker.num(),
        ),
        (
            "abilities mutation wings_marker",
            mutation.wings_marker.num(),
        ),
        (
            "abilities mutation breath_marker",
            mutation.breath_marker.num(),
        ),
        (
            "abilities mutation wings_ability",
            mutation.wings_ability.num(),
        ),
        (
            "abilities mutation breath_ability",
            mutation.breath_ability.num(),
        ),
        (
            "abilities mutation thrown_ability",
            mutation.thrown_ability.num(),
        ),
    ] {
        one(&abilities, label, num, &mut problems);
    }
    one(
        &spells,
        "work endurance",
        c.work.endurance.num(),
        &mut problems,
    );
    c.racial_unrest
        .retain(|capital, _| !races.contains(capital));
    for row in c.racial_unrest.values_mut() {
        row.retain(|city, _| !races.contains(city));
    }
    for (file, nums) in [
        ("races.ron", races),
        ("units.ron", units),
        ("buildings.ron", buildings),
        ("item_powers.ron", powers),
        ("items.ron", items),
    ] {
        if !nums.is_empty() {
            p.off.insert(file, nums.into_iter().collect());
        }
    }
    problems.into_vec()
}

/// Puts what a race says of itself (`builds`, `unrest`) into the tables the rules read.
fn join_races(p: &mut Parts) {
    let off = p.off.get("races.ron").cloned().unwrap_or_default();
    let on: Vec<&RaceDef> = p.races.iter().filter(|r| !off.contains(&r.num)).collect();
    for race in &on {
        let this = crate::rules::RaceId::new(race.num);
        for b in &mut p.buildings {
            if race.builds.iter().any(|n| n.num() == b.num) && !b.races.contains(&this) {
                b.races.push(this);
            }
        }
    }
    let table = &mut p.config.racial_unrest;
    if table.is_empty() {
        return;
    }
    let is_on = |num: u16| on.iter().any(|r| r.num == num);
    let newcomers: Vec<u16> = (on.iter().map(|r| r.num))
        .filter(|n| !table.contains_key(n))
        .collect();
    let mut fill = |capital: u16, city: u16, unrest: i8| {
        let row = table.entry(capital).or_default();
        row.entry(city).or_insert(unrest);
    };
    for race in &on {
        for u in race.unrest.iter().filter(|u| is_on(u.race.num())) {
            fill(race.num, u.race.num(), u.under_us);
            fill(u.race.num(), race.num, u.under_them);
        }
    }
    for &new in &newcomers {
        for other in &on {
            fill(new, other.num, 0);
            fill(other.num, new, 0);
        }
    }
}

fn assemble(mut parts: Parts) -> Result<Rules, ContentError> {
    let mut dropped: BTreeSet<(Element, u16)> = BTreeSet::new();
    let mut degraded: Vec<ContentIssue> = Vec::new();
    out_of_order(
        "wizards.ron",
        Element::Wizard,
        &mut parts.wizards,
        |w| w.num,
        &mut degraded,
    );
    out_of_order(
        "items.ron",
        Element::Item,
        &mut parts.items,
        |i| i.num,
        &mut degraded,
    );
    let cascaded = cascade(&mut parts);
    if !cascaded.is_empty() {
        return Err(ContentError::new(cascaded));
    }
    join_races(&mut parts);
    let parts = &parts;
    let rules = build(parts, &dropped)?;
    let found = validate_rules(&rules);
    let (droppable, fatal): (Vec<ContentIssue>, Vec<ContentIssue>) = found
        .into_iter()
        .partition(|i| i.row.is_some() && element_of(&i.file).is_some());
    if !fatal.is_empty() {
        let all = degraded.into_iter().chain(droppable).chain(fatal).collect();
        return Err(ContentError::new(all));
    }
    if droppable.is_empty() {
        let mut rules = rules;
        rules.degraded = degraded;
        return Ok(rules);
    }
    for issue in droppable {
        if let (Some(element), Some(row)) = (element_of(&issue.file), issue.row) {
            dropped.insert((element, row));
            degraded.push(issue.degrading(element));
        }
    }
    let mut rules = build(parts, &dropped)?;
    let again = validate_rules(&rules);
    if !again.is_empty() {
        return Err(ContentError::new(again));
    }
    rules.degraded = degraded;
    Ok(rules)
}

fn build(p: &Parts, dropped: &BTreeSet<(Element, u16)>) -> Result<Rules, ContentError> {
    let mut problems = Issues::new();
    let keep = |element: Element, num: u16| !dropped.contains(&(element, num));
    let off = |file: &str| -> &[u16] { p.off.get(file).map_or(&[], Vec::as_slice) };
    let races = table(
        "races.ron",
        p.races.clone(),
        off("races.ron"),
        &mut problems,
    );
    let units = table(
        "units.ron",
        p.units.clone(),
        off("units.ron"),
        &mut problems,
    );
    let abilities = table(
        "abilities.ron",
        p.abilities.clone(),
        off("abilities.ron"),
        &mut problems,
    );
    let buildings = table(
        "buildings.ron",
        p.buildings.clone(),
        off("buildings.ron"),
        &mut problems,
    );
    let realms = table(
        "realms.ron",
        p.realms.clone(),
        off("realms.ron"),
        &mut problems,
    );
    let spells = table(
        "spells.ron",
        p.spells.clone(),
        off("spells.ron"),
        &mut problems,
    );
    let items = table(
        "items.ron",
        p.items
            .iter()
            .filter(|i| keep(Element::Item, i.num))
            .cloned()
            .collect(),
        off("items.ron"),
        &mut problems,
    );
    let item_powers = table(
        "item_powers.ron",
        p.item_powers.clone(),
        off("item_powers.ron"),
        &mut problems,
    );
    let level_paths = table(
        "level_paths.ron",
        p.level_paths.clone(),
        off("level_paths.ron"),
        &mut problems,
    );
    let wizards = table(
        "wizards.ron",
        p.wizards
            .iter()
            .filter(|w| keep(Element::Wizard, w.num))
            .cloned()
            .collect(),
        off("wizards.ron"),
        &mut problems,
    );
    let retorts = table(
        "retorts.ron",
        p.retorts.clone(),
        off("retorts.ron"),
        &mut problems,
    );
    if !problems.is_empty() {
        return Err(ContentError::new(problems.into_vec()));
    }
    let mut rules = Rules {
        config: p.config.clone(),
        races,
        units,
        abilities,
        buildings,
        realms,
        spells,
        items,
        item_powers,
        level_paths,
        wizards,
        retorts,
        hero_templates: p.hero_templates.clone(),
        estimate: p.estimate.clone(),
        worth: Vec::new(),
        sight_unmodified: false,
        reforms: Vec::new(),
        unit_reforms: Vec::new(),
        degraded: Vec::new(),
        battle: p.battle.clone(),
        lairs: p.lairs.clone(),
    };
    rules.resolve_flags();
    rules.resolve_worth();
    rules.sight_unmodified = rules.scan_sight_unmodified();
    rules.reforms = rules.scan_reforms();
    rules.unit_reforms = rules.scan_unit_reforms();
    Ok(rules)
}

fn check_ids<T: Def>(kind: &str, reg: &Registry<T>, problems: &mut Issues) {
    let file = file_of(kind);
    let mut seen = HashSet::new();
    for d in reg.defs() {
        problems.row(Some(d.num()));
        problems.extend_opt(id_problem(file, kind, d.id()));
        if !seen.insert(d.id()) {
            problems.duplicate(
                file,
                format!("{kind} {:?}", d.id()),
                "the id",
                format!("{:?}", d.id()),
            );
        }
    }
    problems.row(None);
}

fn file_of(kind: &str) -> &'static str {
    match kind {
        "race" => "races.ron",
        "unit" => "units.ron",
        "ability" => "abilities.ron",
        "building" => "buildings.ron",
        "realm" => "realms.ron",
        "spell" => "spells.ron",
        "item" => "items.ron",
        "item power" => "item_powers.ron",
        "level path" => "level_paths.ron",
        "wizard" => "wizards.ron",
        "retort" => "retorts.ron",
        _ => "",
    }
}

fn check_realms(r: &Rules, p: &mut Issues) {
    let rows: Vec<Realm> = r.realms.defs().iter().map(|d| d.realm).collect();
    if rows != Realm::ALL {
        p.conflict(
            "realms.ron",
            "",
            format!(
                "the rows must be {:?}, one for each realm in order, not {rows:?}",
                Realm::ALL
            ),
        );
    }
}

fn check_lairs(r: &Rules, p: &mut Issues) {
    const F: &str = "lairs.ron";
    let l = &r.lairs;
    for (what, list) in [
        ("tower_realms", &l.tower_realms),
        ("holy_realms", &l.holy_realms),
        ("wild_realms", &l.wild_realms),
    ] {
        if list.iter().map(|(_, w)| u64::from(*w)).sum::<u64>() == 0 {
            p.out_of_range(F, "", what, "all weights 0", "at least one weight above 0");
        }
    }
    if l.hoard.iter().map(|(_, w)| u64::from(*w)).sum::<u64>() == 0 {
        p.out_of_range(
            F,
            "",
            "hoard",
            "all weights 0",
            "at least one weight above 0",
        );
    }
    if l.second_spread <= l.max_first_guards {
        p.out_of_range(
            F,
            "",
            "second_spread",
            l.second_spread,
            format!("above max_first_guards ({})", l.max_first_guards),
        );
    }
    if l.max_first_guards > l.max_guards as i32 {
        p.out_of_range(
            F,
            "",
            "max_first_guards",
            l.max_first_guards,
            format!("at most max_guards ({})", l.max_guards),
        );
    }
    if l.apparent_percent.is_empty() {
        p.missing(F, "", "apparent_percent");
    }
}

fn check_config(r: &Rules, p: &mut Issues) {
    const F: &str = "rules.ron";
    let c = &r.config;
    if c.tax_gold_quarters.len() != c.tax_unrest_percent.len() {
        p.conflict(
            F,
            "",
            "tax_gold_quarters needs one entry for each rate of tax_unrest_percent",
        );
    }
    let unrest = &c.racial_unrest;
    if !unrest.is_empty() {
        for capital in r.races.defs() {
            let lacks = (r.races.defs().iter())
                .find(|city| c.unrest_between(capital.num, city.num).is_none());
            if let Some(city) = lacks {
                p.conflict(
                    F,
                    "",
                    format!(
                        "racial_unrest has nothing for {:?} under {:?}",
                        city.id, capital.id
                    ),
                );
            }
        }
    }
    for (what, u) in [
        ("start_spirit", c.wizard.start_spirit),
        ("start_ship", c.wizard.start_ship),
    ] {
        if r.units.try_get(u).is_none() {
            p.dangling(F, "", what, "unit", u);
        }
    }
    let effects = &c.spell_effects;
    if r.units.try_get(effects.floating_island).is_none() {
        p.dangling(F, "", "floating_island", "unit", effects.floating_island);
    }
    for (what, retort) in [
        ("alchemy_retort", c.targets.alchemy_retort),
        ("myrran_retort", c.targets.myrran_retort),
    ] {
        if r.retorts.try_get(retort).is_none() {
            p.dangling(F, "", what, "retort", retort);
        }
    }
    let guild = c.targets.miners_guild;
    if r.buildings.try_get(guild).is_none() {
        p.dangling(F, "", "miners_guild", "building", guild.num());
    }
    if c.fallback_wizards.is_empty() {
        p.out_of_range(F, "", "fallback_wizards", 0, "at least 1");
    }
    for &n in c.fallback_wizards.iter().flat_map(|w| &w.retorts) {
        if r.retorts.by_num(n.num()).is_none() {
            p.dangling(F, "", "fallback_wizards", "retort", n);
        }
    }
    for &n in &c.limited_ai_races {
        if r.races.try_get(n).is_none() {
            p.dangling(F, "", "limited_ai_races", "race", n);
        }
    }
    let sw = &c.scratch_wizards;
    let named = sw
        .focused
        .lead
        .iter()
        .map(|l| l.retort)
        .chain(
            [&sw.focused, &sw.paired]
                .into_iter()
                .flat_map(|s| s.options.iter())
                .flat_map(|o| o.first.into_iter().chain(o.second)),
        )
        .chain(sw.lottery.iter().copied())
        .chain(sw.two_pick_only.iter().copied())
        .chain(
            sw.rank_steps
                .iter()
                .flat_map(|s| s.lottery_more.iter().copied()),
        )
        .chain(
            sw.vetoes
                .iter()
                .flat_map(|v| std::iter::once(v.retort).chain(v.holding.iter().copied())),
        )
        .chain(sw.finish.iter().flat_map(|f| {
            f.never_focused
                .iter()
                .map(|(r, _)| *r)
                .chain(f.focused_retort.iter().map(|r| r.retort))
                .chain(f.many_realms.iter().map(|r| r.retort))
        }));
    for n in named {
        if r.retorts.try_get(n).is_none() {
            p.dangling(F, "", "scratch_wizards", "retort", n.num());
        }
    }
    for v in &sw.vetoes {
        if v.holding.is_empty() && v.books.is_empty() && v.fewer_realms_than == 0 {
            p.conflict(
                F,
                "scratch_wizards",
                format!("the veto of retort {} has no condition", v.retort.num()),
            );
        }
    }
    for shape in [&sw.focused, &sw.paired]
        .into_iter()
        .filter(|s| !s.options.is_empty())
    {
        if shape.books.0 == 0 || shape.books.0 > shape.books.1 {
            p.conflict(
                F,
                "scratch_wizards",
                "books must be two numbers from 1 up, the fewest first",
            );
        }
        if shape.options.iter().any(|o| o.realms.is_empty()) {
            p.conflict(F, "scratch_wizards", "an option has no realm");
        }
    }
    for (i, &(a, b)) in c.mergeable_realms.iter().enumerate() {
        if a == b {
            p.conflict(
                F,
                "mergeable_realms",
                format!("realm {a:?} cannot be merged with itself"),
            );
        }
        if c.mergeable_realms[..i]
            .iter()
            .any(|&(x, y)| (x, y) == (a, b) || (x, y) == (b, a))
        {
            p.duplicate(
                F,
                "mergeable_realms",
                "the pair of realms",
                format!("{a:?} and {b:?}"),
            );
        }
    }
}

fn check_estimate(r: &Rules, p: &mut Issues) {
    const F: &str = "unit_estimate.ron";
    let e = &r.estimate;
    let ability_exists = |a: crate::rules::Ability| r.abilities.try_get(a).is_some();
    let lists = [
        ("ignored", &e.ignored),
        ("figure_killers", &e.figure_killers),
    ];
    for (field, list) in lists {
        for &a in list.iter().filter(|&&a| !ability_exists(a)) {
            p.dangling(F, field, field, "ability", a.num());
        }
    }
    for f in &e.fixed {
        if !ability_exists(f.ability) {
            p.dangling(F, "fixed", "ability", "ability", f.ability.num());
        }
    }
    for w in &e.weights {
        if let crate::rules::unit_estimate::Term::Ability(a) = w.term {
            if !ability_exists(a) {
                p.dangling(F, "weights", "term", "ability", a.num());
            }
        }
    }
}

fn check_hero_templates(r: &Rules, p: &mut Issues) {
    const F: &str = "heroes.ron";
    if r.hero_templates.is_empty() {
        return;
    }
    for row in &r.config.hero_picks {
        if let PickGain::Ability(a) = row.gain {
            if !crate::hero::HeroAbilities::default().grant(a) {
                p.dangling("rules.ron", "hero_picks", "gain", "hero ability", a.num());
            }
        }
    }
    for row in r.config.item.vials.iter().flat_map(|v| &v.teach) {
        if !crate::hero::HeroAbilities::default().grant(row.ability) {
            let n = row.ability.num();
            p.dangling("rules.ron", "vials", "ability", "hero ability", n);
        }
    }
    let mut seen = HashSet::new();
    for t in &r.hero_templates {
        let who = format!("hero template for unit {}", t.unit.num());
        match r.units.try_get(t.unit) {
            Some(u) if u.kind == UnitKind::Hero => {}
            Some(_) => p.conflict(F, &who, "the unit is not a Hero unit"),
            None => p.dangling(F, &who, "unit", "unit", t.unit.num()),
        }
        if !seen.insert(t.unit) {
            p.duplicate(F, &who, "the template of unit", t.unit.num());
        }
        for &a in &t.abilities {
            if !crate::hero::HeroAbilities::is_hero_ability(a) {
                p.dangling(F, &who, "abilities", "hero ability", a.num());
            }
        }
        for &s in &t.spells {
            if r.spells.try_get(s).is_none() {
                p.dangling(F, &who, "spells", "spell", s.num());
            }
        }
        if t.maker.is_some() != (t.class == crate::rules::HeroClass::Each) {
            p.conflict(F, &who, "a hero of class Each, and no other, has a maker");
        }
        if let Some(maker) = &t.maker {
            let mut spells: Vec<_> = maker.ascension.iter().map(|&(s, _)| s).collect();
            let strayed = maker.strayed.iter().flat_map(|s| &s.gifts);
            for gift in maker.gifts.iter().chain(strayed) {
                for need in &gift.needs {
                    match *need {
                        MakerNeed::Knows(s)
                        | MakerNeed::Lacks(s)
                        | MakerNeed::Global(s)
                        | MakerNeed::FortressSpell(s) => spells.push(s),
                        MakerNeed::Retort(x) if r.retorts.try_get(x).is_none() => {
                            p.dangling(F, &who, "maker", "retort", x.num());
                        }
                        _ => {}
                    }
                }
                match gift.give {
                    MakerGive::Cast(s) | MakerGive::Enchant(s) => spells.push(s),
                    MakerGive::Ability(a) if r.abilities.try_get(a).is_none() => {
                        p.dangling(F, &who, "maker", "ability", a.num());
                    }
                    _ => {}
                }
            }
            for s in spells {
                if r.spells.try_get(s).is_none() {
                    p.dangling(F, &who, "maker", "spell", s.num());
                }
            }
        }
        let open: u32 = r
            .config
            .hero_picks
            .iter()
            .filter(|row| row.needs.iter().all(|path| t.paths.contains(path)))
            .filter(|row| row.not_with.is_none() && !row.magic_ranged_only)
            .filter(|row| !row.missile_ranged_only && (!row.casters_only || t.casting_skill > 0))
            .map(|row| match row.gain {
                PickGain::Skill => t.picks,
                PickGain::Ability(a) => {
                    let mut has = crate::hero::HeroAbilities::from_ids(&t.abilities);
                    u32::from(has.grant(a)) + u32::from(has.grant(a))
                }
            })
            .fold(0, u32::saturating_add);
        if open < t.picks {
            p.out_of_range(
                F,
                &who,
                "picks",
                t.picks,
                "no more than its paths can spend",
            );
        }
        if t.spells.len() > 4 {
            p.out_of_range(
                F,
                &who,
                "spells",
                t.spells.len(),
                "at most four innate spells",
            );
        }
    }
    for u in r.units.defs().iter().filter(|u| u.kind == UnitKind::Hero) {
        if !seen.contains(&crate::rules::UnitId::new(u.num)) {
            p.missing(F, format!("hero {:?}", u.id), "its hero template");
        }
    }
}

fn check_items(r: &Rules, p: &mut Issues) {
    const P: &str = "item_powers.ron";
    const I: &str = "items.ron";
    for power in r.item_powers.defs() {
        let who = format!("item power {:?}", power.id);
        if let Some(spell) = power.spell {
            if r.spells.try_get(spell).is_none() {
                p.dangling(P, &who, "spell", "spell", spell.num());
            }
        }
        if let Some(attack) = power.attack {
            if r.abilities.try_get(attack).is_none() {
                p.dangling(P, &who, "attack", "ability", attack.num());
            }
        }
        for &ability in &power.abilities {
            if r.abilities.try_get(ability).is_none() {
                p.dangling(P, &who, "abilities", "ability", ability.num());
            }
        }
        for &other in &power.clashes {
            if r.item_powers.try_get(other).is_none() {
                p.dangling(P, &who, "clashes", "item power", other.num());
            }
        }
        if power.kinds.is_empty() && !power.found_only {
            p.missing(P, &who, "kinds (it fits no item type)");
        }
    }
    if let Some(rolled) = &r.config.item.rolled {
        for &power in &rolled.late_powers {
            if r.item_powers.try_get(power).is_none() {
                p.dangling(
                    "rules.ron",
                    "rolled",
                    "late_powers",
                    "item power",
                    power.num(),
                );
            }
        }
        if rolled.kinds.iter().all(|&(_, weight)| weight == 0) {
            p.missing("rules.ron", "rolled", "kinds (no item type can be rolled)");
        }
    }
    for ability in r.abilities.defs() {
        if let Some(spell) = ability.casts {
            let battle = |d: &SpellDef| d.contexts.contains(&crate::rules::CastContext::Battle);
            if !r.spells.try_get(spell).is_some_and(battle) {
                p.dangling(
                    "abilities.ron",
                    &ability.id,
                    "casts",
                    "battle spell",
                    spell.num(),
                );
            }
        }
        if let Some(skill) = ability.side_skill {
            if r.abilities.try_get(skill.mark).is_none() {
                let who = ability.id.clone();
                p.dangling(
                    "abilities.ron",
                    &who,
                    "side_skill",
                    "ability",
                    skill.mark.num(),
                );
            }
        }
    }
    for item in r.items.defs() {
        p.row(Some(item.num));
        let who = format!("item {:?}", item.id);
        if item.kind.slot() != item.slot {
            p.conflict(
                I,
                &who,
                format!("a {:?} does not go in the {:?} slot", item.kind, item.slot),
            );
        }
        if item.effects.is_empty()
            && item.powers.is_empty()
            && item.charges.is_none()
            && item.spell_skill == 0
            && item.spell_save == 0
        {
            p.missing(I, &who, "effects (the item does nothing)");
        }
        for &power in &item.powers {
            if r.item_powers.try_get(power).is_none() {
                p.dangling(I, &who, "powers", "item power", power.num());
            }
        }
        if let Some((spell, count)) = item.charges {
            if r.spells.try_get(spell).is_none() {
                p.dangling(I, &who, "charges", "spell", spell.num());
            }
            if count == 0 {
                p.out_of_range(I, &who, "charges", 0, "at least 1 charge");
            }
        }
    }
    p.row(None);
}

/// What the ground rules of a battle, and the tactics of a retort, refer to.
fn check_battle_ground(r: &Rules, p: &mut Issues) {
    const F: &str = "battle.ron";
    let ground = &r.battle.ground;
    for storm in &ground.storms {
        for (spell, _) in &storm.spells {
            if r.spells.try_get(*spell).is_none() {
                p.dangling(F, "ground", "storms", "spell", spell.num());
            }
        }
    }
    for unit in ground.springs.iter().flat_map(|s| &s.units) {
        if r.units.try_get(*unit).is_none() {
            p.dangling(F, "ground", "springs", "unit", unit.num());
        }
    }
    for ability in ground.hazards.iter().flat_map(|h| &h.spares_abilities) {
        if r.abilities.try_get(*ability).is_none() {
            p.dangling(F, "ground", "hazards", "ability", ability.num());
        }
    }
    let warned = r.retorts.iter().filter_map(|(_, d)| d.tactics.as_ref());
    for spell in warned.flat_map(|t| &t.spells_warn) {
        if r.spells.try_get(*spell).is_none() {
            p.dangling(
                "retorts.ron",
                "tactics",
                "spells_warn",
                "spell",
                spell.num(),
            );
        }
    }
}

pub fn validate_rules(r: &Rules) -> Vec<ContentIssue> {
    let mut p = Issues::new();
    check_lairs(r, &mut p);
    check_realms(r, &mut p);
    let map = &r.config.map;
    if map.shares.total() >= 1000 {
        let total = map.shares.total();
        p.out_of_range("rules.ron", "map", "shares", total, "less than 1000");
    }
    let (chaos, apocalypse) = (&r.battle.spells.call_chaos, &r.battle.spells.apocalypse);
    let drawn = [
        ("call_chaos", vec![chaos.warp, chaos.fire_bolt]),
        ("call_chaos", chaos.strikes.to_vec()),
        ("apocalypse", vec![apocalypse.warp, apocalypse.confusion]),
        ("apocalypse", apocalypse.strikes.to_vec()),
        ("mystic_surge", r.battle.spells.mystic_surge.spells()),
    ];
    for (field, spells) in drawn {
        // `by_num` knows one a mod switched off.
        for spell in spells {
            if r.spells.by_num(spell.num()).is_none() {
                p.dangling("battle.ron", "spells", field, "spell", spell.num());
            }
        }
    }
    check_battle_ground(r, &mut p);
    for i in r.battle.problems() {
        p.push(i);
    }
    for i in crate::hero::problems(r) {
        p.push(i);
    }
    check_ids("race", &r.races, &mut p);
    check_ids("unit", &r.units, &mut p);
    check_ids("ability", &r.abilities, &mut p);
    check_ids("building", &r.buildings, &mut p);
    check_ids("realm", &r.realms, &mut p);
    check_ids("spell", &r.spells, &mut p);
    for (i, price) in r.config.spell_prices.iter().enumerate() {
        let kept = match price.cause {
            PriceCause::Kept(s, _) => Some(s),
            _ => None,
        };
        let named = price.spells.iter().filter_map(|s| match s {
            PricedSpell::Spell(s) => Some(*s),
            _ => None,
        });
        for s in kept
            .into_iter()
            .chain(named)
            .chain(price.except.iter().copied())
        {
            if r.spells.try_get(s).is_none() {
                p.dangling(
                    "rules.ron",
                    format!("spell price {i}"),
                    "spells",
                    "spell",
                    s.num(),
                );
            }
        }
    }
    check_ids("item", &r.items, &mut p);
    check_ids("item power", &r.item_powers, &mut p);
    check_ids("level path", &r.level_paths, &mut p);
    check_ids("wizard", &r.wizards, &mut p);
    check_ids("retort", &r.retorts, &mut p);

    check_races(r, &mut p);
    check_units(r, &mut p);
    check_buildings(r, &mut p);
    check_spells(r, &mut p);
    check_level_paths(r, &mut p);
    check_wizards(r, &mut p);
    check_items(r, &mut p);
    check_hero_templates(r, &mut p);
    check_estimate(r, &mut p);
    check_config(r, &mut p);

    let mut carriers: Vec<(String, &[EffectRule])> = Vec::new();
    carriers.extend(
        r.races
            .defs()
            .iter()
            .map(|d| (format!("race {:?}", d.id), &d.effects[..])),
    );
    carriers.extend(
        r.abilities
            .defs()
            .iter()
            .map(|d| (format!("ability {:?}", d.id), &d.effects[..])),
    );
    carriers.extend(
        r.buildings
            .defs()
            .iter()
            .map(|d| (format!("building {:?}", d.id), &d.effects[..])),
    );
    for b in r.buildings.defs() {
        for (i, re) in b.reformed.iter().enumerate() {
            carriers.push((format!("building {:?} reform {i}", b.id), &re.effects[..]));
        }
    }
    carriers.extend(
        r.retorts
            .defs()
            .iter()
            .map(|d| (format!("retort {:?}", d.id), &d.effects[..])),
    );
    carriers.extend(
        r.spells
            .defs()
            .iter()
            .map(|d| (format!("spell {:?}", d.id), &d.effects[..])),
    );
    carriers.extend(
        r.items
            .defs()
            .iter()
            .map(|d| (format!("item {:?}", d.id), &d.effects[..])),
    );
    for retort in r.retorts.defs() {
        for rule in &retort.effects {
            let fine = rule.when == crate::rules::effects::Trigger::Passive
                && matches!(rule.effect, Effect::Modify { stat, .. } if wizard_stat(stat));
            if !fine {
                p.conflict(
                    "retorts.ron",
                    format!("retort {:?}", retort.id),
                    "only passive changes to the wizard stats (SpellCostPercent, SpellUpkeepPercent, UnitManaUpkeepPercent, ManaIncome, ResearchIncome, CastingSkill and the others a wizard has) are understood",
                );
            }
        }
    }
    for spell in r.spells.defs().iter().filter(|s| s.reform) {
        for rule in &spell.effects {
            let fine = rule.when == crate::rules::effects::Trigger::Passive
                && matches!(rule.effect, Effect::Modify { stat, .. }
                    if matches!(
                        rule.target,
                        crate::rules::effects::TargetSel::AllOwnUnits
                            | crate::rules::effects::TargetSel::AllEnemyUnits
                            | crate::rules::effects::TargetSel::AllOwnCities
                            | crate::rules::effects::TargetSel::AllEnemyCities
                    ) || (wizard_stat(stat) && !reform_excluded(stat)))
                || (rule.when == crate::rules::effects::Trigger::Passive
                    && matches!(
                        rule.effect,
                        Effect::GrantAbility(_) | Effect::RevokeAbility(_)
                    )
                    && matches!(
                        rule.target,
                        crate::rules::effects::TargetSel::AllOwnUnits
                            | crate::rules::effects::TargetSel::AllEnemyUnits
                    ));
            if !fine {
                p.conflict(
                    "spells.ron",
                    format!("spell {:?}", spell.id),
                    "a reform may only change, passively, a wizard stat that is read while the game goes on (not the picks of a new wizard), or a stat of the wizard's units or its enemies' by a rule aimed at them (`AllOwnUnits`, `AllEnemyUnits`), or a city's by one aimed at cities (`AllOwnCities`, `AllEnemyCities`)",
                );
            }
        }
    }
    for path in r.level_paths.defs() {
        for (i, level) in path.levels.iter().enumerate() {
            carriers.push((
                format!("level path {:?} level {i}", path.id),
                &level.effects[..],
            ));
        }
    }
    for (owner, rules) in carriers {
        if owner.starts_with("item ") {
            p.row(
                r.items
                    .defs()
                    .iter()
                    .find(|i| owner == format!("item {:?}", i.id))
                    .map(|i| i.num),
            );
        }
        for rule in rules {
            check_rule(r, &owner, rule, &mut p);
        }
        p.row(None);
    }
    p.into_vec()
}

fn check_races(r: &Rules, p: &mut Issues) {
    const F: &str = "races.ron";
    if r.races.defs().is_empty() {
        p.conflict(
            F,
            "",
            "no race is switched on, and a game needs at least one",
        );
    }
    for race in r.races.defs() {
        let at = format!("race {:?}", race.id);
        let this = crate::rules::RaceId::new(race.num);
        if race.units.is_empty() {
            p.missing(F, &at, "units");
        }
        for &u in &race.units {
            match r.units.try_get(u) {
                None => p.dangling(F, &at, "units", "unit", u.num()),
                Some(unit) if unit.race != Some(this) => {
                    p.conflict(
                        F,
                        &at,
                        format!("it lists unit {:?}, which belongs to another race", unit.id),
                    );
                }
                Some(_) => {}
            }
        }
        for &b in &race.buildings {
            match r.buildings.try_get(b) {
                None => p.dangling(F, &at, "buildings", "building", b.num()),
                Some(bd) if !bd.buildable_by(this) => {
                    p.conflict(
                        F,
                        &at,
                        format!(
                            "it lists building {:?}, which its races list excludes",
                            bd.id
                        ),
                    );
                }
                Some(_) => {}
            }
        }
        for &(_, b) in &race.neutral_buildings {
            if r.buildings.try_get(b).is_none() {
                p.dangling(F, &at, "neutral_buildings", "building", b.num());
            }
        }
        for &b in &race.builds {
            if r.buildings.try_get(b).is_none() {
                p.dangling(F, &at, "builds", "building", b.num());
            }
        }
        for &u in &race.without {
            match r.units.try_get(u) {
                None => p.dangling(F, &at, "without", "unit", u.num()),
                Some(unit) if unit.race.is_some() => p.conflict(
                    F,
                    &at,
                    format!(
                        "it does without {:?}, which only another race builds",
                        unit.id
                    ),
                ),
                Some(_) => {}
            }
        }
        for u in &race.unrest {
            if r.races.try_get(u.race).is_none() {
                p.dangling(F, &at, "unrest", "race", u.race.num());
            }
        }
        if race.start_army.len() != 2 || race.start_army.iter().any(|u| !race.units.contains(u)) {
            p.conflict(F, &at, "it must start with two of its own units");
        }
    }
}

fn check_units(r: &Rules, p: &mut Issues) {
    const F: &str = "units.ron";
    for u in r.units.defs() {
        let who = format!("unit {:?}", u.id);
        for stat in [
            Stat::Melee,
            Stat::Defense,
            Stat::Resistance,
            Stat::MaxHp,
            Stat::Figures,
            Stat::Moves,
        ] {
            if !u.stats.contains_key(&stat) {
                p.missing(F, &who, &format!("stats: {stat:?}"));
            }
        }
        let stat = |s: Stat| u.stats.get(&s).map_or(0, |v| v.floor());
        if stat(Stat::Ranged) > 0 && stat(Stat::Ammo) < 1 {
            p.conflict(F, &who, "it has a ranged attack but no ammo");
        }
        if stat(Stat::Thrown) > 0
            && !u.abilities.iter().any(|&a| {
                r.abilities
                    .try_get(a)
                    .is_some_and(|d| d.thrown_attack.as_ref().is_some_and(|a| !a.gaze))
            })
        {
            p.conflict(
                F,
                &who,
                "it has a thrown or breath strength but no ability that gives it that attack",
            );
        }
        if stat(Stat::Gaze) > 0
            && crate::rules::weapon::thrown_slot(&u.abilities, r, crate::rules::weapon::GAZE_SLOT)
                .is_empty()
        {
            p.conflict(F, &who, "it has a gaze strength but no gaze ability");
        }
        if (stat(Stat::Poison) > 0)
            != u.abilities
                .contains(&crate::rules::Ability::new(52 /* poison_touch */))
        {
            p.conflict(
                F,
                &who,
                "its poison strength and its poison touch go together",
            );
        }
        if stat(Stat::ThrownSecond) > 0
            && !crate::rules::weapon::thrown_second_of(&u.abilities, r).is_some()
        {
            p.conflict(
                F,
                &who,
                "it has a second thrown or breath strength but fewer than two abilities that give one",
            );
        }
        if stat(Stat::CasterMana) > 0
            && !u
                .abilities
                .iter()
                .any(|&a| r.abilities.try_get(a).is_some_and(|d| d.caster_mana > 0))
        {
            p.conflict(
                F,
                &who,
                "it has a caster mana but no ability that makes it a caster",
            );
        }
        if let Some(race) = u.race {
            if r.races.try_get(race).is_none() {
                p.dangling(F, &who, "race", "race", race.num());
            }
        }
        for &a in &u.abilities {
            if r.abilities.try_get(a).is_none() {
                p.dangling(F, &who, "abilities", "ability", a.num());
            }
        }
        let mut unbuildable = false;
        for &b in &u.requires {
            match r.buildings.try_get(b) {
                None => p.dangling(F, &who, "requires", "building", b.num()),
                Some(bd) => {
                    if let Some(race) = u.race {
                        if !bd.races.contains(&race) {
                            unbuildable = true;
                        }
                        if !bd.races.contains(&race) && !u.never_built {
                            p.conflict(
                                F,
                                &who,
                                format!(
                                    "it requires building {:?}, which its race cannot build",
                                    bd.id
                                ),
                            );
                        }
                    }
                }
            }
        }
        if u.never_built && !unbuildable {
            p.conflict(
                F,
                &who,
                "it is never_built but its race can build all it requires",
            );
        }
        if let Some(path) = u.level_path {
            if r.level_paths.try_get(path).is_none() {
                p.dangling(F, &who, "level_path", "level path", path.num());
            }
        }
        match u.kind {
            UnitKind::Normal => {
                match &u.race {
                    None => p.missing(F, &who, "race (a Normal unit needs one)"),
                    Some(race) => {
                        let listed = r
                            .races
                            .try_get(*race)
                            .is_some_and(|rd| rd.units.contains(&crate::rules::UnitId::new(u.num)));
                        if !listed {
                            p.conflict(
                                F,
                                &who,
                                "it is not in its race's unit list, so nothing can build it",
                            );
                        }
                    }
                }
                if u.hero.is_some() {
                    p.conflict(F, &who, "it is Normal but has hero data");
                }
            }
            UnitKind::Hero => {
                if u.race.is_some() {
                    p.conflict(F, &who, "it is a Hero and must not have a race");
                }
                if u.hero.is_none() {
                    p.missing(F, &who, "hero (a Hero unit needs hero data)");
                }
            }
            UnitKind::Summoned => {
                if u.realm.is_none() {
                    p.missing(F, &who, "realm (a Summoned unit needs one)");
                }
                if u.cost == 0 {
                    p.out_of_range(
                        F,
                        &who,
                        "cost",
                        0,
                        "above 0 (a Summoned unit needs a mana cost)",
                    );
                }
            }
            UnitKind::Undead => {
                p.conflict(
                    F,
                    &who,
                    "Undead is what a unit is made, not a kind it can have",
                );
            }
            UnitKind::Construct | UnitKind::Ship => {
                let unlisted = u.race.is_some_and(|race| {
                    !r.races
                        .try_get(race)
                        .is_some_and(|rd| rd.units.contains(&crate::rules::UnitId::new(u.num)))
                });
                if unlisted {
                    p.conflict(
                        F,
                        &who,
                        "it is not in its race's unit list, so nothing can build it",
                    );
                }
                if u.hero.is_some() {
                    p.conflict(F, &who, "it is a construct but has hero data");
                }
            }
        }
    }
}

fn check_buildings(r: &Rules, p: &mut Issues) {
    const F: &str = "buildings.ron";
    for b in r.buildings.defs() {
        let at = format!("building {:?}", b.id);
        for &req in &b.requires {
            if r.buildings.try_get(req).is_none() {
                p.dangling(F, &at, "requires", "building", req.num());
            }
        }
        for race in &b.races {
            if r.races.try_get(*race).is_none() {
                p.dangling(F, &at, "races", "race", race.num());
            }
            for &req in &b.requires {
                if r.buildings
                    .try_get(req)
                    .is_some_and(|needed| !needed.races.contains(race))
                {
                    p.conflict(
                        F,
                        &at,
                        format!(
                            "it lists race {}, which cannot build {} that it requires",
                            race.num(),
                            req.num()
                        ),
                    );
                }
            }
        }
        for d in &b.discounts {
            match *d {
                Discount::Race(race, _) if r.races.try_get(race).is_none() => {
                    p.dangling(F, &at, "discounts", "race", race.num());
                }
                Discount::Retort(retort, _) if r.retorts.try_get(retort).is_none() => {
                    p.dangling(F, &at, "discounts", "retort", retort.num());
                }
                _ => {}
            }
        }
        if let Some(hall) = &b.garrison_hall {
            for &race in hall.races.iter().filter(|&&n| r.races.try_get(n).is_none()) {
                p.dangling(F, &at, "garrison_hall", "race", race.num());
            }
            for &n in hall
                .retorts
                .iter()
                .filter(|&&n| r.retorts.try_get(n).is_none())
            {
                p.dangling(F, &at, "garrison_hall", "retort", n.num());
            }
        }
        for gift in &b.trained {
            if let crate::rules::UnitGift::Grant(a) = gift {
                if r.abilities.try_get(*a).is_none() {
                    p.dangling(F, &at, "trained", "ability", a.num());
                }
            }
        }
        for re in &b.reformed {
            if !r.spells.try_get(re.reform).is_some_and(|d| d.reform) {
                p.dangling(F, &at, "reformed", "reform", re.reform.num());
            }
        }
        for spell in &b.siege_spells {
            match r.spells.try_get(*spell) {
                None => p.dangling(F, &at, "siege_spells", "spell", spell.num()),
                Some(d)
                    if d.hook_args(crate::rules::hook_name::BATTLEFIELD).is_none()
                        && d.hook_args(crate::rules::hook_name::WALL).is_none() =>
                {
                    p.dangling(F, &at, "siege_spells", "battle spell", spell.num())
                }
                _ => {}
            }
        }
        for curse in b.siege_curses.iter().flat_map(|c| &c.curses) {
            use crate::rules::battle_ground::CurseKind;
            let spells = match curse.kind {
                CurseKind::Spell(s) => vec![s],
                CurseKind::ByKind { creature, other } => vec![creature, other],
                _ => Vec::new(),
            };
            for s in spells {
                if r.spells.try_get(s).is_none() {
                    p.dangling(F, &at, "siege_curses", "spell", s.num());
                }
            }
        }
        for c in &b.cover {
            for a in [
                Some(c.grant),
                c.unless,
                c.instead.map(|i| i.0),
                c.instead.map(|i| i.1),
            ]
            .into_iter()
            .flatten()
            {
                if r.abilities.try_get(a).is_none() {
                    p.dangling(F, &at, "cover", "ability", a.num());
                }
            }
        }
        if let Some(old) = b.replaces {
            if r.buildings.try_get(old).is_none() {
                p.dangling(F, &at, "replaces", "building", old.num());
            }
        }
    }
    let graph: BTreeMap<u16, Vec<u16>> = r
        .buildings
        .defs()
        .iter()
        .map(|b| (b.num, b.requires.iter().map(|id| id.num()).collect()))
        .collect();
    let mut state: BTreeMap<u16, u8> = BTreeMap::new(); // 1 = on stack, 2 = done
    fn visit(n: u16, g: &BTreeMap<u16, Vec<u16>>, state: &mut BTreeMap<u16, u8>, p: &mut Issues) {
        match state.get(&n) {
            Some(2) => return,
            Some(_) => {
                p.conflict(
                    "buildings.ron",
                    format!("building {n}"),
                    "it is part of a requirement cycle",
                );
                return;
            }
            None => {}
        }
        state.insert(n, 1);
        for &m in g.get(&n).into_iter().flatten() {
            if g.contains_key(&m) {
                visit(m, g, state, p);
            }
        }
        state.insert(n, 2);
    }
    for &n in graph.keys() {
        visit(n, &graph, &mut state, p);
    }
}

fn wizard_stat(stat: Stat) -> bool {
    matches!(
        stat,
        Stat::RemotePenaltyCap
            | Stat::MineralBonusPercent
            | Stat::MineralPowerPercent
            | Stat::MinersGuildPercent
            | Stat::SharesMinerals
            | Stat::SpellCostPercent
            | Stat::SpellUpkeepPercent
            | Stat::UnitManaUpkeepPercent
            | Stat::ManaIncome
            | Stat::ResearchIncome
            | Stat::CastingSkill
            | Stat::StartingSkill
            | Stat::SkillGainPercent
            | Stat::DispelMultiplier
            | Stat::DispelPower
            | Stat::NodeImmunity
            | Stat::CastingDistance
            | Stat::UnitLevels
            | Stat::AlchemyPercent
            | Stat::StartingWeapons
            | Stat::StartingFame
            | Stat::DiplomacyGainPercent
            | Stat::DiplomacyLossPercent
            | Stat::HireCostPercent
            | Stat::OfferChancePercent
            | Stat::OfferLevels
            | Stat::NodePowerDoublings
            | Stat::ReligiousPercent
            | Stat::ReligiousPacifyPercent
            | Stat::RemotePenaltyPercent
            | Stat::DispelResistPercent
            | Stat::SealsEnchantments
            | Stat::CityUnrest
            | Stat::UnitCostPercent
            | Stat::BuildingDiscountPercent
            | Stat::GrowthPerSurplusFood
            | Stat::CityCounterMagic
            | Stat::ThrownToHit
            | Stat::ThrownByFigures
            | Stat::ResolveDivisor
            | Stat::DrainByResistance
            | Stat::ProductionToPowerPercent
            | Stat::ProductionPerPower
            | Stat::TradeGoldPercent
            | Stat::OutpostGrowthPercent
            | Stat::PowerDrainPercent
            | Stat::PowerDrainLeast
            | Stat::ReligiousPowerPercent
            | Stat::BuildingResearchPercent
            | Stat::PoliceAtLeast
            | Stat::FixedGrowth
            | Stat::OverfarmingReturnPercent
            | Stat::CityFoodAfterPercent
            | Stat::CityFoodLandPercent
            | Stat::CityFoodTotalPercent
            | Stat::OutpostGrowth
    )
}

fn reform_excluded(stat: Stat) -> bool {
    matches!(
        stat,
        Stat::StartingSkill | Stat::StartingWeapons | Stat::StartingFame
    )
}

fn check_trained(r: &Rules, gift: &crate::rules::UnitGift, who: &str, p: &mut Issues) {
    use crate::rules::UnitGift as G;
    const F: &str = "spells.ron";
    match gift {
        G::When { gift, .. }
        | G::Chance { gift, .. }
        | G::WithBuilding { gift, .. }
        | G::AtFortress(gift)
        | G::IfUndead(gift)
        | G::Lacks { gift, .. }
        | G::Afloat(gift) => check_trained(r, gift, who, p),
        G::OneOf(choices) => {
            for gift in choices.iter().flatten() {
                check_trained(r, gift, who, p);
            }
        }
        G::Enchant(s) if r.spells.try_get(*s).is_none() => {
            p.dangling(F, who, "trained", "spell", s.num());
        }
        G::Grant(a) if r.abilities.try_get(*a).is_none() => {
            p.dangling(F, who, "trained", "ability", a.num());
        }
        _ => {}
    }
}

fn check_summon_gifts(r: &Rules, s: &SpellDef, who: &str, p: &mut Issues) {
    use crate::rules::{MakerGive, MakerNeed};
    const F: &str = "spells.ron";
    let mut spells = Vec::new();
    for gift in &s.summon_gifts {
        for need in &gift.needs {
            if let MakerNeed::Knows(s)
            | MakerNeed::Lacks(s)
            | MakerNeed::Global(s)
            | MakerNeed::FortressSpell(s) = *need
            {
                spells.push(s);
            }
        }
        match gift.give {
            MakerGive::Enchant(s) => spells.push(s),
            MakerGive::Ability(a) if r.abilities.try_get(a).is_none() => {
                p.dangling(F, who, "summon_gifts", "ability", a.num());
            }
            _ => {}
        }
    }
    for s in spells {
        if r.spells.try_get(s).is_none() {
            p.dangling(F, who, "summon_gifts", "spell", s.num());
        }
    }
}

fn check_spells(r: &Rules, p: &mut Issues) {
    const F: &str = "spells.ron";
    for s in r.spells.defs() {
        let who = format!("spell {:?}", s.id);
        if s.reform {
            if !s.contexts.is_empty() || s.cost != 0 || s.target != crate::rules::SpellTarget::None
            {
                p.conflict(
                    F,
                    &who,
                    "a reform is never cast: no contexts, no cost, no target",
                );
            }
        } else if s.contexts.is_empty() {
            p.missing(F, &who, "contexts (it can be cast nowhere)");
        }
        if s.effects.is_empty() && s.casts.is_empty() && s.duration == Duration::Instant {
            p.missing(F, &who, "effects (it does nothing)");
        }
        check_summon_gifts(r, s, &who, p);
        for &a in s.random_shot.iter().flat_map(|shot| &shot.kinds) {
            if r.abilities.try_get(a).is_none() {
                p.dangling(F, &who, "random_shot", "ability", a.num());
            }
        }
        if let Some(keeper) = s.lasting_under {
            if r.spells.try_get(keeper).is_none() {
                p.dangling(F, &who, "lasting_under", "spell", keeper.num());
            }
        }
        if let Some(a) = s.hovers_after {
            if r.abilities.try_get(a).is_none() {
                p.dangling(F, &who, "hovers_after", "ability", a.num());
            }
        }
        for gift in &s.trained {
            check_trained(r, gift, &who, p);
        }
        for need in &s.needs {
            if let crate::rules::SpellNeed::Known(other) = need {
                if r.spells.try_get(*other).is_none() {
                    p.dangling(F, &who, "needs", "spell", other.num());
                }
            }
        }
        for cast in &s.casts {
            match r.spells.try_get(*cast) {
                None => p.dangling(F, &who, "casts", "spell", cast.num()),
                // One step deep, so that no chain of them turns back on itself.
                Some(c)
                    if c.casts
                        .iter()
                        .any(|&n| r.spells.try_get(n).is_some_and(|n| !n.casts.is_empty())) =>
                {
                    p.conflict(
                        F,
                        &who,
                        "a spell cast together with others may hold one more such step, no more",
                    )
                }
                Some(_) => {}
            }
        }
        if !s.needs.is_empty() && s.retorts.is_empty() {
            p.conflict(
                F,
                &who,
                "needs are for a spell of a retort's alone (`retorts`)",
            );
        }
        for other in &s.not_with {
            if r.spells.try_get(*other).is_none() {
                p.dangling(F, &who, "not_with", "spell", other.num());
            }
        }
        let unknown_abilities = s
            .already_able
            .iter()
            .filter(|a| r.abilities.try_get(**a).is_none());
        for a in unknown_abilities {
            p.dangling(F, &who, "already_able", "ability", a.num());
        }
        if s.duration == Duration::Instant {
            if s.upkeep != 0 {
                p.conflict(F, &who, "it is instant but has upkeep");
            }
            if s.effects.iter().any(|e| e.when == Trigger::Passive) {
                p.conflict(F, &who, "it is instant but has Passive effects; use OnCast");
            }
        }
    }
}

fn check_wizards(r: &Rules, p: &mut Issues) {
    for realm in r.realms.defs() {
        for s in &realm.default_spells {
            if r.spells.try_get(*s).is_none() {
                p.dangling(
                    "realms.ron",
                    format!("realm {:?}", realm.realm.alias()),
                    "default_spells",
                    "spell",
                    s.num(),
                );
            }
        }
    }
    const F: &str = "wizards.ron";
    for w in r.wizards.defs() {
        p.row(Some(w.num));
        for heroes in [true, false] {
            if !heroes && w.without_heroes.is_none() {
                for &retort in &w.retorts {
                    if r.retorts.try_get(retort).is_some_and(|d| d.needs_heroes) {
                        p.missing(F, format!("wizard {:?}", w.id), "without_heroes");
                    }
                }
                continue;
            }
            let at = match heroes {
                true => format!("wizard {:?}", w.id),
                false => format!("wizard {:?} without heroes", w.id),
            };
            let (books, retorts) = w.loadout(heroes);
            let mut picks: u32 = 0;
            for (_, n) in books {
                picks += u32::from(*n);
            }
            for &retort in retorts {
                match r.retorts.try_get(retort) {
                    Some(def) => {
                        picks += u32::from(def.cost);
                        if !heroes && def.needs_heroes {
                            p.conflict(F, &at, "it has a retort that needs heroes");
                        }
                    }
                    None => p.dangling(F, &at, "retorts", "retort", retort.num()),
                }
            }
            let budget = u32::from(r.config.wizard.creation_picks);
            if picks != budget {
                p.out_of_range(
                    F,
                    &at,
                    "picks spent on books and retorts",
                    picks,
                    format!("exactly {budget}"),
                );
            }
        }
    }
    p.row(None);
}

fn check_level_paths(r: &Rules, p: &mut Issues) {
    const F: &str = "level_paths.ron";
    for path in r.level_paths.defs() {
        let who = format!("level path {:?}", path.id);
        match path.levels.first() {
            None => p.missing(F, &who, "levels"),
            Some(first) if first.xp != 0 => {
                p.out_of_range(F, &who, "the xp of the first level", first.xp, "0")
            }
            Some(_) => {}
        }
        if path.levels.windows(2).any(|w| w[1].xp <= w[0].xp) {
            p.conflict(F, &who, "the xp thresholds must strictly increase");
        }
    }
}

fn file_of_owner(owner: &str) -> &'static str {
    [
        ("race ", "races.ron"),
        ("ability ", "abilities.ron"),
        ("building ", "buildings.ron"),
        ("retort ", "retorts.ron"),
        ("spell ", "spells.ron"),
        ("item ", "items.ron"),
        ("level path ", "level_paths.ron"),
    ]
    .iter()
    .find(|(prefix, _)| owner.starts_with(prefix))
    .map_or("", |(_, file)| file)
}

fn check_rule(r: &Rules, owner: &str, rule: &EffectRule, p: &mut Issues) {
    let file = file_of_owner(owner);
    let ability = |a: &AbilityId, p: &mut Issues| {
        if r.abilities.try_get(*a).is_none() {
            p.dangling(file, owner, "effects", "ability", a.num());
        }
    };
    match &rule.effect {
        Effect::GrantAbility(a) | Effect::RevokeAbility(a) => ability(a, p),
        Effect::Summon { unit, .. } => {
            if r.units.try_get(*unit).is_none() {
                p.dangling(file, owner, "effects (summon)", "unit", unit.num());
            }
        }
        Effect::Damage { types, .. } => {
            if types.is_empty() {
                p.missing(file, owner, "the damage type");
            }
            if types.iter().filter(|t| t.realm_num().is_some()).count() > 1 {
                p.conflict(file, owner, "the damage has more than one realm");
            }
        }
        _ => {}
    }
}
