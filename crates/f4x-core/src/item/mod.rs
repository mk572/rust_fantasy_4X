//! Magic items.

pub mod armory;
pub mod crafting;
pub mod entity;
pub mod make;
pub mod vial;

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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemBonus {
    pub attack: i32,
    pub to_hit: i32,
    pub defense: i32,
    pub moves: HalfInt,
    pub resistance: i32,
    pub spell_skill: i32,
    pub spell_save: i32,
    #[serde(default)]
    pub health: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Item {
    #[serde(default)]
    pub name: String,
    #[serde(default = "unread_kind")]
    pub kind: ItemKind,
    #[serde(default)]
    pub cost: u32,
    #[serde(default)]
    pub icon: u16,
    #[serde(default)]
    pub bonus: ItemBonus,
    #[serde(default)]
    pub powers: Vec<ItemPowerId>,
    #[serde(default)]
    pub charges: Option<(SpellId, u32)>,
    #[serde(default)]
    pub prefab: Option<ItemId>,
    #[serde(default)]
    pub made: Option<crafting::MadeName>,
    /// The hero ability a vial teaches.
    #[serde(default)]
    pub teaches: Option<Ability>,
}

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
        let mut out = s.serialize_struct("Item", 10)?;
        out.serialize_field("name", &self.name)?;
        out.serialize_field("kind", &self.kind)?;
        out.serialize_field("cost", &self.cost)?;
        out.serialize_field("icon", &self.icon)?;
        out.serialize_field("bonus", &self.bonus)?;
        out.serialize_field("powers", &self.powers)?;
        out.serialize_field("charges", &self.charges)?;
        out.serialize_field("prefab", &self.prefab)?;
        out.serialize_field("made", &self.made)?;
        out.serialize_field("teaches", &self.teaches)?;
        out.end()
    }
}

impl Item {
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
            teaches: None,
        }
    }

    pub fn has_power(&self, power: ItemPowerId) -> bool {
        self.powers.contains(&power)
    }

    /// What it costs to make the item: its value, or the curve of the rules over it.
    pub fn worth(&self, rules: &Rules) -> u32 {
        let item_rules = &rules.config.item;
        let Some(curve) = item_rules.worth_curve.filter(|_| self.teaches.is_none()) else {
            return self.cost;
        };
        let charge = self
            .charges
            .and_then(|(spell, count)| Some((rules.spells.try_get(spell)?.cost, count)));
        let further = charge.map_or(0, |(cost, count)| {
            cost * item_rules.charge_cost_factor * count.saturating_sub(1)
        });
        let plain = further + item_rules.base_cost(self.kind);
        curve.of(self.cost.saturating_sub(plain)) + plain.min(self.cost)
    }

    pub fn anvil_mana(&self, rules: &Rules) -> i32 {
        (self.worth(rules) * rules.config.item.anvil_percent / 100) as i32
    }

    pub fn granted_spells(&self, rules: &Rules) -> Vec<SpellId> {
        self.powers
            .iter()
            .filter_map(|&p| rules.item_powers.get(p).spell)
            .collect()
    }

    pub fn granted_abilities(&self, rules: &Rules) -> Vec<Ability> {
        let mut out: Vec<Ability> = Vec::new();
        if self.kind == ItemKind::Shield {
            out.push(Ability::new(33 /* large_shield */));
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

    pub fn carried_abilities(&self, rules: &Rules) -> Vec<Ability> {
        self.powers
            .iter()
            .flat_map(|&p| rules.item_powers.get(p).abilities.iter().copied())
            .collect()
    }

    pub fn weapon_attacks(&self) -> Option<(bool, bool, bool)> {
        match self.kind {
            ItemKind::Sword | ItemKind::Mace => Some((true, false, false)),
            ItemKind::Axe => Some((true, true, false)),
            ItemKind::Bow | ItemKind::Staff | ItemKind::Wand => Some((false, false, true)),
            ItemKind::Misc
            | ItemKind::Shield
            | ItemKind::Chainmail
            | ItemKind::Platemail
            | ItemKind::Vial => None,
        }
    }

    fn adds_to_melee(&self) -> bool {
        matches!(
            self.kind,
            ItemKind::Sword | ItemKind::Mace | ItemKind::Axe | ItemKind::Misc
        )
    }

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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeroItems(pub [Option<Item>; 3]);

impl HeroItems {
    pub fn iter(&self) -> impl Iterator<Item = &Item> {
        self.0.iter().flatten()
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    pub fn has_power(&self, power: ItemPowerId) -> bool {
        self.iter().any(|i| i.has_power(power))
    }
}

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
    let thrown = f4x_def::rules::weapon::thrown_is_weapon(abilities, rules);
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

    pub fn carried(&self, unit: hecs::Entity) -> Vec<(u8, Item)> {
        self.slots(unit)
            .items()
            .filter_map(|(slot, e)| Some((slot, self.item(e)?)))
            .collect()
    }

    pub fn carried_entities(&self, unit: hecs::Entity) -> Vec<(hecs::Entity, Item)> {
        self.slots(unit)
            .items()
            .filter_map(|(_, e)| Some((e, self.item(e)?)))
            .collect()
    }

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
            if let Some(id) = grant.spell {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
        out
    }

    pub(crate) fn hero_grants(
        &self,
        unit: hecs::Entity,
    ) -> Vec<(Ability, f4x_def::rules::LevelGrant)> {
        let rules = &self.content.rules;
        let mut out = Vec::new();
        // Asked for every unit, and few are heroes: the level is worked out only for those.
        let Ok(hero) = self.ecs.get::<&crate::hero::Hero>(unit) else {
            return Vec::new();
        };
        let level = self.units().unit_level(unit);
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

    /// The realm a hero has grown into.
    pub(crate) fn hero_realm(&self, unit: hecs::Entity) -> Option<f4x_def::rules::Realm> {
        self.hero_grants(unit)
            .into_iter()
            .find_map(|(_, g)| g.realm)
    }

    pub(crate) fn modifiers(&self, unit: hecs::Entity) -> Vec<Modifier> {
        let items = self.carried(unit);
        if items.is_empty() {
            return Vec::new();
        }
        let units = self.units();
        let abilities = units.unit_abilities(unit);
        let has_ranged = units
            .unit_def(unit)
            .is_some_and(|d| d.has_attack(Stat::Ranged));
        items
            .iter()
            .flat_map(|(slot, item)| {
                modifiers(&self.content.rules, item, *slot, &abilities, has_ranged)
            })
            .collect()
    }
}

impl World {
    pub fn items(&self) -> ItemView<'_> {
        ItemView::new(&self.ecs, &self.content)
    }
}

impl UnitView<'_> {
    pub(crate) fn items(&self) -> ItemView<'_> {
        ItemView::new(self.ecs, self.content)
    }
}
