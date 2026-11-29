//! What a wizard can know about a spell (the spell help of the books, task 595): what kind it is,
//! what it is aimed at, what it costs this wizard to cast, keep and research, and whether the
//! wizard can come to learn it.
//!
//! Tests: `tests/it/c9_spell.rs`.

use f4x_def::half_int::HalfInt;
use f4x_def::rules::effects::Effect;

use crate::item::crafting::Craft;
use crate::player::PlayerId;
use crate::rules::{CastContext, Rarity, RealmId, SpellDef, SpellId, SpellTarget};
use crate::world::World;

/// The sort of spell, by the first of these that fits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellKind {
    /// Brings a creature or a hero.
    Summon,
    /// Cast on the map and stays.
    Enchantment,
    /// Cast in battle only.
    Battle,
    /// Cast on the map and in battle.
    OverlandAndBattle,
    /// Cast on the map only.
    Overland,
}

impl SpellKind {
    fn of(def: &SpellDef, summons: bool) -> Self {
        let overland = def.contexts.contains(&CastContext::Overland);
        let battle = def.contexts.contains(&CastContext::Battle);
        if summons {
            SpellKind::Summon
        } else if overland && def.duration == f4x_def::rules::Duration::Permanent {
            SpellKind::Enchantment
        } else if overland && battle {
            SpellKind::OverlandAndBattle
        } else if overland {
            SpellKind::Overland
        } else {
            SpellKind::Battle
        }
    }
}

/// What the caster aims the spell at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellAimedAt {
    /// A summoning of the map: what it brings appears at the summoning circle.
    SummoningCircle,
    /// What the definition says.
    Target(SpellTarget),
}

/// Whether the wizard has the spell, and if not how it can still be had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellLearn {
    Known,
    /// Among the wizard's spells to research.
    Research,
    /// Not to be researched, but the books allow it: a lair, a trade or a conquest can give it.
    FindOnly,
    /// The wizard has no book of its realm.
    NoBooks,
    /// The wizard's books of its realm do not reach its rarity.
    TooFewBooks,
    /// The Spell of Mastery: offered once nothing else is left to research.
    Mastery,
    /// This game's rules leave it out.
    NotInGame,
}

/// A spell as one wizard sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellFacts {
    pub realm: RealmId,
    pub rarity: Rarity,
    pub kind: SpellKind,
    pub aimed_at: SpellAimedAt,
    /// Mana the wizard pays to cast it on the map; `None` for a spell of battle only and for one
    /// priced by the item it makes.
    pub overland_cost: Option<i32>,
    /// The spell makes an item, and the design of the item sets its price.
    pub priced_by_item: bool,
    /// Mana the wizard pays to cast it in battle, before what distance adds; `None` for a spell
    /// of the map only.
    pub battle_cost: Option<i32>,
    /// Mana the wizard pays each turn to keep one casting going.
    pub upkeep: Option<HalfInt>,
    /// Mana the wizard pays each turn for what the spell summons.
    pub creature_upkeep: Option<HalfInt>,
    pub research_cost: i32,
    pub learn: SpellLearn,
}

impl World {
    /// The facts of `spell` for the wizard of `player`; `None` for a player without a wizard.
    pub fn spell_facts(&self, player: PlayerId, spell: SpellId) -> Option<SpellFacts> {
        let wizard = self.wizard(player)?;
        let content = self.content();
        let def = content.rules.spells.get(spell);
        let summons = self.spell_summons(spell);
        let priced_by_item = Craft::from_spell(spell).is_some();
        let cost = |context, in_battle| {
            def.contexts
                .contains(&context)
                .then(|| self.casting_cost(player, spell, in_battle))
        };
        // What the wizard pays of `mana` of upkeep each turn (a Channeler half).
        let paid = |mana: i32| {
            (mana > 0)
                .then(|| HalfInt::from_int(mana).percent(wizard.upkeep_percent(&content.rules)))
        };
        let creatures: i32 = def
            .effects
            .iter()
            .filter_map(|r| match r.effect {
                Effect::Summon { unit, count } => {
                    let mana = content.rules.units.get(unit).upkeep.mana as i32;
                    let each = crate::wizard::magic::unit_upkeep(
                        mana,
                        wizard.unit_upkeep_percent(&content.rules),
                    );
                    Some(each * i32::from(count))
                }
                _ => None,
            })
            .sum();
        let learn = if wizard.knows(spell) {
            SpellLearn::Known
        } else if wizard.can_research(spell) {
            SpellLearn::Research
        } else if !content.settings.spell_library.is_open(def)
            || (self.spell_has_hook(spell, crate::spell::special::SPELL_OF_MASTERY)
                && !self.mastery_open_to(player))
        {
            SpellLearn::NotInGame
        } else if self.spell_has_hook(spell, crate::spell::special::SPELL_OF_MASTERY) {
            SpellLearn::Mastery
        } else if wizard.books_allow(def) {
            SpellLearn::FindOnly
        } else if wizard.books_in(def.realm) == 0 {
            SpellLearn::NoBooks
        } else {
            SpellLearn::TooFewBooks
        };
        Some(SpellFacts {
            realm: def.realm,
            rarity: def.rarity,
            kind: SpellKind::of(def, summons),
            aimed_at: if summons && def.contexts.contains(&CastContext::Overland) {
                SpellAimedAt::SummoningCircle
            } else {
                SpellAimedAt::Target(def.target)
            },
            overland_cost: cost(CastContext::Overland, false).filter(|_| !priced_by_item),
            priced_by_item,
            battle_cost: cost(CastContext::Battle, true),
            upkeep: paid(def.upkeep as i32),
            creature_upkeep: paid(creatures),
            research_cost: wizard.research_cost(content, spell),
            learn,
        })
    }
}
