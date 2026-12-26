//! Enchant Item and Create Artifact.

use crate::rules::ItemPowerId;
use crate::rules::SpellId;
use crate::world::rng::GameRng;
use f4x_def::half_int::HalfInt;
use serde::{Deserialize, Serialize};

use crate::item::{Item, ItemBonus};
use crate::rules::{ItemKind, ItemPowerDef, PowerBonus, Rules, SpellDef};

pub fn spell_charges(rules: &Rules) -> Option<ItemPowerId> {
    rules
        .item_powers
        .defs()
        .iter()
        .find(|p| p.holds_spell)
        .map(|p| ItemPowerId::new(p.num))
}
pub const CRAFT_ITEM: &str = "craft_item";

f4x_def::effect_enum! {
    /// What a craft spell makes; the spell names it as the argument of its hook.
    #[derive(Serialize, Deserialize)]
    pub enum Craft in CRAFT_ITEM;
    EnchantItem = "enchant_item",
    CreateArtifact = "create_artifact",
}

impl Craft {
    pub fn from_spell(spell: &SpellDef) -> Option<Craft> {
        [Craft::EnchantItem, Craft::CreateArtifact]
            .into_iter()
            .find(|c| c.is_in(spell))
    }

    pub fn max_power_cost(self, rules: &Rules) -> u32 {
        match self {
            Craft::EnchantItem => rules.config.item.enchant_max_power_cost,
            Craft::CreateArtifact => u32::MAX,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemDesign {
    pub name: String,
    pub kind: ItemKind,
    #[serde(default)]
    pub icon: u16,
    pub powers: Vec<ItemPowerId>,
    pub charges: Option<(SpellId, u32)>,
}

impl ItemDesign {
    pub fn picture(&self) -> u16 {
        let (first, last) = self.kind.icon_range();
        if (first..=last).contains(&self.icon) {
            self.icon
        } else {
            first
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CraftError {
    NoPowers,
    TooManyPowers,
    UnknownPower,
    Repeated,
    WrongKind,
    SameGroup,
    TooCostly,
    NeedsArtifact,
    NeedsBooks,
    BadSpell,
    BadCharges,
}

impl CraftError {
    pub fn key(self) -> &'static str {
        match self {
            Self::NoPowers => "refuse_wizard.craft_error_no_powers",
            Self::TooManyPowers => "refuse_wizard.craft_error_too_many_powers",
            Self::UnknownPower => "refuse_wizard.craft_error_unknown_power",
            Self::Repeated => "refuse_wizard.craft_error_repeated",
            Self::WrongKind => "refuse_wizard.craft_error_wrong_kind",
            Self::SameGroup => "refuse_wizard.craft_error_same_group",
            Self::TooCostly => "refuse_wizard.craft_error_too_costly",
            Self::NeedsArtifact => "refuse_wizard.craft_error_needs_artifact",
            Self::NeedsBooks => "refuse_wizard.craft_error_needs_books",
            Self::BadSpell => "refuse_wizard.craft_error_bad_spell",
            Self::BadCharges => "refuse_wizard.craft_error_bad_charges",
        }
    }
}

fn is_plain(power: &ItemPowerDef) -> bool {
    power.bonus.is_some()
}

pub fn cost(design: &ItemDesign, rules: &Rules) -> u32 {
    let mut total = rules.config.item.base_cost(design.kind);
    for &id in &design.powers {
        let Some(power) = rules.item_powers.try_get(id) else {
            continue;
        };
        total += if design.kind == ItemKind::Misc && is_plain(power) {
            power.cost * rules.config.item.misc_plain_factor
        } else {
            power.cost
        };
    }
    if let Some((spell, count)) = &design.charges {
        if let Some(spell) = rules.spells.try_get(*spell) {
            total += spell.cost * count * rules.config.item.charge_cost_factor;
        }
    }
    total
}

pub fn check(
    design: &ItemDesign,
    craft: Craft,
    magic: &crate::wizard::entity::Wizard<'_>,
    rules: &Rules,
) -> Result<(), CraftError> {
    let count = design.powers.len() + usize::from(design.charges.is_some());
    if count == 0 {
        return Err(CraftError::NoPowers);
    }
    if count > rules.config.item.max_powers {
        return Err(CraftError::TooManyPowers);
    }
    let mut groups = Vec::new();
    for (i, &id) in design.powers.iter().enumerate() {
        let power = rules
            .item_powers
            .try_get(id)
            .filter(|p| !p.holds_spell)
            .ok_or(CraftError::UnknownPower)?;
        if design.powers[..i].contains(&id) {
            return Err(CraftError::Repeated);
        }
        check_power(power, design.kind, craft, magic, rules)?;
        let clash = |other: &ItemPowerId| {
            let other_def = rules.item_powers.try_get(*other);
            power.clashes.contains(other) || other_def.is_some_and(|o| o.clashes.contains(&id))
        };
        if design.powers[..i].iter().any(clash) {
            return Err(CraftError::SameGroup);
        }
        if power.group != rules.config.item.free_group {
            if groups.contains(&power.group) {
                return Err(CraftError::SameGroup);
            }
            groups.push(power.group);
        }
    }
    if let Some((spell, charges)) = &design.charges {
        let power = rules
            .item_powers
            .defs()
            .iter()
            .find(|p| p.holds_spell)
            .ok_or(CraftError::UnknownPower)?;
        check_power(power, design.kind, craft, magic, rules)?;
        if !(1..=rules.config.item.max_charges).contains(charges) {
            return Err(CraftError::BadCharges);
        }
        let id = *spell;
        let def = rules.spells.try_get(id).ok_or(CraftError::BadSpell)?;
        if !magic.knows(id) || !def.contexts.contains(&crate::rules::CastContext::Battle) {
            return Err(CraftError::BadSpell);
        }
    }
    Ok(())
}

/// Whether a power may stand beside those a design has: none of its group and none it clashes with.
pub fn fits(design: &ItemDesign, power: &ItemPowerDef, rules: &Rules) -> bool {
    let id = ItemPowerId::new(power.num);
    let free = rules.config.item.free_group;
    design.powers.iter().all(|&other| {
        other != id
            && rules.item_powers.try_get(other).is_none_or(|o| {
                (o.group == free || o.group != power.group)
                    && !o.clashes.contains(&id)
                    && !power.clashes.contains(&other)
            })
    })
}

fn check_power(
    power: &ItemPowerDef,
    kind: ItemKind,
    craft: Craft,
    magic: &crate::wizard::entity::Wizard<'_>,
    rules: &Rules,
) -> Result<(), CraftError> {
    if !power.kinds.contains(&kind) {
        return Err(CraftError::WrongKind);
    }
    if power.found_only {
        return Err(CraftError::UnknownPower);
    }
    if power.artifact_only && craft == Craft::EnchantItem {
        return Err(CraftError::NeedsArtifact);
    }
    if power.cost > craft.max_power_cost(rules) {
        return Err(CraftError::TooCostly);
    }
    if let Some(realm) = power.realm {
        if magic.books_in(realm) < power.books as i32 {
            return Err(CraftError::NeedsBooks);
        }
    }
    Ok(())
}

pub fn available_powers<'a>(
    kind: ItemKind,
    craft: Craft,
    magic: &crate::wizard::entity::Wizard<'_>,
    rules: &'a Rules,
) -> Vec<&'a ItemPowerDef> {
    rules
        .item_powers
        .defs()
        .iter()
        .filter(|p| check_power(p, kind, craft, magic, rules).is_ok())
        .collect()
}

pub fn build(design: &ItemDesign, rules: &Rules) -> Item {
    let mut bonus = ItemBonus::default();
    let mut powers = Vec::new();
    for &id in &design.powers {
        let Some(power) = rules.item_powers.try_get(id) else {
            continue;
        };
        match power.bonus {
            Some((PowerBonus::Attack, v)) => bonus.attack = v,
            Some((PowerBonus::ToHit, v)) => bonus.to_hit = v,
            Some((PowerBonus::Defense, v)) => bonus.defense = v,
            Some((PowerBonus::Moves, v)) => bonus.moves = HalfInt::from_int(v),
            Some((PowerBonus::Resistance, v)) => bonus.resistance = v,
            Some((PowerBonus::SpellSkill, v)) => bonus.spell_skill = v,
            Some((PowerBonus::SpellSave, v)) => bonus.spell_save = v,
            Some((PowerBonus::Health, v)) => bonus.health = v,
            None => powers.push(id),
        }
    }
    bonus.defense += rules.config.item.kind_defense(design.kind);
    let (name, made) = if design.name.trim().is_empty() {
        (String::new(), Some(made_name(design, rules)))
    } else {
        (design.name.clone(), None)
    };
    Item {
        name,
        kind: design.kind,
        cost: cost(design, rules),
        icon: design.picture(),
        bonus,
        powers,
        charges: design.charges,
        prefab: None,
        made,
        teaches: None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypeName {
    Sword,
    Mace,
    Axe,
    Bow,
    Staff,
    Wand,
    Shield,
    ChainMail,
    PlateMail,
    Amulet,
    Ring,
    Cloak,
    Gauntlet,
    Helm,
    Orb,
}

impl TypeName {
    pub fn key(self) -> &'static str {
        match self {
            Self::Sword => "item.type_sword",
            Self::Mace => "item.type_mace",
            Self::Axe => "item.type_axe",
            Self::Bow => "item.type_bow",
            Self::Staff => "item.type_staff",
            Self::Wand => "item.type_wand",
            Self::Shield => "item.type_shield",
            Self::ChainMail => "item.type_chain_mail",
            Self::PlateMail => "item.type_plate_mail",
            Self::Amulet => "item.type_amulet",
            Self::Ring => "item.type_ring",
            Self::Cloak => "item.type_cloak",
            Self::Gauntlet => "item.type_gauntlet",
            Self::Helm => "item.type_helm",
            Self::Orb => "item.type_orb",
        }
    }

    pub fn of(kind: ItemKind, icon: u16) -> TypeName {
        match kind {
            ItemKind::Sword => Self::Sword,
            ItemKind::Mace => Self::Mace,
            ItemKind::Axe => Self::Axe,
            ItemKind::Bow => Self::Bow,
            ItemKind::Staff => Self::Staff,
            ItemKind::Wand => Self::Wand,
            ItemKind::Misc | ItemKind::Vial => match icon {
                ..=77 => Self::Amulet,
                78..=83 => Self::Ring,
                84..=89 => Self::Cloak,
                90..=93 => Self::Gauntlet,
                94..=100 => Self::Helm,
                _ => Self::Orb,
            },
            ItemKind::Shield => Self::Shield,
            ItemKind::Chainmail => Self::ChainMail,
            ItemKind::Platemail => Self::PlateMail,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Suffix {
    Strength,
    Accuracy,
    Defense,
    Wizardry,
    Power,
    Speed,
    Protection,
    Health,
    Special(ItemPowerId),
    Spell(SpellId, u32),
}

impl Suffix {
    pub fn key(&self) -> Option<&'static str> {
        Some(match self {
            Self::Strength => "item.suffix_strength",
            Self::Accuracy => "item.suffix_accuracy",
            Self::Defense => "item.suffix_defense",
            Self::Wizardry => "item.suffix_wizardry",
            Self::Power => "item.suffix_power",
            Self::Speed => "item.suffix_speed",
            Self::Protection => "item.suffix_protection",
            Self::Health => "item.suffix_health",
            Self::Special(_) | Self::Spell(..) => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MadeName {
    pub kind: TypeName,
    pub bonus: Option<i32>,
    pub suffix: Option<Suffix>,
}

pub fn made_name(design: &ItemDesign, rules: &Rules) -> MadeName {
    let kind = TypeName::of(design.kind, design.picture());
    let weapon = matches!(
        design.kind,
        ItemKind::Sword
            | ItemKind::Mace
            | ItemKind::Axe
            | ItemKind::Bow
            | ItemKind::Staff
            | ItemKind::Wand
    );
    let mut left: Vec<(usize, &ItemPowerDef)> = design
        .powers
        .iter()
        .filter_map(|&at| Some((at.num() as usize, rules.item_powers.try_get(at)?)))
        .collect();
    let mut bonus = None;
    if weapon {
        if let Some(i) = left
            .iter()
            .position(|(_, p)| matches!(p.bonus, Some((PowerBonus::Attack, _))))
        {
            if let Some((PowerBonus::Attack, v)) = left[i].1.bonus {
                bonus = Some(v);
            }
            left.remove(i);
        }
    }
    let highest = left.iter().max_by_key(|(at, _)| *at).map(|(_, p)| *p);
    let suffix = if let Some(power) = highest {
        Some(match power.bonus {
            Some((PowerBonus::Attack, _)) => Suffix::Strength,
            Some((PowerBonus::ToHit, _)) => Suffix::Accuracy,
            Some((PowerBonus::Defense, _)) => Suffix::Defense,
            Some((PowerBonus::SpellSkill, _)) => Suffix::Wizardry,
            Some((PowerBonus::SpellSave, _)) => Suffix::Power,
            Some((PowerBonus::Moves, _)) => Suffix::Speed,
            Some((PowerBonus::Resistance, _)) => Suffix::Protection,
            Some((PowerBonus::Health, _)) => Suffix::Health,
            None => Suffix::Special(ItemPowerId::new(power.num)),
        })
    } else {
        design
            .charges
            .as_ref()
            .map(|(spell, count)| Suffix::Spell(*spell, *count))
    };
    MadeName {
        kind,
        bonus,
        suffix,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CraftingError {
    UnknownPlayer,
    Magic(crate::wizard::magic::MagicError),
    Design(CraftError),
}

impl CraftingError {
    pub fn key(self) -> &'static str {
        match self {
            Self::UnknownPlayer => "refuse_wizard.crafting_error_unknown_player",
            Self::Magic(e) => e.key(),
            Self::Design(e) => e.key(),
        }
    }
}

impl crate::world::World {
    pub fn craft_item(
        &mut self,
        player: crate::player::PlayerId,
        craft: Craft,
        design: &ItemDesign,
        rng: &mut GameRng,
    ) -> Result<Vec<crate::world::Event>, CraftingError> {
        let Some(spell) = craft.spell_in(&self.content.rules) else {
            return Err(CraftingError::Magic(
                crate::wizard::magic::MagicError::NotAvailable,
            ));
        };
        let reserve = self
            .player(player)
            .ok_or(CraftingError::UnknownPlayer)?
            .treasury()
            .mana;
        let (item, price, now) = {
            let magic = self.wizard(player).ok_or(CraftingError::UnknownPlayer)?;
            magic.check_can_cast(spell).map_err(CraftingError::Magic)?;
            check(design, craft, &magic, &self.content.rules).map_err(CraftingError::Design)?;
            let item = build(design, &self.content.rules);
            let price = self.crafting_price(player, spell, item.worth(&self.content.rules));
            let now = price <= magic.instant_budget(reserve.floor());
            (item, price, now)
        };
        if now {
            if let Some(mut w) = self.wizard_mut(player) {
                w.spend_skill(price);
            }
        } else {
            self.begin_casting(player, spell, price);
            self.spawn_item(item.clone(), crate::item::entity::HeldBy::Crafting(player));
        }
        if now {
            if let Some(t) = self.treasury_mut(player) {
                t.mana -= price;
            }
        }
        self.begin_cast_relations(player, spell);
        if now {
            // Patch 1.50, note 270.
            if let Some((by, counter)) =
                self.suppressed_at_cost(player, spell, Some(price.max(0) as u32), rng)
            {
                return Ok(vec![crate::world::Event::SpellSuppressed {
                    player,
                    spell,
                    by,
                    counter,
                }]);
            }
            Ok(self.finish_crafted(player, spell, item))
        } else {
            Ok(Vec::new())
        }
    }

    pub(crate) fn crafting_price(
        &self,
        player: crate::player::PlayerId,
        spell: crate::rules::SpellId,
        value: u32,
    ) -> i32 {
        let value = value as i32;
        let def = self.content.rules.spells.get(spell);
        match self.wizard(player) {
            Some(magic) => {
                value - value * magic.cost_reduction(&self.content.rules, def, false) / 100
            }
            None => value,
        }
    }

    fn finish_crafted(
        &mut self,
        player: crate::player::PlayerId,
        spell: crate::rules::SpellId,
        item: Item,
    ) -> Vec<crate::world::Event> {
        let shown = item.clone();
        let placed = self.give_item(player, item);
        vec![
            crate::world::Event::SpellCast { player, spell },
            crate::world::Event::ItemMade {
                player,
                item: shown,
                placed,
            },
        ]
    }

    pub(crate) fn complete_crafting(
        &mut self,
        player: crate::player::PlayerId,
    ) -> Vec<crate::world::Event> {
        let Some((entity, item)) = crate::item::entity::crafting_of(&self.ecs, player) else {
            return Vec::new();
        };
        let shown = item;
        let placed = self.place_item(player, entity);
        vec![crate::world::Event::ItemMade {
            player,
            item: shown,
            placed,
        }]
    }
}
