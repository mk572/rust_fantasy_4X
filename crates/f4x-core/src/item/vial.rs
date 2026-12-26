//! Vials, which teach a hero an ability.

use super::{Item, ItemBonus};
use crate::hero::Hero;
use crate::rules::damage_type::RangedKind;
use crate::rules::{Ability, ItemKind, Rules, Stat, VialNeed};
use crate::unit::UnitView;
use crate::world::rng::GameRng;
use crate::world::World;

/// A vial of one of the abilities found in this round.
pub(crate) fn make_vial(rng: &mut GameRng, rules: &Rules, round: u32) -> Option<Item> {
    let vials = rules.config.item.vials.as_ref()?;
    let open: Vec<_> = (vials.teach.iter())
        .filter(|r| r.from_round.is_none_or(|n| n <= round))
        .filter(|r| r.until_round.is_none_or(|n| round <= n))
        .collect();
    if open.is_empty() {
        return None;
    }
    let row = open[rng.roll(open.len() as u32) as usize - 1];
    Some(Item {
        name: String::new(),
        kind: ItemKind::Vial,
        cost: vials.cost,
        icon: vials.icon,
        bonus: ItemBonus::default(),
        powers: Vec::new(),
        charges: None,
        prefab: None,
        made: None,
        teaches: Some(row.ability),
    })
}

impl UnitView<'_> {
    /// Whether a vial of the ability teaches the hero anything.
    pub fn can_learn(&self, unit: hecs::Entity, ability: Ability) -> bool {
        let Ok(mut abilities) = self.ecs.get::<&Hero>(unit).map(|h| h.abilities) else {
            return false;
        };
        let rules = &self.content.rules;
        let rows = rules.config.item.vials.iter().flat_map(|v| &v.teach);
        let magic = || {
            crate::battle::world::ranged_kind_of(&self.abilities_shared(unit), rules)
                == RangedKind::Magic
        };
        let has = |need: &VialNeed| match need {
            VialNeed::Ammo => self.unit_stat(unit, Stat::Ammo) > 0,
            VialNeed::Mana => self.hero_mana(unit) > 0,
            VialNeed::MagicShots => magic(),
            VialNeed::NoMagicShots => !magic(),
        };
        abilities.grant(ability)
            && rows
                .filter(|r| r.ability == ability)
                .all(|r| r.needs.iter().all(has))
    }
}

impl World {
    pub(crate) fn teach_hero(&mut self, unit: hecs::Entity, ability: Ability) {
        if let Ok(mut hero) = self.ecs.get::<&mut Hero>(unit) {
            hero.abilities.grant(ability);
        }
    }
}
