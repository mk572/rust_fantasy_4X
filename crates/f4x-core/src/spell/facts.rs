//! What a wizard can know about a spell.

use f4x_def::half_int::HalfInt;
use f4x_def::rules::effects::Effect;

use crate::item::crafting::Craft;
use crate::player::PlayerId;
use crate::rules::{CastContext, Rarity, Realm, SpellDef, SpellId, SpellTarget};
use crate::world::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellKind {
    Summon,
    Enchantment,
    Battle,
    OverlandAndBattle,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellAimedAt {
    SummoningCircle,
    Target(SpellTarget),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellLearn {
    Known,
    Research,
    FindOnly,
    NoBooks,
    TooFewBooks,
    Mastery,
    NotInGame,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellFacts {
    pub realm: Realm,
    pub rarity: Rarity,
    pub kind: SpellKind,
    pub aimed_at: SpellAimedAt,
    pub overland_cost: Option<i32>,
    pub priced_by_item: bool,
    pub battle_cost: Option<i32>,
    pub upkeep: Option<HalfInt>,
    pub creature_upkeep: Option<HalfInt>,
    pub research_cost: i32,
    pub learn: SpellLearn,
}

impl World {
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
