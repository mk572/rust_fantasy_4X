//! Developer tooling: content validation and map preview.
//!
//! Tests: in the modules that have logic apart from files and the console (`art`, `audio`,
//! `image`, `lbx`, `map_art`, `metrics`, `refile`, `screens`, `versus`); this file only dispatches
//! to them and prints, and `soak`, `console_cmd` and `cache` are run by hand (`f4x-tools soak`).

mod cache;
mod console_cmd;
mod contestant;
mod duel;
mod estimate;
mod hero_duel;
mod ladder;
mod metrics;
mod modcmd;
mod queries;
mod reference;
mod report;
mod soak;
mod spell_duel;
mod spell_values;
#[cfg(test)]
mod testutil;
mod versus;
mod world_methods;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::Plane;
use f4x_def::content::Content;
use f4x_def::feature::FeatureKind;
use f4x_newgame::mapgen::{generate, GenParams};

const USAGE: &str = "usage:
  f4x-tools validate [content-dir] [--mod DIR]...
                                              check content files (default: content); with --mod, the mods
                                              (in load order, the last wins) are laid over them and the
                                              issues of the merged result, and the fields two mods set, are told
  f4x-tools mod hooks                          the Rust hooks a spell's Custom effect may name, with their arguments
  f4x-tools mod new <id> [--in DIR]           make the folder of a new mod with a manifest (default: mods)
  f4x-tools mapgen <seed> [width height] [land%] [content-dir]
                                              print both planes as ASCII
  f4x-tools mapgen-stats [runs] [content-dir] count tiles, rivers, lakes, landmasses and features over
                                              many maps (seeds 1..=runs, default 100, standard size) made
                                              by our generator and by the original's, as a table
  f4x-tools start-stats [runs] [content-dir]  neutral cities and fortress distances of whole new games
                                              (seeds 1..=runs, default 100, 3 wizards, standard size)
                                              with our rules and with the original's, as a table
  f4x-tools console [--seed N] [--load FILE] [--content DIR] [--access readonly|play|full] [--script FILE]
                                              run the game from text commands (stdin, or the script)
  f4x-tools soak [--seeds A..B] [--turns N] [--players 2..5] [--every N] [--refused-log FILE|--no-refused-log]
                                              AI wizards play whole games and report; --events adds
                                              a line on the random events; the casts per spell
                                              and the spells never cast are always printed; with
                                              every refused command goes to --refused-log FILE (default
                                              soak-out/refused-TIME.tsv; --no-refused-log: none; TSV, with why
                                              in the last column; scripts/refused_summary.py groups it);
                                              --snapshots-every N --out DIR saves the game every N turns
                                              (--no-heroes: without heroes and items; --no-lairs:
                                              without lairs and roaming monsters)
  f4x-tools queries --from SAVE [--player N] [--repeat N]
                                              time the game queries the client asks for in every frame
                                              on a saved game (task 476)
  f4x-tools spell-values --from SAVE [--from SAVE ...]
                                              every overland spell as each AI wizard of a saved game
                                              weighs it now: kind, known, score, lifetime mana (task 879)
  f4x-tools soak-versus [--seeds A..B] [--turns N] [--players 2..5] [--snapshots-every N] [--out DIR]
                                              the AI under work against the frozen reference (scripts/fork_ai.py):
                                              four games a seed (ref only, new in each half of the seats, new only)
  f4x-tools duel pairs|teams|ladder [--units N,..] [--seeds N] [--battles N] [--csv FILE]
                                              real battles between shipped units, played by the battle AI, with the
                                              rules' invariants checked and the win rate of each unit (task 655)
  f4x-tools soak-diff SNAPSHOT_A SNAPSHOT_B   show how two saved games differ
  f4x-tools world-methods                      methods on World per file of f4x-core, and the files over the guideline
                                              (a report, not a test)";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("validate") if args[1..].iter().any(|a| a == "--mod") => {
            modcmd::parse_validate(&args[1..])
                .and_then(|(c, mods, anyway)| modcmd::validate_mods(c.as_deref(), &mods, anyway))
                .map(|said| print!("{said}"))
        }
        Some("validate") => validate(args.get(1)),
        Some("mod") => mod_command(&args[1..]),
        Some("mapgen") => mapgen(&args[1..]),
        Some("mapgen-stats") => mapgen_stats(&args[1..]),
        Some("start-stats") => start_stats(&args[1..]),
        Some("console") => console_cmd::run(&args[1..]),
        Some("world-methods") => world_methods::run(&args[1..]),
        Some("soak") => soak::run(&args[1..]),
        Some("queries") => queries::run(&args[1..]),
        Some("spell-values") => spell_values::run(&args[1..]),
        Some("soak-versus") => versus::run(&args[1..]),
        Some("duel") => duel::run(&args[1..]),
        Some("soak-diff") => versus::diff(&args[1..]),
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::FAILURE
        }
    }
}

/// The content in `dir` (default `content`), over the committed `content/` for any file it lacks.
fn content(dir: Option<&String>) -> Result<Content, String> {
    let dir = dir.map_or_else(|| PathBuf::from(f4x_def::SHIPPED_CONTENT), PathBuf::from);
    f4x_def::load::load_content_layers(&[&dir, Path::new(f4x_def::SHIPPED_CONTENT)])
        .map_err(|e| e.to_string())
}

fn validate(dir: Option<&String>) -> Result<(), String> {
    let c = content(dir)?;
    println!("terrain.ron: ok ({} definitions)", c.terrains.defs().len());
    println!("features.ron: ok ({} definitions)", c.features.defs().len());
    let r = &c.rules;
    println!(
        "rules: ok ({} races, {} units, {} abilities, {} buildings, {} realms, {} spells, {} items, {} level paths)",
        r.races.len(),
        r.units.len(),
        r.abilities.len(),
        r.buildings.len(),
        r.realms.len(),
        r.spells.len(),
        r.items.len(),
        r.level_paths.len()
    );
    Ok(())
}

fn mod_command(args: &[String]) -> Result<(), String> {
    match args {
        [new, id] if new == "new" => report_new(PathBuf::from("mods"), id),
        [new, id, flag, root] if new == "new" && flag == "--in" => {
            report_new(PathBuf::from(root), id)
        }
        [hooks] if hooks == "hooks" => {
            print!("{}", modcmd::hooks());
            Ok(())
        }
        _ => Err(USAGE.to_string()),
    }
}

fn report_new(root: PathBuf, id: &str) -> Result<(), String> {
    let dir = modcmd::new_mod(&root, id)?;
    println!("made {}", dir.display());
    Ok(())
}

fn mapgen(args: &[String]) -> Result<(), String> {
    let num = |i: usize, name: &str| -> Result<Option<u64>, String> {
        args.get(i)
            .map(|s| {
                s.parse()
                    .map_err(|_| format!("{name} must be a number, got {s:?}\n{USAGE}"))
            })
            .transpose()
    };
    let seed = num(0, "seed")?.ok_or(USAGE)?;
    let d = GenParams::default();
    let params = GenParams {
        width: num(1, "width")?.map_or(d.width, |v| v as u32),
        height: num(2, "height")?.map_or(d.height, |v| v as u32),
        land_percent: num(3, "land%")?.map_or(d.land_percent, |v| v.min(255) as u8),
        ..d
    };
    let c = content(args.get(4))?;
    let generated = generate(seed, &params, &c).map_err(|e| e.to_string())?;
    let (map, placements) = (generated.map, generated.placements);
    for plane in Plane::all() {
        println!("{plane:?}");
        let grid = map.plane(plane);
        for y in 0..grid.height() as i32 {
            let row: String = (0..grid.width() as i32)
                .map(|x| tile_glyph(&c, grid, &placements, plane, x, y))
                .collect();
            println!("{row}");
        }
        println!();
    }
    Ok(())
}

/// Counts of one generated map, summed over both planes.
fn map_counts(c: &Content, g: &f4x_newgame::mapgen::Generated) -> BTreeMap<String, f64> {
    let mut n: BTreeMap<String, f64> = BTreeMap::new();
    let mut add = |k: String, v: f64| *n.entry(k).or_default() += v;
    for plane in Plane::all() {
        let grid = g.map.plane(plane);
        let (width, h) = (grid.width() as i32, grid.height() as i32);
        let land = |x: i32, y: i32| {
            grid.get(x, y)
                .and_then(|t| c.terrains.get(t))
                .is_some_and(|d| d.class != TerrainClass::Ocean)
        };
        for y in 0..h {
            for x in 0..width {
                let class = grid
                    .get(x, y)
                    .and_then(|t| c.terrains.get(t))
                    .map(|d| d.class);
                if let Some(class) = class {
                    add(format!("tiles: {class:?}"), 1.0);
                }
                if let Some(m) = grid.mineral(x, y).and_then(|f| c.features.try_get(f)) {
                    add(format!("mineral: {}", m.id), 1.0);
                }
                add("rivers".into(), f64::from(u8::from(grid.has_river(x, y))));
                add("lakes".into(), f64::from(u8::from(grid.is_lake(x, y))));
            }
        }
        // Landmasses: 8-connected land, x wrapping.
        let mut seen = vec![false; (width * h) as usize];
        let (mut count, mut largest, mut total) = (0.0, 0.0f64, 0.0);
        for y in 0..h {
            for x in 0..width {
                if seen[(y * width + x) as usize] || !land(x, y) {
                    continue;
                }
                count += 1.0;
                let (mut size, mut stack) = (0.0, vec![(x, y)]);
                seen[(y * width + x) as usize] = true;
                while let Some((cx, cy)) = stack.pop() {
                    size += 1.0;
                    for (dx, dy) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
                        let (nx, ny) = ((cx + dx).rem_euclid(width), cy + dy);
                        if (0..h).contains(&ny) && land(nx, ny) && !seen[(ny * width + nx) as usize]
                        {
                            seen[(ny * width + nx) as usize] = true;
                            stack.push((nx, ny));
                        }
                    }
                }
                largest = largest.max(size);
                total += size;
            }
        }
        add("landmasses".into(), count);
        add(
            "largest landmass, % of land (mean of planes)".into(),
            50.0 * largest / total.max(1.0),
        );
    }
    for p in &g.placements {
        if let Some(d) = c.features.try_get(p.feature) {
            add(format!("{:?}: {}", d.kind, d.id), 1.0);
        }
    }
    n
}

/// Both generators over seeds `1..=runs`, standard size, as a markdown table of per-map means.
fn mapgen_stats(args: &[String]) -> Result<(), String> {
    let runs: u64 = match args.first() {
        Some(s) => s
            .parse()
            .map_err(|_| format!("runs must be a number\n{USAGE}"))?,
        None => 100,
    };
    let c = content(args.get(1))?;
    let mut means = Vec::new();
    for original_generator in [false, true] {
        let params = GenParams {
            original_generator,
            ..GenParams::default()
        };
        let mut sum: BTreeMap<String, f64> = BTreeMap::new();
        for seed in 1..=runs {
            let g = generate(seed, &params, &c).map_err(|e| e.to_string())?;
            for (k, v) in map_counts(&c, &g) {
                *sum.entry(k).or_default() += v / runs as f64;
            }
        }
        means.push(sum);
    }
    println!("Means per map (both planes, {runs} maps of 60 by 40 each; ours = noise, original = random walks)\n");
    println!("| count | ours | original | ours vs original |");
    println!("|---|---:|---:|---:|");
    let keys: std::collections::BTreeSet<_> =
        means.iter().flat_map(|m| m.keys().cloned()).collect();
    for k in keys {
        let (a, b) = (
            means[0].get(&k).copied().unwrap_or(0.0),
            means[1].get(&k).copied().unwrap_or(0.0),
        );
        let diff = if b == 0.0 {
            "n/a".to_string()
        } else {
            format!("{:+.0}%", 100.0 * (a - b) / b)
        };
        println!("| {k} | {a:.1} | {b:.1} | {diff} |");
    }
    Ok(())
}

/// New games with `original_map_generator` off and on: the neutral cities each plane gets (the
/// original's target is 15) and how far apart the wizards' fortresses stand.
fn start_stats(args: &[String]) -> Result<(), String> {
    use f4x_newgame::setup::{new_game, NewGame};
    let runs: u64 = match args.first() {
        Some(s) => s
            .parse()
            .map_err(|_| format!("runs must be a number\n{USAGE}"))?,
        None => 100,
    };
    let c = content(args.get(1))?;
    println!("{runs} games of 3 wizards on 60 by 40 maps\n");
    println!("| | ours | original |");
    println!("|---|---:|---:|");
    let mut rows: Vec<[f64; 2]> = vec![[0.0; 2]; 6];
    for (col, original) in [false, true].into_iter().enumerate() {
        for seed in 1..=runs {
            let mut spec = NewGame::with_wizards(3);
            spec.seed = seed;
            spec.settings.basic.original_map_generator = original;
            let (w, _) = new_game(&c, &spec)?;
            let cities = w.economy().cities();
            let mut per_plane = [0.0; 2];
            let mut forts = Vec::new();
            for (_, city, at) in &cities {
                if w.is_neutral_player(city.owner) {
                    per_plane[at.plane.index()] += 1.0;
                } else {
                    forts.push(*at);
                }
            }
            let mut nearest = f64::MAX;
            for (i, a) in forts.iter().enumerate() {
                for b in &forts[i + 1..] {
                    if a.plane == b.plane {
                        let dx = a.x.abs_diff(b.x);
                        let d = dx.min(60 - dx).max(a.y.abs_diff(b.y));
                        nearest = nearest.min(f64::from(d));
                    }
                }
            }
            let n = runs as f64;
            rows[0][col] += per_plane[0] / n;
            rows[1][col] += per_plane[1] / n;
            rows[2][col] += f64::from(u8::from(per_plane[0] >= 15.0)) * 100.0 / n;
            rows[3][col] += f64::from(u8::from(per_plane[1] >= 15.0)) * 100.0 / n;
            if nearest < f64::MAX {
                rows[4][col] += nearest / n;
            }
            rows[5][col] += f64::from(u8::from(nearest < 10.0)) * 100.0 / n;
        }
    }
    let names = [
        "neutral cities, Arcanus (target 15)",
        "neutral cities, Myrror (target 15)",
        "% of games with all 15 on Arcanus",
        "% of games with all 15 on Myrror",
        "nearest two fortresses on a plane (squares)",
        "% of games with fortresses under 10 apart",
    ];
    for (name, r) in names.iter().zip(&rows) {
        println!("| {name} | {:.1} | {:.1} |", r[0], r[1]);
    }
    Ok(())
}

/// Features win over terrain: `T` tower, `N` node, `!` encounter site, `*` mineral.
fn tile_glyph(
    c: &Content,
    grid: &f4x_core::map::Grid,
    placements: &[f4x_core::feature::entity::Placement],
    plane: Plane,
    x: i32,
    y: i32,
) -> char {
    // A tower stands on both planes, though it is placed on Arcanus.
    let placed = placements.iter().find(|p| {
        let tower = c
            .features
            .try_get(p.feature)
            .is_some_and(|d| d.kind == FeatureKind::Tower);
        (p.at.plane == plane || tower) && p.at.x as i32 == x && p.at.y as i32 == y
    });
    let feature = placed
        .map(|p| p.feature)
        .or_else(|| grid.mineral(x, y))
        .and_then(|f| c.features.try_get(f));
    match feature.map(|f| f.kind) {
        Some(FeatureKind::Tower) => 'T',
        Some(FeatureKind::Node) => 'N',
        Some(FeatureKind::Encounter) => '!',
        Some(FeatureKind::Mineral) => '*',
        None => glyph(
            grid.get(x, y)
                .and_then(|t| c.terrains.get(t))
                .map(|d| d.class),
        ),
    }
}

fn glyph(class: Option<TerrainClass>) -> char {
    match class {
        Some(TerrainClass::Ocean) => '~',
        Some(TerrainClass::Grassland) => '.',
        Some(TerrainClass::Forest) => 'f',
        Some(TerrainClass::Hills) => 'h',
        Some(TerrainClass::Mountains) => '^',
        Some(TerrainClass::Swamp) => 's',
        Some(TerrainClass::Desert) => 'd',
        Some(TerrainClass::Tundra) => 't',
        Some(TerrainClass::SorceryNode | TerrainClass::NatureNode | TerrainClass::ChaosNode) => 'N',
        None => '?',
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::shipped;
    use f4x_core::map::Grid;

    /// The 8-connected land of a plane with x wrapping, counted another way than the tool does it:
    /// by joining the squares that touch (union-find). Gives the number of landmasses, the land
    /// squares and the size of the largest landmass.
    fn landmasses(c: &Content, grid: &Grid) -> (f64, f64, f64) {
        let (w, h) = (grid.width() as i32, grid.height() as i32);
        let is_land = |x: i32, y: i32| {
            grid.get(x, y)
                .and_then(|t| c.terrains.get(t))
                .is_some_and(|d| d.class != TerrainClass::Ocean)
        };
        let mut parent: Vec<usize> = (0..(w * h) as usize).collect();
        fn root(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        for y in 0..h {
            for x in 0..w {
                if !is_land(x, y) {
                    continue;
                }
                for (dx, dy) in [(1, 0), (-1, 1), (0, 1), (1, 1)] {
                    let (nx, ny) = ((x + dx).rem_euclid(w), y + dy);
                    if ny < h && is_land(nx, ny) {
                        let a = root(&mut parent, (y * w + x) as usize);
                        let b = root(&mut parent, (ny * w + nx) as usize);
                        parent[a] = b;
                    }
                }
            }
        }
        let mut sizes: BTreeMap<usize, f64> = BTreeMap::new();
        for y in 0..h {
            for x in 0..w {
                if is_land(x, y) {
                    *sizes
                        .entry(root(&mut parent, (y * w + x) as usize))
                        .or_default() += 1.0;
                }
            }
        }
        let land: f64 = sizes.values().sum();
        let largest = sizes.values().copied().fold(0.0, f64::max);
        (sizes.len() as f64, land, largest)
    }

    fn total(n: &BTreeMap<String, f64>, prefix: &str) -> f64 {
        n.iter()
            .filter(|(k, _)| k.starts_with(prefix))
            .map(|(_, v)| v)
            .sum()
    }

    #[test]
    fn the_counts_of_a_generated_map_are_what_the_map_holds() {
        let c = shipped();
        for seed in [3, 11] {
            let g = generate(seed, &GenParams::default(), c).expect("a map");
            let n = map_counts(c, &g);
            let (mut squares, mut rivers, mut lakes, mut minerals) = (0.0, 0.0, 0.0, 0.0);
            let (mut masses, mut largest_share) = (0.0, 0.0);
            for plane in Plane::all() {
                let grid = g.map.plane(plane);
                for y in 0..grid.height() as i32 {
                    for x in 0..grid.width() as i32 {
                        squares += 1.0;
                        rivers += f64::from(u8::from(grid.has_river(x, y)));
                        lakes += f64::from(u8::from(grid.is_lake(x, y)));
                        minerals += f64::from(u8::from(
                            grid.mineral(x, y)
                                .and_then(|f| c.features.try_get(f))
                                .is_some(),
                        ));
                    }
                }
                let (count, land, largest) = landmasses(c, grid);
                masses += count;
                largest_share += 50.0 * largest / land.max(1.0);
            }
            assert_eq!(
                total(&n, "tiles: "),
                squares,
                "seed {seed}: a count per square"
            );
            assert_eq!(n["rivers"], rivers, "seed {seed}");
            assert_eq!(n["lakes"], lakes, "seed {seed}");
            assert_eq!(total(&n, "mineral: "), minerals, "seed {seed}");
            assert_eq!(n["landmasses"], masses, "seed {seed}");
            let share = n["largest landmass, % of land (mean of planes)"];
            assert!(
                (share - largest_share).abs() < 1e-9,
                "seed {seed}: {share} against {largest_share}"
            );
            let placed = g
                .placements
                .iter()
                .filter(|p| c.features.try_get(p.feature).is_some())
                .count() as f64;
            let kinds = ["Tower: ", "Node: ", "Encounter: ", "Mineral: "];
            let counted: f64 = kinds.iter().map(|k| total(&n, k)).sum();
            assert_eq!(counted, placed, "seed {seed}: a count per placement");
        }
    }

    #[test]
    fn a_tile_class_is_counted_under_its_own_name() {
        let c = shipped();
        let g = generate(5, &GenParams::default(), c).expect("a map");
        let n = map_counts(c, &g);
        let mut by_class: BTreeMap<String, f64> = BTreeMap::new();
        for plane in Plane::all() {
            let grid = g.map.plane(plane);
            for y in 0..grid.height() as i32 {
                for x in 0..grid.width() as i32 {
                    if let Some(d) = grid.get(x, y).and_then(|t| c.terrains.get(t)) {
                        *by_class.entry(format!("tiles: {:?}", d.class)).or_default() += 1.0;
                    }
                }
            }
        }
        for (name, count) in &by_class {
            assert_eq!(n.get(name), Some(count), "{name}");
        }
    }
}

#[cfg(test)]
mod command_tests {
    use super::*;
    use f4x_def::testdir::TestDir;

    /// A content folder with a terrain file that is no content at all.
    fn broken() -> (TestDir, String) {
        let dir = TestDir::new("tools_broken_content");
        std::fs::write(dir.join("terrain.ron"), "this is not content").expect("a file");
        let name = dir.to_string_lossy().into_owned();
        (dir, name)
    }

    /// The shipped content folder as the commands take it (`content` itself reads a path from the
    /// repository's root, where the tool is run, and a test runs in its crate's folder).
    fn shipped_folder() -> String {
        f4x_def::testdir::shipped_dir()
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn a_content_folder_is_loaded_and_a_broken_one_is_refused() {
        let shipped = content(Some(&shipped_folder())).expect("the shipped content loads");
        assert!(!shipped.rules.units.is_empty() && !shipped.terrains.defs().is_empty());
        let (_dir, name) = broken();
        assert!(content(Some(&name)).is_err());
    }

    #[test]
    fn validate_passes_the_shipped_content_and_fails_a_broken_folder() {
        assert_eq!(validate(Some(&shipped_folder())), Ok(()));
        let (_dir, name) = broken();
        assert!(validate(Some(&name)).is_err());
    }

    #[test]
    fn mapgen_needs_a_seed_and_says_which_number_is_not_one() {
        let say = |args: &[&str]| {
            mapgen(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
                .expect_err("a bad command line")
        };
        assert!(say(&[]).contains("usage"));
        assert!(say(&["x"]).contains("seed"));
        assert!(say(&["1", "wide"]).contains("width"));
        assert!(say(&["1", "60", "tall"]).contains("height"));
        assert!(say(&["1", "60", "40", "land"]).contains("land%"));
    }
}
