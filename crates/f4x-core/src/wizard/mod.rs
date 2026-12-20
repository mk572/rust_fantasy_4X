//! Creating a wizard: the pick budget, retort prerequisites and starting spells.
//!
//! The rules: eleven picks buy spell books (one each) and retorts (one each; two for Warlord,
//! Channeler, Divine Power, Famous and Infernal Power; three for Myrran), at most six retorts, and
//! some retorts need books first. A realm with `n` books lets the wizard choose `n - 1` common
//! spells to start with; with eleven (all the picks) it knows all ten common spells and chooses two
//! uncommon and one rare.
//!
//! Tests: `tests/it/c9_wizard.rs` (the making of a wizard); the new game's limits in `f4x-newgame` `c4_pick_rules`.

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
// The most retorts a wizard may be made with is `max_chosen_retorts` of `wizard` in `rules.ron`, the
// picks `creation_picks`; `max_retorts` caps those it has in all.
/// Most books in one realm in the original, and the setting's default
/// (`WizardSettings::max_books_per_realm` is what a game uses).
pub const MAX_BOOKS: u8 = f4x_def::settings::DEFAULT_MAX_BOOKS_PER_REALM;

/// What a wizard is made of, before the game starts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WizardBuild {
    pub name: String,
    /// For the messages that name the wizard (`docs/text.md`).
    pub gender: f4x_def::text::Gender,
    /// Books by realm id.
    pub books: BTreeMap<Realm, u8>,
    pub retorts: BTreeSet<Retort>,
    /// Chosen starting spells; realms with fewer than `books - 1` choices are filled from
    /// the realm's defaults.
    pub spells: Vec<SpellId>,
    /// The banner colour chosen (0 to 4); `None` keeps the player's default.
    pub banner: Option<u8>,
    /// The wizard picture chosen (0 to 13); `None` keeps the player's default. A ready-made
    /// wizard has the picture of its place in the rules' list, which is the original's order.
    pub portrait: Option<u8>,
    /// A ready-made wizard: exempt from the pick budget and retort prerequisites.
    pub preset: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    /// More than eleven picks spent.
    TooManyPicks {
        spent: u8,
    },
    /// Picks left over: a wizard must spend all of them.
    UnspentPicks {
        left: u8,
    },
    TooManyRetorts,
    /// The retort's prerequisites are not met.
    RetortNotAvailable(Retort),
    UnknownRealm(Realm),
    TooManyBooks(Realm),
    /// More books in all realms than the game allows (`max_books_total`).
    TooManyBooksInAll,
    /// A chosen spell is not a common spell of one of the wizard's realms, or too many.
    BadSpell(SpellId),
    Magic(MagicError),
}

/// Picks a retort costs (its row in `retorts.ron`).
pub fn retort_cost(rules: &Rules, retort: Retort) -> u8 {
    rules.retorts.get(retort).cost
}

/// Every retort that can be picked (not a `granted` one), in numeric order: the creation screen, the AI and every loop over the retorts go
/// in this order.
pub fn all_retorts(rules: &Rules) -> impl Iterator<Item = Retort> + '_ {
    rules
        .retorts
        .iter()
        .filter(|(_, d)| !d.granted)
        .map(|(id, _)| id)
}

/// Whether the retort is in a game with heroes and items, or without them (`heroes`).
pub fn retort_in_game(rules: &Rules, retort: Retort, heroes: bool) -> bool {
    heroes || !rules.retorts.get(retort).needs_heroes
}

/// The books a retort needs before it may be picked (its `requires` in `retorts.ron`: the
/// original's `wsa_picklist_start` and the unlocks in its pick screen).
pub fn retort_available(rules: &Rules, retort: Retort, books: &BTreeMap<Realm, u8>) -> bool {
    rules.retorts.get(retort).available(books)
}

/// Whether one of the retorts in `picked` rules `retort` out (`excludes`, either way round).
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
    /// The books in a realm (0 for a realm with none).
    pub fn books_in(&self, realm: Realm) -> u8 {
        self.books.get(&realm).copied().unwrap_or(0)
    }

    /// Take the books above `most` in a realm away. A build that lost some is no longer a
    /// ready-made wizard: its picks have to be spent again under the pick rules. Whether any
    /// were taken.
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

    /// Picks spent on books and retorts.
    pub fn picks_spent(&self, rules: &Rules) -> u8 {
        let books: u8 = self.books.values().sum();
        books
            + self
                .retorts
                .iter()
                .map(|&r| retort_cost(rules, r))
                .sum::<u8>()
    }

    /// Picks still to spend (negative if over budget).
    pub fn picks_left(&self, rules: &Rules) -> i16 {
        i16::from(rules.config.wizard.creation_picks) - i16::from(self.picks_spent(rules))
    }

    /// Spells of a rarity the wizard may choose in a realm: the `chosen` row of the library
    /// table for the realm's books. The rest of what the wizard knows are defaults.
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
    /// Check a build against the pick rules (not the starting spells).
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

    /// Set up `player` as the wizard `build` describes: books, retorts, casting skill and
    /// starting spells (chosen ones first, then defaults, then any common spell).
    pub fn create_wizard(
        &mut self,
        player: PlayerId,
        build: &WizardBuild,
        rng: &mut GameRng,
    ) -> Result<(), BuildError> {
        self.check_wizard_build(build)?;
        // Chosen spells must be of a realm the wizard has books in, and of a rarity and number
        // the books allow.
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
        // Only the picture of a wizard the rules have.
        let wizards = self.content.rules.wizards.defs();
        if let Some(b) = build
            .portrait
            .filter(|&b| wizards.iter().any(|w| entity::portrait_of(w.num) == b))
        {
            self.wizard_set(player, entity::Portrait(b));
        }
        Ok(())
    }

    /// A ready-made wizard from the rules as a build.
    pub fn preset_build(&self, num: u16) -> Option<WizardBuild> {
        let heroes = self.settings.world.heroes_enabled;
        preset_build_of(self.content.rules.wizards.defs(), num, heroes)
    }
}

/// The ready-made wizard `num` of a list of them, as a build for a game with heroes and items
/// or without them (`heroes`). The portrait is its number.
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
