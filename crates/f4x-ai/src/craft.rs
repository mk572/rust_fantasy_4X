//! Making items for the heroes.

use crate::lever::Levered;
use f4x_core::item::crafting::{self, Craft, ItemDesign};
use f4x_core::player::view::PlayerView;
use f4x_core::world::{Command, Event};
use f4x_def::rules::{ItemKind, PowerBonus, SlotKind};

use crate::Ai;
use f4x_master::Seat;

fn kind_for(slot: SlotKind) -> ItemKind {
    match slot {
        SlotKind::Sword | SlotKind::SwordOrStaff => ItemKind::Sword,
        SlotKind::Bow => ItemKind::Bow,
        SlotKind::Staff => ItemKind::Staff,
        SlotKind::Armor => ItemKind::Platemail,
        SlotKind::Misc => ItemKind::Misc,
    }
}

fn useful(bonus: Option<PowerBonus>) -> bool {
    !matches!(bonus, Some(PowerBonus::SpellSkill | PowerBonus::SpellSave))
}

fn design(view: &PlayerView, craft: Craft, slot: SlotKind, budget: i32) -> Option<ItemDesign> {
    let rules = &view.content().rules;
    let magic = view.wizard()?;
    let kind = kind_for(slot);
    let mut powers = crafting::available_powers(kind, craft, &magic, rules);
    powers.retain(|p| !p.holds_spell && useful(p.bonus.map(|b| b.0)));
    powers.sort_by_key(|p| std::cmp::Reverse(p.cost));
    let mut design = ItemDesign {
        name: String::new(),
        kind,
        icon: 0,
        powers: Vec::new(),
        charges: None,
    };
    let mut groups = Vec::new();
    for p in powers {
        if design.powers.len() == view.levers().items.craft_powers {
            break;
        }
        if p.group != rules.config.item.free_group && groups.contains(&p.group) {
            continue;
        }
        let mut trial = design.clone();
        trial.powers.push(f4x_def::rules::ItemPowerId::new(p.num));
        if crafting::cost(&trial, rules) as i32 > budget {
            continue;
        }
        if p.group != rules.config.item.free_group {
            groups.push(p.group);
        }
        design = trial;
    }
    (!design.powers.is_empty()).then_some(design)
}

pub fn run(ai: &Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let me = ai.player;
    let choice = {
        let view = game.view();
        let Some(magic) = view.wizard() else {
            return;
        };
        if magic.casting().is_some() {
            return;
        }
        let rules = &game.content().rules;
        let Some(craft) = [Craft::CreateArtifact, Craft::EnchantItem]
            .into_iter()
            .find(|c| c.spell_in(rules).is_some_and(|s| magic.knows(s)))
        else {
            return;
        };
        let mana = view.treasury().mana.floor();
        let levers = game.levers();
        let budget = (mana - levers.shared.mana_reserve).min(levers.items.craft_max_value);
        if budget <= 0 {
            return;
        }
        let waiting = {
            let armory = view.armory();
            armory.vault.iter().flatten().count()
        };
        let slots: Vec<SlotKind> = view
            .my_heroes()
            .into_iter()
            .flat_map(|h| view.hero_free_slots(h))
            .map(|(_, k)| k)
            .collect();
        let _ = rules;
        let Some(&slot) = slots.get(waiting) else {
            return;
        };
        design(&view, craft, slot, budget).map(|d| (craft, d))
    };
    if let Some((craft, design)) = choice {
        ai.order(
            game,
            Command::CraftItem {
                player: me,
                craft,
                design,
            },
            events,
        );
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{fresh_game, P1};
    use f4x_core::player::view::PlayerView;
    use f4x_core::world::World;
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn rich(w: &mut Game) -> TestResult {
        let t = w.treasury_mut(P1).ok_or("player 1 has a treasury")?;
        t.gold = f4x_def::half_int::HalfInt::from_int(50_000);
        t.mana = f4x_def::half_int::HalfInt::from_int(5_000);
        Ok(())
    }

    #[test]
    fn a_wizard_that_knows_create_artifact_makes_an_item_for_a_hero_with_an_empty_slot(
    ) -> TestResult {
        let mut w = fresh_game()?;
        let ai = Ai::new(P1);
        rich(&mut w)?;
        w.hire_hero(P1, 1).map_err(|e| format!("{e:?}"))?;
        let items = |w: &World| {
            let armory = PlayerView::new(w, P1).armory();
            armory.vault.iter().flatten().count()
        };
        let mut events = Vec::new();
        run(&ai, &mut Seat::new(&mut w, P1), &mut events);
        assert_eq!(items(&w), 0, "{events:?}");
        let artifact = Craft::CreateArtifact
            .spell_in(&w.content().rules)
            .ok_or("no spell")?;
        w.cheat_learn_spell(P1, artifact);
        run(&ai, &mut Seat::new(&mut w, P1), &mut events);
        let begun = w
            .wizard(P1)
            .ok_or("a wizard")?
            .casting()
            .is_some_and(|c| c.spell == artifact);
        assert!(
            begun || items(&w) > 0,
            "an item is made or begun: {events:?}"
        );
        Ok(())
    }
}
