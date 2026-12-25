//! Creating a wizard: picks, retorts and starting spells.

pub mod astrology;
pub mod entity;
pub mod fortress;
pub mod magic;
pub(crate) mod magic_command;
pub mod magic_income;
pub(crate) mod magic_world;
pub mod objective;
pub mod retort;
pub mod sheet;

use crate::world::rng::GameRng;
use std::collections::{BTreeMap, BTreeSet};

use crate::player::PlayerId;
use crate::rules::{Rarity, Realm, Rules, SpellId};
use crate::wizard::magic::{MagicError, Retort};
use crate::world::setting::SpellLibraryDef;
use crate::world::World;

pub use f4x_def::settings::PICKS;
pub const MAX_BOOKS: u8 = f4x_def::settings::DEFAULT_MAX_BOOKS_PER_REALM;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WizardBuild {
    pub name: String,
    pub gender: f4x_def::text::Gender,
    pub books: BTreeMap<Realm, u8>,
    pub retorts: BTreeSet<Retort>,
    pub spells: Vec<SpellId>,
    pub banner: Option<u8>,
    pub portrait: Option<u8>,
    pub preset: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    TooManyPicks { spent: u8 },
    UnspentPicks { left: u8 },
    TooManyRetorts,
    RetortNotAvailable(Retort),
    UnknownRealm(Realm),
    TooManyBooks(Realm),
    TooManyBooksInAll,
    BadSpell(SpellId),
    Magic(MagicError),
}

pub fn retort_cost(rules: &Rules, retort: Retort) -> u8 {
    rules.retorts.get(retort).cost
}

pub fn all_retorts(rules: &Rules) -> impl Iterator<Item = Retort> + '_ {
    rules
        .retorts
        .iter()
        .filter(|(_, d)| !d.granted)
        .map(|(id, _)| id)
}

pub fn retort_in_game(rules: &Rules, retort: Retort, heroes: bool) -> bool {
    !rules.retorts.is_off(retort.num()) && (heroes || !rules.retorts.get(retort).needs_heroes)
}

/// `wsa_picklist_start` and the pick screen's unlocks.
pub fn retort_available(rules: &Rules, retort: Retort, books: &BTreeMap<Realm, u8>) -> bool {
    rules.retorts.get(retort).available(books)
}

pub fn retort_excluded(rules: &Rules, retort: Retort, picked: &BTreeSet<Retort>) -> bool {
    let row = rules.retorts.get(retort);
    picked
        .iter()
        .filter(|&&other| other != retort)
        .any(|&other| {
            rules
                .retorts
                .try_get(other)
                .is_some_and(|o| row.excludes.contains(&o.num) || o.excludes.contains(&row.num))
        })
}

impl WizardBuild {
    pub fn books_in(&self, realm: Realm) -> u8 {
        self.books.get(&realm).copied().unwrap_or(0)
    }

    pub fn trim_books(&mut self, most: u8) -> bool {
        let mut cut = false;
        for n in self.books.values_mut().filter(|n| **n > most) {
            *n = most;
            cut = true;
        }
        if cut {
            self.preset = false;
        }
        cut
    }

    pub fn picks_spent(&self, rules: &Rules) -> u8 {
        let books: u8 = self.books.values().sum();
        books
            + self
                .retorts
                .iter()
                .map(|&r| retort_cost(rules, r))
                .sum::<u8>()
    }

    pub fn picks_left(&self, rules: &Rules) -> i16 {
        i16::from(rules.config.wizard.creation_picks) - i16::from(self.picks_spent(rules))
    }

    pub fn spell_choices_of(
        &self,
        library: &SpellLibraryDef,
        realm: Realm,
        rarity: Rarity,
    ) -> usize {
        let row = SpellLibraryDef::row(&library.chosen, self.books_in(realm));
        usize::from(match rarity {
            Rarity::Common => row.common,
            Rarity::Uncommon => row.uncommon,
            Rarity::Rare => row.rare,
            Rarity::VeryRare => row.very_rare,
        })
    }
}

impl World {
    pub fn check_wizard_build(&self, build: &WizardBuild) -> Result<(), BuildError> {
        let most = self.settings.wizards.max_books_per_realm;
        for (&realm, &n) in &build.books {
            if n > 0 && self.content.rules.realms.try_get(realm).is_none() {
                return Err(BuildError::UnknownRealm(realm));
            }
            if n > most {
                return Err(BuildError::TooManyBooks(realm));
            }
        }
        if build.books.values().map(|&n| u16::from(n)).sum::<u16>()
            > u16::from(self.settings.wizards.max_books_total)
        {
            return Err(BuildError::TooManyBooksInAll);
        }
        if build.preset {
            return Ok(());
        }
        if build.retorts.len() > self.content.rules.config.wizard.max_chosen_retorts {
            return Err(BuildError::TooManyRetorts);
        }
        for &r in &build.retorts {
            if !retort_available(&self.content.rules, r, &build.books)
                || retort_excluded(&self.content.rules, r, &build.retorts)
                || !retort_in_game(&self.content.rules, r, self.settings.world.heroes_enabled)
            {
                return Err(BuildError::RetortNotAvailable(r));
            }
        }
        let spent = build.picks_spent(&self.content.rules);
        let picks = self.content.rules.config.wizard.creation_picks;
        if spent > picks {
            return Err(BuildError::TooManyPicks { spent });
        }
        if spent < picks {
            return Err(BuildError::UnspentPicks {
                left: picks - spent,
            });
        }
        Ok(())
    }

    pub fn create_wizard(
        &mut self,
        player: PlayerId,
        build: &WizardBuild,
        rng: &mut GameRng,
    ) -> Result<(), BuildError> {
        self.check_wizard_build(build)?;
        let mut per_realm: BTreeMap<(Option<Realm>, Rarity), Vec<SpellId>> = BTreeMap::new();
        for &s in &build.spells {
            let def = self.content.rules.spells.get(s);
            let realm = Some(def.realm);
            let key = (realm, def.rarity);
            let room = realm.map_or(0, |realm| {
                build.spell_choices_of(&self.content.settings.spell_library, realm, def.rarity)
            });
            let list = per_realm.entry(key).or_default();
            if list.contains(&s) || list.len() >= room {
                return Err(BuildError::BadSpell(s));
            }
            list.push(s);
        }
        let books: Vec<(Realm, u8)> = build.books.iter().map(|(&r, &n)| (r, n)).collect();
        let retorts: Vec<Retort> = build.retorts.iter().copied().collect();
        self.init_wizard(player, &books, &retorts, Some(&build.spells), rng)
            .map_err(BuildError::Magic)?;
        if !build.name.is_empty() {
            self.wizard_set(player, entity::Name(build.name.clone()));
        }
        self.wizard_set(player, build.gender);
        if let Some(b) = build.banner {
            self.wizard_set(
                player,
                entity::Banner(b.min(crate::player::BANNER_CHOICES - 1)),
            );
        }
        let wizards = self.content.rules.wizards.defs();
        if let Some(b) = build
            .portrait
            .filter(|&b| wizards.iter().any(|w| entity::portrait_of(w.num) == b))
        {
            self.wizard_set(player, entity::Portrait(b));
        }
        Ok(())
    }

    pub fn preset_build(&self, num: u16) -> Option<WizardBuild> {
        let heroes = self.settings.world.heroes_enabled;
        preset_build_of(self.content.rules.wizards.defs(), num, heroes)
    }
}

pub fn preset_build_of(
    defs: &[crate::rules::WizardDef],
    num: u16,
    heroes: bool,
) -> Option<WizardBuild> {
    let def = defs.iter().find(|w| w.num == num)?;
    let (books, retorts) = def.loadout(heroes);
    Some(WizardBuild {
        name: String::new(),
        gender: def.gender,
        books: books.iter().copied().collect(),
        retorts: retorts.iter().copied().collect(),
        spells: Vec::new(),
        banner: None,
        portrait: Some(entity::portrait_of(def.num)),
        preset: true,
    })
}
