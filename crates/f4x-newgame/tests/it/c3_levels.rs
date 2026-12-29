//! Class 3: what a level of the mineral and climate settings changes.

use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::Plane;
use f4x_def::content::Content;
use f4x_newgame::mapgen::{generate, GenParams, Generated};

use crate::support::with_mod;

const SEEDS: std::ops::RangeInclusive<u64> = 1..=6;

fn levels(content: &Content) -> (u8, u8) {
    let config = &content.rules.config;
    (
        u8::try_from(config.mineral_level_count()).expect("a few levels"),
        u8::try_from(config.climate_level_count()).expect("a few levels"),
    )
}

fn make(content: &Content, seed: u64, mineral: u8, climate: u8, original: bool) -> Generated {
    let params = GenParams {
        mineral_level: mineral,
        climates: [climate; 2],
        original_generator: original,
        ..GenParams::default()
    };
    generate(seed, &params, content).unwrap_or_else(|e| panic!("seed {seed}: {e}"))
}

fn tiles(g: &Generated, content: &Content, class: TerrainClass) -> usize {
    Plane::all()
        .map(|plane| {
            let grid = g.map.plane(plane);
            (0..grid.height())
                .flat_map(|y| (0..grid.width()).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    grid.get(x as i32, y as i32)
                        .and_then(|t| content.terrains.get(t))
                        .is_some_and(|d| d.class == class)
                })
                .count()
        })
        .sum()
}

fn rivers(g: &Generated) -> usize {
    Plane::all()
        .map(|plane| {
            let grid = g.map.plane(plane);
            (0..grid.height())
                .flat_map(|y| (0..grid.width()).map(move |x| (x, y)))
                .filter(|&(x, y)| grid.has_river(x as i32, y as i32))
                .count()
        })
        .sum()
}

fn minerals(g: &Generated) -> usize {
    Plane::all()
        .map(|plane| {
            let grid = g.map.plane(plane);
            (0..grid.height())
                .flat_map(|y| (0..grid.width()).map(move |x| (x, y)))
                .filter(|&(x, y)| grid.mineral(x as i32, y as i32).is_some())
                .count()
        })
        .sum()
}

#[test]
fn a_richer_level_of_the_mineral_setting_makes_more_minerals() {
    let content = with_mod("caster_of_magic");
    let config = &content.rules.config;
    let (count, _) = levels(&content);
    assert!(count > 1, "the mod has levels of the setting");
    let total = |level: u8| -> usize {
        SEEDS
            .map(|seed| minerals(&make(&content, seed, level, 1, false)))
            .sum()
    };
    for a in 0..count {
        for b in 0..count {
            if config.mineral_amount(a) < config.mineral_amount(b) {
                assert!(
                    total(a) < total(b),
                    "level {a} ({}%) has fewer minerals than level {b} ({}%)",
                    config.mineral_amount(a),
                    config.mineral_amount(b)
                );
            }
        }
    }
}

#[test]
fn every_mineral_lies_where_a_rule_for_the_level_or_a_bonus_of_it_says() {
    let content = with_mod("caster_of_magic");
    let config = &content.rules.config;
    let (count, _) = levels(&content);
    for level in 0..count {
        for seed in SEEDS {
            let g = make(&content, seed, level, 1, false);
            for plane in Plane::all() {
                let grid = g.map.plane(plane);
                for y in 0..grid.height() {
                    for x in 0..grid.width() {
                        let Some(found) = grid.mineral(x as i32, y as i32) else {
                            continue;
                        };
                        let class = grid
                            .get(x as i32, y as i32)
                            .and_then(|t| content.terrains.get(t))
                            .map(|d| d.class)
                            .expect("land");
                        let by_rule = content
                            .features
                            .weighted(
                                f4x_core::feature::def::FeatureKind::Mineral,
                                class,
                                plane,
                                config.mineral_level(level),
                            )
                            .iter()
                            .any(|(f, _)| *f == found);
                        let by_bonus = config.mineral_bonus.iter().any(|b| {
                            b.feature == found.num()
                                && b.terrain.contains(&class)
                                && b.planes.contains(&plane)
                        });
                        assert!(
                            by_rule || by_bonus,
                            "level {level}, seed {seed}: a mineral {} on {class:?} of {plane:?}",
                            found.num()
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn the_climate_setting_changes_the_deserts_the_swamps_and_the_rivers() {
    let content = with_mod("caster_of_magic");
    let config = &content.rules.config;
    let (_, count) = levels(&content);
    assert!(count > 1, "the mod has levels of the setting");
    for original in [false, true] {
        let total = |level: u8, of: &dyn Fn(&Generated) -> usize| -> usize {
            SEEDS
                .map(|seed| of(&make(&content, seed, 1, level, original)))
                .sum()
        };
        let deserts = |g: &Generated| tiles(g, &content, TerrainClass::Desert);
        let swamps = |g: &Generated| tiles(g, &content, TerrainClass::Swamp);
        for a in 0..count {
            for b in 0..count {
                let (x, y) = (config.climate(a), config.climate(b));
                let at = format!("original generator {original}, levels {a} and {b}");
                if x.desert_percent < y.desert_percent {
                    assert!(total(a, &deserts) < total(b, &deserts), "deserts, {at}");
                }
                if x.swamp_percent < y.swamp_percent {
                    assert!(total(a, &swamps) < total(b, &swamps), "swamps, {at}");
                }
                if x.river_percent < y.river_percent {
                    assert!(total(a, &rivers) < total(b, &rivers), "rivers, {at}");
                }
            }
        }
    }
}

#[test]
fn a_content_with_one_level_leaves_the_settings_without_effect() {
    let mut content = f4x_def::testdir::shipped().copy_to_change();
    content.rules.config.mineral_amount_percent.clear();
    content.rules.config.climates.clear();
    let content = &content;
    assert_eq!(levels(content), (1, 1));
    for seed in SEEDS {
        let fair = make(content, seed, 1, 1, false);
        let other = make(content, seed, 2, 0, false);
        assert!(
            fair.map == other.map,
            "seed {seed}: the settings changed a map of a content that has no levels"
        );
    }
}

#[test]
fn a_climate_lifts_the_land_and_carries_the_tundra_as_its_setting_says() {
    let content = with_mod("warlord");
    let config = &content.rules.config;
    let (_, count) = levels(&content);
    let mut compared = 0;
    for original in [false, true] {
        let total = |level: u8, class: TerrainClass| -> usize {
            SEEDS
                .map(|seed| tiles(&make(&content, seed, 1, level, original), &content, class))
                .sum()
        };
        let plain = f4x_def::rules::Climate::normal();
        let fair = (0..count)
            .find(|&l| config.climate(l) == plain)
            .expect("a normal climate");
        for level in 0..count {
            let climate = config.climate(level);
            let at = format!("original generator {original}, climate {}", climate.id);
            if climate.more_mountains_percent > plain.more_mountains_percent {
                let class = TerrainClass::Mountains;
                assert!(total(level, class) > total(fair, class), "{at}");
                compared += 1;
            }
            if climate.tundra_reach_percent > plain.tundra_reach_percent {
                let class = TerrainClass::Tundra;
                assert!(total(level, class) > total(fair, class), "{at}");
                compared += 1;
            }
        }
    }
    assert!(compared > 0, "a climate with other hills or tundra");
}

#[test]
fn a_new_world_has_wild_volcanoes_where_its_climate_has_them() {
    use f4x_newgame::setup::{new_game, NewGame};
    let content = with_mod("warlord");
    let (_, count) = levels(&content);
    let mut seen = 0;
    for level in 0..count {
        let mut spec = NewGame::with_wizards(2);
        spec.settings.world.climate = level;
        let (world, _) = new_game(&content, &spec).expect("a game");
        let volcanoes = world.economy().volcanoes();
        let climate = content.rules.config.climate(level);
        assert_eq!(
            !volcanoes.is_empty(),
            climate.volcano_percent > 0,
            "{}",
            climate.id
        );
        assert_eq!(
            world.is_land_frozen(f4x_core::map::Plane::Arcanus),
            climate.frozen,
            "{}",
            climate.id
        );
        for (_, owner) in volcanoes {
            assert!(world.wizard(owner).is_none(), "a wild volcano has a wizard");
            seen += 1;
        }
    }
    assert!(seen > 0, "a climate with volcanoes");
}

#[test]
fn the_bonus_minerals_can_be_switched_off_and_nothing_else_changes() {
    for name in ["caster_of_magic", "caster_of_magic_2", "warlord"] {
        let content = with_mod(name);
        let config = &content.rules.config;
        assert!(!config.mineral_bonus.is_empty(), "{name} has the rule");
        let (count, _) = levels(&content);
        let mut turned = 0;
        for level in 0..count {
            for seed in SEEDS {
                let made = |bonus: bool| {
                    let params = GenParams {
                        mineral_level: level,
                        mineral_bonus: bonus,
                        original_generator: false,
                        ..GenParams::default()
                    };
                    generate(seed, &params, &content).expect("a map")
                };
                let (with, without) = (made(true), made(false));
                for plane in Plane::all() {
                    let (a, b) = (with.map.plane(plane), without.map.plane(plane));
                    for y in 0..a.height() as i32 {
                        for x in 0..a.width() as i32 {
                            let (new, old) = (a.mineral(x, y), b.mineral(x, y));
                            assert_eq!(a.get(x, y), b.get(x, y));
                            if new == old {
                                continue;
                            }
                            turned += 1;
                            let by_rule = config.mineral_bonus.iter().any(|r| {
                                new.is_some_and(|f| f.num() == r.feature)
                                    && r.planes.contains(&plane)
                            });
                            assert!(by_rule && old.is_some(), "{name}, seed {seed}: {new:?}");
                        }
                    }
                }
            }
        }
        assert!(turned > 0, "{name}: the bonus did nothing");
    }
}

#[test]
fn a_new_game_takes_the_bonus_minerals_from_its_setting() {
    for bonus in [false, true] {
        let mut settings = f4x_def::settings::GameSettings::default();
        settings.world.mineral_bonus = bonus;
        let params = f4x_newgame::setup::gen_params(&settings);
        assert_eq!(params.mineral_bonus, bonus);
    }
}
