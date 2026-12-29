//! The unit statistics sheet: what the original's `Unit_Statistics_Popup` shows about one unit,
//! built from the game (this file) and drawn by `unit_screen.rs`.
use crate::text::{Args, Term, Texts};
use f4x_battle::battle::{Battle, RangedKind};
use f4x_battle::BattleUnit;
use f4x_core::rules::unit_flag::UnitFlag;
use f4x_def::rules::damage_type::{AbilityAttack, Ammo, DamageType};
use f4x_def::rules::weapon::ranged_kind_of;
use f4x_def::rules::SpellId;
use f4x_def::rules::{Ability, Rules};
use f4x_def::rules::{MovementType, Stat, UnitKind};
use f4x_lang::symbol::stat;

use crate::view::App;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Overland(hecs::Entity),
    Battle(usize),
    Offer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Row {
    pub icon: char,
    pub value: i32,
    pub gold: i32,
    pub grey: i32,
}

impl Row {
    pub fn stat(icon: char, value: i32, base: i32) -> Self {
        Self {
            icon,
            value: value.max(0),
            gold: (value - base).max(0),
            grey: (base - value).max(0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ItemIcon {
    Held(String),
    Empty(&'static str),
    Power(&'static str),
    Note(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HeroView {
    pub portrait: usize,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Special {
    pub name: String,
    pub icon: Option<&'static str>,
    pub ability: Option<Ability>,
    pub spell: Option<f4x_def::rules::SpellId>,
    pub removable: bool,
    pub help: Option<u16>,
    pub item: Option<ItemIcon>,
    pub card: Option<f4x_core::item::Item>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SheetUpkeep {
    pub gold: f4x_def::half_int::HalfInt,
    pub mana: i32,
    pub food: f4x_def::half_int::HalfInt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sheet {
    pub source: Source,
    pub name: String,
    pub term: Term,
    pub unit_type: Option<usize>,
    pub banner: u8,
    pub figures: u32,
    pub water: bool,
    pub moves: u32,
    pub move_icon: char,
    pub upkeep: Option<SheetUpkeep>,
    pub damage: Option<i32>,
    pub melee: Row,
    pub ranged: Option<Row>,
    pub defense: Row,
    pub resist: Row,
    pub hits: Row,
    pub hurt: i32,
    pub specials: Vec<Special>,
    pub level: Option<Special>,
    pub can_dismiss: bool,
    pub hero: Option<HeroView>,
}

const RANK_LINES: [&str; 6] = ["rank_0", "rank_1", "rank_2", "rank_3", "rank_4", "rank_5"];

#[cfg(test)]
pub(crate) const LIST_LINES: &[&str] = &[
    "quiver",
    "to_hit_plus",
    "to_hit_minus",
    "construction",
    "scouting",
    "undead",
    "hero_lucky",
    "merging",
];

#[cfg(test)]
pub(crate) fn rank_lines() -> &'static [&'static str] {
    &RANK_LINES
}

pub(crate) fn melee_icon(quality: u8) -> char {
    match quality {
        1 => stat::MELEE_MAGIC,
        2 => stat::MELEE_MITHRIL,
        3 => stat::MELEE_ADAMANTIUM,
        _ => stat::MELEE,
    }
}

fn ranged_row(
    rules: &Rules,
    abilities: &[Ability],
    ranged: i32,
    thrown: i32,
    gaze: i32,
    base: impl Fn(Stat) -> i32,
) -> Option<Row> {
    if ranged > 0 {
        let shot: Vec<Ability> = if thrown > 0 || gaze > 0 {
            abilities
                .iter()
                .copied()
                .filter(|&a| rules.abilities.get(a).thrown_attack.is_none())
                .collect()
        } else {
            abilities.to_vec()
        };
        Some(Row::stat(
            ranged_icon(rules, &shot),
            ranged,
            base(Stat::Ranged),
        ))
    } else if thrown > 0 {
        Some(Row::stat(
            ranged_icon(rules, abilities),
            thrown,
            base(Stat::Thrown),
        ))
    } else if gaze > 0 {
        Some(Row::stat(
            ranged_icon(rules, abilities),
            gaze,
            base(Stat::Gaze),
        ))
    } else {
        None
    }
}

pub(crate) fn ranged_icon(rules: &Rules, abilities: &[Ability]) -> char {
    let defs = || abilities.iter().map(|&a| rules.abilities.get(a));
    let breathes = |t: &AbilityAttack| t.gaze || t.types.contains(&DamageType::Breath);
    if defs()
        .filter_map(|d| d.thrown_attack.as_ref())
        .any(breathes)
    {
        stat::BREATH
    } else if defs().any(|d| d.thrown_attack.is_some()) {
        stat::THROWN
    } else if shoots(rules, abilities, Ammo::Rock) || shoots(rules, abilities, Ammo::Bullet) {
        stat::ROCK
    } else if shoots(rules, abilities, Ammo::Arrow) {
        stat::BOW
    } else if ranged_kind_of(abilities, rules) == RangedKind::Magic {
        stat::BOLT
    } else {
        stat::BOW
    }
}

fn shoots(rules: &Rules, abilities: &[Ability], ammo: Ammo) -> bool {
    let mut attacks = abilities
        .iter()
        .filter_map(|&a| rules.abilities.get(a).attack.as_ref());
    attacks.any(|a| a.ammo == Some(ammo))
}

pub(crate) fn quiver_name(
    texts: &Texts,
    rules: &Rules,
    abilities: &[Ability],
    count: i32,
) -> Option<String> {
    let caster = || {
        let mut defs = abilities.iter().map(|&a| rules.abilities.get(a));
        defs.any(|d| d.caster_mana > 0)
    };
    let key = if shoots(rules, abilities, Ammo::Rock) {
        "unit.quiver_rock"
    } else if shoots(rules, abilities, Ammo::Arrow) {
        "unit.quiver_arrow"
    } else if shoots(rules, abilities, Ammo::Bullet) {
        "unit.quiver_bullet"
    } else if !caster() && ranged_icon(rules, abilities) == stat::BOLT {
        "unit.quiver_spell"
    } else {
        return None;
    };
    Some(texts.get(key, &Args::new().count("n", count)))
}

pub(crate) fn curse_spell(curses: &[u16], spells: &[SpellId]) -> Option<SpellId> {
    curses
        .iter()
        .map(|&n| SpellId::new(n))
        .find(|s| spells.contains(s))
}

pub(crate) struct SpecialsInput<'a> {
    pub abilities: &'a [Ability],
    pub stasis_held: bool,
    pub ammo: i32,
    pub to_hit: i32,
    pub construction: bool,
    pub scouting: i32,
    pub mana: i32,
    pub undead: bool,
    pub transport: i32,
    pub ability_name: &'a dyn Fn(Ability) -> String,
    pub ability_help: &'a dyn Fn(Ability) -> Option<u16>,
    pub texts: &'a Texts,
    pub rules: &'a f4x_def::rules::Rules,
    pub special_level: i32,
    pub poison: i32,
    pub thrown: i32,
    pub thrown_second: i32,
    pub gaze: i32,
    pub granted: &'a [Ability],
    pub hero_level: Option<usize>,
    pub enchantments: Vec<(f4x_def::rules::SpellId, String, bool, Option<u16>)>,
}

pub(crate) fn level_special(level: Option<(&str, u32, usize)>, texts: &Texts) -> Option<Special> {
    let (name, xp, level) = level?;
    let args = Args::new().text("name", name).count("xp", xp);
    Some(Special {
        name: texts.get("unit.level", &args),
        icon: Some(RANK_LINES[level.min(5)]),
        ability: None,
        spell: None,
        removable: false,
        help: None,
        item: None,
        card: None,
    })
}

fn hero_abilities(input: &SpecialsInput, level: usize, out: &mut Vec<Special>) {
    use f4x_def::hero::{self, HeroAbilities, Tier};
    let abilities = HeroAbilities::from_ids(input.abilities);
    let tiered = [
        "leadership",
        "legendary",
        "blademaster",
        "armsmaster",
        "constitution",
        "might",
        "arcane_power",
        "sage",
        "prayermaster",
        "agility",
        "divine_barrier",
        "soul_linker",
        "guiding_beacon",
        "logistics",
        "supply_commander",
        "capacity",
        "battlemage",
        "ritual_master",
        "aether_master",
    ];
    for name in tiered {
        let Some(tier) = abilities.tier(name).filter(|&t| t != Tier::None) else {
            continue;
        };
        let doubled = hero::super_number(name).filter(|_| tier == Tier::Super);
        let id = Ability::new(doubled.unwrap_or(hero::tiered_number(name)));
        let shown = (input.ability_name)(id);
        let n = match name {
            "logistics" => 0,
            _ => input.rules.hero_value(name, tier, level),
        };
        out.push(Special {
            name: if n > 0 && name == "blademaster" {
                let plus = crate::temp_effect_view::chance(input.rules.battle.combat_die, n);
                input.texts.get(
                    "unit.ability_chance",
                    &Args::new().text("name", shown).text("n", plus),
                )
            } else if n > 0 {
                input.texts.get(
                    "unit.ability_plus",
                    &Args::new().text("name", shown).count("n", n),
                )
            } else {
                shown
            },
            icon: None,
            ability: Some(id),
            help: (input.ability_help)(id),
            spell: None,
            removable: false,
            item: None,
            card: None,
        });
    }
    for (on, id) in [
        (abilities.lucky, 38),
        (abilities.charmed, 94),
        (abilities.noble, 95),
    ] {
        if on {
            let id = Ability::new(id);
            let own = (id == Ability::new(38 /* lucky */)).then_some("hero_lucky");
            out.push(Special {
                name: (input.ability_name)(id),
                icon: own,
                ability: own.is_none().then_some(id),
                help: (input.ability_help)(id),
                spell: None,
                removable: false,
                item: None,
                card: None,
            });
        }
    }
}

pub(crate) fn specials(input: &SpecialsInput) -> Vec<Special> {
    let mut out = Vec::new();
    let plain = |name: String, icon: Option<&'static str>| Special {
        name,
        icon,
        ability: None,
        spell: None,
        removable: false,
        help: None,
        item: None,
        card: None,
    };
    if let Some(level) = input.hero_level {
        hero_abilities(input, level, &mut out);
    }
    if let Some(name) = quiver_name(input.texts, input.rules, input.abilities, input.ammo) {
        out.push(plain(name, Some("quiver")));
    }
    if input.to_hit != 0 {
        let (icon, key) = if input.to_hit > 0 {
            ("to_hit_plus", "unit.to_hit_plus")
        } else {
            ("to_hit_minus", "unit.to_hit_minus")
        };
        let shown = crate::temp_effect_view::chance(input.rules.battle.combat_die, input.to_hit);
        let args = Args::new().text("n", shown);
        out.push(plain(input.texts.get(key, &args), Some(icon)));
    }
    if input.construction {
        out.push(plain(
            input.texts.get("unit.construction", &Args::new()),
            Some("construction"),
        ));
    }
    if input.scouting > 1 {
        let args = Args::new().count("n", input.scouting);
        out.push(plain(
            input.texts.get("unit.scouting", &args),
            Some("scouting"),
        ));
    }
    if input.transport > 0 {
        let args = Args::new().count("n", input.transport);
        out.push(plain(input.texts.get("unit.carries", &args), None));
    }
    let has = |a: Ability| input.abilities.contains(&a);
    if has(Ability::new(42 /* merging */)) {
        out.push(Special {
            help: (input.ability_help)(Ability::new(42 /* merging */)),
            item: Some(ItemIcon::Power("merging")),
            ..plain((input.ability_name)(Ability::new(42 /* merging */)), None)
        });
    }
    let special = f4x_battle::special::SpecialAttacks::of_unit(
        input.abilities,
        input.granted,
        input.special_level,
        input.poison,
    );
    let number = |id: Ability| -> Option<i32> {
        match id.num() {
            52 => Some(special.poison),
            68 | 19 | 36 => {
                let second = f4x_def::rules::weapon::thrown_slot(input.abilities, input.rules, 1)
                    .iter()
                    .any(|(a, _)| *a == id);
                Some(if second {
                    input.thrown_second
                } else {
                    input.thrown
                })
            }
            34 | 63 | 14 => Some(-special.penalty),
            45 => Some(input.gaze),
            98 => Some(-(special.penalty + special.death_extra(&input.rules.battle))),
            65 => Some(-(special.penalty + special.stoning_extra(&input.rules.battle))),
            _ => None,
        }
        .filter(|&n| n != 0)
    };
    let mut listed: Vec<_> = input
        .rules
        .abilities
        .iter()
        .filter_map(|(id, def)| Some((def.sheet_line?, def.num, id)))
        .collect();
    listed.sort();
    for (_, _, id) in listed {
        if !has(id) {
            continue;
        }
        if id == Ability::new(38 /* lucky */) && input.hero_level.is_some() {
            continue;
        }
        if has(Ability::new(49 /* pathfinding */))
            && (id == Ability::new(24 /* forester */)
                || id == Ability::new(44 /* mountaineer */))
        {
            continue;
        }
        let mut name = (input.ability_name)(id);
        if let Some(n) = number(id) {
            let args = Args::new().text("name", name).count("n", n);
            name = input.texts.get("unit.ability_value", &args);
        }
        if (id == Ability::new(60 /* spellcaster */)
            || id == Ability::new(61 /* spellcaster_major */))
            && input.mana > 0
        {
            name = input
                .texts
                .get("unit.caster", &Args::new().count("n", input.mana));
        }
        out.push(Special {
            ability: Some(id),
            help: (input.ability_help)(id),
            ..plain(name, None)
        });
    }
    if input.undead {
        out.push(plain(
            input.texts.get("unit.undead", &Args::new()),
            Some("undead"),
        ));
    }
    if input.stasis_held {
        out.push(plain(
            input.texts.get("unit.stasis_held", &Args::new()),
            None,
        ));
    }
    let mutation = &input.rules.config.abilities.mutation;
    for (marker, key) in [
        (mutation.armor_marker, "unit.mutation_armor"),
        (mutation.wings_marker, "unit.mutation_wings"),
        (mutation.breath_marker, "unit.mutation_breath"),
    ] {
        if has(marker) {
            out.push(plain(input.texts.get(key, &Args::new()), None));
        }
    }
    for (spell, name, removable, help) in &input.enchantments {
        out.push(Special {
            name: name.clone(),
            icon: None,
            ability: None,
            spell: Some(*spell),
            removable: *removable,
            help: *help,
            item: None,
            card: None,
        });
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Cell {
    pub x: i32,
    pub y: i32,
    pub gold: bool,
    pub dark: bool,
}

pub(crate) fn stat_cells(row: Row, row_length: i32) -> Vec<Cell> {
    let mut total = row.value + row.grey;
    let mut grey = row.grey;
    if total < 1 {
        return Vec::new();
    }
    if row_length * 2 < total {
        if row_length * 2 < row.value {
            total = row_length * 2;
            grey = 0;
        } else {
            grey = row_length * 2 - row.value;
            total = row.value + grey;
        }
    }
    cells(total, row_length, |i| {
        (i >= total - row.gold, i >= total - grey)
    })
}

pub(crate) fn hit_cells(per_figure: i32, bonus: i32, damage: i32, row_length: i32) -> Vec<Cell> {
    if per_figure < 1 {
        return Vec::new();
    }
    let base = per_figure - bonus;
    let total = per_figure.min(row_length * 2);
    cells(total, row_length, |i| (i >= base, i >= total - damage))
}

fn cells(total: i32, row_length: i32, look: impl Fn(i32) -> (bool, bool)) -> Vec<Cell> {
    (0..total)
        .map(|i| {
            let (col, second) = if i < row_length {
                (i, false)
            } else {
                (i - row_length, true)
            };
            let (gold, dark) = look(i);
            Cell {
                x: 10 * col + 2 * (col / 5) + if second { 3 } else { 0 },
                y: if second { 2 } else { 0 },
                gold,
                dark,
            }
        })
        .collect()
}

pub(crate) fn figure_spot(count: usize, index: usize) -> (i32, i32) {
    const TABLE: &[&[(i32, i32)]] = &[
        &[(1, 8)],
        &[(-8, 9), (8, 9)],
        &[(0, 4), (-7, 10), (8, 10)],
        &[(1, 3), (-9, 8), (11, 8), (1, 13)],
        &[(1, 3), (-9, 8), (1, 8), (9, 8), (1, 14)],
        &[(1, 3), (4, 7), (-10, 8), (10, 10), (-3, 11), (1, 15)],
        &[(1, 3), (6, 6), (-9, 8), (1, 8), (10, 8), (-3, 11), (1, 14)],
        &[
            (1, 3),
            (6, 6),
            (-2, 7),
            (-10, 8),
            (10, 8),
            (3, 9),
            (-5, 11),
            (1, 14),
        ],
    ];
    let row = TABLE[count.clamp(1, 8) - 1];
    row[index.min(row.len() - 1)]
}

fn move_icon_of(movement: MovementType) -> char {
    match movement {
        MovementType::Walking => stat::WALK,
        MovementType::Flying => stat::FLY,
        MovementType::Swimming | MovementType::Sailing => stat::SWIM,
    }
}

impl App {
    pub(crate) fn overland_sheet(&self, unit: hecs::Entity) -> Option<Sheet> {
        let game = &self.game;
        let units = game.units();
        let def = units.unit_def(unit)?;
        let content = game.content();
        let abilities = units.unit_abilities(unit);
        let granted = units.unit_granted_abilities(unit);
        let stasis_held = game.unit_in_stasis(unit);
        let stat = |s: Stat| units.unit_stat(unit, s);
        let base = |s: Stat| def.stats.get(&s).map_or(0, |v| v.floor());
        let hp = stat(Stat::MaxHp).max(1);
        let (cur, _) = units.unit_hits(unit);
        let cur = cur as i32;
        let figures = if cur > 0 { (cur + hp - 1) / hp } else { 0 };
        let front = if cur > 0 {
            hp - ((cur - 1) % hp + 1)
        } else {
            0
        };
        let owner = units.unit_owner(unit)?;
        let ranged = stat(Stat::Ranged);
        let level_path = def.level_path.map(|p| content.rules.level_paths.get(p));
        let level = level_path
            .filter(|_| {
                (def.kind.is_normal() || def.kind == UnitKind::Hero)
                    && !game.units().unit_is_undead(unit)
            })
            .and_then(|p| {
                let i = units.unit_level(unit);
                p.level(i)
                    .map(|_| (self.names.level(p.num, i), units.unit_experience(unit), i))
            });
        let ability_name = |id: Ability| {
            self.names
                .ability(content.rules.abilities.get(id).num)
                .to_string()
        };
        let ability_help = |id: Ability| content.rules.abilities.get(id).help;
        let from_items = game
            .items()
            .spells(unit)
            .into_iter()
            .map(|spell| (spell, crate::view::HUMAN));
        let own = units.unit_enchantments(unit);
        let enchantments = own
            .iter()
            .copied()
            .chain(from_items.filter(|(s, _)| !own.iter().any(|(o, _)| o == s)))
            .chain(units.unit_curses(unit))
            .map(|(spell, caster)| {
                let def = content.rules.spells.get(spell);
                (
                    spell,
                    self.names.spell(def.num).to_string(),
                    caster == crate::view::HUMAN && own.iter().any(|(o, _)| *o == spell),
                    def.help,
                )
            })
            .collect();
        let mana = f4x_def::rules::weapon::caster_mana_with(
            &abilities,
            stat(Stat::CasterMana),
            &content.rules,
        );
        let mut specials = specials(&SpecialsInput {
            abilities: &abilities,
            stasis_held,
            ammo: stat(Stat::Ammo),
            to_hit: stat(Stat::ToHit),
            construction: stat(Stat::Construction) > 0,
            scouting: units.unit_sight(unit).floor().max(0),
            mana,
            undead: units.unit_is_undead(unit),
            transport: stat(Stat::Transport),
            ability_name: &ability_name,
            ability_help: &ability_help,
            texts: self.texts(),
            rules: &content.rules,
            enchantments,
            special_level: stat(Stat::SpecialLevel),
            poison: stat(Stat::Poison),
            thrown: stat(Stat::Thrown),
            thrown_second: stat(Stat::ThrownSecond),
            gaze: stat(Stat::Gaze),
            granted: &granted,
            hero_level: def.hero.is_some().then(|| units.unit_level(unit)),
        });
        specials.extend(
            self.temp_effect_lines(unit)
                .into_iter()
                .map(|name| Special {
                    name,
                    icon: None,
                    ability: None,
                    spell: None,
                    removable: false,
                    help: None,
                    item: None,
                    card: None,
                }),
        );
        if let Some(cast) = units.unit_cast(unit) {
            let spell = content.rules.spells.get(cast.spell);
            let line = |name: String| Special {
                name,
                icon: None,
                ability: None,
                spell: None,
                removable: false,
                help: spell.help,
                item: None,
                card: None,
            };
            let args = Args::new()
                .term("spell", self.names.spell_term(spell.num))
                .count("n", cast.charges);
            specials.push(line(self.text_with("battle.charges_all", &args)));
            if cast.recharge > 0 {
                let back = Args::new().count("n", cast.recharge);
                specials.push(line(self.text_with("battle.recharge", &back)));
            }
        }
        let hero = self.hero_view(unit, &mut specials);
        let art = self.art.unit_row(def.num);
        Some(Sheet {
            source: Source::Overland(unit),
            name: self.names.unit(def.num).to_string(),
            term: self.names.unit_term(def.num),
            unit_type: art,
            banner: self.banner_index(owner.0),
            figures: figures as u32,
            water: matches!(def.movement, MovementType::Sailing | MovementType::Swimming)
                || stat(Stat::Transport) > 0,
            moves: stat(Stat::Moves).max(0) as u32,
            move_icon: move_icon_of(def.movement),
            upkeep: Some(SheetUpkeep {
                gold: units.unit_gold_upkeep(unit),
                mana: def.upkeep.mana as i32,
                food: units.unit_food(unit),
            }),
            damage: None,
            melee: Row::stat(
                melee_icon(units.unit_weapon_quality(unit)),
                stat(Stat::Melee),
                base(Stat::Melee),
            ),
            ranged: ranged_row(
                &content.rules,
                &abilities,
                ranged,
                stat(Stat::Thrown),
                stat(Stat::Gaze),
                base,
            ),
            defense: Row::stat(stat::ARMOR, stat(Stat::Defense), base(Stat::Defense)),
            resist: Row::stat(stat::RESIST, stat(Stat::Resistance), base(Stat::Resistance)),
            hits: Row {
                grey: 0,
                ..Row::stat(stat::HITS, hp, base(Stat::MaxHp))
            },
            hurt: front,
            specials,
            level: level_special(level, self.texts()),
            can_dismiss: owner == crate::view::HUMAN,
            hero,
        })
    }

    fn hero_view(&self, unit: hecs::Entity, specials: &mut Vec<Special>) -> Option<HeroView> {
        let units = self.game.units();
        let def = units.unit_def(unit)?;
        let hero = def.hero.as_ref()?;
        let held = self.game.items().hero_items(unit);
        let lines = hero
            .slots()
            .into_iter()
            .zip(held.0)
            .map(|(kind, item)| Special {
                name: item.as_ref().map(|i| i.name.clone()).unwrap_or_default(),
                icon: None,
                ability: None,
                spell: None,
                removable: false,
                help: None,
                item: Some(match &item {
                    Some(i) => ItemIcon::Held(self.art.item_file(i)),
                    None => ItemIcon::Empty(crate::item_screen::slot_line(kind)),
                }),
                card: item.clone(),
            });
        // What the hero is to its wizard comes first after its items.
        let notes = self.game.maker_notes(unit).into_iter().map(|note| Special {
            name: (self.help.topic(note)).map_or_else(String::new, |t| t.title.clone()),
            icon: None,
            ability: None,
            spell: None,
            removable: false,
            help: Some(note),
            item: (self.art.icons().notes.get(&note)).map(|p| ItemIcon::Note(p.clone())),
            card: None,
        });
        specials.splice(0..0, lines.chain(notes));
        Some(HeroView {
            portrait: self.art.hero_portrait(def.num).unwrap_or(usize::MAX),
            name: units.hero_name(unit).unwrap_or_default(),
        })
    }

    pub(crate) fn offer_sheet(
        &self,
        def: &f4x_def::rules::UnitDef,
        level: Option<usize>,
        owner: u8,
    ) -> Sheet {
        use f4x_def::rules::effects::Effect;
        use f4x_def::rules::ModOp;
        let content = self.game.content();
        let mut stats = def.stats.clone();
        let mut level_line = None;
        let path = def.level_path.map(|p| content.rules.level_paths.get(p));
        if let (Some(path), Some(level)) = (path, level) {
            for l in path.levels.iter().take(level + 1) {
                for rule in &l.effects {
                    if let Effect::Modify {
                        stat,
                        op: ModOp::Add,
                        value,
                        ..
                    } = rule.effect
                    {
                        *stats
                            .entry(stat)
                            .or_insert(f4x_def::half_int::HalfInt::ZERO) += value;
                    }
                }
            }
            if let Some(l) = path.levels.get(level) {
                level_line = Some((self.names.level(path.num, level), l.xp, level));
            }
        }
        let stat = |s: Stat| stats.get(&s).map_or(0, |v| v.floor());
        let base = |s: Stat| def.stats.get(&s).map_or(0, |v| v.floor());
        let abilities = &def.abilities;
        let ability_name = |id: Ability| {
            self.names
                .ability(content.rules.abilities.get(id).num)
                .to_string()
        };
        let ability_help = |id: Ability| content.rules.abilities.get(id).help;
        let mana = f4x_def::rules::weapon::caster_mana_with(
            abilities,
            stat(Stat::CasterMana),
            &content.rules,
        );
        let specials = specials(&SpecialsInput {
            abilities,
            stasis_held: false,
            ammo: stat(Stat::Ammo),
            to_hit: stat(Stat::ToHit),
            construction: stat(Stat::Construction) > 0,
            scouting: stats.get(&Stat::Sight).map_or(0, |v| v.floor().max(0)),
            mana,
            undead: false,
            transport: stat(Stat::Transport),
            ability_name: &ability_name,
            ability_help: &ability_help,
            texts: self.texts(),
            rules: &content.rules,
            enchantments: Vec::new(),
            special_level: stat(Stat::SpecialLevel),
            poison: stat(Stat::Poison),
            thrown: stat(Stat::Thrown),
            thrown_second: stat(Stat::ThrownSecond),
            gaze: stat(Stat::Gaze),
            granted: &[],
            hero_level: None,
        });
        let ranged = stat(Stat::Ranged);
        Sheet {
            source: Source::Offer,
            name: self.names.unit(def.num).to_string(),
            term: self.names.unit_term(def.num),
            unit_type: self.art.unit_row(def.num),
            banner: self.banner_index(owner),
            figures: stat(Stat::Figures).max(1) as u32,
            water: matches!(def.movement, MovementType::Sailing | MovementType::Swimming)
                || stat(Stat::Transport) > 0,
            moves: stat(Stat::Moves).max(0) as u32,
            move_icon: move_icon_of(def.movement),
            upkeep: Some(SheetUpkeep {
                gold: def.upkeep.gold,
                mana: def.upkeep.mana as i32,
                food: def.upkeep.food,
            }),
            damage: None,
            melee: Row::stat(melee_icon(0), stat(Stat::Melee), base(Stat::Melee)),
            ranged: ranged_row(
                &content.rules,
                abilities,
                ranged,
                stat(Stat::Thrown),
                stat(Stat::Gaze),
                base,
            ),
            defense: Row::stat(stat::ARMOR, stat(Stat::Defense), base(Stat::Defense)),
            resist: Row::stat(stat::RESIST, stat(Stat::Resistance), base(Stat::Resistance)),
            hits: Row {
                grey: 0,
                ..Row::stat(stat::HITS, stat(Stat::MaxHp).max(1), base(Stat::MaxHp))
            },
            hurt: 0,
            specials,
            level: level_special(level_line, self.texts()),
            can_dismiss: false,
            hero: None,
        }
    }

    pub(crate) fn hero_portrait_view(
        &self,
        def: &f4x_def::rules::UnitDef,
        name: &str,
    ) -> Option<HeroView> {
        def.hero.as_ref()?;
        Some(HeroView {
            portrait: self.art.hero_portrait(def.num)?,
            name: name.to_string(),
        })
    }

    pub(crate) fn battle_sheet(&self, battle: &Battle, id: usize) -> Option<Sheet> {
        let u: &BattleUnit = battle.unit(id)?;
        let now = battle.now_of(u);
        let content = self.game.content();
        let def = content.rules.units.get(u.unit_id?);
        let base = |s: Stat| def.stats.get(&s).map_or(0, |v| v.floor());
        let ability_name = |id: Ability| {
            self.names
                .ability(content.rules.abilities.get(id).num)
                .to_string()
        };
        let ability_help = |id: Ability| content.rules.abilities.get(id).help;
        let enchantments = u
            .enchantments
            .iter()
            .copied()
            .chain(u.lasting().iter().map(|l| l.spell))
            .map(|spell| {
                let s = content.rules.spells.get(spell);
                (spell, self.names.spell(s.num).to_string(), false, s.help)
            })
            .collect();
        let mut specials = specials(&SpecialsInput {
            abilities: &u.abilities,
            stasis_held: false,
            ammo: u.ammo,
            to_hit: now.to_hit(),
            construction: false,
            scouting: 0,
            mana: if u.ranged_kind == RangedKind::Magic {
                u.mana
            } else {
                0
            },
            undead: u.undead,
            transport: 0,
            ability_name: &ability_name,
            ability_help: &ability_help,
            texts: self.texts(),
            rules: &content.rules,
            enchantments,
            special_level: u.special_level,
            poison: u.poison,
            thrown: now.thrown(),
            thrown_second: now.thrown_second(),
            gaze: now.gaze(),
            granted: &u.granted,
            hero_level: def.hero.is_some().then(|| {
                self.game
                    .battle_unit_source(id)
                    .map_or(0, |e| self.game.units().unit_level(e))
            }),
        });
        for c in self.game.battle_unit_charges(id) {
            let spell = content.rules.spells.get(c.spell);
            let args = Args::new()
                .term("spell", self.names.spell_term(spell.num))
                .count("left", c.left)
                .count("max", c.max);
            let name = match c.back_in {
                Some(n) => self.text_with("battle.charges_line_back", &args.count("n", n)),
                None => self.text_with("battle.charges_line", &args),
            };
            specials.push(Special {
                name,
                icon: None,
                ability: None,
                spell: None,
                removable: false,
                help: spell.help,
                item: None,
                card: None,
            });
        }
        if let Some(unit) = self.game.battle_unit_source(id) {
            let _ = self.hero_view(unit, &mut specials);
        }
        let owner = battle.player_of(u.side).0;
        let art = self.art.unit_row(def.num);
        Some(Sheet {
            source: Source::Battle(id),
            name: self.names.unit(def.num).to_string(),
            term: self.names.unit_term(def.num),
            unit_type: art,
            banner: self.banner_index(owner),
            figures: u.figures,
            water: matches!(def.movement, MovementType::Sailing | MovementType::Swimming),
            moves: u.moves.floor().max(0) as u32,
            move_icon: if u.flag(UnitFlag::Flies) {
                stat::FLY
            } else {
                move_icon_of(def.movement)
            },
            upkeep: None,
            damage: Some(u.front_damage),
            melee: Row::stat(melee_icon(u.weapon_quality), now.melee(), base(Stat::Melee)),
            ranged: ranged_row(
                &content.rules,
                &u.abilities,
                now.ranged(),
                now.thrown(),
                now.gaze(),
                base,
            ),
            defense: Row::stat(stat::ARMOR, now.defense(), base(Stat::Defense)),
            resist: Row::stat(stat::RESIST, now.resistance(), base(Stat::Resistance)),
            hits: Row {
                grey: 0,
                ..Row::stat(stat::HITS, u.hits, base(Stat::MaxHp))
            },
            hurt: u.front_damage,
            specials,
            level: None,
            can_dismiss: false,
            hero: self.hero_portrait_view(def, &u.hero_name),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_curse_of_the_order_shows_and_black_sleep_has_none() {
        let s = SpellId::new;
        let curses = &crate::test_app::shipped::spell_art().curses;
        let (first, second) = (s(curses[0]), s(curses[1]));
        assert_eq!(curse_spell(curses, &[second, first]), Some(first));
        let asleep = s(164) /* black_sleep */;
        assert_eq!(curse_spell(curses, &[asleep]), None);
        assert_eq!(curse_spell(curses, &[asleep, second]), Some(second));
        assert_eq!(curse_spell(curses, &[s(69) /* haste */]), None);
    }

    fn en() -> &'static Texts {
        crate::test_app::shipped::texts()
    }

    fn formulas() -> &'static f4x_def::rules::Rules {
        &f4x_def::testdir::shipped().rules
    }

    fn names(list: &[Special]) -> Vec<&str> {
        list.iter().map(|s| s.name.as_str()).collect()
    }

    #[test]
    fn a_stat_row_marks_the_bonus_icons_gold_and_leaves_a_gap_after_five() {
        let row = Row::stat(stat::MELEE, 7, 5);
        let cells = stat_cells(row, 15);
        assert_eq!(cells.len(), 7);
        assert_eq!(cells[0].x, 0);
        assert_eq!(cells[4].x, 40);
        assert_eq!(cells[5].x, 52);
        assert!(!cells[4].gold && cells[5].gold && cells[6].gold);
    }

    #[test]
    fn a_curse_leaves_darkened_icons_and_a_long_row_wraps_to_a_second_one() {
        let curse = Row::stat(stat::MELEE, 3, 5);
        let cells = stat_cells(curse, 15);
        assert_eq!(cells.len(), 5);
        assert!(cells[3].dark && cells[4].dark && !cells[2].dark);
        let long = stat_cells(Row::stat(stat::MELEE, 20, 20), 15);
        assert_eq!(long.len(), 20);
        assert_eq!((long[15].x, long[15].y), (3, 2));
        assert_eq!(stat_cells(Row::stat(stat::MELEE, 40, 40), 15).len(), 30);
    }

    #[test]
    fn hearts_darken_from_the_end_and_the_bonus_ones_are_gold() {
        let cells = hit_cells(5, 1, 2, 15);
        assert_eq!(cells.len(), 5);
        assert!(cells[4].gold && !cells[3].gold);
        assert!(cells[3].dark && cells[4].dark && !cells[2].dark);
        assert!(hit_cells(0, 0, 0, 15).is_empty());
    }

    #[test]
    fn the_list_runs_level_quiver_to_hit_abilities_then_spells() {
        let abilities = [
            Ability::new(2 /* bow */),
            Ability::new(22 /* first_strike */),
            Ability::new(51 /* poison_immunity */),
        ];
        let name = |id: Ability| format!("ability {}", id.num());
        let no_help = |_: Ability| None;
        let list = specials(&SpecialsInput {
            abilities: &abilities,
            ammo: 8,
            to_hit: 10,
            construction: false,
            scouting: 0,
            mana: 0,
            undead: false,
            transport: 0,
            ability_name: &name,
            ability_help: &no_help,
            stasis_held: false,
            texts: en(),
            rules: formulas(),
            enchantments: Vec::new(),
            special_level: 0,
            poison: 0,
            thrown: 0,
            thrown_second: 0,
            gaze: 0,
            granted: &[],
            hero_level: None,
        });
        assert_eq!(
            names(&list),
            ["Arrows x8", "+1 To Hit", "ability 51", "ability 22"]
        );
        let rank = level_special(Some(("Veteran", 65, 2)), en()).expect("a level has a line");
        assert_eq!(rank.name, "Veteran (65 ep)");
        assert_eq!(rank.icon, Some("rank_2"));
        assert!(level_special(None, en()).is_none());
    }

    #[test]
    fn pathfinding_stands_in_for_forester_and_mountaineer() {
        let abilities = [
            Ability::new(24 /* forester */),
            Ability::new(44 /* mountaineer */),
            Ability::new(49 /* pathfinding */),
        ];
        let name = |id: Ability| format!("ability {}", id.num());
        let no_help = |_: Ability| None;
        let list = specials(&SpecialsInput {
            abilities: &abilities,
            ammo: 0,
            to_hit: 0,
            construction: false,
            scouting: 0,
            mana: 0,
            undead: false,
            transport: 0,
            ability_name: &name,
            ability_help: &no_help,
            stasis_held: false,
            texts: en(),
            rules: formulas(),
            enchantments: Vec::new(),
            special_level: 0,
            poison: 0,
            thrown: 0,
            thrown_second: 0,
            gaze: 0,
            granted: &[],
            hero_level: None,
        });
        assert_eq!(names(&list), ["ability 49"]);
    }

    #[test]
    fn spell_casters_show_their_mana_and_no_quiver() {
        let abilities = [
            Ability::new(60 /* spellcaster */),
            Ability::new(21 /* fireball_attack */),
        ];
        let name = |id: Ability| format!("ability {}", id.num());
        let no_help = |_: Ability| None;
        let list = specials(&SpecialsInput {
            abilities: &abilities,
            ammo: 4,
            to_hit: 0,
            construction: false,
            scouting: 0,
            mana: 20,
            undead: false,
            transport: 0,
            ability_name: &name,
            ability_help: &no_help,
            stasis_held: false,
            texts: en(),
            rules: formulas(),
            enchantments: Vec::new(),
            special_level: 0,
            poison: 0,
            thrown: 0,
            thrown_second: 0,
            gaze: 0,
            granted: &[],
            hero_level: None,
        });
        let caster = en().get("unit.caster", &Args::new().count("n", 20));
        assert_eq!(names(&list), [caster.as_str()]);
        let short = crate::test_app::shipped::names()
            .resource_short(f4x_def::rules::Resource::Mana)
            .to_string();
        assert!(caster.contains(&short) && caster.contains("20"), "{caster}");
    }

    #[test]
    fn life_steal_and_death_touch_show_what_they_take_off_the_save() {
        let name = |id: Ability| match id.num() {
            34 => "Life Steal".to_string(),
            98 => "Death Touch".to_string(),
            n => format!("ability {n}"),
        };
        let no_help = |_: Ability| None;
        let abilities = [
            Ability::new(101 /* power_drain */),
            Ability::new(98 /* death_touch */),
            Ability::new(99 /* destruction */),
            Ability::new(100 /* doom_damage */),
            Ability::new(34 /* life_steal */),
        ];
        let granted = [Ability::new(98 /* death_touch */)];
        let list = specials(&SpecialsInput {
            abilities: &abilities,
            ammo: 0,
            to_hit: 0,
            construction: false,
            scouting: 0,
            mana: 0,
            undead: false,
            transport: 0,
            ability_name: &name,
            ability_help: &no_help,
            stasis_held: false,
            texts: en(),
            rules: formulas(),
            special_level: 2,
            poison: 0,
            thrown: 0,
            thrown_second: 0,
            gaze: 0,
            granted: &granted,
            hero_level: None,
            enchantments: Vec::new(),
        });
        assert_eq!(
            names(&list),
            [
                "Life Steal -2",
                "ability 100",
                "ability 99",
                "Death Touch -5",
                "ability 101"
            ]
        );
    }

    fn listed(
        abilities: &[Ability],
        special_level: i32,
        thrown: i32,
        hero: Option<usize>,
    ) -> Vec<Special> {
        let name = |id: Ability| format!("ability {}", id.num());
        let no_help = |_: Ability| None;
        specials(&SpecialsInput {
            abilities,
            ammo: 0,
            to_hit: 0,
            construction: false,
            scouting: 0,
            mana: 0,
            undead: false,
            transport: 0,
            ability_name: &name,
            ability_help: &no_help,
            stasis_held: false,
            texts: en(),
            rules: formulas(),
            special_level,
            poison: special_level,
            thrown,
            thrown_second: 0,
            gaze: 0,
            granted: &[],
            hero_level: hero,
            enchantments: Vec::new(),
        })
    }

    #[test]
    fn a_hero_lists_its_abilities_with_their_values_for_its_level() {
        let abilities = [
            Ability::new(85 /* super_might */),
            Ability::new(74 /* leadership */),
            Ability::new(80 /* armsmaster */),
            Ability::new(88 /* sage */),
            Ability::new(38 /* lucky */),
            Ability::new(94 /* charmed */),
            Ability::new(95 /* noble */),
        ];
        let list = listed(&abilities, 0, 0, Some(2));
        assert_eq!(
            names(&list),
            [
                "ability 74 +1",
                "ability 80 +6",
                "ability 85 +4",
                "ability 88 +6",
                "ability 38",
                "ability 94",
                "ability 95"
            ]
        );
        assert_eq!(list[5].ability, Some(Ability::new(94 /* charmed */)));
        assert_eq!(list[6].ability, Some(Ability::new(95 /* noble */)));
        assert_eq!(listed(&abilities, 0, 0, None).len(), 1, "only Lucky");
    }

    #[test]
    fn merging_is_listed_with_the_picture_of_its_item_power() {
        let list = listed(
            &[
                Ability::new(42 /* merging */),
                Ability::new(67 /* teleport */),
            ],
            0,
            0,
            None,
        );
        assert_eq!(names(&list), ["ability 42", "ability 67"]);
        assert_eq!(list[0].item, Some(ItemIcon::Power("merging")));
    }

    #[test]
    fn strengths_and_saves_follow_the_name_of_the_ability_that_has_one() {
        assert_eq!(
            names(&listed(&[Ability::new(52 /* poison_touch */)], 4, 0, None)),
            ["ability 52 4"]
        );
        assert_eq!(
            names(&listed(&[Ability::new(68 /* thrown */)], 0, 3, None)),
            ["ability 68 3"]
        );
        assert_eq!(
            names(&listed(&[Ability::new(19 /* fire_breath */)], 0, 5, None)),
            ["ability 19 5"]
        );
        assert_eq!(
            names(&listed(&[Ability::new(63 /* stoning_gaze */)], 2, 1, None)),
            ["ability 63 -2"]
        );
        assert_eq!(
            names(&listed(&[Ability::new(65 /* stoning_touch */)], 1, 0, None)),
            ["ability 65 -1"]
        );
        assert_eq!(
            names(&listed(&[Ability::new(65 /* stoning_touch */)], 0, 0, None)),
            ["ability 65"]
        );
    }

    #[test]
    fn a_scout_lists_its_scouting_level() {
        let name = |id: Ability| format!("ability {}", id.num());
        let no_help = |_: Ability| None;
        let input = |scouting| SpecialsInput {
            abilities: &[],
            ammo: 0,
            to_hit: 0,
            construction: false,
            scouting,
            mana: 0,
            undead: false,
            transport: 0,
            ability_name: &name,
            ability_help: &no_help,
            stasis_held: false,
            texts: en(),
            rules: formulas(),
            special_level: 0,
            poison: 0,
            thrown: 0,
            thrown_second: 0,
            gaze: 0,
            granted: &[],
            hero_level: None,
            enchantments: Vec::new(),
        };
        assert!(specials(&input(1)).is_empty());
        assert_eq!(names(&specials(&input(3))), ["Scouting 3"]);
        let mut ship = input(1);
        ship.transport = 5;
        assert_eq!(names(&specials(&ship)), ["Carries 5"]);
    }

    #[test]
    fn figures_stand_on_the_diamond_where_the_original_puts_them() {
        assert_eq!(figure_spot(1, 0), (1, 8));
        assert_eq!(figure_spot(4, 3), (1, 13));
        assert_eq!(figure_spot(8, 7), (1, 14));
    }

    #[test]
    fn the_weapon_and_ranged_icons_follow_the_unit() {
        let rules = &f4x_def::testdir::shipped().rules;
        assert_eq!(melee_icon(0), stat::MELEE);
        assert_eq!(melee_icon(2), stat::MELEE_MITHRIL);
        assert_eq!(ranged_icon(rules, &[Ability::new(2 /* bow */)]), stat::BOW);
        assert_eq!(
            ranged_icon(rules, &[Ability::new(19 /* fire_breath */)]),
            stat::BREATH
        );
        assert_eq!(
            ranged_icon(rules, &[Ability::new(56 /* rock_throwing */)]),
            stat::ROCK
        );
        assert_eq!(
            ranged_icon(rules, &[Ability::new(28 /* ice_bolt */)]),
            stat::BOLT
        );
    }

    #[test]
    fn a_heros_sheet_names_its_level_and_keeps_the_item_cards() -> Result<(), String> {
        let mut app = crate::view::App::for_test();
        app.select_first_stack();
        let at = app
            .game
            .units()
            .unit_position(app.selection[0])
            .ok_or("the stack has no position")?;
        let hero = app
            .game
            .spawn_hero(crate::view::HUMAN, at, 0)
            .map_err(|e| format!("{e:?}"))?;
        let sheet = app.overland_sheet(hero).ok_or("the hero has no sheet")?;
        assert!(sheet.hero.is_some());
        let items = sheet.specials.iter().filter(|s| s.item.is_some()).count();
        assert_eq!(items, 3, "the three item slots head the list");
        assert!(
            sheet
                .level
                .as_ref()
                .is_some_and(|l| l.name.starts_with("Hero")),
            "the level title is in the corner: {:?}",
            sheet.level
        );
        assert!(
            sheet.specials.iter().all(|s| !s.name.starts_with("Hero (")),
            "and not a line of the list: {:?}",
            names(&sheet.specials)
        );
        assert!(
            sheet.specials.iter().all(|s| s.card.is_none()),
            "empty slots have no card"
        );
        Ok(())
    }

    #[test]
    fn a_heros_sheet_lists_the_abilities_rolled_for_its_game() -> Result<(), String> {
        let mut app = crate::view::App::for_test();
        app.select_first_stack();
        let at = app
            .game
            .units()
            .unit_position(app.selection[0])
            .ok_or("the stack has no position")?;
        let hero = app
            .game
            .spawn_hero(crate::view::HUMAN, at, 0)
            .map_err(|e| format!("{e:?}"))?;
        let sheet = app.overland_sheet(hero).ok_or("the hero has no sheet")?;
        let all = names(&sheet.specials);
        assert!(
            all.iter()
                .any(|n| n.starts_with("Constitution") && n.ends_with("+1")),
            "{all:?}"
        );
        Ok(())
    }

    #[test]
    fn a_hero_type_gets_a_portrait_on_the_sheets_of_offers_and_battles() -> Result<(), String> {
        let app = crate::view::App::for_test();
        let content = app.game.content().clone();
        let rules = &content.rules;
        let template = rules.hero_templates.first().ok_or("no hero type")?;
        let def = rules.units.get(template.unit);
        let view = app
            .hero_portrait_view(def, "Rolf")
            .ok_or("a hero type has a portrait")?;
        assert_eq!(view.name, "Rolf");
        let plain = rules
            .units
            .iter()
            .find(|(_, d)| d.hero.is_none())
            .map(|(_, d)| d)
            .ok_or("no plain unit")?;
        assert!(app.hero_portrait_view(plain, "").is_none());
        Ok(())
    }

    #[test]
    fn a_hero_in_a_battle_shows_its_own_name_and_the_sheet_is_an_overlay() -> Result<(), String> {
        let mut app = crate::view::App::for_test();
        app.select_first_stack();
        let at = app
            .game
            .units()
            .unit_position(app.selection[0])
            .ok_or("the stack has no position")?;
        let hero = app
            .game
            .spawn_hero(crate::view::HUMAN, at, 0)
            .map_err(|e| format!("{e:?}"))?;
        let name = app.game.units().hero_name(hero).ok_or("no hero name")?;
        app.open_test_battle();
        let battle = app.game.battle().cloned().ok_or("no battle")?;
        let id = battle
            .units
            .iter()
            .map(|u| u.id)
            .find(|&id| app.game.battle_unit_source(id) == Some(hero))
            .ok_or("the hero is not in the battle")?;
        let over = app
            .battle_sheet_over(&battle, id)
            .ok_or("the hero has no battle sheet")?;
        assert!(over.over && !over.closed);
        let items = over.sheet.specials.iter().filter(|l| l.item.is_some());
        assert_eq!(
            items.count(),
            3,
            "the item slots head the list, as overland"
        );
        let view = over.sheet.hero.ok_or("a hero sheet has a portrait")?;
        assert_eq!(view.name, name);
        Ok(())
    }
}
