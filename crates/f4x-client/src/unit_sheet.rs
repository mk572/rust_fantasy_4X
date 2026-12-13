//! The unit statistics sheet: what the original's `Unit_Statistics_Popup` shows about
//! one unit, built from the game (this file) and drawn by `unit_screen.rs`.
//!
//! The layout, the icon rows and the order of the abilities list follow ReMoM (`UnitStat.c`
//! `Thing_View_Draw`, `UV_Draw_Stat_Icons`, `UV_Draw_Hits_Icons`; `UnitView.c`
//! `USW_Build_Effect_List`). The numbers in the tables below are picture indexes into the
//! original's `special.lbx` (and `special2.lbx` from 111 on), not art.
use crate::text::{Args, Term, Texts};
use f4x_battle::battle::{Battle, RangedKind};
use f4x_battle::BattleUnit;
use f4x_core::rules::unit_flag::UnitFlag;
use f4x_def::rules::Ability;
use f4x_def::rules::SpellId;
use f4x_def::rules::{MovementType, Stat, UnitKind};
use f4x_lang::symbol::stat;

use crate::view::App;

/// Where a sheet's unit lives, for Dismiss.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Overland(hecs::Entity),
    Battle(usize),
    /// A hero or a company of mercenaries on offer: not a unit yet.
    Offer,
}

/// One row of stat icons: `value` icons, of which the last `gold` are bonus ones, plus `grey`
/// icons for what a curse took away (drawn darkened).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Row {
    /// The figure symbol of the row (`f4x_lang::symbol::stat`).
    pub icon: char,
    pub value: i32,
    pub gold: i32,
    pub grey: i32,
}

impl Row {
    /// A stat now `value` that was `base` before bonuses and curses.
    pub fn stat(icon: char, value: i32, base: i32) -> Self {
        Self {
            icon,
            value: value.max(0),
            gold: (value - base).max(0),
            grey: (base - value).max(0),
        }
    }
}

/// The picture of an item line of a hero's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ItemIcon {
    /// The file of the item's own picture.
    Held(String),
    /// An empty slot: the key of the picture of the kind of item it takes.
    Empty(&'static str),
    /// The key of the picture of an item power (Merging).
    Power(&'static str),
}

/// What a hero's sheet shows in place of the unit on its diamond.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HeroView {
    /// The unit's row of the art table, whose portrait is drawn.
    pub portrait: usize,
    /// The hero's own name; the unit type's name goes under it ("The Dwarf").
    pub name: String,
}

/// One line of the abilities list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Special {
    pub name: String,
    /// The key of the line's picture (`icon_art.ron`, `lines`) when it is no ability or spell;
    /// `None` draws no icon of its own.
    pub icon: Option<&'static str>,
    /// The ability this line is, when it is one: a picture of its own (`ability/<id>.png` in an
    /// art folder) is drawn instead of `icon`.
    pub ability: Option<Ability>,
    /// The lasting spell this line is, when it is one.
    pub spell: Option<f4x_def::rules::SpellId>,
    /// A click on the line turns the spell off: it is the viewer's own and not in a battle.
    pub removable: bool,
    /// The help topic a right-click on the line opens: the `help` of its ability or spell.
    pub help: Option<u16>,
    /// The line is one of a hero's item slots, drawn with this picture instead of `icon`.
    pub item: Option<ItemIcon>,
    /// The item this line is, for its card (a right-click) and the item screen (a click).
    pub card: Option<f4x_core::item::Item>,
}

/// What a unit costs each turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SheetUpkeep {
    pub gold: f4x_def::half_int::HalfInt,
    pub mana: i32,
    pub food: f4x_def::half_int::HalfInt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sheet {
    pub source: Source,
    /// The unit's whole name, its race included ("Dwarven Swordsmen"): a language words it as it likes.
    pub name: String,
    /// The same name as a term, for the messages that need a form of it.
    pub term: Term,
    /// The unit's row of the art table, which the figure pictures use, and the owner's banner.
    pub unit_type: Option<usize>,
    pub banner: u8,
    pub figures: u32,
    pub water: bool,
    pub moves: u32,
    pub move_icon: char,
    /// Gold, mana and food upkeep (the map sheet).
    pub upkeep: Option<SheetUpkeep>,
    /// Damage on the front figure (the battle sheet).
    pub damage: Option<i32>,
    pub melee: Row,
    pub ranged: Option<Row>,
    pub defense: Row,
    pub resist: Row,
    /// Hit points of one figure; `grey` is not used. `damage` is on the front figure.
    pub hits: Row,
    pub hurt: i32,
    pub specials: Vec<Special>,
    /// The rank and experience line: drawn in the top right corner of the sheet.
    pub level: Option<Special>,
    pub can_dismiss: bool,
    /// A hero: its portrait and name, and its item slots head the list.
    pub hero: Option<HeroView>,
}

/// The picture key of each experience level, lowest first.
const RANK_LINES: [&str; 6] = ["rank_0", "rank_1", "rank_2", "rank_3", "rank_4", "rank_5"];

/// The picture keys the lines of a unit's list use, beside the abilities' and spells' own
/// pictures and the empty slots'.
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

/// The symbol of the melee row for a weapon quality (0 normal, 1 magic, 2 mithril,
/// 3 adamantium).
pub(crate) fn melee_icon(quality: u8) -> char {
    match quality {
        1 => stat::MELEE_MAGIC,
        2 => stat::MELEE_MITHRIL,
        3 => stat::MELEE_ADAMANTIUM,
        _ => stat::MELEE,
    }
}

/// The symbol of the ranged row for a unit's abilities.
pub(crate) fn ranged_icon(abilities: &[Ability]) -> char {
    let has = |a: Ability| abilities.contains(&a);
    if has(Ability::new(20 /* fire_breath */))
        || has(Ability::new(37 /* lightning_breath */))
        || has(Ability::new(64 /* stoning_gaze */))
        || has(Ability::new(15 /* death_gaze */))
        || has(Ability::new(46 /* doom_gaze */))
    {
        stat::BREATH
    } else if has(Ability::new(69 /* thrown */)) {
        stat::THROWN
    } else if has(Ability::new(57 /* rock_throwing */)) || has(Ability::new(59 /* sling */)) {
        stat::ROCK
    } else if has(Ability::new(3 /* bow */)) {
        stat::BOW
    } else if [
        Ability::new(22 /* fireball_attack */), // fireball attack
        Ability::new(36 /* lightning_bolt */),  // lightning bolt
        Ability::new(29 /* ice_bolt */),        // ice bolt
        Ability::new(58 /* shaman_bolt */),     // shaman bolt
        Ability::new(60 /* sorcery_bolt */),    // sorcery bolt
        Ability::new(14 /* death_bolt */),      // death bolt
        Ability::new(18 /* drow_bolt */),       // drow bolt
        Ability::new(63 /* sprite_bolt */),     // sprite bolt
        Ability::new(47 /* nature_bolt */),     // nature bolt
        Ability::new(30 /* illusion_attack */), // illusion attack
    ]
    .iter()
    .any(|&a| has(a))
    {
        stat::BOLT
    } else {
        stat::BOW
    }
}

/// The quiver line ("Arrows x8", "Spells x3") for a ranged unit that is not a spell caster.
pub(crate) fn quiver_name(texts: &Texts, abilities: &[Ability], ammo: i32) -> Option<String> {
    let has = |a: Ability| abilities.contains(&a);
    let caster = has(Ability::new(61 /* spellcaster */))
        || has(Ability::new(62 /* spellcaster_major */));
    let key = if has(Ability::new(57 /* rock_throwing */)) {
        "unit.quiver_rock"
    } else if has(Ability::new(3 /* bow */)) {
        "unit.quiver_arrow"
    } else if has(Ability::new(59 /* sling */)) {
        "unit.quiver_bullet"
    } else if !caster && ranged_icon(abilities) == stat::BOLT {
        "unit.quiver_spell"
    } else {
        return None;
    };
    Some(texts.get(key, &Args::new().count("n", ammo)))
}

const LISTED: &[Ability] = &[
    // Movement and special unit abilities (`USW_Abilities`).
    Ability::new(68 /* teleport */),
    Ability::new(25 /* forester */),
    Ability::new(45 /* mountaineer */),
    Ability::new(50 /* pathfinding */),
    Ability::new(34 /* large_shield */),
    Ability::new(70 /* wall_crusher */),
    Ability::new(27 /* healer */),
    Ability::new(12 /* create_outpost */),
    Ability::new(33 /* invisibility */),
    Ability::new(13 /* create_undead */),
    Ability::new(38 /* long_range */),
    Ability::new(108 /* quick_casting */),
    Ability::new(42 /* meld */),
    Ability::new(49 /* non_corporeal */),
    Ability::new(74 /* wind_walking */),
    Ability::new(55 /* regeneration */),
    Ability::new(54 /* purify */),
    Ability::new(48 /* negate_first_strike */),
    Ability::new(51 /* planar_travel */),
    Ability::new(71 /* water_walking */),
    // Summoning and spell casting.
    Ability::new(67 /* summon_demon */),
    Ability::new(61 /* spellcaster */),
    Ability::new(62 /* spellcaster_major */),
    // Immunities and bonuses (`USW_Attributes_1` and `_2`).
    Ability::new(39 /* lucky */),
    Ability::new(52 /* poison_immunity */),
    Ability::new(21 /* fire_immunity */),
    Ability::new(65 /* stoning_immunity */),
    Ability::new(72 /* weapon_immunity */),
    Ability::new(44 /* missile_immunity */),
    Ability::new(31 /* illusion_immunity */),
    Ability::new(10 /* cold_immunity */),
    Ability::new(40 /* magic_immunity */),
    Ability::new(16 /* death_immunity */),
    Ability::new(6 /* casts_healing */),
    Ability::new(5 /* casts_fireball */),
    Ability::new(4 /* casts_doom_bolt */),
    Ability::new(32 /* immolation */),
    Ability::new(8 /* cause_fear */),
    Ability::new(7 /* casts_web */),
    Ability::new(56 /* resist_all */),
    Ability::new(28 /* holy_bonus */),
    // Attack flags (`USW_ATK_Flags`) and the special ranged attacks (`USW_SR_Attacks`).
    Ability::new(1 /* armor_piercing */),
    Ability::new(53 /* poison_touch */),
    Ability::new(35 /* life_steal */),
    Ability::new(101 /* doom_damage */),
    Ability::new(100 /* destruction */),
    Ability::new(30 /* illusion_attack */),
    Ability::new(66 /* stoning_touch */),
    Ability::new(99 /* death_touch */),
    Ability::new(103 /* power_drain */),
    Ability::new(17 /* dispel_evil */),
    Ability::new(23 /* first_strike */),
    Ability::new(69 /* thrown */),
    Ability::new(20 /* fire_breath */),
    Ability::new(37 /* lightning_breath */),
    Ability::new(64 /* stoning_gaze */),
    Ability::new(15 /* death_gaze */),
    Ability::new(46 /* doom_gaze */),
    // Ours and Caster of Magic's.
    Ability::new(130 /* primal_force */),
    Ability::new(107 /* supernatural */),
    Ability::new(109 /* sharpshooting */),
];

/// The spells that animate over a cursed unit, the one that shows first when a unit has several
/// (`Battle_Unit_Curse_Effects`). The pictures are the art table's (`Role::Curse`).
const CURSE_ORDER: &[u16] = &[
    53,  /* vertigo */
    46,  /* confusion */
    67,  /* mind_storm */
    88,  /* shatter */
    162, /* weakness */
    5,   /* web */
];

/// The spell whose curse shows over a unit with these lasting spells in a battle. Black Sleep has
/// none, as in the original, which only greys the figure.
pub(crate) fn curse_spell(spells: &[SpellId]) -> Option<SpellId> {
    CURSE_ORDER
        .iter()
        .map(|&n| SpellId::new(n))
        .find(|s| spells.contains(s))
}

/// What the abilities list is built from.
pub(crate) struct SpecialsInput<'a> {
    pub abilities: &'a [Ability],
    /// The unit is held in stasis (a line of its own, not an ability).
    pub stasis_held: bool,
    pub ammo: i32,
    pub to_hit: i32,
    pub construction: bool,
    /// The scouting level: how far the unit sees, when that is more than one square.
    pub scouting: i32,
    /// The mana of a spell caster unit.
    pub mana: i32,
    pub undead: bool,
    /// How many land units a ship carries (0 for everything else).
    pub transport: i32,
    /// Display name of an ability.
    pub ability_name: &'a dyn Fn(Ability) -> String,
    /// The help topic of an ability (its `help`).
    pub ability_help: &'a dyn Fn(Ability) -> Option<u16>,
    pub texts: &'a Texts,
    /// The rules, for what a hero's abilities give per level (`abilities.ron`).
    pub rules: &'a f4x_def::rules::Rules,
    /// The unit's special level (poison strength, the penalty of its touches and gazes) and its
    /// ranged strength, which the abilities that have a number show.
    pub special_level: i32,
    pub ranged: i32,
    /// The abilities an item or a spell gave (their touches cost the target's save more).
    pub granted: &'a [Ability],
    /// The experience level of a hero (0-based): its abilities are listed, with their values.
    pub hero_level: Option<usize>,
    /// Lasting spells on the unit: spell, id, name, and whether the viewer may turn it off.
    pub enchantments: Vec<(f4x_def::rules::SpellId, String, bool, Option<u16>)>,
}

/// The unit's rank and experience ("Veteran (65 ep)") with the picture of its level; the sheet
/// draws it in the top right corner, not in the list.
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

/// A hero's abilities with their values for its level (`f4x_def::hero`); the doubled ability is
/// the number after the plain one's. Lucky, Charmed and Noble have no value.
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
        let id = Ability::new(hero::tiered_number(name) + u16::from(tier == Tier::Super));
        let shown = (input.ability_name)(id);
        // Logistics counts in half moves, which the name does not say.
        let n = match name {
            "logistics" => 0,
            _ => input.rules.hero_value(name, tier, level),
        };
        out.push(Special {
            name: if n > 0 {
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
        (abilities.lucky, 39),
        (abilities.charmed, 95),
        (abilities.noble, 96),
    ] {
        if on {
            let id = Ability::new(id);
            // A hero's Lucky has another picture than a unit's, which is the ability's in the table.
            let own = (id == Ability::new(39 /* lucky */)).then_some("hero_lucky");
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
    if let Some(name) = quiver_name(input.texts, input.abilities, input.ammo) {
        out.push(plain(name, Some("quiver")));
    }
    if input.to_hit != 0 {
        let (icon, key) = if input.to_hit > 0 {
            ("to_hit_plus", "unit.to_hit_plus")
        } else {
            ("to_hit_minus", "unit.to_hit_minus")
        };
        let args = Args::new().count("n", input.to_hit);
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
    if has(Ability::new(43 /* merging */)) {
        out.push(Special {
            help: (input.ability_help)(Ability::new(43 /* merging */)),
            item: Some(ItemIcon::Power("merging")),
            ..plain((input.ability_name)(Ability::new(43 /* merging */)), None)
        });
    }
    // Some abilities show a number: poison strength, the strength of a thrown weapon or a
    // breath, and what a touch or a gaze takes off the target's save (Life Steal and Death
    // Touch since 1.50).
    let special = f4x_battle::special::SpecialAttacks::of_unit(
        input.abilities,
        input.granted,
        input.special_level,
    );
    let number = |id: Ability| -> Option<i32> {
        match id.num() {
            53 => Some(special.poison),
            69 | 20 | 37 => Some(input.ranged),
            35 | 64 | 15 | 46 => Some(-special.penalty),
            99 => Some(-(special.penalty + special.death_extra(&input.rules.battle))),
            66 => Some(-(special.penalty + special.stoning_extra(&input.rules.battle))),
            _ => None,
        }
        .filter(|&n| n != 0)
    };
    for &id in LISTED {
        if !has(id) {
            continue;
        }
        // A hero's Lucky is one of its hero abilities, listed with them.
        if id == Ability::new(39 /* lucky */) && input.hero_level.is_some() {
            continue;
        }
        // Pathfinding replaces the forester and mountaineer lines it contains.
        if has(Ability::new(50 /* pathfinding */))
            && (id == Ability::new(25 /* forester */)
                || id == Ability::new(45 /* mountaineer */))
        {
            continue;
        }
        let mut name = (input.ability_name)(id);
        if let Some(n) = number(id) {
            let args = Args::new().text("name", name).count("n", n);
            name = input.texts.get("unit.ability_value", &args);
        }
        if (id == Ability::new(61 /* spellcaster */)
            || id == Ability::new(62 /* spellcaster_major */))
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
    for (marker, key) in [
        (
            Ability::new(104 /* mutation_armor */),
            "unit.mutation_armor",
        ),
        (
            Ability::new(105 /* mutation_wings */),
            "unit.mutation_wings",
        ),
        (
            Ability::new(106 /* mutation_breath */),
            "unit.mutation_breath",
        ),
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

/// One icon of a row: where it goes (pixels from the row's start), and how it looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Cell {
    pub x: i32,
    pub y: i32,
    pub gold: bool,
    pub dark: bool,
}

/// The icons of a stat row (`UV_Draw_Stat_Icons`): icons ten pixels apart, a gap after every
/// fifth, at most two rows of `row_length`, the second row a little to the right and below.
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

/// The hearts of the hits row (`UV_Draw_Hits_Icons`): the last `damage` are darkened.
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

/// Where figure `index` of `count` stands on the sheet's diamond, from the figure's top left
/// (`Unit_Figure_Position`).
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

/// The movement symbol for a unit's movement type.
fn move_icon_of(movement: MovementType) -> char {
    match movement {
        MovementType::Walking => stat::WALK,
        MovementType::Flying => stat::FLY,
        MovementType::Swimming | MovementType::Sailing => stat::SWIM,
    }
}

impl App {
    /// The sheet of a unit on the map.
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
                matches!(def.kind, UnitKind::Normal | UnitKind::Hero)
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
        // The lasting spells the unit's items put on it come after its own (`USW_Item_UEs`); they
        // go with the item and cannot be turned off.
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
        let mana = if abilities.contains(&Ability::new(62 /* spellcaster_major */)) {
            40
        } else if abilities.contains(&Ability::new(61 /* spellcaster */)) {
            20
        } else {
            0
        };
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
            ranged: stat(Stat::Ranged),
            granted: &granted,
            hero_level: def.hero.is_some().then(|| units.unit_level(unit)),
        });
        // What temporary effects do to the unit, after its own abilities.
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
        let hero = self.hero_view(unit, &mut specials);
        let art = self.art.unit_row(&def.id);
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
            ranged: (ranged > 0)
                .then(|| Row::stat(ranged_icon(&abilities), ranged, base(Stat::Ranged))),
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

    /// A hero's portrait and name, with its three item slots put at the head of `specials` (the
    /// original lists the items first, then the abilities); `None` for any other unit.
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
        specials.splice(0..0, lines);
        Some(HeroView {
            portrait: self.art.hero_portrait(&def.id).unwrap_or(usize::MAX),
            name: units.hero_name(unit).unwrap_or_default(),
        })
    }

    /// The sheet of a unit that is only offered (a hero for hire, mercenaries): the unit type's
    /// own numbers, with what its level adds when it has one (`level` is 0-based).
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
            // Every level up to this one adds its bonuses.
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
        let mana = if abilities.contains(&Ability::new(62 /* spellcaster_major */)) {
            40
        } else if abilities.contains(&Ability::new(61 /* spellcaster */)) {
            20
        } else {
            0
        };
        let specials = specials(&SpecialsInput {
            abilities,
            stasis_held: false,
            ammo: stat(Stat::Ammo),
            to_hit: stat(Stat::ToHit),
            construction: stat(Stat::Construction) > 0,
            scouting: stats.get(&Stat::Sight).map_or(0, |v| v.floor().max(0)),
            mana,
            // No unit definition lists "undead" among its abilities: an offered unit is never undead.
            undead: false,
            transport: stat(Stat::Transport),
            ability_name: &ability_name,
            ability_help: &ability_help,
            texts: self.texts(),
            rules: &content.rules,
            enchantments: Vec::new(),
            special_level: stat(Stat::SpecialLevel),
            ranged: stat(Stat::Ranged),
            granted: &[],
            hero_level: None,
        });
        let ranged = stat(Stat::Ranged);
        Sheet {
            source: Source::Offer,
            name: self.names.unit(def.num).to_string(),
            term: self.names.unit_term(def.num),
            unit_type: self.art.unit_row(&def.id),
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
            ranged: (ranged > 0)
                .then(|| Row::stat(ranged_icon(abilities), ranged, base(Stat::Ranged))),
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

    /// The portrait of a hero type for a sheet that does not belong to an overland unit; `name`
    /// is the hero's own name when one is known, else empty. `None` for any other unit.
    pub(crate) fn hero_portrait_view(
        &self,
        def: &f4x_def::rules::UnitDef,
        name: &str,
    ) -> Option<HeroView> {
        def.hero.as_ref()?;
        Some(HeroView {
            portrait: self.art.hero_portrait(&def.id)?,
            name: name.to_string(),
        })
    }

    /// The sheet of a unit in the battle on screen.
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
            ranged: now.ranged(),
            granted: &u.granted,
            hero_level: def.hero.is_some().then(|| {
                self.game
                    .battle_unit_source(id)
                    .map_or(0, |e| self.game.units().unit_level(e))
            }),
        });
        // A hero's three item slots head the list, as on the overland sheet; the portrait and
        // the name come from the battle unit, which kept the name when the battle began.
        if let Some(unit) = self.game.battle_unit_source(id) {
            let _ = self.hero_view(unit, &mut specials);
        }
        let owner = battle.player_of(u.side).0;
        let art = self.art.unit_row(&def.id);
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
            ranged: (now.ranged() > 0)
                .then(|| Row::stat(ranged_icon(&u.abilities), now.ranged(), base(Stat::Ranged))),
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
        let both = [s(5) /* web */, s(53) /* vertigo */];
        assert_eq!(curse_spell(&both), Some(s(53)));
        assert_eq!(curse_spell(&[s(165) /* black_sleep */]), None);
        let second = [s(165) /* black_sleep */, s(162) /* weakness */];
        assert_eq!(curse_spell(&second), Some(s(162)));
        assert_eq!(curse_spell(&[s(70) /* haste */]), None);
    }

    /// The English messages of the shipped content.
    fn en() -> &'static Texts {
        crate::test_app::shipped::texts()
    }

    /// What the heroes' abilities give, from the shipped content.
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
        // The sixth icon follows the gap.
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
        // More than two rows are cut off.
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
        // bow, first strike, poison immunity
        let abilities = [
            Ability::new(3 /* bow */),
            Ability::new(23 /* first_strike */),
            Ability::new(52 /* poison_immunity */),
        ];
        let name = |id: Ability| format!("ability {}", id.num());
        let no_help = |_: Ability| None;
        let list = specials(&SpecialsInput {
            abilities: &abilities,
            ammo: 8,
            to_hit: 1,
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
            ranged: 0,
            granted: &[],
            hero_level: None,
        });
        assert_eq!(
            names(&list),
            ["Arrows x8", "+1 To Hit", "ability 52", "ability 23"]
        );
        // The rank is no line of the list: the sheet draws it in its top right corner.
        let rank = level_special(Some(("Veteran", 65, 2)), en()).expect("a level has a line");
        assert_eq!(rank.name, "Veteran (65 ep)");
        assert_eq!(rank.icon, Some("rank_2"));
        assert!(level_special(None, en()).is_none());
    }

    #[test]
    fn pathfinding_stands_in_for_forester_and_mountaineer() {
        // forester, mountaineer, pathfinding
        let abilities = [
            Ability::new(25 /* forester */),
            Ability::new(45 /* mountaineer */),
            Ability::new(50 /* pathfinding */),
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
            ranged: 0,
            granted: &[],
            hero_level: None,
        });
        assert_eq!(names(&list), ["ability 50"]);
    }

    #[test]
    fn spell_casters_show_their_mana_and_no_quiver() {
        // spellcaster, fireball attack
        let abilities = [
            Ability::new(61 /* spellcaster */),
            Ability::new(22 /* fireball_attack */),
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
            ranged: 0,
            granted: &[],
            hero_level: None,
        });
        // The caster's row is the message with the unit's mana, and the message carries the
        // language's abbreviation of mana, whatever the two are worded.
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
            35 => "Life Steal".to_string(),
            99 => "Death Touch".to_string(),
            n => format!("ability {n}"),
        };
        let no_help = |_: Ability| None;
        // Life steal, destruction, death touch, power drain and doom damage.
        let abilities = [
            Ability::new(103 /* power_drain */),
            Ability::new(99 /* death_touch */),
            Ability::new(100 /* destruction */),
            Ability::new(101 /* doom_damage */),
            Ability::new(35 /* life_steal */),
        ];
        // Special level 2; the unit's own life steal costs 2, a death touch an item gave 2 + 3.
        let granted = [Ability::new(99 /* death_touch */)];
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
            ranged: 0,
            granted: &granted,
            hero_level: None,
            enchantments: Vec::new(),
        });
        assert_eq!(
            names(&list),
            [
                "Life Steal -2",
                "ability 101",
                "ability 100",
                "Death Touch -5",
                "ability 103"
            ]
        );
    }

    fn listed(
        abilities: &[Ability],
        special_level: i32,
        ranged: i32,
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
            ranged,
            granted: &[],
            hero_level: hero,
            enchantments: Vec::new(),
        })
    }

    #[test]
    fn a_hero_lists_its_abilities_with_their_values_for_its_level() {
        // Super Might (86), Leadership (75), Armsmaster (81), Sage (89), Lucky (39), Charmed (95),
        // Noble (96), at level 2 (the third): x = 3.
        let abilities = [
            Ability::new(86 /* super_might */),
            Ability::new(75 /* leadership */),
            Ability::new(81 /* armsmaster */),
            Ability::new(89 /* sage */),
            Ability::new(39 /* lucky */),
            Ability::new(95 /* charmed */),
            Ability::new(96 /* noble */),
        ];
        let list = listed(&abilities, 0, 0, Some(2));
        assert_eq!(
            names(&list),
            [
                "ability 75 +1",
                "ability 81 +6",
                "ability 86 +4",
                "ability 89 +6",
                "ability 39",
                "ability 95",
                "ability 96"
            ]
        );
        assert_eq!(list[5].ability, Some(Ability::new(95 /* charmed */)));
        assert_eq!(list[6].ability, Some(Ability::new(96 /* noble */)));
        // A unit that is no hero lists none of them (they are not its abilities).
        assert_eq!(listed(&abilities, 0, 0, None).len(), 1, "only Lucky");
    }

    #[test]
    fn merging_is_listed_with_the_picture_of_its_item_power() {
        let list = listed(
            &[
                Ability::new(43 /* merging */),
                Ability::new(68 /* teleport */),
            ],
            0,
            0,
            None,
        );
        assert_eq!(names(&list), ["ability 43", "ability 68"]);
        assert_eq!(list[0].item, Some(ItemIcon::Power("merging")));
    }

    #[test]
    fn strengths_and_saves_follow_the_name_of_the_ability_that_has_one() {
        // Poison touch 4, thrown 3, fire breath 5, a stoning gaze -2 and a stoning touch -1.
        assert_eq!(
            names(&listed(&[Ability::new(53 /* poison_touch */)], 4, 0, None)),
            ["ability 53 4"]
        );
        assert_eq!(
            names(&listed(&[Ability::new(69 /* thrown */)], 0, 3, None)),
            ["ability 69 3"]
        );
        assert_eq!(
            names(&listed(&[Ability::new(20 /* fire_breath */)], 0, 5, None)),
            ["ability 20 5"]
        );
        assert_eq!(
            names(&listed(&[Ability::new(64 /* stoning_gaze */)], 2, 1, None)),
            ["ability 64 -2"]
        );
        assert_eq!(
            names(&listed(&[Ability::new(66 /* stoning_touch */)], 1, 0, None)),
            ["ability 66 -1"]
        );
        // Nothing to show: a touch with no penalty stays plain.
        assert_eq!(
            names(&listed(&[Ability::new(66 /* stoning_touch */)], 0, 0, None)),
            ["ability 66"]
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
            ranged: 0,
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
        assert_eq!(melee_icon(0), stat::MELEE);
        assert_eq!(melee_icon(2), stat::MELEE_MITHRIL);
        // bow, fire breath, rock throwing, ice bolt
        assert_eq!(ranged_icon(&[Ability::new(3 /* bow */)]), stat::BOW);
        assert_eq!(
            ranged_icon(&[Ability::new(20 /* fire_breath */)]),
            stat::BREATH
        );
        assert_eq!(
            ranged_icon(&[Ability::new(57 /* rock_throwing */)]),
            stat::ROCK
        );
        assert_eq!(ranged_icon(&[Ability::new(29 /* ice_bolt */)]), stat::BOLT);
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
        // Hero type 0 (Brax) has Constitution as a fixed ability; at level 0 it is worth +1.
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
        let rules = app.game.content().rules.clone();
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
        // Renaming afterwards changes nothing in the battle: the name was stored at the start.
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
