//! Casting in a battle: which spells a wizard can cast there, what they cost, and what they do.
//!
//! The rules follow the original's `Combat_Cast_Spell` and `Combat_Cast_Apply_Spell_Effect`:
//! - The wizard casts one spell on each of their turns, from the spells they know that can be
//!   cast in battle. A spell costs its price (before the overland five-fold), less the usual
//!   reductions, out of the casting skill they have for the whole battle, and the reserve pays
//!   that times the range multiplier (`f4x_battle::battlemagic::caster::range_percent`).
//! - A bolt, a dispel, Counter Magic and Banish take extra mana: the more put in, the stronger the
//!   spell (one more strength per `mana_per_point` mana for a bolt; a dispel's strength is the
//!   mana; Counter Magic's reserve is the mana).
//! - The enemy's Counter Magic reserve then tries to stop the spell: a dispel of the reserve's
//!   strength against the mana put in. The attempt drains the reserve either way, and a stopped
//!   spell still costs its mana and the wizard's turn.
//! - Lasting spells on units last until the battle ends; a dispel can take them off. A curse
//!   (`SpellDef::save`) first gives its target a resistance check.
//! - Battlefield enchantments (`field.rs`) stay up for the battle.
//!
//! Not here: the effect of a cast that needs nothing outside the battle (`f4x_battle`'s
//! `battlemagic/spell.rs`, `Battle::apply_spell`; here the effects that reach the overland units:
//! Animate and Raise Dead, Chaos Channels, Call Chaos, Dispel), the spells whose effects are not in
//! the game, the node counter and the heroes' own casting.
//!
//! Tests: in battle/tests.rs, on whole battles.

use super::{Battle, BattleEvent};
use crate::player::PlayerId;
use crate::world::{DispelSite, Event, World};
pub use f4x_battle::battlemagic::spell_type::{
    slay_allows, BattleEffect, BattleSpell, CityWall, DamageOdds, LegalCast, SpellType,
    BATTLE_EFFECT,
};

pub use f4x_battle::battlemagic::unit_cast::{SpellCharge, SpellSource, UnitSpell};

impl World {
    /// The spells `player` knows that can be cast in a battle, in the order of the spell list, with
    /// what each costs the wizard. None is `castable` here: that is for the battle in progress to
    /// say (`Battle::battle_spells`).
    pub fn known_battle_spells(&self, player: PlayerId) -> Vec<BattleSpell> {
        let Some(magic) = self.wizard(player) else {
            return Vec::new();
        };
        magic
            .known()
            .iter()
            .filter_map(|&spell| {
                let def = self.content.rules.spells.get(spell);
                let kind = SpellType::of(spell, def)?;
                Some(BattleSpell {
                    spell,
                    cost: self.casting_cost(player, spell, true),
                    takes_extra_mana: kind.takes_extra_mana(&self.content.rules.battle),
                    target: def.battle_target(),
                    castable: false,
                })
            })
            .collect()
    }
}

/// The events of a cast in a battle, and after each dispel of lasting spells or of a battlefield
/// spell the world's `EnchantmentDispelled` for the wizard who lost it.
pub(super) fn battle_event_list(battle: &Battle, events: Vec<BattleEvent>) -> Vec<Event> {
    let mut out = Vec::new();
    for event in events {
        let notices: Vec<Event> = match &event {
            BattleEvent::SpellDispelled { spells, .. } => spells
                .iter()
                .map(|&(spell, victim)| Event::EnchantmentDispelled {
                    victim,
                    spell,
                    site: DispelSite::BattleUnit,
                })
                .collect(),
            BattleEvent::FieldDispelled { side, spell } => vec![Event::EnchantmentDispelled {
                victim: battle.player_of(*side),
                spell: *spell,
                site: DispelSite::Field,
            }],
            _ => Vec::new(),
        };
        out.push(Event::Battle(event));
        out.extend(notices);
    }
    out
}
