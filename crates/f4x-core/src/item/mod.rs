//! Magic items: what an item is, where it fits and what it does for the hero that
//! carries it.
//!
//! An [`Item`] is an instance, not an id of the content: a crafted item is not in any
//! file. Each one is an entity (`entity.rs`: the `Item` component and `HeldBy`). A prefab item is a copy
//! of its [`ItemDef`] ([`Item::from_def`]). Its effects reach the rules through the stat engine
//! ([`modifiers`]) and the unit's abilities and lasting spells ([`Item::granted_spells`],
//! [`Item::granted_abilities`]), so no rule needs a special case for items.
//!
//! The module has three parts, as units have: this file (the item, the hero's slots, the stat
//! rules and the [`ItemView`] view the other rules ask), [`armory`] (where a wizard's items are and the
//! item screen's rules) and [`crafting`] (Enchant Item and Create Artifact).
//!
//! The rules are those of the original (`COMBINIT.c:Battle_Unit_Item_Stats`, `ItemScrn.c`):
//! design in `docs/heroes-items-design.md` sections 2.1, 3.1 and 3.4.
//!
//! Tests: `tests/it/c9_item.rs`, `tests/it/c9_hero.rs`; what items add in battle in `f4x-battle`.

pub mod armory;
pub mod crafting;
pub mod entity;
pub mod make;

use crate::rules::Ability;
use crate::rules::ItemId;
use crate::rules::ItemPowerId;
use f4x_def::half_int::HalfInt;
use serde::{Deserialize, Serialize};

use crate::battle::world::ranged_kind_of;
use crate::battle::RangedKind;
use f4x_def::content::Content;

use crate::rules::damage_type::{DamageType, DamageTypes};
use crate::rules::effects::Effect;
use crate::rules::stats::{Modifier, Source};
use crate::rules::{ItemDef, ItemKind, ItemPowerDef, ModOp, Rules, SpellId, Stat};
use crate::unit::UnitView;
use crate::world::World;

/// The plain bonuses of an item.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemBonus {
    pub attack: i32,
    pub to_hit: i32,
    pub defense: i32,
    /// Squares.
    #[serde(with = "f4x_def::half_int::saved_moves")]
    pub moves: HalfInt,
    pub resistance: i32,
    pub spell_skill: i32,
    /// The size of the resistance penalty put on what the hero's spells hit.
    pub spell_save: i32,
    /// Hit points added to the hero.
    #[serde(default)]
    pub health: i32,
}

/// A magic item. A copy of a prefab item is saved as a reference to it (its number and the
/// charges left) and filled in from the content when the save is loaded ([`Item::refresh`]).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Item {
    #[serde(default)]
    pub name: String,
    /// Absent from a reference.
    #[serde(default = "unread_kind")]
    pub kind: ItemKind,
    /// The item's value in gold: what the anvil and the merchants go by.
    #[serde(default)]
    pub cost: u32,
    /// The picture, an entry of the original's `ITEMS.LBX`, of an item a wizard made or one found
    /// at random. A copy of a prefab item has none (0): the client's table `item_art.ron` says
    /// which picture the prefab has.
    #[serde(default)]
    pub icon: u16,
    #[serde(default)]
    pub bonus: ItemBonus,
    /// The special powers (numbers in `item_powers.ron`).
    #[serde(default)]
    pub powers: Vec<ItemPowerId>,
    /// The spell the hero can cast from the item, and how many times.
    #[serde(default)]
    pub charges: Option<(SpellId, u32)>,
    /// The prefab item this is a copy of; `None` for one made by a wizard or at random.
    #[serde(default)]
    pub prefab: Option<ItemId>,
    /// The parts of the default name of an item made without one: a language puts
    /// them in its own order. `name` is empty then.
    #[serde(default)]
    pub made: Option<crafting::MadeName>,
}

/// The kind of a reference until it is filled in.
fn unread_kind() -> ItemKind {
    ItemKind::Misc
}

impl Serialize for Item {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        if self.prefab.is_some() {
            let mut out = s.serialize_struct("Item", 2)?;
            out.serialize_field("charges", &self.charges)?;
            out.serialize_field("prefab", &self.prefab)?;
            return out.end();
        }
        let mut out = s.serialize_struct("Item", 9)?;
        out.serialize_field("name", &self.name)?;
        out.serialize_field("kind", &self.kind)?;
        out.serialize_field("cost", &self.cost)?;
        out.serialize_field("icon", &self.icon)?;
        out.serialize_field("bonus", &self.bonus)?;
        out.serialize_field("powers", &self.powers)?;
        out.serialize_field("charges", &self.charges)?;
        out.serialize_field("prefab", &self.prefab)?;
        out.serialize_field("made", &self.made)?;
        out.end()
    }
}

impl Item {
    /// Fill a copy of a prefab item in from the content; its charges are its own. Nothing for an
    /// item of its own. `false` if the content has no such prefab.
    #[must_use]
    pub fn refresh(&mut self, rules: &Rules) -> bool {
        let Some(id) = self.prefab else {
            return true;
        };
        let Some(def) = rules.items.id_numbered(id.num()) else {
            return false;
        };
        let def = rules.items.get(def);
        *self = Item {
            charges: self.charges,
            ..Item::from_def(def)
        };
        true
    }

    /// A copy of a prefab item of the content.
    pub fn from_def(def: &ItemDef) -> Item {
        let mut bonus = ItemBonus {
            spell_skill: def.spell_skill,
            spell_save: def.spell_save,
            ..ItemBonus::default()
        };
        for rule in &def.effects {
            if let Effect::Modify {
                stat,
                op: ModOp::Add,
                value,
                ..
            } = rule.effect
            {
                match stat {
                    Stat::Melee => bonus.attack += value.floor(),
                    Stat::ToHit => bonus.to_hit += value.floor(),
                    Stat::Defense => bonus.defense += value.floor(),
                    Stat::Moves => bonus.moves += value,
                    Stat::Resistance => bonus.resistance += value.floor(),
                    Stat::MaxHp => bonus.health += value.floor(),
                    _ => {}
                }
            }
        }
        Item {
            name: String::new(),
            kind: def.kind,
            cost: def.cost,
            icon: 0,
            bonus,
            powers: def.powers.clone(),
            charges: def.charges.as_ref().map(|&(spell, n)| (spell, n)),
            prefab: Some(ItemId::new(def.num)),
            made: None,
        }
    }

    pub fn has_power(&self, power: ItemPowerId) -> bool {
        self.powers.contains(&power)
    }

    /// What the anvil gives for it: `anvil_percent` of its value in mana (half; help 246).
    pub fn anvil_mana(&self, rules: &f4x_def::rules::ItemRules) -> i32 {
        (self.cost * rules.anvil_percent / 100) as i32
    }

    /// The lasting spells its powers put on the hero that carries it (the original turns them
    /// into unit enchantments, `Item_Powers_To_Unit_Enchantments`; they are not the wizard's, so
    /// dispelling does not touch them).
    pub fn granted_spells(&self, rules: &Rules) -> Vec<SpellId> {
        self.powers
            .iter()
            .filter_map(|&p| rules.item_powers.get(p).spell)
            .collect()
    }

    /// The abilities the item gives its carrier: a shield gives the large shield, and the attack
    /// powers give the matching special attack (`Item_Powers_To_Attack_Attributes`). A weapon's
    /// counts only for the attacks the weapon makes ([`Self::weapon_attacks`]).
    pub fn granted_abilities(&self, rules: &Rules) -> Vec<Ability> {
        let mut out: Vec<Ability> = Vec::new();
        if self.kind == ItemKind::Shield {
            out.push(Ability::new(33 /* large_shield */) /* large_shield */);
        }
        for &p in &self.powers {
            let power = rules.item_powers.get(p);
            for &ability in power.attack.iter().chain(&power.abilities) {
                if !out.contains(&ability) {
                    out.push(ability);
                }
            }
        }
        out
    }

    /// Of those, the ones that count whatever the carrier attacks with (`abilities` of a power).
    pub fn carried_abilities(&self, rules: &Rules) -> Vec<Ability> {
        self.powers
            .iter()
            .flat_map(|&p| rules.item_powers.get(p).abilities.iter().copied())
            .collect()
    }

    /// The attacks a weapon makes, as (melee, thrown, ranged); `None` for what is no weapon.
    pub fn weapon_attacks(&self) -> Option<(bool, bool, bool)> {
        match self.kind {
            ItemKind::Sword | ItemKind::Mace => Some((true, false, false)),
            ItemKind::Axe => Some((true, true, false)),
            ItemKind::Bow | ItemKind::Staff | ItemKind::Wand => Some((false, false, true)),
            ItemKind::Misc | ItemKind::Shield | ItemKind::Chainmail | ItemKind::Platemail => None,
        }
    }

    /// Does the item's attack bonus count for the hero's melee attack?
    fn adds_to_melee(&self) -> bool {
        matches!(
            self.kind,
            ItemKind::Sword | ItemKind::Mace | ItemKind::Axe | ItemKind::Misc
        )
    }

    /// Does the item's attack bonus count for a hero with this ranged attack? A bow adds to
    /// arrows, a staff or wand to magic, an axe to a thrown attack and a miscellaneous item to
    /// any.
    fn adds_to_ranged(&self, kind: RangedKind, thrown: bool) -> bool {
        match self.kind {
            ItemKind::Bow => kind == RangedKind::Missile,
            ItemKind::Staff | ItemKind::Wand => kind == RangedKind::Magic,
            ItemKind::Axe => thrown,
            ItemKind::Misc => true,
            _ => false,
        }
    }
}

/// The items a hero carries, one per slot (the slot kinds are the hero's `HeroKind::slots`), as
/// one value: `ItemView::hero_items` reads it, the save writes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeroItems(pub [Option<Item>; 3]);

impl HeroItems {
    pub fn iter(&self) -> impl Iterator<Item = &Item> {
        self.0.iter().flatten()
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    /// Whether any item has the power.
    pub fn has_power(&self, power: ItemPowerId) -> bool {
        self.iter().any(|i| i.has_power(power))
    }
}

/// The stat modifiers of the item in slot `slot` of a hero whose abilities are `abilities` and
/// who has a ranged attack if `has_ranged`. Defence, resistance and movement count for all
/// items; attack and to hit go to the melee attack or the ranged one by the kind of the item
/// (`Battle_Unit_Item_Stats`). A power adds its `melee_bonus` and `ranged_bonus` (`item_powers.ron`:
/// Flaming to both attacks, Giant Strength to the melee attack and a thrown axe's). The item's to hit is kept apart from the unit's
/// ([`Stat::MeleeToHit`] and [`Stat::RangedToHit`]) because it counts for one attack only.
pub fn modifiers(
    rules: &Rules,
    item: &Item,
    slot: u8,
    abilities: &[Ability],
    has_ranged: bool,
) -> Vec<Modifier> {
    let source = Source::Item(slot);
    let mut mods = Vec::new();
    let mut add = |stat: Stat, value: i32| {
        if value != 0 {
            mods.push(Modifier::new(stat, ModOp::Add, value, source));
        }
    };
    let b = &item.bonus;
    add(Stat::Defense, b.defense);
    add(Stat::Resistance, b.resistance);
    add(Stat::MaxHp, b.health);
    if b.moves != HalfInt::ZERO {
        mods.push(Modifier::amount(Stat::Moves, ModOp::Add, b.moves, source));
    }
    let powers: Vec<&ItemPowerDef> = item
        .powers
        .iter()
        .filter_map(|&p| rules.item_powers.try_get(p))
        .collect();
    // The bonus dice of a power with `bonus_types` are of those types (Flaming: fire); the rest
    // of the blow is the item's own.
    let mut add_typed = |stat: Stat, value: i32, types: &[DamageType]| {
        if value == 0 {
            return;
        }
        let m = Modifier::new(stat, ModOp::Add, value, source);
        mods.push(m.of_types(DamageTypes::of(types)));
    };
    let plain = |p: &&&ItemPowerDef| p.bonus_types.is_empty();
    if item.adds_to_melee() {
        let melee: i32 = powers.iter().filter(plain).map(|p| p.melee_bonus).sum();
        add_typed(Stat::Melee, b.attack + melee, &[]);
        for p in powers.iter().filter(|p| !p.bonus_types.is_empty()) {
            add_typed(Stat::Melee, p.melee_bonus, &p.bonus_types);
        }
        add_typed(Stat::MeleeToHit, b.to_hit, &[]);
    }
    let kind = ranged_kind_of(abilities, rules);
    let thrown = crate::battle::world::weapon_shot_of(abilities, rules)
        == Some(crate::battle::RangedKind::Short);
    if has_ranged && item.adds_to_ranged(kind, thrown) {
        let counts =
            |p: &&&ItemPowerDef| p.ranged_kinds.is_empty() || p.ranged_kinds.contains(&item.kind);
        let ranged: i32 = powers
            .iter()
            .filter(plain)
            .filter(counts)
            .map(|p| p.ranged_bonus)
            .sum();
        add_typed(Stat::Ranged, b.attack + ranged, &[]);
        for p in powers
            .iter()
            .filter(|p| !p.bonus_types.is_empty())
            .filter(counts)
        {
            add_typed(Stat::Ranged, p.ranged_bonus, &p.bonus_types);
        }
        add_typed(Stat::RangedToHit, b.to_hit, &[]);
    }
    mods
}

/// The item rules' view of the game, as [`UnitView`] is the unit rules': the world, the content and
/// the players, read-only. Get one with `World::items()`; the unit rules build one from their own
/// view to ask what a unit carries.
#[derive(Clone, Copy)]
pub struct ItemView<'a> {
    ecs: &'a hecs::World,
    content: &'a Content,
}

impl<'a> ItemView<'a> {
    pub fn new(ecs: &'a hecs::World, content: &'a Content) -> Self {
        ItemView { ecs, content }
    }

    fn units(&self) -> UnitView<'a> {
        UnitView::new(self.ecs, self.content)
    }

    /// The items a unit carries with the slot each is in (only heroes carry any).
    pub fn carried(&self, unit: hecs::Entity) -> Vec<(u8, Item)> {
        self.slots(unit)
            .items()
            .filter_map(|(slot, e)| Some((slot, self.item(e)?)))
            .collect()
    }

    /// The items a unit carries as entities, in slot order (only heroes carry any).
    pub fn carried_entities(&self, unit: hecs::Entity) -> Vec<(hecs::Entity, Item)> {
        self.slots(unit)
            .items()
            .filter_map(|(_, e)| Some((e, self.item(e)?)))
            .collect()
    }

    /// The lasting spells the unit's items put on it (see [`Item::granted_spells`]).
    pub fn spells(&self, unit: hecs::Entity) -> Vec<SpellId> {
        let mut out = Vec::new();
        for (_, item) in self.carried(unit) {
            for id in item.granted_spells(&self.content.rules) {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
        for (_, grant) in self.hero_grants(unit) {
            if let (Some(id), true) = (grant.spell, true) {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
        out
    }

    /// What the hero's own abilities grant it at its level (the Wards, Chaos Boon, Death
    /// Ascension): the abilities of the unit's hero that have `grants_by_level`, with the grants
    /// its level has reached.
    fn hero_grants(&self, unit: hecs::Entity) -> Vec<(Ability, f4x_def::rules::LevelGrant)> {
        let units = self.units();
        let level = units.unit_level(unit);
        let rules = &self.content.rules;
        let mut out = Vec::new();
        // Not through `unit_abilities`, which asks the items, which ask this.
        let Ok(hero) = self.ecs.get::<&crate::hero::Hero>(unit) else {
            return Vec::new();
        };
        for a in hero.abilities.ids() {
            let Some(def) = rules.abilities.try_get(a) else {
                continue;
            };
            if def.grants_by_level.is_empty() {
                continue;
            }
            let value = def.per_level.map_or(0, |f| f.at(level));
            out.extend(
                def.grants_by_level
                    .iter()
                    .filter(|g| g.at <= value)
                    .map(|&g| (a, g)),
            );
        }
        out
    }

    /// The special attack and shield abilities the unit's items give (see
    /// [`Item::granted_abilities`]), each once.
    pub fn abilities(&self, unit: hecs::Entity) -> Vec<Ability> {
        let mut out: Vec<Ability> = Vec::new();
        for (_, item) in self.carried(unit) {
            for a in item.granted_abilities(&self.content.rules) {
                if !out.contains(&a) {
                    out.push(a);
                }
            }
        }
        for (_, grant) in self.hero_grants(unit) {
            if let Some(a) = grant.ability {
                if !out.contains(&a) {
                    out.push(a);
                }
            }
        }
        out
    }

    /// The stat modifiers of the unit's items (see [`modifiers`]).
    pub(crate) fn modifiers(&self, unit: hecs::Entity) -> Vec<Modifier> {
        let items = self.carried(unit);
        if items.is_empty() {
            return Vec::new();
        }
        let units = self.units();
        let abilities = units.unit_abilities(unit);
        let has_ranged = units
            .unit_def(unit)
            .is_some_and(|d| d.stats.get(&Stat::Ranged).map_or(0, |v| v.floor()) > 0);
        items
            .iter()
            .flat_map(|(slot, item)| {
                modifiers(&self.content.rules, item, *slot, &abilities, has_ranged)
            })
            .collect()
    }
}

impl World {
    /// The item rules' view of the game.
    pub fn items(&self) -> ItemView<'_> {
        ItemView::new(&self.ecs, &self.content)
    }
}

impl UnitView<'_> {
    /// The item rules' view, built from this one.
    pub(crate) fn items(&self) -> ItemView<'_> {
        ItemView::new(self.ecs, self.content)
    }
}
