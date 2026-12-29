//! The worlds tests make, for this crate and `f4x-master` (feature `testutil`).

use f4x_core::world::setting::GameSettings;
use f4x_def::testdir::shipped;

use crate::setup::NewGame;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Variant {
    Plain,
    OriginalGenerator,
    NoiseGenerator,
    ExtendTinyIslands,
    NoExtendTinyIslands,
    RoadsAtStart,
    MixNeutralRaces,
    LimitAiRaces,
    AnyAiRaces,
    BanLifeAndDeath,
    NoBanLifeAndDeath,
    RandomisedAiWizards,
    PlainAiWizards,
    OneContinent,
    SmallContinents,
}

pub const VARIANTS: &[Variant] = &[
    Variant::Plain,
    Variant::OriginalGenerator,
    Variant::NoiseGenerator,
    Variant::ExtendTinyIslands,
    Variant::NoExtendTinyIslands,
    Variant::RoadsAtStart,
    Variant::MixNeutralRaces,
    Variant::LimitAiRaces,
    Variant::AnyAiRaces,
    Variant::BanLifeAndDeath,
    Variant::NoBanLifeAndDeath,
    Variant::RandomisedAiWizards,
    Variant::PlainAiWizards,
    Variant::OneContinent,
    Variant::SmallContinents,
];

impl Variant {
    pub fn apply(self, s: &mut GameSettings) {
        match self {
            Variant::Plain => {}
            Variant::OriginalGenerator => s.basic.original_map_generator = true,
            Variant::NoiseGenerator => s.basic.original_map_generator = false,
            Variant::ExtendTinyIslands => s.rules.extend_tiny_islands = true,
            Variant::NoExtendTinyIslands => s.rules.extend_tiny_islands = false,
            Variant::RoadsAtStart => s.rules.roads_at_start = true,
            Variant::MixNeutralRaces => s.rules.mix_neutral_races = true,
            Variant::LimitAiRaces => s.rules.limit_ai_races = true,
            Variant::AnyAiRaces => s.rules.limit_ai_races = false,
            Variant::BanLifeAndDeath => s.rules.ban_life_and_death = true,
            Variant::NoBanLifeAndDeath => s.rules.ban_life_and_death = false,
            Variant::RandomisedAiWizards => s.ai.wizards.randomise = true,
            Variant::PlainAiWizards => s.ai.wizards.randomise = false,
            Variant::OneContinent => {
                s.world.single_continent = true;
                s.world.inland_lakes = false;
            }
            Variant::SmallContinents => {
                s.world.max_continent_percent =
                    *GameSettings::range_of::<u8>("world.max_continent_percent").start();
                s.world.polar_caps = false;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorldCase {
    pub seed: u64,
    pub wizards: u8,
    pub all_ai: bool,
    pub width: u16,
    pub height: u16,
    pub land: u8,
    pub variant: Variant,
}

impl WorldCase {
    pub fn settings(&self) -> GameSettings {
        let mut s = shipped()
            .settings
            .default_game()
            .expect("the shipped content has a default game");
        s.basic.opponents = self.wizards - 1;
        s.basic.map_width = self.width;
        s.basic.map_height = self.height;
        s.basic.land_percent = self.land;
        self.variant.apply(&mut s);
        if s.basic.original_map_generator {
            s.basic.land_percent = s
                .basic
                .land_percent
                .min(f4x_def::settings::ORIGINAL_GENERATOR_MAX_LAND);
        }
        s
    }

    pub fn spec(&self) -> NewGame {
        NewGame {
            seed: self.seed,
            all_ai: self.all_ai,
            settings: self.settings(),
            ..Default::default()
        }
    }
}

pub fn standard() -> WorldCase {
    let s = shipped()
        .settings
        .default_game()
        .expect("the shipped content has a default game");
    WorldCase {
        seed: 1,
        wizards: s.basic.opponents + 1,
        all_ai: true,
        width: s.basic.map_width,
        height: s.basic.map_height,
        land: s.basic.land_percent,
        variant: Variant::Plain,
    }
}

pub fn sizes() -> Vec<(u16, u16)> {
    let (w, h) = (
        f4x_def::settings::GameSettings::range_of::<u16>("basic.map_width"),
        f4x_def::settings::GameSettings::range_of::<u16>("basic.map_height"),
    );
    let std = standard();
    let mut v = vec![
        (std.width, std.height),
        (*w.start(), *h.start()),
        (*w.end(), *h.start()),
        (*w.start(), *h.end()),
        (*w.end(), *h.end()),
    ];
    v.dedup();
    v
}

pub fn most_wizards() -> u8 {
    shipped().settings.max_opponents + 1
}
