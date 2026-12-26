//! Class 9: items.

use crate::support::{around, state, text, worlds};
use f4x_core::item::armory::{ItemError, ItemSpot, Placed, Spot};
use f4x_core::item::Item;
use f4x_core::map::Position;
use f4x_core::player::PlayerId;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event, Rejection, World};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::stats::Stat;

fn items(w: &World) -> Vec<Item> {
    w.content()
        .rules
        .items
        .defs()
        .iter()
        .map(Item::from_def)
        .collect()
}

fn mana(w: &World, p: PlayerId) -> HalfInt {
    w.player(p).expect("a player").treasury().mana
}

fn gold(w: &World, p: PlayerId) -> HalfInt {
    w.player(p).expect("a player").treasury().gold
}

fn armory_size(w: &World, p: PlayerId) -> usize {
    w.items().armory(p).items().count()
}

fn item_error(events: &[Event]) -> Option<ItemError> {
    events.iter().find_map(|e| match e {
        Event::Rejected(Rejection::Item(why)) => Some(*why),
        _ => None,
    })
}

fn move_item(w: &mut Table, p: PlayerId, from: ItemSpot, to: ItemSpot, pay: bool) -> Vec<Event> {
    w.apply(Command::MoveItem {
        player: p,
        from,
        to,
        pay,
    })
}

#[test]
fn items_given_to_a_wizard_fill_the_vault_slot_by_slot_and_none_is_made_or_lost_on_the_way() {
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let all = items(&w);
        let mut vaulted = 0usize;
        let mut last_vault = None;
        for item in all.iter().cycle().take(40) {
            match w.give_item(p, item.clone()) {
                Placed::Vault(i) => {
                    assert!(
                        last_vault.is_none_or(|l| i > l),
                        "{name}: slot {i} after {last_vault:?}"
                    );
                    last_vault = Some(i);
                    vaulted += 1;
                }
                Placed::Lost => panic!("{name}: an item given to a wizard is lost"),
            }
        }
        assert_eq!(vaulted, 40, "{name}");
        assert_eq!(
            armory_size(&w, p),
            vaulted,
            "{name}: an item was lost or made"
        );
    }
}

#[test]
fn an_item_moves_between_the_vault_slots_and_a_refusal_changes_nothing() {
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let all = items(&w);
        w.give_item(p, all[0].clone());
        w.give_item(p, all[1].clone());
        let before = state(&w);
        assert_eq!(
            item_error(&move_item(
                &mut w,
                p,
                ItemSpot::Vault(0),
                ItemSpot::Vault(0),
                false
            )),
            None,
            "{name}"
        );
        assert_eq!(
            item_error(&move_item(
                &mut w,
                p,
                ItemSpot::Vault(3),
                ItemSpot::Vault(0),
                false
            )),
            Some(ItemError::Empty),
            "{name}"
        );
        assert_eq!(
            item_error(&move_item(
                &mut w,
                p,
                ItemSpot::Vault(0),
                ItemSpot::Hero(hecs::Entity::DANGLING, 0),
                false
            )),
            Some(ItemError::NoSuchPlace),
            "{name}"
        );
        assert_eq!(state(&w), before, "{name}: a refusal changed the game");
        let (a, b) = (
            w.items().armory(p).vault[0].clone(),
            w.items().armory(p).vault[1].clone(),
        );
        assert_eq!(
            item_error(&move_item(
                &mut w,
                p,
                ItemSpot::Vault(0),
                ItemSpot::Vault(1),
                false
            )),
            None,
            "{name}"
        );
        let now = w.items().armory(p);
        assert_eq!(
            (now.vault[0].clone(), now.vault[1].clone()),
            (b, a),
            "{name}"
        );
    }
}

fn hero_at(w: &mut Table, p: PlayerId, pos: Position) -> Option<hecs::Entity> {
    let kinds = w.content().rules.hero_templates.len();
    (0..kinds).find_map(|k| w.spawn_hero(p, pos, k).ok())
}

#[test]
fn a_heros_slot_takes_the_items_its_kind_fits_and_refuses_the_others() {
    let stride = if f4x_def::testdir::deep() { 1 } else { 4 };
    let (mut taken, mut refused) = (0, 0);
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let fortress = w
            .wizard(p)
            .expect("a wizard")
            .fortress()
            .expect("a fortress");
        let Some(hero) = hero_at(&mut w, p, fortress) else {
            continue;
        };
        let slots = w
            .units()
            .unit_def(hero)
            .and_then(|d| d.hero.as_ref())
            .expect("a hero")
            .kind
            .slots();
        for item in items(&w).into_iter().step_by(stride) {
            for (i, slot) in slots.iter().enumerate() {
                let from = match w.give_item(p, item.clone()) {
                    Placed::Vault(i) => ItemSpot::Vault(i),
                    Placed::Lost => continue,
                };
                let events = move_item(&mut w, p, from, ItemSpot::Hero(hero, i), false);
                let error = item_error(&events);
                if error.is_none() {
                    move_item(
                        &mut w,
                        p,
                        ItemSpot::Hero(hero, i),
                        ItemSpot::Vault(0),
                        false,
                    );
                }
                let _ = w.scrap_item(p, Spot::Vault(0));
                match (slot.fits(item.kind), error) {
                    (true, None) => taken += 1,
                    (false, Some(ItemError::WrongSlot)) => refused += 1,
                    (fits, other) => panic!(
                        "{name}: {:?} in slot {i} ({slot:?}): fits {fits}, got {other:?}",
                        item.kind
                    ),
                }
            }
        }
    }
    assert!(taken > 0 && refused > 0, "{taken} taken, {refused} refused");
}

fn far_hero(w: &mut Table, p: PlayerId) -> Option<(hecs::Entity, usize)> {
    let fortress = w.wizard(p)?.fortress()?;
    let pos = around(w, fortress).into_iter().find(|&q| q != fortress)?;
    let hero = hero_at(w, p, pos)?;
    let slots = w.units().unit_def(hero)?.hero.as_ref()?.slots();
    let slot = 0;
    let kind = items(w).into_iter().find(|i| slots[slot].fits(i.kind))?;
    w.give_item(p, kind);
    Some((hero, slot))
}

#[test]
fn carrying_an_item_to_a_hero_away_from_the_fortress_costs_mana_only_when_the_wizard_agrees() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let Some((hero, slot)) = far_hero(&mut w, p) else {
            continue;
        };
        tried += 1;
        let price = w.content().rules.config.item.transfer_mana;
        let to = ItemSpot::Hero(hero, slot);
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(price + 50);
        let before = mana(&w, p);
        assert_eq!(
            item_error(&move_item(&mut w, p, ItemSpot::Vault(0), to, false)),
            Some(ItemError::Transfer),
            "{name}"
        );
        assert_eq!(mana(&w, p), before, "{name}: a refusal cost mana");
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(price - 1);
        assert_eq!(
            item_error(&move_item(&mut w, p, ItemSpot::Vault(0), to, true)),
            Some(ItemError::NoMana),
            "{name}"
        );
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(price + 50);
        assert_eq!(
            item_error(&move_item(&mut w, p, ItemSpot::Vault(0), to, true)),
            None,
            "{name}"
        );
        assert_eq!(
            mana(&w, p),
            HalfInt::from_int(50),
            "{name}: the price is the rule's"
        );
        assert!(w.items().hero_item_entity(hero, slot).is_some(), "{name}");
        assert_eq!(
            item_error(&move_item(&mut w, p, to, ItemSpot::Vault(0), false)),
            None,
            "{name}"
        );
        assert_eq!(mana(&w, p), HalfInt::from_int(50), "{name}");
    }
    assert!(tried > 0, "no world had a hero to try");
}

#[test]
fn the_anvil_pays_half_the_value_in_mana_and_the_item_is_gone() {
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let item = items(&w)
            .into_iter()
            .find(|i| i.anvil_mana(&w.content().rules) > 0)
            .expect("a costly item");
        w.give_item(p, item.clone());
        let (m, n) = (mana(&w, p), armory_size(&w, p));
        let events = w.apply(Command::ScrapItem {
            player: p,
            from: Spot::Vault(0),
        });
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::ItemScrapped { .. })),
            "{name}: {events:?}"
        );
        assert_eq!(
            mana(&w, p),
            m + item.anvil_mana(&w.content().rules),
            "{name}"
        );
        assert_eq!(armory_size(&w, p), n - 1, "{name}");
        let again = w.apply(Command::ScrapItem {
            player: p,
            from: Spot::Vault(0),
        });
        assert_eq!(item_error(&again), Some(ItemError::Empty), "{name}");
        assert_eq!(
            mana(&w, p),
            m + item.anvil_mana(&w.content().rules),
            "{name}: an empty slot paid"
        );
    }
}

#[test]
fn a_sale_pays_gold_at_once_and_the_item_is_offered_on_or_lost() {
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let item = items(&w)
            .into_iter()
            .find(|i| i.anvil_mana(&w.content().rules) > 0)
            .expect("a costly item");
        w.give_item(p, item.clone());
        let (gld, n) = (gold(&w, p), armory_size(&w, p));
        let events = w.apply(Command::SellItem {
            player: p,
            from: Spot::Vault(0),
        });
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::ItemSold { player, gold, .. }
                if *player == p && *gold == item.anvil_mana(&w.content().rules))),
            "{name}: {events:?}"
        );
        assert_eq!(
            gold(&w, p),
            gld + item.anvil_mana(&w.content().rules),
            "{name}"
        );
        assert_eq!(
            armory_size(&w, p),
            n - 1,
            "{name}: the item stayed with the seller"
        );
        let again = w.apply(Command::SellItem {
            player: p,
            from: Spot::Vault(0),
        });
        assert_eq!(item_error(&again), Some(ItemError::Empty), "{name}");
    }
}

use f4x_core::item::crafting::{self, Craft, CraftError, CraftingError, ItemDesign};
use f4x_def::rules::ItemKind;

const KINDS: [ItemKind; 9] = [
    ItemKind::Sword,
    ItemKind::Mace,
    ItemKind::Axe,
    ItemKind::Bow,
    ItemKind::Staff,
    ItemKind::Wand,
    ItemKind::Misc,
    ItemKind::Shield,
    ItemKind::Chainmail,
];

fn design(kind: ItemKind, powers: Vec<f4x_def::rules::ItemPowerId>) -> ItemDesign {
    ItemDesign {
        name: String::new(),
        kind,
        icon: 0,
        powers,
        charges: None,
    }
}

fn open_powers<'a>(
    kind: ItemKind,
    craft: Craft,
    magic: &f4x_core::wizard::entity::Wizard<'_>,
    rules: &'a f4x_def::rules::Rules,
) -> Vec<(
    f4x_def::rules::ItemPowerId,
    &'a f4x_def::rules::ItemPowerDef,
)> {
    let names: Vec<_> = crafting::available_powers(kind, craft, magic, rules)
        .into_iter()
        .map(|d| d.id.clone())
        .collect();
    rules
        .item_powers
        .iter()
        .filter(|(_, d)| names.contains(&d.id))
        .collect()
}

fn maker(w: &mut Table) -> PlayerId {
    let p = w.wizards()[0];
    for c in [Craft::EnchantItem, Craft::CreateArtifact] {
        let spell = c.spell_in(&w.content().rules).expect("a craft spell");
        w.cheat_learn_spell(p, spell);
    }
    p
}

#[test]
fn a_design_is_checked_power_by_power_and_a_good_one_builds_an_item_worth_its_cost() {
    let (mut good, mut bad) = (0, 0);
    for (name, mut w) in worlds() {
        let p = maker(&mut w);
        let content = w.content().clone();
        let rules = &content.rules;
        let magic = w.wizard(p).expect("a wizard");
        for kind in KINDS {
            for craft in [Craft::EnchantItem, Craft::CreateArtifact] {
                let open: Vec<_> = open_powers(kind, craft, &magic, rules)
                    .into_iter()
                    .map(|(id, _)| id)
                    .collect();
                for (id, power) in rules.item_powers.iter() {
                    let one = design(kind, vec![id]);
                    let result = crafting::check(&one, craft, &magic, rules);
                    if power.holds_spell {
                        assert_eq!(result, Err(CraftError::UnknownPower), "{name}: {power:?}");
                    } else if open.contains(&id) {
                        assert_eq!(result, Ok(()), "{name}: {kind:?} {craft:?} {id:?}");
                        let item = crafting::build(&one, rules);
                        assert_eq!(item.cost, crafting::cost(&one, rules), "{name}");
                        assert!(
                            item.cost > rules.config.item.base_cost(kind),
                            "{name}: a power adds nothing"
                        );
                        assert_eq!(item.kind, kind, "{name}");
                        good += 1;
                    } else {
                        let why = result.expect_err("a closed power is refused");
                        assert!(
                            matches!(
                                why,
                                CraftError::WrongKind
                                    | CraftError::TooCostly
                                    | CraftError::NeedsBooks
                            ),
                            "{name}: {why:?}"
                        );
                        bad += 1;
                    }
                }
            }
        }
    }
    assert!(good > 0 && bad > 0, "{good} good, {bad} bad");
}

#[test]
fn enchant_item_refuses_what_create_artifact_takes_and_the_other_rules_of_a_design() {
    let (mut dear, mut grouped) = (0, 0);
    for (name, mut w) in worlds() {
        let p = maker(&mut w);
        let content = w.content().clone();
        let rules = &content.rules;
        let magic = w.wizard(p).expect("a wizard");
        let check = |d: &ItemDesign, c| crafting::check(d, c, &magic, rules);
        for kind in KINDS {
            assert_eq!(
                check(&design(kind, vec![]), Craft::CreateArtifact),
                Err(CraftError::NoPowers),
                "{name}"
            );
            let artifact = open_powers(kind, Craft::CreateArtifact, &magic, rules);
            let enchant = open_powers(kind, Craft::EnchantItem, &magic, rules);
            if let Some(power) = artifact
                .iter()
                .find(|(id, _)| !enchant.iter().any(|(e, _)| e == id))
            {
                let d = design(kind, vec![power.0]);
                assert_eq!(
                    check(&d, Craft::EnchantItem),
                    Err(CraftError::TooCostly),
                    "{name}"
                );
                assert_eq!(check(&d, Craft::CreateArtifact), Ok(()), "{name}");
                dear += 1;
            }
            let Some(&(first, first_def)) = artifact.first() else {
                continue;
            };
            assert_eq!(
                check(&design(kind, vec![first, first]), Craft::CreateArtifact),
                Err(CraftError::Repeated),
                "{name}"
            );
            if let Some(second) = artifact.iter().find(|d| {
                d.0 != first
                    && d.1.group == first_def.group
                    && first_def.group != rules.config.item.free_group
            }) {
                assert_eq!(
                    check(&design(kind, vec![first, second.0]), Craft::CreateArtifact),
                    Err(CraftError::SameGroup),
                    "{name}"
                );
                grouped += 1;
            }
            let many: Vec<_> = artifact.iter().map(|(id, _)| *id).collect();
            let limit = rules.config.item.max_powers;
            if many.len() > limit {
                assert_eq!(
                    check(
                        &design(kind, many[..=limit].to_vec()),
                        Craft::CreateArtifact
                    ),
                    Err(CraftError::TooManyPowers),
                    "{name}"
                );
            }
        }
    }
    assert!(dear > 0 && grouped > 0, "{dear} dear, {grouped} grouped");
}

#[test]
fn a_wizard_with_the_skill_and_the_mana_makes_the_item_at_once_and_pays_its_price() {
    let mut made = 0;
    for (name, mut w) in worlds() {
        let p = maker(&mut w);
        let content = w.content().clone();
        let rules = &content.rules;
        let kind = ItemKind::Sword;
        let Some(power) = open_powers(
            kind,
            Craft::EnchantItem,
            &w.wizard(p).expect("a wizard"),
            rules,
        )
        .first()
        .map(|(id, _)| *id) else {
            continue;
        };
        let d = design(kind, vec![power]);
        w.scenario_set_casting_skill(p, 600);
        w.wizard_mut(p).expect("a wizard").add_skill_left(5_000);
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
        let (m, n) = (mana(&w, p), armory_size(&w, p));
        let events = w.apply(Command::CraftItem {
            player: p,
            craft: Craft::EnchantItem,
            design: d.clone(),
        });
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::ItemMade { player, .. } if *player == p)),
            "{name}: {events:?}"
        );
        assert!(mana(&w, p) < m, "{name}: free");
        assert_eq!(armory_size(&w, p), n + 1, "{name}");
        assert!(
            w.wizard(p).expect("a wizard").casting().is_none(),
            "{name}: still casting"
        );
        made += 1;
    }
    assert!(made > 0, "no world made an item");
}

#[test]
fn a_wizard_who_cannot_pay_at_once_pays_over_turns_and_the_item_comes_when_it_is_paid() {
    let mut slow = 0;
    for (name, mut w) in worlds() {
        let p = maker(&mut w);
        let content = w.content().clone();
        let rules = &content.rules;
        let kind = ItemKind::Sword;
        let Some(power) = open_powers(
            kind,
            Craft::CreateArtifact,
            &w.wizard(p).expect("a wizard"),
            rules,
        )
        .into_iter()
        .max_by_key(|(_, d)| d.cost)
        .map(|(id, _)| id) else {
            continue;
        };
        w.scenario_set_casting_skill(p, 1);
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(1);
        let n = armory_size(&w, p);
        let events = w.apply(Command::CraftItem {
            player: p,
            craft: Craft::CreateArtifact,
            design: design(kind, vec![power]),
        });
        if events.iter().any(|e| matches!(e, Event::ItemMade { .. })) {
            continue;
        }
        assert!(
            events.iter().all(|e| !matches!(e, Event::Rejected(_))),
            "{name}: {events:?}"
        );
        slow += 1;
        assert!(
            w.wizard(p).expect("a wizard").casting().is_some(),
            "{name}: not casting"
        );
        assert_eq!(
            armory_size(&w, p),
            n,
            "{name}: the item came before it was paid"
        );
        let second = w.apply(Command::CraftItem {
            player: p,
            craft: Craft::EnchantItem,
            design: design(kind, vec![power]),
        });
        assert!(
            second.iter().any(|e| matches!(
                e,
                Event::Rejected(Rejection::Craft(CraftingError::Magic(_)))
            )),
            "{name}: {second:?}"
        );
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
        w.scenario_set_casting_skill(p, 600);
        let mut arrived = false;
        for _ in 0..200 {
            if w.end_player_turn(p)
                .iter()
                .any(|e| matches!(e, Event::ItemMade { .. }))
            {
                arrived = true;
                break;
            }
        }
        assert!(arrived, "{name}: the item never came");
        assert_eq!(armory_size(&w, p), n + 1, "{name}");
    }
    assert!(slow > 0, "no world paid over turns");
}

#[test]
fn crafting_without_the_spell_is_refused_and_changes_nothing() {
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let content = w.content().clone();
        let rules = &content.rules;
        let d = design(
            ItemKind::Sword,
            vec![rules.item_powers.iter().next().expect("a power").0],
        );
        let before = state(&w);
        let events = w.apply(Command::CraftItem {
            player: p,
            craft: Craft::EnchantItem,
            design: d,
        });
        let known = w.wizard(p).expect("a wizard").knows(
            Craft::EnchantItem
                .spell_in(&w.content().rules)
                .expect("a craft spell"),
        );
        if known {
            continue;
        }
        assert!(
            events.iter().any(|e| matches!(
                e,
                Event::Rejected(Rejection::Craft(CraftingError::Magic(_)))
            )),
            "{name}: {events:?}"
        );
        assert_eq!(state(&w), before, "{name}");
    }
}

#[test]
fn an_item_that_keeps_a_hero_afloat_cannot_be_taken_away_over_the_sea() {
    use f4x_core::map::terrain::TerrainClass;
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let content = w.content().clone();
        let rules = &content.rules;
        let floating: Vec<Item> = items(&w)
            .into_iter()
            .filter(|i| {
                i.granted_spells(rules).iter().any(|s| {
                    [
                        7,  /* water_walking */
                        55, /* flight */
                        62, /* wind_walking */
                    ]
                    .contains(&s.num())
                })
            })
            .collect();
        let fortress = w
            .wizard(p)
            .expect("a wizard")
            .fortress()
            .expect("a fortress");
        let sea = (1..4)
            .flat_map(|r| (-r..=r).flat_map(move |dx| (-r..=r).map(move |dy| (dx, dy))))
            .filter_map(|(dx, dy)| {
                let (x, y) = (fortress.x as i32 + dx, fortress.y as i32 + dy);
                (x >= 0 && y >= 0).then_some(Position {
                    x: x as u32,
                    y: y as u32,
                    ..fortress
                })
            })
            .find(|&q| w.economy().terrain_class_at(q) == Some(TerrainClass::Ocean));
        let Some(sea) = sea else {
            continue;
        };
        let pick = (0..rules.hero_templates.len()).find_map(|k| {
            let entity = w.units().hero_entity(k)?;
            let template = rules.hero_templates.get(k)?;
            let slots = rules
                .units
                .try_get(template.unit)?
                .hero
                .as_ref()?
                .kind
                .slots();
            let free = w.units().hero_state(entity) == Some(f4x_core::hero::HeroState::Free);
            floating
                .iter()
                .find_map(|i| (0..3).find(|&s| slots[s].fits(i.kind)).map(|s| (i, s)))
                .filter(|_| free)
                .map(|(i, s)| (k, i.clone(), s))
        });
        let Some((kind, float, slot)) = pick else {
            continue;
        };
        let Ok(hero) = w.spawn_hero(p, sea, kind) else {
            continue;
        };
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(10_000);
        let Placed::Vault(at) = w.give_item(p, float.clone()) else {
            continue;
        };
        let to = ItemSpot::Hero(hero, slot);
        assert_eq!(
            item_error(&move_item(&mut w, p, ItemSpot::Vault(at), to, true)),
            None,
            "{name}"
        );
        tried += 1;
        let before = state(&w);
        assert_eq!(
            item_error(&move_item(&mut w, p, to, ItemSpot::Vault(at), true)),
            Some(ItemError::WouldDrown),
            "{name}: the hero would drown"
        );
        assert_eq!(state(&w), before, "{name}: a refusal changed the game");
    }
    assert!(
        tried > 0,
        "no world had a hero at sea with an item that floats"
    );
}

#[test]
fn an_older_saves_award_list_loads_into_the_free_vault_slots_after_the_vault_items() {
    use f4x_core::world::save::{HeldSave, Snapshot};
    let (_, mut w) = worlds().remove(0);
    let p = w.wizards()[0];
    let all = items(&w);
    for item in all.iter().take(3) {
        w.give_item(p, item.clone());
    }
    let mut s = Snapshot::from_text(&crate::support::text(&w)).expect("reads");
    s.items.sort_by_key(|i| i.serial);
    s.items[0].held = HeldSave::Award(p.0);
    s.items[1].held = HeldSave::Vault(p.0, 0);
    let loaded = s.restore(crate::support::content()).expect("restores");
    let vault = loaded.items().armory(p).vault;
    let expected = vec![
        Some(all[1].clone()),
        Some(all[0].clone()),
        Some(all[2].clone()),
    ];
    assert_eq!(vault, expected);
    assert_eq!(
        f4x_core::check::world_problems(&loaded),
        Vec::<String>::new()
    );
}

#[test]
fn an_item_found_is_a_prefab_one_of_the_grade_and_value_asked_once_a_game_or_one_rolled_from_plain_powers(
) {
    use f4x_core::item::make::{make_item, Grade};
    use std::collections::BTreeSet;
    let (_, mut w) = worlds().remove(0);
    let content = w.content().clone();
    let rules = &content.rules;
    let item_rules = rules.config.item.clone();
    let rng = &mut w.rng;
    let values = [0, 100, 300, 1000, 3000];
    let round = 1;
    for grade in [Grade::Any, Grade::Enchant, Grade::Artifact] {
        for value in values {
            let mut taken = Vec::new();
            let mut prefabs = BTreeSet::new();
            for _ in 0..200 {
                let item = make_item(rng, rules, grade, value, round, &mut taken);
                match item.prefab {
                    Some(id) => {
                        assert!(prefabs.insert(id), "{id:?} given twice");
                        assert!(taken.contains(&id));
                        let def = rules.items.get(id);
                        assert_eq!(item, Item::from_def(def));
                        match grade {
                            Grade::Any => {}
                            Grade::Enchant => assert!(!def.flag, "{id:?}"),
                            Grade::Artifact => assert!(def.flag, "{id:?}"),
                        }
                        if value != 0 {
                            let least = value * item_rules.prefab_least_percent / 100;
                            assert!((least..=value).contains(&def.cost), "{id:?}");
                        }
                    }
                    None if item_rules.rolled.is_some() && value > 0 => {
                        assert!(item.cost <= value.max(item_rules.base_cost(item.kind)));
                        let design = design_of(&item);
                        assert!(design.powers.len() <= item_rules.max_powers);
                        for &power in &design.powers {
                            let def = rules.item_powers.get(power);
                            assert!(def.kinds.contains(&item.kind), "{item:?}");
                            assert!(grade != Grade::Enchant || !def.artifact_only, "{item:?}");
                            let mut others = design.clone();
                            others.powers.retain(|&other| other != power);
                            assert!(crafting::fits(&others, def, rules), "{item:?}");
                        }
                    }
                    None => {
                        let max_cost = match grade {
                            Grade::Enchant => Craft::EnchantItem.max_power_cost(rules),
                            _ => item_rules.random_max_power_cost,
                        };
                        let best = rules
                            .item_powers
                            .defs()
                            .iter()
                            .filter(|d| {
                                d.bonus.is_some()
                                    && d.kinds.contains(&item.kind)
                                    && d.cost <= max_cost
                            })
                            .map(|d| {
                                let mut one = design_of(&item);
                                one.powers = vec![f4x_def::rules::ItemPowerId::new(d.num)];
                                figures(&crafting::build(&one, rules))
                            })
                            .fold([0; 7], |a, b| std::array::from_fn(|k| a[k].max(b[k])));
                        let got = figures(&item);
                        assert!(got.iter().any(|&f| f > 0), "{item:?}");
                        for k in 0..7 {
                            assert!(got[k] <= best[k], "{item:?}: figure {k} over {best:?}");
                        }
                    }
                }
            }
            assert_eq!(prefabs.len(), taken.len());
        }
    }
}

fn design_of(item: &Item) -> ItemDesign {
    ItemDesign {
        name: String::new(),
        kind: item.kind,
        icon: item.icon,
        powers: item.powers.clone(),
        charges: item.charges,
    }
}

fn figures(item: &Item) -> [i32; 7] {
    let b = &item.bonus;
    [
        b.attack * 2,
        b.to_hit * 2,
        b.defense * 2,
        b.moves.raw(),
        b.resistance * 2,
        b.spell_skill * 2,
        b.spell_save * 2,
    ]
}

#[test]
fn a_copy_of_a_prefab_item_has_the_spell_bonuses_of_its_definition() {
    for (name, w) in worlds() {
        for (n, def) in w.content().rules.items.defs().iter().enumerate() {
            let bonus = Item::from_def(def).bonus;
            assert_eq!(bonus.spell_skill, def.spell_skill, "{name}: item {n}");
            assert_eq!(bonus.spell_save, def.spell_save, "{name}: item {n}");
        }
    }
}

#[test]
fn a_hero_carrying_an_item_has_its_bonus_in_the_stats() {
    use f4x_def::rules::Stat;
    let mut checked = 0;
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let fortress = w
            .wizard(p)
            .expect("a wizard")
            .fortress()
            .expect("a fortress");
        let Some(hero) = hero_at(&mut w, p, fortress) else {
            continue;
        };
        let slots = w
            .units()
            .unit_def(hero)
            .and_then(|d| d.hero.as_ref())
            .expect("a hero")
            .kind
            .slots();
        for item in items(&w) {
            for (stat, bonus) in [
                (Stat::Defense, item.bonus.defense),
                (Stat::Melee, item.bonus.attack),
            ] {
                let Some(i) = slots.iter().position(|s| s.fits(item.kind)) else {
                    continue;
                };
                if bonus <= 0 {
                    continue;
                }
                let before = w.units().unit_stat(hero, stat);
                let Placed::Vault(v) = w.give_item(p, item.clone()) else {
                    continue;
                };
                let events = move_item(
                    &mut w,
                    p,
                    ItemSpot::Vault(v),
                    ItemSpot::Hero(hero, i),
                    false,
                );
                if item_error(&events).is_some() {
                    let _ = w.scrap_item(p, Spot::Vault(v));
                    continue;
                }
                let after = w.units().unit_stat(hero, stat);
                assert!(
                    after > before,
                    "{name}: {stat:?} {before} to {after} with {:?}",
                    item.kind
                );
                checked += 1;
                move_item(
                    &mut w,
                    p,
                    ItemSpot::Hero(hero, i),
                    ItemSpot::Vault(0),
                    false,
                );
                let _ = w.scrap_item(p, Spot::Vault(0));
            }
        }
    }
    assert!(checked > 0, "no item with a bonus was carried");
}

#[test]
fn a_swords_attack_ability_is_the_heros_for_its_melee_blows_only() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let Some(home) = w.wizard(p).and_then(|m| m.fortress()) else {
            continue;
        };
        let Some(hero) = hero_at(&mut w, p, home) else {
            continue;
        };
        let content = w.content().clone();
        let rules = &content.rules;
        let own = w.units().unit_abilities(hero);
        let Some(slot) = w
            .units()
            .unit_def(hero)
            .and_then(|d| d.hero.as_ref())
            .and_then(|h| h.slots().iter().position(|s| s.fits(ItemKind::Sword)))
        else {
            continue;
        };
        let Some(sword) = items(&w).into_iter().find(|i| {
            i.kind == ItemKind::Sword && i.granted_abilities(rules).iter().any(|a| !own.contains(a))
        }) else {
            continue;
        };
        let given: Vec<_> = sword
            .granted_abilities(rules)
            .into_iter()
            .filter(|a| !own.contains(a))
            .collect();
        w.give_item(p, sword);
        let events = move_item(
            &mut w,
            p,
            ItemSpot::Vault(0),
            ItemSpot::Hero(hero, slot),
            true,
        );
        assert_eq!(item_error(&events), None, "{name}");
        tried += 1;
        let bound = w.units().unit_weapon_abilities(hero);
        for ability in given {
            assert!(
                bound
                    .iter()
                    .any(|b| b.ability == ability && b.melee && !b.ranged && !b.thrown),
                "{name}: {ability:?} in {bound:?}"
            );
        }
        assert!(
            bound.iter().all(|b| !own.contains(&b.ability)),
            "{name}: {bound:?}"
        );
    }
    assert!(tried > 0);
}

#[test]
fn a_prefab_item_is_saved_as_a_reference_and_comes_back_whole_with_its_charges() {
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let content = w.content().clone();
        let rules = &content.rules;
        let def = rules
            .items
            .defs()
            .iter()
            .find(|d| d.charges.is_some())
            .expect("an item with charges");
        let mut item = Item::from_def(def);
        if let Some((_, left)) = item.charges.as_mut() {
            *left -= 1;
        }
        w.give_item(p, item.clone());
        let saved = text(&w);
        assert!(saved.contains("prefab: Some("), "{name}");
        assert!(
            !saved.contains("powers: ["),
            "{name}: the item written whole"
        );
        let back = f4x_core::world::save::Snapshot::from_text(&saved)
            .and_then(|s| s.restore(crate::support::content()))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(
            back.items().armory(p).vault[0].as_ref(),
            Some(&item),
            "{name}"
        );
    }
}

#[test]
fn an_items_hit_points_count_for_the_hero_that_carries_it() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let fortress = w
            .wizard(p)
            .expect("a wizard")
            .fortress()
            .expect("a fortress");
        let Some(hero) = hero_at(&mut w, p, fortress) else {
            continue;
        };
        let slots = w
            .units()
            .unit_def(hero)
            .and_then(|d| d.hero.as_ref())
            .expect("a hero")
            .kind
            .slots();
        let fitting = slots.iter().enumerate().find_map(|(i, slot)| {
            let item = items(&w).into_iter().find(|it| slot.fits(it.kind))?;
            Some((i, item))
        });
        let Some((slot, mut item)) = fitting else {
            continue;
        };
        item.bonus.health = 3;
        item.powers.clear();
        item.prefab = None;
        let before = w.units().unit_stat(hero, Stat::MaxHp);
        let Placed::Vault(at) = w.give_item(p, item) else {
            continue;
        };
        let events = move_item(
            &mut w,
            p,
            ItemSpot::Vault(at),
            ItemSpot::Hero(hero, slot),
            false,
        );
        assert_eq!(item_error(&events), None, "{name}");
        assert_eq!(w.units().unit_stat(hero, Stat::MaxHp), before + 3, "{name}");
        tried += 1;
    }
    assert!(tried > 0, "no hero could be given an item");
}

#[test]
fn an_item_costs_its_value_to_make_or_the_curve_of_the_rules_over_it() {
    let (name, w) = worlds().remove(0);
    let rules = &w.content().rules;
    for item in items(&w) {
        let worth = item.worth(rules);
        let Some(curve) = rules.config.item.worth_curve else {
            assert_eq!(worth, item.cost, "{name}: {item:?}");
            continue;
        };
        if item.charges.is_none() {
            let base = rules.config.item.base_cost(item.kind);
            assert_eq!(worth, base + curve.of(item.cost - base), "{name}: {item:?}");
        }
    }
    if let Some(curve) = rules.config.item.worth_curve {
        let mut last = 0;
        for value in (0..=2 * curve.turn).step_by(10) {
            let worth = curve.of(value);
            assert!(worth >= last, "a dearer item costs less to make: {value}");
            last = worth;
        }
    }
}

#[test]
fn an_item_drawn_by_the_chances_of_its_powers_is_worth_what_was_asked_and_fits_together() {
    use f4x_core::item::make::{make_item, Grade};
    let (_, mut w) = worlds().remove(0);
    for name in ["caster_of_magic_2", "warlord"] {
        let content = crate::support::with_mod(name);
        let rules = &content.rules;
        let item_rules = &rules.config.item;
        let rolled = item_rules.rolled.as_ref().expect("rolls its items");
        for value in [
            rolled.dear_from / 2,
            rolled.dear_from,
            rolled.very_dear_from,
        ] {
            for round in [1, rolled.early_until] {
                let least = value * item_rules.prefab_least_percent / 100;
                let mut own = 0;
                let mut met = 0;
                for _ in 0..200 {
                    let item =
                        make_item(&mut w.rng, rules, Grade::Any, value, round, &mut Vec::new());
                    if item.prefab.is_some() {
                        continue;
                    }
                    own += 1;
                    met += u32::from((least..=value).contains(&item.cost));
                    for &power in &item.powers {
                        let def = rules.item_powers.get(power);
                        assert!(def.kinds.contains(&item.kind), "{name}: {item:?}");
                        assert!(
                            !def.clashes.iter().any(|&other| item.has_power(other)),
                            "{name}: {item:?}"
                        );
                    }
                }
                assert!(
                    own > 0 && met * 10 >= own * 9,
                    "{name}: {met} of {own} worth {value}"
                );
            }
        }
    }
}
