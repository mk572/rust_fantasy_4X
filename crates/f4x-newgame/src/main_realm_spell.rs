//! A computer wizard's guaranteed spell of its main realm (`spell_library.ai_main_realm_known`).

use f4x_core::player::PlayerId;
use f4x_core::rules::{Realm, SpellId};
use f4x_core::wizard::sheet::KnownSpells;
use f4x_core::wizard::WizardBuild;
use f4x_core::world::rng::GameRng;
use f4x_core::world::World;

fn main_realm(books: &std::collections::BTreeMap<Realm, u8>) -> Option<Realm> {
    Realm::ALL
        .into_iter()
        .filter_map(|id| Some((id, *books.get(&id)?)))
        .fold(None, |best: Option<(Realm, u8)>, (id, n)| match best {
            Some((_, b)) if b >= n => best,
            _ => Some((id, n)),
        })
        .map(|(realm, _)| realm)
}

/// Where the guaranteed spell is one of those its books give, a computer wizard chooses it.
pub(crate) fn choose_main_realm_spell(world: &World, build: &mut WizardBuild) {
    let content = world.content();
    let library = &content.settings.spell_library;
    if !library.ai_main_realm_counts || !world.settings().ai.wizards.guaranteed_summoning_spell {
        return;
    }
    let Some(realm) = main_realm(&build.books) else {
        return;
    };
    let Some(&spell) = library.ai_main_realm_known.get(&realm) else {
        return;
    };
    let rarity = content.rules.spells.get(spell).rarity;
    let of = |s: &SpellId| {
        let def = content.rules.spells.get(*s);
        def.realm == realm && def.rarity == rarity
    };
    let chosen = build.spells.iter().filter(|s| of(s)).count();
    let room = build.spell_choices_of(library, realm, rarity);
    if chosen < room && !build.spells.contains(&spell) {
        build.spells.push(spell);
    }
}

pub fn give_main_realm_spell(world: &mut World, player: PlayerId, rng: &mut GameRng) {
    if world.human() == Some(player) {
        return;
    }
    let guaranteed = world.settings().ai.wizards.guaranteed_summoning_spell;
    let Some(w) = world.wizard(player) else {
        return;
    };
    let books = w.books();
    let Some(realm) = main_realm(&books) else {
        return;
    };
    let library = &world.content().settings.spell_library;
    let known = (guaranteed && !library.ai_main_realm_counts)
        .then(|| library.ai_main_realm_known.get(&realm).copied())
        .flatten();
    let open = (world.difficulty() >= library.ai_main_realm_researchable_from)
        .then(|| library.ai_main_realm_researchable.get(&realm).copied())
        .flatten();
    if let Some(open) = open {
        let known = world.wizard(player).is_some_and(|w| w.knows(open));
        if let Some(mut w) = world.wizard_mut(player).filter(|_| !known) {
            w.get_mut::<KnownSpells>().researchable.insert(open);
        }
    }
    match known {
        Some(spell) => {
            let content = world.content().clone();
            if let Some(mut w) = world.wizard_mut(player) {
                w.learn(&content, spell);
            }
            world.refill_research(player, rng);
        }
        None => world.refill_research(player, rng),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_core::map::{Grid, Map};
    use f4x_core::wizard::magic::Retort;
    use f4x_core::world::rng::GameRng;
    use f4x_core::world::setting::GameSettings;
    use f4x_core::world::testutil::Table;
    use f4x_def::testdir::{shipped, TestResult};

    const P0: PlayerId = PlayerId(0);

    fn game(edit: impl FnOnce(&mut GameSettings)) -> Table {
        let c = shipped();
        let grass = c
            .terrains
            .id_numbered(4 /* grassland */)
            .expect("the shipped content has grassland");
        let mut settings = GameSettings::default();
        edit(&mut settings);
        let map = Map::new(Grid::new(14, 8, grass), Grid::new(14, 8, grass));
        let world = World::begin_world(settings, c, Default::default(), map, Vec::new());
        let mut w = Table::new(world, GameRng::new(5));
        w.add_player(P0, "W");
        w
    }

    fn preset(books: &[(Realm, u8)], retorts: &[Retort]) -> WizardBuild {
        WizardBuild {
            name: "Test".into(),
            preset: true,
            books: books.iter().copied().collect(),
            retorts: retorts.iter().copied().collect(),
            ..Default::default()
        }
    }

    fn spell_id(w: &World, id: u16) -> f4x_core::rules::SpellId {
        w.content()
            .rules
            .spells
            .id_numbered(id)
            .expect("a shipped spell")
    }

    #[test]
    fn a_computer_wizard_knows_a_spell_of_its_main_realm_and_the_human_does_not() -> TestResult {
        for (books, spell) in [
            (
                vec![(Realm::Nature, 4), (Realm::Life, 2)],
                8, /* sprites */
            ),
            (
                vec![(Realm::Sorcery, 3), (Realm::Chaos, 3)],
                48, /* nagas */
            ),
            (
                vec![(Realm::Chaos, 1), (Realm::Life, 5)],
                128, /* guardian_spirit */
            ),
            (
                vec![(Realm::Death, 2), (Realm::Life, 2)],
                128, /* guardian_spirit */
            ),
            (
                vec![(Realm::Death, 3), (Realm::Life, 2)],
                165, /* ghouls */
            ),
        ] {
            let mut w = game(|s| s.ai.wizards.guaranteed_summoning_spell = true);
            w.create_wizard(P0, &preset(&books, &[]))
                .map_err(|e| format!("{e:?}"))?;
            give_main_realm_spell(&mut w.world, P0, &mut w.rng);
            assert!(
                w.wizard(P0)
                    .ok_or("wizard is missing")?
                    .known()
                    .contains(&spell_id(&w, spell)),
                "{spell}"
            );
        }
        let mut w = game(|_| {});
        w.create_wizard(P0, &preset(&[(Realm::Nature, 1)], &[]))
            .map_err(|e| format!("{e:?}"))?;
        w.set_human(Some(P0));
        give_main_realm_spell(&mut w.world, P0, &mut w.rng);
        assert!(!w
            .wizard(P0)
            .ok_or("wizard is missing")?
            .known()
            .contains(&spell_id(&w, 8 /* sprites */)));
        Ok(())
    }

    #[test]
    fn from_hard_on_a_computer_wizard_may_research_an_uncommon_summoning_spell() -> TestResult {
        for (difficulty, open) in [(2, false), (3, true), (4, true)] {
            let mut w = game(|s| s.basic.difficulty = difficulty);
            w.create_wizard(P0, &preset(&[(Realm::Nature, 1)], &[]))
                .map_err(|e| format!("{e:?}"))?;
            give_main_realm_spell(&mut w.world, P0, &mut w.rng);
            let m = w.wizard(P0).ok_or("wizard is missing")?;
            let basilisk = spell_id(&w, 19 /* basilisk */);
            assert_eq!(m.can_research(basilisk), open, "difficulty {difficulty}");
            assert!(!m.knows(basilisk));
        }
        Ok(())
    }
}
