//! Class 3 (`docs/f4x-newgame-test-design.md`): the generated world keeps its placement rules,
//! re-derived without calling the placement code.

use crate::support::*;
use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::{Plane, Position};
use f4x_def::content::Content;
use f4x_def::feature::FeatureKind;
use f4x_newgame::mapgen::{GenParams, Generated};

struct Site<'a> {
    at: Position,
    kind: FeatureKind,
    p: &'a f4x_core::feature::entity::Placement,
}

fn class_at(g: &Generated, c: &Content, plane: Plane, x: u32, y: u32) -> Option<TerrainClass> {
    let id = g.map.plane(plane).get(x as i32, y as i32)?;
    Some(c.terrains.get(id)?.class)
}

pub fn map_problems(g: &Generated, c: &Content, p: &GenParams, count_rules: bool) -> Vec<String> {
    let mut bad = Vec::new();
    let (width, h) = (g.map.width(), g.map.height());
    let mut say = |rule: &str, what: String| bad.push(format!("{rule}: {what}"));

    if (width, h) != (p.width, p.height) {
        say("size", format!("{width}x{h} for {}x{}", p.width, p.height));
    }
    for plane in Plane::all() {
        let grid = g.map.plane(plane);
        if (grid.width(), grid.height()) != (width, h) {
            say("size", format!("{plane:?} has another size"));
        }
        for y in 0..h {
            for x in 0..width {
                if class_at(g, c, plane, x, y).is_none() {
                    say("terrain", format!("{plane:?} ({x},{y}) is no terrain"));
                }
            }
        }
    }

    let sites: Vec<Site> = g
        .placements
        .iter()
        .filter_map(|pl| {
            let kind = c.features.try_get(pl.feature)?.kind;
            Some(Site {
                at: pl.at,
                kind,
                p: pl,
            })
        })
        .collect();
    if sites.len() != g.placements.len() {
        say(
            "feature",
            "a placement names a feature that is not there".into(),
        );
    }
    // Land is added after placing by the island setting and the original's islands.
    let grown = p.extend_tiny_islands || p.original_generator;
    let of_kind = |k: FeatureKind| sites.iter().filter(move |s| s.kind == k);

    let mut seen = std::collections::BTreeSet::new();
    for s in &sites {
        let (plane, x, y) = (s.at.plane, s.at.x, s.at.y);
        if x >= width || y >= h {
            say("on-map", format!("{:?} at {x},{y}", s.kind));
            continue;
        }
        if class_at(g, c, plane, x, y) == Some(TerrainClass::Ocean) {
            say("on-land", format!("{:?} at {plane:?} {x},{y}", s.kind));
        }
        if !seen.insert((plane.index(), x, y)) {
            say(
                "one-per-square",
                format!("two features at {plane:?} {x},{y}"),
            );
        }
        if s.kind == FeatureKind::Tower && plane != Plane::Arcanus {
            say("tower-once", format!("a tower entity on Myrror at {x},{y}"));
        }
        if s.kind == FeatureKind::Tower
            && class_at(g, c, Plane::Myrror, x, y) == Some(TerrainClass::Ocean)
        {
            say(
                "on-land",
                format!("tower at {x},{y} on Myrror is in the sea"),
            );
        }
    }

    let towers: Vec<(u32, u32)> = of_kind(FeatureKind::Tower)
        .map(|s| (s.at.x, s.at.y))
        .collect();
    for (i, &a) in towers.iter().enumerate() {
        if a.1 < map_rules().pole_margin || a.1 >= h.saturating_sub(map_rules().pole_margin) {
            say("tower-pole", format!("tower at {a:?} is in the polar rows"));
        }
        for &b in &towers[i + 1..] {
            if dist_sq(width, a, b) < map_rules().tower_spacing * map_rules().tower_spacing {
                say("tower-spacing", format!("towers at {a:?} and {b:?}"));
            }
        }
    }
    if count_rules {
        let want = usize::from(p.tower_count);
        if towers.len() > want {
            say("tower-count", format!("{} towers for {want}", towers.len()));
        }
        if towers.len() < want {
            let free = (map_rules().pole_margin..h.saturating_sub(map_rules().pole_margin))
                .flat_map(|y| (0..width).map(move |x| (x, y)))
                .find(|&sq| {
                    towers.iter().all(|&t| {
                        dist_sq(width, t, sq)
                            >= map_rules().tower_spacing * map_rules().tower_spacing
                    })
                });
            if let Some(sq) = free {
                say(
                    "tower-count",
                    format!("{} towers for {want}, and {sq:?} was free", towers.len()),
                );
            }
        }
    }

    for s in of_kind(FeatureKind::Node) {
        let (plane, x, y) = (s.at.plane, s.at.x, s.at.y);
        let def = c.features.try_get(s.p.feature).expect("a node feature");
        let want = def.realm.and_then(TerrainClass::of_node_realm);
        if want.is_none() || class_at(g, c, plane, x, y) != want {
            say(
                "node-terrain",
                format!(
                    "node at {plane:?} {x},{y} stands on {:?}",
                    class_at(g, c, plane, x, y)
                ),
            );
        }
        if g.map.plane(plane).has_river(x as i32, y as i32) {
            say("node-river", format!("a river under the node at {x},{y}"));
        }
        if y < map_rules().pole_margin || y >= h.saturating_sub(map_rules().pole_margin) {
            say("node-pole", format!("node at {x},{y}"));
        }
        for &t in &towers {
            if dist_sq(width, t, (x, y)) < map_rules().node_spacing * map_rules().node_spacing {
                say("node-spacing", format!("node {x},{y} near the tower {t:?}"));
            }
        }
        for o in of_kind(FeatureKind::Node) {
            if o.at != s.at
                && o.at.plane == plane
                && dist_sq(width, (o.at.x, o.at.y), (x, y))
                    < map_rules().node_spacing * map_rules().node_spacing
            {
                say(
                    "node-spacing",
                    format!("nodes {x},{y} and {},{}", o.at.x, o.at.y),
                );
            }
        }
        let Some(node) = &s.p.node else {
            say("node-record", format!("no node record at {x},{y}"));
            continue;
        };
        if Some(node.realm) != def.realm {
            say(
                "node-record",
                format!("the realm of the node at {x},{y} differs"),
            );
        }
        if node.power == 0 {
            say("node-power", format!("node at {x},{y} has no power"));
        }
        let mut aura = node.aura.clone();
        let squares = aura.len();
        aura.sort_unstable();
        aura.dedup();
        if aura.len() != squares {
            say("aura", format!("a square twice in the aura of {x},{y}"));
        }
        if !aura.contains(&(x, y)) {
            say("aura", format!("the aura of {x},{y} lacks its own square"));
        }
        if squares > usize::from(node.power) {
            say(
                "aura",
                format!("{squares} squares for power {}", node.power),
            );
        }
        for &(ax, ay) in &aura {
            if ax >= width
                || ay >= h
                || chebyshev(width, (ax, ay), (x, y)) > map_rules().node_aura_reach as u32
            {
                say("aura", format!("the aura of {x},{y} reaches {ax},{ay}"));
            }
        }
    }
    if count_rules {
        for plane in Plane::all() {
            let n = of_kind(FeatureKind::Node)
                .filter(|s| s.at.plane == plane)
                .count();
            let want = usize::from(p.planes[plane.index()].node_count);
            if n > want {
                say("node-count", format!("{n} nodes on {plane:?} for {want}"));
            }
            // Not asked where islands are built out: that land was sea when the nodes were placed.
            if n < want && !grown {
                if let Some((x, y)) = free_node_square(g, c, plane, &sites) {
                    say(
                        "node-count",
                        format!("{n} nodes on {plane:?} for {want}, and {x},{y} was free"),
                    );
                }
            }
        }
    }

    let every: Vec<&Site> = sites
        .iter()
        .filter(|s| {
            matches!(
                s.kind,
                FeatureKind::Tower | FeatureKind::Node | FeatureKind::Encounter
            )
        })
        .collect();
    for s in of_kind(FeatureKind::Encounter) {
        let at = (s.at.x, s.at.y);
        if at.1 < map_rules().site_margin || at.1 >= h.saturating_sub(map_rules().site_margin) {
            say("site-margin", format!("site at {at:?}"));
        }
        for o in &every {
            if o.at != s.at && chebyshev(width, (o.at.x, o.at.y), at) < map_rules().site_spacing {
                say("site-spacing", format!("site {at:?} near {:?}", o.kind));
            }
        }
        if s.p.lair.is_none() {
            say("lair", format!("the site at {at:?} has no lair"));
        }
    }
    if count_rules {
        let n = of_kind(FeatureKind::Encounter).count();
        let want = (p.strong_sites + p.weak_sites) as usize;
        if n > want {
            say("site-count", format!("{n} sites for {want}"));
        }
        if n < want && !grown {
            if let Some((plane, x, y)) = free_site_square(g, c, &sites) {
                say(
                    "site-count",
                    format!("{n} sites for {want}, and {plane:?} {x},{y} was free"),
                );
            }
        }
    }

    for s in &sites {
        let has_lair = s.p.lair.is_some();
        let needs = matches!(
            s.kind,
            FeatureKind::Tower | FeatureKind::Node | FeatureKind::Encounter
        );
        if has_lair != needs {
            say(
                "lair",
                format!("{:?} at {:?}: lair is {has_lair}", s.kind, s.at),
            );
        }
        if s.p.node.is_some() != (s.kind == FeatureKind::Node) {
            say("node-record", format!("{:?} at {:?}", s.kind, s.at));
        }
    }

    for plane in Plane::all() {
        let grid = g.map.plane(plane);
        for y in 0..h {
            for x in 0..width {
                let Some(m) = grid.mineral(x as i32, y as i32) else {
                    continue;
                };
                let Some(def) = c.features.try_get(m) else {
                    say("mineral", format!("{plane:?} {x},{y} names no feature"));
                    continue;
                };
                if def.kind != FeatureKind::Mineral {
                    say("mineral", format!("{:?} is in the mineral layer", def.kind));
                }
                match class_at(g, c, plane, x, y) {
                    Some(TerrainClass::Ocean) | None => {
                        say("mineral-land", format!("{plane:?} {x},{y} in the sea"))
                    }
                    Some(class) => {
                        if !c
                            .features
                            .weighted(
                                FeatureKind::Mineral,
                                class,
                                plane,
                                c.rules.config.mineral_level(1),
                            )
                            .iter()
                            .any(|(f, _)| *f == m)
                            && !(class == TerrainClass::Tundra
                                && c.rules.config.ore_blocks.as_ref().is_some_and(|b| {
                                    b.tundra_game.is_some() && b.wild_game == m.num()
                                }))
                        {
                            say(
                                "mineral-allowed",
                                format!("{} on {class:?} of {plane:?}", def.id),
                            );
                        }
                    }
                }
                let under = sites.iter().any(|s| {
                    (s.at.x, s.at.y) == (x, y)
                        && (s.at.plane == plane || s.kind == FeatureKind::Tower)
                });
                if under {
                    say(
                        "mineral-under",
                        format!("{plane:?} {x},{y} is under a feature"),
                    );
                }
            }
        }
    }

    for plane in Plane::all() {
        let grid = g.map.plane(plane);
        for y in 0..h {
            for x in 0..width {
                let (xi, yi) = (x as i32, y as i32);
                if grid.has_river(xi, yi)
                    && class_at(g, c, plane, x, y) == Some(TerrainClass::Ocean)
                    && !grid.is_lake(xi, yi)
                {
                    say("river", format!("{plane:?} {x},{y} runs on open sea"));
                }
                if grid.is_lake(xi, yi) {
                    for (ox, oy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let n = grid.get(grid.wrap_x(xi + ox) as i32, yi + oy);
                        let water = n
                            .and_then(|t| c.terrains.get(t))
                            .is_some_and(|d| d.class == TerrainClass::Ocean)
                            && !grid.is_lake(grid.wrap_x(xi + ox) as i32, yi + oy);
                        if water {
                            say("lake", format!("{plane:?} {x},{y} touches the sea"));
                        }
                    }
                }
            }
        }
        // The original's desert walks may paint a pole row (ReMoM `MAPGEN.c`).
        for y in [0, h - 1].into_iter().filter(|_| !p.original_generator) {
            for x in 0..width {
                let class = class_at(g, c, plane, x, y);
                if !matches!(class, Some(TerrainClass::Tundra | TerrainClass::Ocean)) {
                    say("pole", format!("{plane:?} {x},{y} is {class:?}"));
                }
            }
        }
    }
    bad
}

fn free_node_square(
    g: &Generated,
    c: &Content,
    plane: Plane,
    sites: &[Site],
) -> Option<(u32, u32)> {
    let (width, h) = (g.map.width(), g.map.height());
    for y in map_rules().pole_margin..h.saturating_sub(map_rules().pole_margin) {
        for x in 0..width {
            if matches!(
                class_at(g, c, plane, x, y),
                Some(TerrainClass::Ocean) | None
            ) {
                continue;
            }
            let blocked = sites.iter().any(|s| {
                let on_it = (s.at.x, s.at.y) == (x, y)
                    && (s.at.plane == plane || s.kind == FeatureKind::Tower);
                let too_near = (s.kind == FeatureKind::Tower
                    || (s.kind == FeatureKind::Node && s.at.plane == plane))
                    && dist_sq(width, (s.at.x, s.at.y), (x, y))
                        < map_rules().node_spacing * map_rules().node_spacing;
                (on_it && s.kind != FeatureKind::Encounter) || too_near
            });
            if !blocked {
                return Some((x, y));
            }
        }
    }
    None
}

fn free_site_square(g: &Generated, c: &Content, sites: &[Site]) -> Option<(Plane, u32, u32)> {
    let (width, h) = (g.map.width(), g.map.height());
    for plane in Plane::all() {
        for y in map_rules().site_margin..h.saturating_sub(map_rules().site_margin) {
            for x in 0..width {
                let Some(class) = class_at(g, c, plane, x, y).filter(|&k| k != TerrainClass::Ocean)
                else {
                    continue;
                };
                if c.features
                    .weighted(FeatureKind::Encounter, class, plane, 0)
                    .is_empty()
                {
                    continue;
                }
                let blocked = sites.iter().any(|s| {
                    matches!(
                        s.kind,
                        FeatureKind::Tower | FeatureKind::Node | FeatureKind::Encounter
                    ) && chebyshev(width, (s.at.x, s.at.y), (x, y)) < map_rules().site_spacing
                });
                let taken = sites.iter().any(|s| {
                    (s.at.x, s.at.y) == (x, y)
                        && (s.at.plane == plane || s.kind == FeatureKind::Tower)
                });
                if !blocked && !taken {
                    return Some((plane, x, y));
                }
            }
        }
    }
    None
}

fn tag(problems: &[String], rule: &str) -> bool {
    problems.iter().any(|p| p.starts_with(&format!("{rule}:")))
}

fn report(case: WorldCase, problems: &[String]) -> String {
    format!("{case:?}\n  {}", problems.join("\n  "))
}

#[test]
fn every_world_of_the_matrix_keeps_the_placement_rules() {
    let mut failures = Vec::new();
    for case in worlds() {
        let g = generated(case);
        let problems = map_problems(&g, content(), &params(case), true);
        if !problems.is_empty() {
            failures.push(report(case, &problems));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn standard_map() -> Generated {
    (*generated(standard())).clone()
}

fn problems_of(g: &Generated) -> Vec<String> {
    map_problems(g, content(), &params(standard()), true)
}

#[test]
fn the_standard_world_has_no_problem_to_start_from() {
    assert_eq!(problems_of(&standard_map()), Vec::<String>::new());
}

fn first(g: &Generated, kind: FeatureKind) -> usize {
    g.placements
        .iter()
        .position(|p| {
            content()
                .features
                .try_get(p.feature)
                .is_some_and(|d| d.kind == kind)
        })
        .unwrap_or_else(|| panic!("the standard map has no {kind:?}"))
}

fn ocean(g: &Generated, plane: Plane) -> (u32, u32) {
    let grid = g.map.plane(plane);
    for y in 0..grid.height() {
        for x in 0..grid.width() {
            if class_at(g, content(), plane, x, y) == Some(TerrainClass::Ocean) {
                return (x, y);
            }
        }
    }
    panic!("no sea on {plane:?}");
}

#[test]
fn a_tower_in_the_sea_is_found() {
    let mut g = standard_map();
    let i = first(&g, FeatureKind::Tower);
    let (x, y) = ocean(&g, Plane::Arcanus);
    g.placements[i].at = Position {
        plane: Plane::Arcanus,
        x,
        y,
    };
    assert!(tag(&problems_of(&g), "on-land"), "{:?}", problems_of(&g));
}

#[test]
fn two_towers_side_by_side_are_found() {
    let mut g = standard_map();
    let t: Vec<usize> = (0..g.placements.len())
        .filter(|&i| {
            content()
                .features
                .try_get(g.placements[i].feature)
                .is_some_and(|d| d.kind == FeatureKind::Tower)
        })
        .collect();
    let at = g.placements[t[0]].at;
    g.placements[t[1]].at = Position { x: at.x + 1, ..at };
    assert!(tag(&problems_of(&g), "tower-spacing"));
}

#[test]
fn a_tower_in_the_polar_rows_is_found() {
    let mut g = standard_map();
    let i = first(&g, FeatureKind::Tower);
    g.placements[i].at.y = 0;
    assert!(tag(&problems_of(&g), "tower-pole"));
}

#[test]
fn a_node_on_a_tower_is_found() {
    let mut g = standard_map();
    let (n, t) = (first(&g, FeatureKind::Node), first(&g, FeatureKind::Tower));
    let at = g.placements[t].at;
    g.placements[n].at = Position {
        plane: g.placements[n].at.plane,
        ..at
    };
    assert!(tag(&problems_of(&g), "node-spacing"));
}

#[test]
fn a_node_on_the_wrong_ground_is_found() {
    let mut g = standard_map();
    let n = first(&g, FeatureKind::Node);
    let at = g.placements[n].at;
    let other = content()
        .terrains
        .first_of_class(TerrainClass::Grassland, at.plane)
        .expect("grassland");
    g.map.plane_mut(at.plane).set(at.x, at.y, other);
    assert!(tag(&problems_of(&g), "node-terrain"));
}

#[test]
fn a_node_without_its_own_square_in_the_aura_is_found() {
    let mut g = standard_map();
    let n = first(&g, FeatureKind::Node);
    let own = (g.placements[n].at.x, g.placements[n].at.y);
    let node = g.placements[n].node.as_mut().expect("a node record");
    node.aura.retain(|&s| s != own);
    assert!(tag(&problems_of(&g), "aura"));
}

#[test]
fn an_aura_off_the_map_is_found() {
    let mut g = standard_map();
    let n = first(&g, FeatureKind::Node);
    let h = g.map.height();
    g.placements[n]
        .node
        .as_mut()
        .expect("a node record")
        .aura
        .push((0, h + 5));
    assert!(tag(&problems_of(&g), "aura"));
}

#[test]
fn a_site_on_the_margin_is_found() {
    let mut g = standard_map();
    let s = first(&g, FeatureKind::Encounter);
    g.placements[s].at.y = 0;
    assert!(tag(&problems_of(&g), "site-margin"));
}

#[test]
fn a_site_without_a_lair_is_found() {
    let mut g = standard_map();
    let s = first(&g, FeatureKind::Encounter);
    g.placements[s].lair = None;
    assert!(tag(&problems_of(&g), "lair"));
}

#[test]
fn a_mineral_under_a_feature_is_found() {
    let mut g = standard_map();
    let n = first(&g, FeatureKind::Node);
    let at = g.placements[n].at;
    let mineral = (0..content().features.defs().len() as u16)
        .map(f4x_core::map::FeatureId::new)
        .find(|&f| {
            content()
                .features
                .try_get(f)
                .is_some_and(|d| d.kind == FeatureKind::Mineral)
        })
        .expect("a mineral kind");
    g.map
        .plane_mut(at.plane)
        .set_mineral(at.x, at.y, Some(mineral));
    assert!(tag(&problems_of(&g), "mineral-under"));
}

#[test]
fn a_mineral_in_the_sea_is_found() {
    let mut g = standard_map();
    let (x, y) = ocean(&g, Plane::Arcanus);
    let mineral = (0..content().features.defs().len() as u16)
        .map(f4x_core::map::FeatureId::new)
        .find(|&f| {
            content()
                .features
                .try_get(f)
                .is_some_and(|d| d.kind == FeatureKind::Mineral)
        })
        .expect("a mineral kind");
    g.map
        .plane_mut(Plane::Arcanus)
        .set_mineral(x, y, Some(mineral));
    assert!(tag(&problems_of(&g), "mineral-land"));
}

#[test]
fn a_missing_tower_is_found_by_the_count() {
    let mut g = standard_map();
    let i = first(&g, FeatureKind::Tower);
    g.placements.remove(i);
    assert!(tag(&problems_of(&g), "tower-count"));
}

#[test]
fn a_river_in_the_sea_is_found() {
    let mut g = standard_map();
    let (x, y) = ocean(&g, Plane::Myrror);
    g.map.plane_mut(Plane::Myrror).set_river(x, y, true);
    assert!(tag(&problems_of(&g), "river"));
}

#[test]
fn a_pole_of_grass_is_found() {
    let case = WorldCase {
        variant: Variant::NoiseGenerator,
        ..standard()
    };
    let mut g = (*generated(case)).clone();
    let grass = content()
        .terrains
        .first_of_class(TerrainClass::Grassland, Plane::Arcanus)
        .expect("grassland");
    g.map.plane_mut(Plane::Arcanus).set(3, 0, grass);
    let problems = map_problems(&g, content(), &params(case), true);
    assert!(tag(&problems, "pole"));
}

use f4x_newgame::mapgen::land_percent;

#[test]
fn the_land_is_the_share_asked_for_or_a_little_more() {
    let mut failures = Vec::new();
    for case in worlds() {
        let g = generated(case);
        for plane in Plane::all() {
            let got = land_percent(g.map.plane(plane), &content().terrains);
            let asked = u32::from(case.settings().basic.land_percent);
            if got + 1 < asked {
                failures.push(format!("{case:?} {plane:?}: {got}% for {asked}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn more_land_asked_for_is_more_land_made() {
    let share = |variant, land| {
        let case = WorldCase {
            land,
            variant,
            seed: 5,
            ..standard()
        };
        land_percent(
            generated(case).map.plane(Plane::Arcanus),
            &content().terrains,
        )
    };
    let noise: Vec<u32> = [10, 30, 60, 90, 99]
        .map(|l| share(Variant::NoiseGenerator, l))
        .into();
    assert!(noise.windows(2).all(|p| p[0] < p[1]), "{noise:?}");
    let most = f4x_def::settings::ORIGINAL_GENERATOR_MAX_LAND;
    let original: Vec<u32> = [10, 20, 30, most]
        .map(|l| share(Variant::OriginalGenerator, l))
        .into();
    assert!(original.windows(2).all(|p| p[0] < p[1]), "{original:?}");
}

#[test]
fn the_two_planes_are_not_the_same_land() {
    for case in worlds()
        .into_iter()
        .filter(|case| case.width * case.height >= 45 * 30)
    {
        let g = generated(case);
        let (a, b) = (g.map.plane(Plane::Arcanus), g.map.plane(Plane::Myrror));
        let is_land = |grid: &f4x_core::map::Grid, x, y| {
            class_at_grid(grid, x, y) != Some(TerrainClass::Ocean)
        };
        let same = (0..a.height())
            .flat_map(|y| (0..a.width()).map(move |x| (x, y)))
            .all(|(x, y)| is_land(a, x, y) == is_land(b, x, y));
        assert!(!same, "{case:?}: both planes have the same coast");
    }
}

fn class_at_grid(grid: &f4x_core::map::Grid, x: u32, y: u32) -> Option<TerrainClass> {
    Some(content().terrains.get(grid.get(x as i32, y as i32)?)?.class)
}

#[test]
fn the_minerals_are_the_share_of_the_land_the_settings_ask_for() {
    let c = content();
    for case in worlds().into_iter().filter(|case| {
        !matches!(
            case.variant,
            Variant::OriginalGenerator | Variant::ExtendTinyIslands
        ) && !params(*case).extend_tiny_islands
    }) {
        let g = generated(case);
        let p = params(case);
        for plane in Plane::all() {
            let grid = g.map.plane(plane);
            let minerals = (0..grid.height())
                .flat_map(|y| (0..grid.width()).map(move |x| (x, y)))
                .filter(|&(x, y)| grid.mineral(x as i32, y as i32).is_some())
                .count();
            let free = (0..grid.height())
                .flat_map(|y| (0..grid.width()).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    let class = class_at_grid(grid, x, y);
                    let occupied = g.placements.iter().any(|s| {
                        (s.at.x, s.at.y) == (x, y)
                            && (s.at.plane == plane
                                || c.features
                                    .try_get(s.feature)
                                    .is_some_and(|d| d.kind == FeatureKind::Tower))
                    });
                    !occupied
                        && class.is_some_and(|k| {
                            k != TerrainClass::Ocean
                                && !c
                                    .features
                                    .weighted(
                                        FeatureKind::Mineral,
                                        k,
                                        plane,
                                        c.rules.config.mineral_level(1),
                                    )
                                    .is_empty()
                        })
                })
                .count();
            let share = usize::from(p.planes[plane.index()].mineral_percent);
            assert_eq!(minerals, free * share / 100, "{case:?} {plane:?}");
        }
    }
}

#[test]
fn every_node_kind_has_its_share_of_the_nodes() {
    let c = content();
    for case in worlds().into_iter().filter(|case| case.land >= 30) {
        let g = generated(case);
        let p = params(case);
        let want: usize = p.planes.iter().map(|x| usize::from(x.node_count)).sum();
        let mut by_kind = std::collections::BTreeMap::new();
        for s in &g.placements {
            if c.features
                .try_get(s.feature)
                .is_some_and(|d| d.kind == FeatureKind::Node)
            {
                *by_kind.entry(s.feature.num()).or_insert(0usize) += 1;
            }
        }
        let have: usize = by_kind.values().sum();
        if have < want {
            continue;
        }
        let (min, max) = (
            by_kind.values().min().copied().unwrap_or(0),
            by_kind.values().max().copied().unwrap_or(0),
        );
        assert!(max - min <= 1, "{case:?}: {by_kind:?}");
    }
}

#[test]
fn nodes_of_myrror_are_stronger_than_nodes_of_arcanus_on_the_whole() {
    let (mut arcanus, mut myrror) = ((0usize, 0usize), (0usize, 0usize));
    for case in worlds() {
        for s in &generated(case).placements {
            if let Some(n) = &s.node {
                let side = if s.at.plane == Plane::Arcanus {
                    &mut arcanus
                } else {
                    &mut myrror
                };
                side.0 += usize::from(n.power);
                side.1 += 1;
            }
        }
    }
    assert!(arcanus.1 > 0 && myrror.1 > 0);
    assert!(
        myrror.0 * arcanus.1 > arcanus.0 * myrror.1,
        "{arcanus:?} {myrror:?}"
    );
}

#[test]
fn the_setting_scales_the_guards_of_the_sites() {
    let guards = |percent: u16| -> usize {
        let mut s = standard().settings();
        s.world.lair_guard_percent = percent;
        s.rules.stronger_lairs = false;
        let g = f4x_newgame::mapgen::generate(3, &f4x_newgame::setup::gen_params(&s), content())
            .expect("a map");
        g.placements
            .iter()
            .filter(|p| p.lair.is_some())
            .map(|p| p.guards.iter().map(|&(_, n)| n as usize).sum::<usize>())
            .sum()
    };
    let normal_percent = standard().settings().world.lair_guard_percent;
    let (none, normal, most) = (
        guards(0),
        guards(normal_percent),
        guards(normal_percent * 2),
    );
    assert_eq!(none, 0, "no guards at 0 percent");
    assert!(none < normal && normal < most, "{none} {normal} {most}");
}

#[test]
fn rivers_and_lakes_exist_on_the_standard_map() {
    let g = generated(standard());
    let count = |f: &dyn Fn(&f4x_core::map::Grid, i32, i32) -> bool| -> usize {
        Plane::all()
            .map(|plane| {
                let grid = g.map.plane(plane);
                (0..grid.height() as i32)
                    .flat_map(|y| (0..grid.width() as i32).map(move |x| (x, y)))
                    .filter(|&(x, y)| f(grid, x, y))
                    .count()
            })
            .sum()
    };
    assert!(count(&|g, x, y| g.has_river(x, y)) > 0, "no river");
    assert!(count(&|g, x, y| g.is_lake(x, y)) > 0, "no lake");
}

#[test]
fn every_mineral_kind_a_plane_allows_is_made_on_it_somewhere_in_the_matrix() {
    let c = content();
    let mut made = std::collections::BTreeSet::new();
    for case in worlds() {
        let g = generated(case);
        for plane in Plane::all() {
            let grid = g.map.plane(plane);
            for y in 0..grid.height() {
                for x in 0..grid.width() {
                    if let Some(m) = grid.mineral(x as i32, y as i32) {
                        made.insert((plane.index(), m.num()));
                    }
                }
            }
        }
    }
    for plane in Plane::all() {
        let allowed: std::collections::BTreeSet<u16> = c
            .terrains
            .defs()
            .iter()
            .map(|d| d.class)
            .flat_map(|k| {
                c.features.weighted(
                    FeatureKind::Mineral,
                    k,
                    plane,
                    c.rules.config.mineral_level(1),
                )
            })
            .map(|(f, _)| f.num())
            .collect();
        assert!(!allowed.is_empty());
        for f in allowed {
            assert!(
                made.contains(&(plane.index(), f)),
                "{plane:?}: feature {f} never made"
            );
        }
    }
}

#[test]
fn every_size_the_settings_allow_makes_a_map_that_keeps_the_rules() {
    let std = standard();
    let (ws, hs) = (
        f4x_def::settings::GameSettings::range_of::<u16>("basic.map_width"),
        f4x_def::settings::GameSettings::range_of::<u16>("basic.map_height"),
    );
    for width in ws.clone().step_by(7).chain([*ws.end()]) {
        for height in hs.clone().step_by(7).chain([*hs.end()]) {
            let case = WorldCase {
                width,
                height,
                seed: 9,
                ..std
            };
            let problems = map_problems(&generated(case), content(), &params(case), true);
            assert!(problems.is_empty(), "{case:?}: {problems:?}");
        }
    }
}

#[test]
fn a_mod_that_rolls_minerals_in_blocks_keeps_the_placement_rules_and_never_rolls_more_than_it_may()
{
    let content = with_mod("warlord");
    let blocks = content
        .rules
        .config
        .ore_blocks
        .clone()
        .expect("the mod rolls its minerals in blocks");
    let level = content.rules.config.mineral_level(1);
    for seed in [1, 2, 3, 0xDEAD_BEEF] {
        let case = WorldCase { seed, ..standard() };
        let mut settings = content
            .settings
            .default_game()
            .unwrap_or_else(|| case.settings());
        settings.basic.opponents = case.settings().basic.opponents;
        let p = f4x_newgame::setup::gen_params(&settings);
        let g = f4x_newgame::mapgen::generate(seed, &p, &content)
            .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        assert_eq!(
            map_problems(&g, &content, &p, true),
            Vec::<String>::new(),
            "seed {seed}"
        );
        for plane in Plane::all() {
            let grid = g.map.plane(plane);
            let blocks_across = grid.width().div_ceil(blocks.block);
            let blocks_down = grid.height().div_ceil(blocks.block);
            let rate = blocks.rolls[plane.index()][usize::from(level)];
            let most = blocks_across * blocks_down * rate.div_ceil(100);
            let on_tundra = |x: u32, y: u32| {
                grid.get(x as i32, y as i32)
                    .and_then(|t| content.terrains.get(t))
                    .is_some_and(|t| t.class == TerrainClass::Tundra)
            };
            let ores = (0..grid.height())
                .flat_map(|y| (0..grid.width()).map(move |x| (x, y)))
                .filter(|&(x, y)| grid.mineral(x as i32, y as i32).is_some())
                .filter(|&(x, y)| blocks.tundra_game.is_none() || !on_tundra(x, y))
                .count() as u32;
            assert!(
                ores > 0 && ores <= most,
                "seed {seed} {plane:?}: {ores} of at most {most}"
            );
        }
    }
}

#[test]
fn wild_game_roams_the_tundra_of_a_mod_that_puts_it_there_more_of_it_in_a_rough_climate() {
    let content = with_mod("warlord");
    let config = &content.rules.config;
    let blocks = config
        .ore_blocks
        .clone()
        .expect("the mod rolls its minerals");
    let (percent, rim) = blocks.tundra_game.expect("wild game on tundra");
    for climate in 0..config.climate_level_count() as u8 {
        let share = percent * config.climate(climate).tundra_game_percent.unwrap_or(100) / 100;
        let (mut open, mut game) = (0u32, 0u32);
        for seed in 0..24 {
            let mut settings = content.settings.default_game().expect("a default game");
            settings.world.climate = climate;
            let p = f4x_newgame::setup::gen_params(&settings);
            let g = f4x_newgame::mapgen::generate(seed, &p, &content)
                .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
            for plane in Plane::all() {
                let grid = g.map.plane(plane);
                for y in rim..grid.height() - rim {
                    for x in 0..grid.width() {
                        let class = grid
                            .get(x as i32, y as i32)
                            .and_then(|t| content.terrains.get(t))
                            .map(|t| t.class);
                        if class != Some(TerrainClass::Tundra) {
                            continue;
                        }
                        open += 1;
                        let ore = grid.mineral(x as i32, y as i32);
                        game += u32::from(ore.is_some_and(|m| m.num() == blocks.wild_game));
                    }
                }
            }
        }
        if open < 400 {
            continue;
        }
        let (low, high) = (open * share / 250, open * share / 40);
        assert!(
            (low..=high).contains(&game),
            "climate {climate}: {game} of {open} squares have wild game, not about {share}%"
        );
    }
}
