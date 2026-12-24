//! Casting in a battle (`Combat_Cast_Spell`, `Combat_Cast_Apply_Spell_Effect`).

use super::{Battle, BattleEvent};
use crate::player::PlayerId;
use crate::world::{DispelSite, Event, World};
pub use f4x_battle::battlemagic::spell_type::{
    slay_allows, BattleEffect, BattleSpell, CityWall, DamageOdds, LegalCast, SpellType,
    BATTLE_EFFECT,
};

pub use f4x_battle::battlemagic::unit_cast::{SpellCharge, SpellSource, UnitSpell};

impl World {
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
