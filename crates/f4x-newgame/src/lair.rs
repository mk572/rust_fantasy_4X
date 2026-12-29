//! Guards and treasure of the towers, nodes and encounter sites of a new world (the original's
//! `Create_Lair`; differences: `docs/game-flow.md` 12).

use rand::RngExt;
use rand_pcg::Pcg64Mcg;

use crate::mapgen::GenParams;
use crate::place::Placed;
use f4x_core::feature::def::FeatureKind;
use f4x_core::feature::lair::{create, Lair};
use f4x_core::feature::node::Node;
use f4x_core::map::{Map, Plane, Position};
use f4x_def::content::Content;

pub type Guards = Vec<(f4x_core::rules::UnitId, u32)>;

pub fn generate_lairs(
    rng: &mut Pcg64Mcg,
    params: &GenParams,
    map: &Map,
    placed: &Placed,
    nodes: &[(Position, Node)],
    content: &Content,
) -> Vec<(Position, Lair, Guards)> {
    let style = params.lair_style;
    // Patch 1.50's guard scale by difficulty replaces the percent; treasure has no reverse of it.
    let guards = if style.stronger {
        content
            .settings
            .level(params.difficulty)
            .map_or(100, |l| l.stronger_guard_percent)
    } else {
        i32::from(params.lair_guard_percent)
    };
    let treasure = i32::from(params.lair_treasure_percent);
    let magic = i32::try_from(content.rules.config.magic_percent(params.magic_strength))
        .unwrap_or(i32::MAX);
    let mut lairs: Vec<(Position, Lair, Guards)> = Vec::new();
    let mut seen_towers: Vec<(u32, u32)> = Vec::new();
    for plane in Plane::all() {
        for y in 0..map.height() {
            for x in 0..map.width() {
                let Some(def) = placed
                    .get(plane, x as i32, y as i32)
                    .and_then(|f| content.features.try_get(f))
                else {
                    continue;
                };
                if def.kind != FeatureKind::Tower || seen_towers.contains(&(x, y)) {
                    continue;
                }
                seen_towers.push((x, y));
                let budget = create::tower_budget(rng, content, style)
                    * i32::from(params.tower_guard_percent)
                    / 100;
                let (lair, guards) = create::create(
                    rng,
                    content,
                    Plane::Arcanus,
                    create::SiteType::Tower,
                    None,
                    budget,
                    guards,
                    treasure,
                    style,
                );
                lairs.push((
                    Position {
                        plane: Plane::Arcanus,
                        x,
                        y,
                    },
                    lair,
                    guards,
                ));
            }
        }
    }
    for (pos, node) in nodes {
        let budget = create::node_budget(rng, content, pos.plane, i32::from(node.power), magic);
        let (lair, guards) = create::create(
            rng,
            content,
            pos.plane,
            create::SiteType::Node(node.realm),
            None,
            budget,
            guards,
            treasure,
            style,
        );
        lairs.push((*pos, lair, guards));
    }
    let mut sites = Vec::new();
    for plane in Plane::all() {
        for y in 0..map.height() {
            for x in 0..map.width() {
                let Some(def) = placed
                    .get(plane, x as i32, y as i32)
                    .and_then(|f| content.features.try_get(f))
                else {
                    continue;
                };
                if def.kind == FeatureKind::Encounter {
                    sites.push((plane, x, y, def));
                }
            }
        }
    }
    let mut order: Vec<usize> = (0..sites.len()).collect();
    for i in (1..order.len()).rev() {
        order.swap(i, rng.random_range(0..=i));
    }
    let strong_count = (params.strong_sites as usize).min(sites.len());
    let strong: Vec<bool> = {
        let mut flags = vec![false; sites.len()];
        for &i in &order[..strong_count] {
            flags[i] = true;
        }
        flags
    };
    for (i, &(plane, x, y, def)) in sites.iter().enumerate() {
        let percent = if strong[i] {
            params.strong_guard_percent
        } else {
            params.weak_guard_percent
        };
        let budget =
            create::site_budget(rng, content, plane, strong[i], style) * i32::from(percent) / 100;
        let (lair, guards) = create::create(
            rng,
            content,
            plane,
            create::site_type(def),
            None,
            budget,
            guards,
            treasure,
            style,
        );
        lairs.push((Position { plane, x, y }, lair, guards));
    }
    lairs
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_core::map::{Grid, Map};
    use f4x_def::testdir::{shipped, TestResult};
    fn stream(seed: u64) -> rand_pcg::Pcg64Mcg {
        <rand_pcg::Pcg64Mcg as rand::SeedableRng>::seed_from_u64(seed)
    }

    fn grass_map(c: &Content, w: u32, h: u32) -> Map {
        let grass = c
            .terrains
            .id_numbered(4 /* grassland */)
            .expect("the shipped content has grassland");
        Map::new(Grid::new(w, h, grass), Grid::new(w, h, grass))
    }

    #[test]
    fn every_site_gets_a_lair_and_a_tower_has_one_for_both_planes() -> TestResult {
        let c = shipped();
        let map = grass_map(c, 24, 14);
        let mut placed = Placed::new(24, 14);
        let id = |n: u16| c.features.id_numbered(n).expect("id_numbered succeeds");
        placed.set(Plane::Arcanus, 3, 3, id(21 /* tower */));
        placed.set(Plane::Myrror, 3, 3, id(21 /* tower */));
        placed.set(Plane::Arcanus, 8, 5, id(13 /* monster_lair */));
        placed.set(Plane::Myrror, 9, 5, id(13 /* monster_lair */));
        placed.set(Plane::Myrror, 12, 9, id(13 /* monster_lair */));
        let params = GenParams::default();
        let lairs = generate_lairs(&mut stream(11), &params, &map, &placed, &[], c);
        assert_eq!(lairs.len(), 1 + 3, "one tower, three encounter sites");
        assert!(lairs.iter().all(|(_, l, _)| l.intact));
        let towers: Vec<_> = lairs
            .iter()
            .filter(|(p, ..)| (p.x, p.y) == (3, 3))
            .collect();
        assert_eq!(towers.len(), 1);
        assert_eq!(towers[0].0.plane, Plane::Arcanus);
        assert!(towers[0].1.special >= 1, "a tower always holds a spell");
        let again = generate_lairs(&mut stream(11), &params, &map, &placed, &[], c);
        assert_eq!(again, lairs);
        let other = generate_lairs(&mut stream(12), &params, &map, &placed, &[], c);
        assert_ne!(other, lairs);
        Ok(())
    }

    #[test]
    fn the_patch_switches_change_the_guards_and_the_treasure_of_a_new_world() {
        use f4x_core::rules::lair::LairStyle;
        let c = shipped();
        let map = grass_map(c, 24, 14);
        let mut placed = Placed::new(24, 14);
        let id = |n: u16| c.features.id_numbered(n).expect("id_numbered succeeds");
        for (i, plane) in Plane::all().enumerate() {
            for k in 0..10u32 {
                placed.set(plane, 1 + k, 1 + 4 * i as u32, id(13 /* monster_lair */));
            }
        }
        let make = |style: LairStyle, guard_percent: u16, treasure_percent: u16| {
            let params = GenParams {
                strong_sites: 10,
                weak_sites: 10,
                difficulty: 3,
                lair_guard_percent: guard_percent,
                lair_treasure_percent: treasure_percent,
                lair_style: style,
                ..GenParams::default()
            };
            generate_lairs(&mut stream(5), &params, &map, &placed, &[], c)
        };
        let guards = |lairs: &[(Position, Lair, Guards)]| {
            lairs
                .iter()
                .flat_map(|(_, _, g)| g.iter().map(|&(_, n)| n))
                .sum::<u32>()
        };
        let treasure = |lairs: &[(Position, Lair, Guards)]| {
            lairs
                .iter()
                .map(|(_, l, _)| l.gold + l.mana + l.items.iter().sum::<u32>())
                .sum::<u32>()
        };
        let original = make(LairStyle::default(), 100, 100);
        let stronger = make(
            LairStyle {
                stronger: true,
                treasure: false,
                no_heroes: false,
                ..Default::default()
            },
            25,
            100,
        );
        assert!(
            guards(&stronger) > guards(&original),
            "stronger budgets, whatever the setting says"
        );
        assert_eq!(
            stronger,
            make(
                LairStyle {
                    stronger: true,
                    treasure: false,
                    no_heroes: false,
                    ..Default::default()
                },
                300,
                100
            ),
            "the percent of the setting is not read"
        );
        let patch_treasure = make(
            LairStyle {
                stronger: false,
                treasure: true,
                no_heroes: false,
                ..Default::default()
            },
            100,
            100,
        );
        assert_eq!(
            patch_treasure,
            make(
                LairStyle {
                    stronger: false,
                    treasure: true,
                    no_heroes: false,
                    ..Default::default()
                },
                100,
                400
            ),
            "the treasure percent is not read"
        );
        assert_ne!(treasure(&patch_treasure), treasure(&original));
        assert_ne!(
            original,
            make(LairStyle::default(), 100, 400),
            "the original reads it"
        );
    }
}
