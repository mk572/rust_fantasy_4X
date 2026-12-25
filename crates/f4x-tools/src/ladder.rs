//! `f4x-tools duel ladder`: which unit beats which, as an exchange rate (`docs/combat.md` 11).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use f4x_ai::battle::cast::next_command;
use f4x_battle::battle::BattleEvent;
use f4x_battle::map::BattleMap;
use f4x_core::battle::world::{play_battle, ActiveBattle};
use f4x_core::hero::kind::roll_one;
use f4x_core::map::{Grid, Map, Plane, Position};
use f4x_core::player::PlayerId;
use f4x_core::rules::UnitKind;
use f4x_core::world::rng::GameRng;
use f4x_core::world::FIRST_ROUND;
use f4x_core::world::{Command, Event, World};
use f4x_def::content::Content;
use f4x_def::names::NameBundle;

use crate::reference::{Ratings, RATINGS};

pub const USAGE: &str = "usage: f4x-tools duel ladder [--levels 1-9|N,N,..] [--units N,N,..] [--normal] [--cross LO-HI|A,B] [--prior DIR] [--combine LO-HI] [--ratings FILE] [--measured FILE] [--efficiency FILE] [--estimate FILE] [--seeds N] [--jobs N] [--out DIR] [--report] [--content DIR]
  Fights every unit against every other at each experience level (1 is a recruit or a plain hero,
  9 a Demi-God; a normal unit stops at 6, a fantastic unit has no levels) and writes, per level
  into DIR (default target/ladder): ladder_L.csv (every pair), ladder_L_rank.csv (the fitted strength
  of each unit) and ladder_L.html (the table of who beats whom); with several levels also
  ladder_ranking.csv; --normal fights the units that gain levels only (normal units and heroes, no
  creatures); --cross 1-4 (or one pair, 2,5) fights every such unit at a level against every one at a
  higher level (cross_A_B.csv, kept if there); --prior DIR starts each pair's ladder at its result in
  the ladder_L.csv and cross_A_B.csv files of an earlier run, and ends a series whose first two
  fights confirm a wipeout (or a stalemate) there; --combine 1-4 fits one worth for every unit at every level
  from ladder_L.csv and cross_A_B.csv into ladder_levels.csv; --ratings FILE writes the
  measured ratings (the tool's reference, crates/f4x-tools/reference/unit_ratings.ron); --efficiency FILE
  writes the rating per resource of every measured unit (reference/unit_efficiency.ron, from the
  measured ratings and the unit rows); --estimate FILE fits the estimate (unit_estimate.ron, which the
  game rates every unit by, keeping its hand-set parts) to the measured ratings and reports how far off
  a unit is when the fit has not seen it; --measured FILE reads the measured ratings from FILE instead
  of the reference file, for --efficiency and --estimate;
  --report builds the other files from the ladder_L.csv of an earlier run
  without fighting. --seeds is the fights of a step (default 10, even), --jobs the threads (default 4).";

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const MAX_COMMANDS: usize = 40_000;
const PAWN: u16 = 104; /* high_men_spearmen */
const START: u8 = 4;
const MOST: u8 = 9;

/// 1.3 rules: the death and magic immunity exceptions are on (the shipped default has them off).
fn settings(w: &mut World) {
    w.scenario_change_settings(|s| {
        s.rules.death_immunity_exceptions = true;
        s.rules.magic_immunity_exceptions = true;
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    A,
    B,
    Draw,
}

pub fn path_index(content: &Content, num: u16, level: usize) -> Option<usize> {
    let def = content
        .rules
        .units
        .iter()
        .map(|(_, d)| d)
        .find(|d| d.num == num)?;
    if !(def.kind.is_normal() || def.kind == UnitKind::Hero) {
        return None;
    }
    let path = content.rules.level_paths.get(def.level_path?);
    Some((level.max(1) - 1).min(path.level_count().saturating_sub(1)))
}

pub fn give_level(
    world: &mut World,
    content: &Content,
    unit: f4x_core::Entity,
    owner: PlayerId,
    num: u16,
    level: usize,
) {
    let Some(index) = path_index(content, num, level) else {
        return;
    };
    let Some(def) = content
        .rules
        .units
        .iter()
        .map(|(_, d)| d)
        .find(|d| d.num == num)
    else {
        return;
    };
    let Some(path) = def.level_path.map(|p| content.rules.level_paths.get(p)) else {
        return;
    };
    let top = path.levels.len().saturating_sub(1);
    let xp = path.levels[index.min(top)].xp;
    world.scenario_set_experience(unit, xp);
    world.scenario_level_bonus(owner, index.saturating_sub(top));
}

pub fn base_game(content: &Arc<Content>, seed: u64) -> Result<(World, GameRng), String> {
    let ocean = content
        .terrains
        .id_numbered(8 /* ocean */)
        .ok_or("no ocean")?;
    let grass = content
        .terrains
        .id_numbered(4 /* grassland */)
        .ok_or("no grassland")?;
    let race = content
        .rules
        .races
        .id_numbered(7 /* high_elf */)
        .ok_or("no race 7")?;
    let grid = || {
        let mut g = Grid::new(40, 14, ocean);
        for y in 3..=10 {
            for x in (3..=10).chain(28..=35) {
                g.set(x, y, grass);
            }
        }
        g
    };
    let mut rng = GameRng::new(seed);
    let mut world = World::new();
    world.set_content(Arc::clone(content));
    settings(&mut world);
    world.set_map(Map::new(grid(), grid()));
    world.add_player(P0, "West");
    world.add_player(P1, "East");
    for (owner, x, name) in [(P0, 10, "Westport"), (P1, 28, "Eastport")] {
        world.apply(
            Command::FoundCity {
                owner,
                pos: Position {
                    plane: Plane::Arcanus,
                    x,
                    y: 6,
                },
                name: name.into(),
                race: Some(race),
                population: 8,
            },
            FIRST_ROUND,
            &mut rng,
        );
    }
    Ok((world, rng))
}

pub fn fight(
    content: &Arc<Content>,
    (a, na): (u16, u8),
    (b, nb): (u16, u8),
    levels: (usize, usize),
    a_attacks: bool,
    seed: u64,
) -> Result<Outcome, String> {
    let (mut world, mut rng) = base_game(content, seed)?;
    let (west, east) = if a_attacks {
        ((a, na, levels.0), (b, nb, levels.1))
    } else {
        ((b, nb, levels.1), (a, na, levels.0))
    };
    let mut sides = [Vec::new(), Vec::new()];
    for (i, (owner, x, (num, count, level))) in
        [(P0, 4u32, west), (P1, 5, east)].into_iter().enumerate()
    {
        let id = content
            .rules
            .units
            .id_numbered(num)
            .ok_or(format!("no unit {num}"))?;
        for copy in 0..count {
            let at = Position {
                plane: Plane::Arcanus,
                x,
                y: 4,
            };
            let unit =
                match rolled_hero(content, num, mix(&[seed, u64::from(owner.0), copy.into()])) {
                    Some(hero) => world
                        .scenario_spawn_hero_copy(owner, at, hero)
                        .map_err(|e| format!("{e:?}"))?,
                    None => world.spawn_unit(owner, at, id),
                };
            give_level(&mut world, content, unit, owner, num, level);
            sides[i].push(unit);
        }
    }
    let [attackers, defenders] = sides;
    let mut slot = None;
    world.apply_in(
        &mut slot,
        Command::BeginBattle {
            attackers,
            defenders,
        },
        FIRST_ROUND,
        &mut rng,
    );
    play_out(&mut world, &mut slot, &mut rng).map(|winner| match winner {
        None => Outcome::Draw,
        Some(w) if w == (if a_attacks { P0 } else { P1 }) => Outcome::A,
        Some(_) => Outcome::B,
    })
}

fn rolled_hero(content: &Content, num: u16, seed: u64) -> Option<f4x_core::hero::Hero> {
    let rules = &content.rules;
    let kind = rules
        .hero_templates
        .iter()
        .position(|t| rules.units.get(t.unit).num == num)?;
    let mut rng = GameRng::new(seed);
    Some(roll_one(
        &mut rng,
        rules,
        &NameBundle::default(),
        kind,
        &rules.hero_templates[kind],
    ))
}

pub fn play_out(
    world: &mut World,
    slot: &mut Option<ActiveBattle>,
    rng: &mut GameRng,
) -> Result<Option<PlayerId>, String> {
    let Some(active) = slot.as_mut() else {
        return Err("no battle began".into());
    };
    active.battle.map = BattleMap::open(*active.battle.map.movement());
    let mut exhausted = false;
    for _ in 0..MAX_COMMANDS {
        let Some(active) = slot.as_ref() else { break };
        let Some(command) = next_command(&active.battle) else {
            break;
        };
        let events = battle_events(play_battle(world, slot, command.clone(), false, rng));
        for event in &events {
            match event {
                Event::Rejected(why) => return Err(format!("{command:?} refused: {why:?}")),
                Event::Battle(BattleEvent::Exhausted) => exhausted = true,
                Event::BattleEnded { winner, .. } => {
                    return Ok(if exhausted { None } else { Some(*winner) });
                }
                _ => {}
            }
        }
    }
    Err("never ended".into())
}

pub fn battle_events(played: Result<Vec<Event>, f4x_battle::battle::BattleError>) -> Vec<Event> {
    played.unwrap_or_else(|e| vec![Event::Rejected(f4x_core::world::Rejection::Battle(e))])
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub a: u32,
    pub b: u32,
    pub draws: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    A,
    B,
    Even,
    Stalemate,
}

impl Step {
    pub fn verdict(&self) -> Verdict {
        match self.a.cmp(&self.b) {
            std::cmp::Ordering::Greater => Verdict::A,
            std::cmp::Ordering::Less => Verdict::B,
            std::cmp::Ordering::Equal if self.draws > 2 * self.a => Verdict::Stalemate,
            std::cmp::Ordering::Equal => Verdict::Even,
        }
    }
}

fn mix(parts: &[u64]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for p in parts {
        h = (h ^ p).wrapping_mul(0x0100_0000_01b3).rotate_left(17);
    }
    h
}

fn step(
    content: &Arc<Content>,
    (a, na): (u16, u8),
    (b, nb): (u16, u8),
    levels: (usize, usize),
    seeds: u64,
    early: Option<Outcome>,
    errors: &mut Vec<String>,
) -> Step {
    let mut s = Step::default();
    for i in 0..seeds {
        // The first two fights (each side attacking once) can settle a wipeout or stalemate.
        if i == 2 {
            let settled = match early {
                Some(Outcome::A) => s.a == 2,
                Some(Outcome::B) => s.b == 2,
                Some(Outcome::Draw) => s.draws == 2,
                None => false,
            };
            if settled {
                break;
            }
        }
        if u64::from(s.a.max(s.b)) * 2 > seeds {
            break;
        }
        let seed = mix(&[
            levels.0 as u64 * 16 + levels.1 as u64,
            u64::from(a),
            u64::from(b),
            u64::from(na),
            u64::from(nb),
            i,
        ]);
        match fight(content, (a, na), (b, nb), levels, i % 2 == 0, seed) {
            Ok(Outcome::A) => s.a += 1,
            Ok(Outcome::B) => s.b += 1,
            Ok(Outcome::Draw) => s.draws += 1,
            Err(e) => errors.push(format!(
                "{a} x{na} v {b} x{nb} levels {levels:?} seed {seed}: {e}"
            )),
        }
    }
    s
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Flip,
    Even,
    Wipeout,
    Stalemate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair {
    pub a: u16,
    pub b: u16,
    pub kind: Kind,
    pub first: Verdict,
    pub na: u8,
    pub nb: u8,
}

impl Pair {
    pub fn flipped(&self) -> Pair {
        Pair {
            a: self.b,
            b: self.a,
            first: match self.first {
                Verdict::A => Verdict::B,
                Verdict::B => Verdict::A,
                v => v,
            },
            na: self.nb,
            nb: self.na,
            ..*self
        }
    }

    pub fn log_ratio(&self) -> Option<f64> {
        (self.kind != Kind::Stalemate).then(|| (f64::from(self.nb) / f64::from(self.na)).ln())
    }

    pub fn winner_at_cell(&self) -> &'static str {
        let (first_a, first_b) = (self.first == Verdict::A, self.first == Verdict::B);
        match self.kind {
            Kind::Stalemate => "draw",
            Kind::Even => "even",
            Kind::Flip if first_a => "b",
            Kind::Flip if first_b => "a",
            Kind::Wipeout if first_a => "a",
            Kind::Wipeout if first_b => "b",
            _ => "even",
        }
    }

    pub fn held_cell(&self) -> String {
        let (first_a, first_b) = (self.first == Verdict::A, self.first == Verdict::B);
        if !(first_a || first_b) || matches!(self.kind, Kind::Stalemate) {
            return String::new();
        }
        let (w, l) = if first_a {
            (self.na, self.nb)
        } else {
            (self.nb, self.na)
        };
        let held = match CELLS.iter().position(|&c| c == (w, l)) {
            Some(i) if self.kind != Kind::Wipeout => i.checked_sub(1).map(|i| CELLS[i]),
            Some(_) => Some((w, l)),
            None => None,
        };
        match held {
            Some((w, l)) if first_a => format!("{w}:{l}"),
            Some((w, l)) => format!("{l}:{w}"),
            None => String::new(),
        }
    }

    pub fn cell(&self) -> String {
        match self.kind {
            Kind::Stalemate => "draw".into(),
            Kind::Wipeout if self.na < self.nb => format!("{}:{}+", self.na, self.nb),
            Kind::Wipeout => format!("{}+:{}", self.na, self.nb),
            _ => format!("{}:{}", self.na, self.nb),
        }
    }
}

const CELLS: [(u8, u8); 9] = [
    (4, 4),
    (4, 5),
    (3, 5),
    (3, 6),
    (2, 6),
    (2, 7),
    (1, 7),
    (1, 8),
    (1, 9),
];

#[derive(Default)]
pub struct Prior(HashMap<(u16, u16, usize, usize), Pair>);

impl Prior {
    pub fn load(dir: &Path) -> Result<Prior, String> {
        let mut map = HashMap::new();
        let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries.flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            let Some(stem) = file.strip_suffix(".csv") else {
                continue;
            };
            let numbers: Vec<usize> = if let Some(l) = stem.strip_prefix("ladder_") {
                l.parse().map(|l| vec![l, l]).unwrap_or_default()
            } else if let Some(c) = stem.strip_prefix("cross_") {
                c.split('_').filter_map(|n| n.parse().ok()).collect()
            } else {
                Vec::new()
            };
            let [la, lb] = numbers[..] else {
                continue;
            };
            let text = std::fs::read_to_string(entry.path())
                .map_err(|e| format!("{}: {e}", entry.path().display()))?;
            for p in read_pairs(&text)? {
                map.insert((p.a, p.b, la, lb), p);
                map.insert((p.b, p.a, lb, la), p.flipped());
            }
        }
        Ok(Prior(map))
    }

    /// The old run stopped at level 6, so a higher level starts where level 6 ended.
    fn get(&self, a: u16, b: u16, levels: (usize, usize)) -> Option<&Pair> {
        self.0.get(&(a, b, levels.0.min(6), levels.1.min(6)))
    }
}

pub fn ladder(
    content: &Arc<Content>,
    a: u16,
    b: u16,
    levels: (usize, usize),
    seeds: u64,
    old: Option<&Pair>,
    errors: &mut Vec<String>,
) -> Pair {
    let mut early_first = None;
    if let Some(old) = old {
        let winner = match old.first {
            Verdict::A => Some(true),
            Verdict::B => Some(false),
            _ => None,
        };
        match (old.kind, winner) {
            (Kind::Stalemate, _) => early_first = Some(Outcome::Draw),
            (Kind::Wipeout, Some(w)) => {
                let wins = if w { Outcome::A } else { Outcome::B };
                if let Some(p) =
                    from_cell(content, (a, b), levels, seeds, (w, 8, Some(wins)), errors)
                {
                    return p;
                }
            }
            (Kind::Flip | Kind::Even, Some(w)) => {
                let (n, m) = if w {
                    (old.na, old.nb)
                } else {
                    (old.nb, old.na)
                };
                if let Some(i) = CELLS.iter().position(|&c| c == (n, m)).filter(|&i| i > 0) {
                    if let Some(p) = from_cell(content, (a, b), levels, seeds, (w, i, None), errors)
                    {
                        return p;
                    }
                }
            }
            _ => {}
        }
    }
    whole_ladder(content, a, b, levels, seeds, early_first, errors)
}

fn from_cell(
    content: &Arc<Content>,
    (a, b): (u16, u16),
    levels: (usize, usize),
    seeds: u64,
    (winner_a, start, early): (bool, usize, Option<Outcome>),
    errors: &mut Vec<String>,
) -> Option<Pair> {
    let first = if winner_a { Verdict::A } else { Verdict::B };
    let counts = |i: usize| {
        let (w, l) = CELLS[i];
        if winner_a {
            (w, l)
        } else {
            (l, w)
        }
    };
    let mut fought = |i: usize, early: Option<Outcome>| {
        let (na, nb) = counts(i);
        let s = step(content, (a, na), (b, nb), levels, seeds, early, errors);
        match s.verdict() {
            Verdict::A if winner_a => None,
            Verdict::B if !winner_a => None,
            Verdict::A | Verdict::B => Some(Kind::Flip),
            _ => Some(Kind::Even),
        }
    };
    let pair = |kind, i: usize| {
        let (na, nb) = counts(i);
        Pair {
            a,
            b,
            kind,
            first,
            na,
            nb,
        }
    };
    let mut at = start;
    let mut failure = fought(at, early);
    if failure.is_none() {
        while at + 1 < CELLS.len() {
            at += 1;
            failure = fought(at, None);
            if let Some(kind) = failure {
                return Some(pair(kind, at));
            }
        }
        return Some(pair(Kind::Wipeout, at));
    }
    while at > 0 {
        let kind = failure?;
        let before = fought(at - 1, None);
        if before.is_none() {
            return Some(pair(kind, at));
        }
        at -= 1;
        failure = before;
    }
    None
}

fn whole_ladder(
    content: &Arc<Content>,
    a: u16,
    b: u16,
    levels: (usize, usize),
    seeds: u64,
    early: Option<Outcome>,
    errors: &mut Vec<String>,
) -> Pair {
    let pair = |kind, first, na, nb| Pair {
        a,
        b,
        kind,
        first,
        na,
        nb,
    };
    let first = step(
        content,
        (a, START),
        (b, START),
        levels,
        seeds,
        early,
        errors,
    );
    let winner_a = match first.verdict() {
        Verdict::A => true,
        Verdict::B => false,
        Verdict::Stalemate => return pair(Kind::Stalemate, Verdict::Stalemate, START, START),
        Verdict::Even => return pair(Kind::Even, Verdict::Even, START, START),
    };
    let first_verdict = if winner_a { Verdict::A } else { Verdict::B };
    let (mut w, mut l) = (START, START);
    let mut add_to_loser = true;
    loop {
        // The winner never drops below one unit.
        if add_to_loser || w == 1 {
            l += 1;
        } else {
            w -= 1;
        }
        add_to_loser = !add_to_loser;
        let (na, nb) = if winner_a { (w, l) } else { (l, w) };
        let s = step(content, (a, na), (b, nb), levels, seeds, None, errors);
        let winner_still_wins = match s.verdict() {
            Verdict::A => winner_a,
            Verdict::B => !winner_a,
            _ => false,
        };
        if !winner_still_wins {
            let kind = match s.verdict() {
                Verdict::A | Verdict::B => Kind::Flip,
                _ => Kind::Even,
            };
            return pair(kind, first_verdict, na, nb);
        }
        if w == 1 && l == MOST {
            return pair(Kind::Wipeout, first_verdict, na, nb);
        }
    }
}

pub fn unit_set(
    content: &Arc<Content>,
    chosen: &[u16],
    leveling_only: bool,
) -> (Vec<u16>, Vec<u16>) {
    let (mut set, mut left_out) = (Vec::new(), Vec::new());
    for (_, d) in content.rules.units.iter() {
        if !chosen.is_empty() && !chosen.contains(&d.num) {
            continue;
        }
        if leveling_only && !(d.kind.is_normal() || d.kind == UnitKind::Hero) {
            continue;
        }
        if fight(content, (d.num, 1), (d.num, 1), (1, 1), true, 1).is_ok() {
            set.push(d.num);
        } else {
            left_out.push(d.num);
        }
    }
    set.sort_unstable();
    left_out.sort_unstable();
    (set, left_out)
}

/// A creature has no experience levels.
fn top_level(content: &Content, num: u16) -> usize {
    match content
        .rules
        .units
        .iter()
        .find(|(_, u)| u.num == num)
        .map(|(_, u)| u.kind)
    {
        Some(UnitKind::Hero) => 9,
        Some(UnitKind::Normal) => 6,
        _ => 1,
    }
}

fn is_hero(content: &Content, num: u16) -> bool {
    top_level(content, num) == 9
}

pub fn run_level(
    content: &Arc<Content>,
    set: &[u16],
    level: usize,
    seeds: u64,
    jobs: usize,
    prior: &Prior,
    level_6: &[Pair],
) -> (Vec<Pair>, Vec<String>) {
    let capped = |a: u16, b: u16| level > 6 && !is_hero(content, a) && !is_hero(content, b);
    let todo: Vec<(u16, u16)> = set
        .iter()
        .enumerate()
        .flat_map(|(i, &a)| set[i + 1..].iter().map(move |&b| (a, b)))
        .filter(|&(a, b)| !capped(a, b))
        .collect();
    let (mut pairs, errors) = run_todo(content, &todo, (level, level), seeds, jobs, prior);
    pairs.extend(level_6.iter().filter(|p| capped(p.a, p.b)));
    pairs.sort_by_key(|p| (p.a, p.b));
    (pairs, errors)
}

pub fn run_cross(
    content: &Arc<Content>,
    set: &[u16],
    (la, lb): (usize, usize),
    seeds: u64,
    jobs: usize,
    prior: &Prior,
) -> (Vec<Pair>, Vec<String>) {
    let todo: Vec<(u16, u16)> = set
        .iter()
        .flat_map(|&a| set.iter().map(move |&b| (a, b)))
        .filter(|&(a, b)| top_level(content, a) >= la && top_level(content, b) >= lb)
        .collect();
    run_todo(content, &todo, (la, lb), seeds, jobs, prior)
}

fn run_todo(
    content: &Arc<Content>,
    todo: &[(u16, u16)],
    levels: (usize, usize),
    seeds: u64,
    jobs: usize,
    prior: &Prior,
) -> (Vec<Pair>, Vec<String>) {
    let next = AtomicUsize::new(0);
    let done = Mutex::new((Vec::new(), Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(&(a, b)) = todo.get(i) else {
                    break;
                };
                let mut errors = Vec::new();
                let old = prior.get(a, b, levels);
                let p = ladder(content, a, b, levels, seeds, old, &mut errors);
                let mut d = done
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                d.0.push(p);
                d.1.extend(errors);
                if i.is_multiple_of(500) {
                    eprintln!("levels {levels:?}: {i} of {} pairs", todo.len());
                }
            });
        }
    });
    let (mut pairs, errors) = done
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    pairs.sort_by_key(|p| (p.a, p.b));
    (pairs, errors)
}

const HUBER: f64 = std::f64::consts::LN_2;

/// A robust (Huber) fit: a unit that counters a few stronger ones does not take their rank.
pub fn strengths(set: &[u16], pairs: &[Pair]) -> BTreeMap<u16, f64> {
    let mut s: BTreeMap<u16, f64> = set.iter().map(|&u| (u, 0.0)).collect();
    let mut links: BTreeMap<u16, Vec<Pair>> = BTreeMap::new();
    for p in pairs.iter().filter(|p| p.log_ratio().is_some()) {
        links.entry(p.a).or_default().push(*p);
        links.entry(p.b).or_default().push(p.flipped());
    }
    for _ in 0..40 {
        for _ in 0..25 {
            let mut next = s.clone();
            for (u, ls) in &links {
                let (mut sum, mut weight) = (0.0, 0.0);
                for p in ls {
                    let Some(r) = residual(&s, p) else { continue };
                    let w = if r.abs() <= HUBER {
                        1.0
                    } else {
                        HUBER / r.abs()
                    };
                    sum += w * (s[&p.b] + (s[&p.a] - s[&p.b]) + r);
                    weight += w;
                }
                if weight > 0.0 {
                    next.insert(*u, sum / weight);
                }
            }
            let mean = next.values().sum::<f64>() / next.len().max(1) as f64;
            for v in next.values_mut() {
                *v -= mean;
            }
            s = next;
        }
    }
    s
}

pub fn holdout(set: &[u16], pairs: &[Pair]) -> (usize, f64, f64) {
    let held = |p: &Pair| mix(&[u64::from(p.a), u64::from(p.b), 99]).is_multiple_of(5);
    let train: Vec<Pair> = pairs.iter().filter(|p| !held(p)).copied().collect();
    let s = strengths(set, &train);
    let (mut tested, mut right, mut err, mut flips) = (0usize, 0usize, 0.0, 0usize);
    for p in pairs.iter().filter(|p| held(p)) {
        let fitted = s[&p.a] - s[&p.b];
        if matches!(p.first, Verdict::A | Verdict::B) {
            tested += 1;
            right += usize::from((fitted > 0.0) == (p.first == Verdict::A));
        }
        if let (Kind::Flip, Some(d)) = (p.kind, p.log_ratio()) {
            err += (d - fitted).abs();
            flips += 1;
        }
    }
    (
        tested,
        right as f64 / tested.max(1) as f64,
        err / flips.max(1) as f64,
    )
}

fn name(content: &Content, num: u16) -> String {
    content
        .rules
        .units
        .iter()
        .find(|(_, u)| u.num == num)
        .map_or_else(|| "?".to_string(), |(_, u)| u.id.clone())
}

fn kind_name(content: &Content, num: u16) -> &'static str {
    match content
        .rules
        .units
        .iter()
        .find(|(_, u)| u.num == num)
        .map(|(_, u)| u.kind)
    {
        Some(UnitKind::Normal) => "normal",
        Some(UnitKind::Hero) => "hero",
        Some(UnitKind::Summoned) => "summoned",
        _ => "fantastic",
    }
}

fn verdict_name(v: Verdict) -> &'static str {
    match v {
        Verdict::A => "a",
        Verdict::B => "b",
        Verdict::Even => "even",
        Verdict::Stalemate => "stalemate",
    }
}

fn kind_label(k: Kind) -> &'static str {
    match k {
        Kind::Flip => "flip",
        Kind::Even => "even",
        Kind::Wipeout => "wipeout",
        Kind::Stalemate => "stalemate",
    }
}

pub fn pairs_csv(content: &Content, pairs: &[Pair]) -> String {
    let mut out = String::from(
        "a,b,a_name,b_name,first_winner,result,a_count,b_count,cell,winner_at_cell,held_cell\n",
    );
    for p in pairs {
        out += &format!(
            "{},{},{},{},{},{},{},{},{},{},{}\n",
            p.a,
            p.b,
            name(content, p.a),
            name(content, p.b),
            verdict_name(p.first),
            kind_label(p.kind),
            p.na,
            p.nb,
            p.cell(),
            p.winner_at_cell(),
            p.held_cell()
        );
    }
    out
}

pub fn residual(strength: &BTreeMap<u16, f64>, p: &Pair) -> Option<f64> {
    let d = p.log_ratio()?;
    let r = d - (strength[&p.a] - strength[&p.b]);
    Some(match p.kind {
        Kind::Wipeout if d > 0.0 => r.max(0.0),
        Kind::Wipeout => r.min(0.0),
        _ => r,
    })
}

pub fn misfits_csv(content: &Content, strength: &BTreeMap<u16, f64>, pairs: &[Pair]) -> String {
    let mut rows: Vec<(f64, &Pair)> = pairs
        .iter()
        .filter_map(|p| residual(strength, p).map(|r| (r, p)))
        .collect();
    rows.sort_by(|x, y| y.0.abs().total_cmp(&x.0.abs()));
    let mut out = String::from("a,b,a_name,b_name,seen,fitted,residual\n");
    for (r, p) in rows.into_iter().take(300) {
        let fitted = (strength[&p.a] - strength[&p.b]).exp();
        out += &format!(
            "{},{},{},{},{},{:.2},{:.2}\n",
            p.a,
            p.b,
            name(content, p.a),
            name(content, p.b),
            p.cell(),
            fitted,
            r
        );
    }
    out
}

pub fn bracket(spearmen: f64) -> String {
    let mut steps: Vec<f64> = vec![0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0];
    let mut x: f64 = 4.0;
    while x < 4096.0 {
        steps.extend([x, x * 1.5]);
        x *= 2.0;
    }
    let near = steps
        .iter()
        .copied()
        .min_by(|a, b| {
            (a.ln() - spearmen.ln())
                .abs()
                .total_cmp(&(b.ln() - spearmen.ln()).abs())
        })
        .unwrap_or(1.0);
    format!("{near}")
}

pub fn rank_csv(content: &Content, strength: &BTreeMap<u16, f64>, pairs: &[Pair]) -> String {
    let mut rows: Vec<(u16, f64)> = strength.iter().map(|(&u, &s)| (u, s)).collect();
    rows.sort_by(|x, y| y.1.total_cmp(&x.1));
    let floor = rows.last().map_or(0.0, |r| r.1);
    // The pawn is High Men spearmen: other races' basic units are buffed.
    let pawn = strength.get(&PAWN).copied().unwrap_or(0.0);
    let mut out = String::from(
        "rank,unit,name,kind,worth,spearmen,bracket,wins,losses,even,draws,misfit,cost,beats_above_its_rank,loses_below_its_rank\n",
    );
    let cost_of = |u: u16| {
        content
            .rules
            .units
            .iter()
            .find(|(_, d)| d.num == u)
            .map_or(0, |(_, d)| d.cost)
    };
    for (i, (u, s)) in rows.iter().enumerate() {
        let (mut w, mut l, mut e, mut d) = (0, 0, 0, 0);
        for p in pairs {
            let p = if p.a == *u {
                *p
            } else if p.b == *u {
                p.flipped()
            } else {
                continue;
            };
            match (p.kind, p.log_ratio()) {
                (Kind::Stalemate, _) => d += 1,
                (_, Some(r)) if r > 1e-9 => w += 1,
                (_, Some(r)) if r < -1e-9 => l += 1,
                _ => e += 1,
            }
        }
        let squares: Vec<f64> = pairs
            .iter()
            .filter(|p| p.a == *u || p.b == *u)
            .filter_map(|p| residual(strength, p))
            .map(|r| r * r)
            .collect();
        let misfit = (squares.iter().sum::<f64>() / squares.len().max(1) as f64).sqrt();
        let cost = cost_of(*u);
        let mut seen: Vec<(f64, u16)> = pairs
            .iter()
            .filter(|p| p.a == *u || p.b == *u)
            .filter_map(|p| {
                let p = if p.a == *u { *p } else { p.flipped() };
                residual(strength, &p).map(|r| (r, p.b))
            })
            .collect();
        seen.sort_by(|x, y| y.0.total_cmp(&x.0));
        let list = |it: Vec<&(f64, u16)>| {
            it.iter()
                .filter(|x| x.0.abs() > HUBER)
                .map(|x| name(content, x.1))
                .collect::<Vec<_>>()
                .join(";")
        };
        let over = list(seen.iter().take(4).collect());
        let under = list(seen.iter().rev().take(4).collect());
        out += &format!(
            "{},{},{},{},{:.2},{:.2},{},{w},{l},{e},{d},{misfit:.2},{cost},{over},{under}\n",
            i + 1,
            u,
            name(content, *u),
            kind_name(content, *u),
            (s - floor).exp(),
            (s - pawn).exp(),
            bracket((s - pawn).exp()),
        );
    }
    out
}

pub fn html(
    content: &Content,
    level: usize,
    strength: &BTreeMap<u16, f64>,
    pairs: &[Pair],
) -> String {
    let mut order: Vec<u16> = strength.keys().copied().collect();
    order.sort_by(|a, b| strength[b].total_cmp(&strength[a]));
    let mut by: BTreeMap<(u16, u16), Pair> = BTreeMap::new();
    for p in pairs {
        by.insert((p.a, p.b), *p);
        by.insert((p.b, p.a), p.flipped());
    }
    let mut out = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Unit ladder, level {level}</title><style>\
:root{{--bg:#fff;--fg:#1a1a1a;--line:#ddd;--win:#2a9d4a;--lose:#d1453b;--grey:#999}}\
@media(prefers-color-scheme:dark){{:root{{--bg:#16181c;--fg:#e8e8e8;--line:#333}}}}\
body{{background:var(--bg);color:var(--fg);font:12px system-ui,sans-serif;margin:16px}}\
table{{border-collapse:collapse}}td,th{{border:1px solid var(--line);padding:1px 4px;text-align:center;white-space:nowrap}}\
th.row{{text-align:left;position:sticky;left:0;background:var(--bg)}}th.col{{writing-mode:vertical-rl;height:9em}}\
</style></head><body><h1>Who beats whom, level {level}</h1><p>Rows and columns strongest first. A cell <b>a:b</b> says <b>a</b> of the row's unit are worth <b>b</b> of the column's; green where the row's unit is stronger, red where weaker, <b>+</b> a wipeout, <b>draw</b> no winner in 100 turns.</p><table><tr><th></th>"
    );
    for &c in &order {
        out += &format!("<th class=\"col\">{}</th>", name(content, c));
    }
    out += "</tr>";
    for &r in &order {
        out += &format!("<tr><th class=\"row\">{}</th>", name(content, r));
        for &c in &order {
            let Some(p) = by.get(&(r, c)) else {
                out += "<td></td>";
                continue;
            };
            let (text, style) = match p.log_ratio() {
                None => ("draw".to_string(), "color:var(--grey)".to_string()),
                Some(x) => {
                    let strength = (x.abs() / 9f64.ln()).clamp(0.0, 1.0);
                    let colour = if x > 1e-9 {
                        "var(--win)"
                    } else if x < -1e-9 {
                        "var(--lose)"
                    } else {
                        "var(--grey)"
                    };
                    (
                        p.cell(),
                        format!(
                            "background:color-mix(in srgb,{colour} {}%,transparent)",
                            (strength * 70.0).round() as u32 + 5
                        ),
                    )
                }
            };
            out += &format!(
                "<td style=\"{style}\" title=\"{} against {}\">{text}</td>",
                name(content, r),
                name(content, c)
            );
        }
        out += "</tr>";
    }
    out + "</table></body></html>\n"
}

pub fn read_pairs(text: &str) -> Result<Vec<Pair>, String> {
    let bad = |line: &str| format!("bad ladder line {line:?}");
    text.lines()
        .skip(1)
        .map(|line| {
            let f: Vec<&str> = line.split(',').collect();
            if f.len() < 8 {
                return Err(bad(line));
            }
            let num = |i: usize| f[i].parse::<u16>().map_err(|_| bad(line));
            let verdict = match f[4] {
                "a" => Verdict::A,
                "b" => Verdict::B,
                "even" => Verdict::Even,
                _ => Verdict::Stalemate,
            };
            let kind = match f[5] {
                "flip" => Kind::Flip,
                "even" => Kind::Even,
                "wipeout" => Kind::Wipeout,
                _ => Kind::Stalemate,
            };
            Ok(Pair {
                a: num(0)?,
                b: num(1)?,
                kind,
                first: verdict,
                na: f[6].parse().map_err(|_| bad(line))?,
                nb: f[7].parse().map_err(|_| bad(line))?,
            })
        })
        .collect()
}

fn node(num: u16, level: usize) -> u16 {
    num * 16 + level as u16
}

fn levels_up(content: &Content, num: u16) -> bool {
    content
        .rules
        .units
        .iter()
        .find(|(_, u)| u.num == num)
        .is_some_and(|(_, u)| u.kind.is_normal() || u.kind == UnitKind::Hero)
}

fn node_at(content: &Content, num: u16, level: usize) -> u16 {
    node(num, if levels_up(content, num) { level } else { 0 })
}

fn combine_levels(
    content: &Arc<Content>,
    content_dir: &Path,
    range: &[usize],
    dir: &Path,
    ratings: Option<&Path>,
) -> Result<(), String> {
    let (set, _) = unit_set(content, &[], false);
    let read = |file: PathBuf| -> Result<Vec<Pair>, String> {
        let text =
            std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        read_pairs(&text)
    };
    let mut pairs = Vec::new();
    for (i, &la) in range.iter().enumerate() {
        for p in read(dir.join(format!("ladder_{la}.csv")))? {
            let both_fixed = !levels_up(content, p.a) && !levels_up(content, p.b);
            // Past level 6 a normal unit is its level 6 self: not a second node, nor the same fights twice.
            let capped_normal = |n: u16| top_level(content, n) == 6;
            if la > 6 && (capped_normal(p.a) || capped_normal(p.b)) {
                continue;
            }
            if set.contains(&p.a) && set.contains(&p.b) && (!both_fixed || la == range[0]) {
                pairs.push(Pair {
                    a: node_at(content, p.a, la),
                    b: node_at(content, p.b, la),
                    ..p
                });
            }
        }
        for &lb in &range[i + 1..] {
            for p in read(dir.join(format!("cross_{la}_{lb}.csv")))? {
                pairs.push(Pair {
                    a: node(p.a, la),
                    b: node(p.b, lb),
                    ..p
                });
            }
        }
    }
    let held: std::collections::BTreeSet<u16> = pairs.iter().flat_map(|p| [p.a, p.b]).collect();
    let set: Vec<u16> = set
        .into_iter()
        .filter(|&u| {
            range
                .iter()
                .any(|&l| held.contains(&node_at(content, u, l)))
        })
        .collect();
    let mut nodes: Vec<u16> = set
        .iter()
        .flat_map(|&u| range.iter().map(move |&l| node_at(content, u, l)))
        .collect();
    nodes.sort_unstable();
    nodes.dedup();
    let strength = strengths(&nodes, &pairs);
    let (tested, right, error) = holdout(&nodes, &pairs);
    println!(
        "all levels: {} units at {} levels, {} pairs; the fit predicts the winner of {:.1}% of {tested} pairs it has not seen (mean error of a flip a factor {:.2})",
        set.len(),
        range.len(),
        pairs.len(),
        right * 100.0,
        error.exp()
    );
    let pawn = strength
        .get(&node(PAWN, range[0]))
        .copied()
        .ok_or("the pawn is not in the data")?;
    let worth = |u: u16, l: usize| (strength[&node_at(content, u, l)] - pawn).exp();
    let mut text = String::from("unit,name,kind");
    for l in range {
        text += &format!(",spearmen_{l},bracket_{l}");
    }
    text += "\n";
    let mut rows: Vec<(f64, u16)> = set.iter().map(|&u| (worth(u, range[0]), u)).collect();
    rows.sort_by(|x, y| y.0.total_cmp(&x.0));
    for &(_, u) in &rows {
        text += &format!("{u},{},{}", name(content, u), kind_name(content, u));
        for &l in range {
            let w = worth(u, l);
            text += &format!(",{w:.2},{}", bracket(w));
        }
        text += "\n";
    }
    let file = dir.join("ladder_levels.csv");
    std::fs::write(&file, text).map_err(|e| e.to_string())?;
    println!("worth of every unit at every level: {}", file.display());
    if let Some(path) = ratings {
        let mut sorted: Vec<u16> = set;
        sorted.sort_unstable();
        let mut ron = format!(
            "// What a unit is worth in a fight, in High Men spearmen (a recruit High Men spearman is 1): the\n// fit of `f4x-tools duel ladder` over real battles (`docs/combat.md` 11). `levels` is the worth at\n// experience level 1, 2, ... as far as it was measured (6 for a normal unit, 9 for a hero, one number for a\n// creature, which does not level); a higher level takes the last number. It is a rough guide, a\n// few percent either way: two units of 100 are worth one of 200, and rock-paper-scissors cases\n// (immunities, special attacks) can overturn it. A hero was fought with the abilities and spells the\n// game rolls for a hero (no items).\n// Reference data of the tool, not game content: the game rates every unit by `unit_estimate.ron`,\n// which `f4x-tools duel ladder --estimate FILE` fits to these rows.\n// Written by `f4x-tools duel ladder --combine {}-{} --ratings FILE`; no unit of the settler kind.\n{}(\n    units: [\n",
            range[0],
            range[range.len() - 1],
            made_for(content_dir),
        );
        for u in sorted {
            let values: Vec<String> = if levels_up(content, u) {
                range
                    .iter()
                    .filter(|&&l| l <= top_level(content, u))
                    .map(|&l| sig3(worth(u, l)))
                    .collect()
            } else {
                vec![sig3(worth(u, range[0]))]
            };
            ron += &format!(
                "        (num: {u}, id: \"{}\", levels: [{}]),\n",
                name(content, u),
                values.join(", ")
            );
        }
        ron += "    ],\n)\n";
        std::fs::write(path, ron).map_err(|e| e.to_string())?;
        println!("the ratings: {}", path.display());
    }
    Ok(())
}

fn write_efficiency(content: &Content, ratings: &Ratings, path: &Path) -> Result<(), String> {
    let rules = &content.rules;
    let turns = rules.config.upkeep_turns;
    let rated = |num: u16| -> Option<(String, f64, f64)> {
        let (_, def) = rules.units.iter().find(|(_, u)| u.num == num)?;
        let row = ratings.row_of(num, &def.id)?;
        let factor = if def.kind == f4x_def::rules::UnitKind::Hero {
            f64::from(rules.estimate.hero_factor)
        } else {
            1.0
        };
        let avg = row.levels.iter().map(|&v| f64::from(v)).sum::<f64>() * factor
            / row.levels.len() as f64;
        let upkeep = def.upkeep.gold.as_f32() + def.upkeep.food.as_f32() + def.upkeep.mana as f32;
        let cost = f64::from(def.cost) + f64::from(turns) * f64::from(upkeep);
        Some((def.id.clone(), avg, cost))
    };
    let (_, pawn_rating, pawn_cost) = rated(PAWN).ok_or("the pawn has no rating")?;
    let pawn = pawn_rating / pawn_cost * 100.0;
    let mut ron = format!(
        "// What a unit's rating buys per resource: the rating (the measured `unit_ratings.ron`, averaged over the\n// levels, a hero's with its factor) over the base cost plus {turns} turns of upkeep, gold, food and\n// mana counting alike (the half-upkeep setting is not applied). `per_100` is rating per 100 resources,\n// `relative` that over a High Men spearman's. Made by `f4x-tools duel ladder --efficiency FILE`; a\n// rough guide.\n// Reference data of the tool, not game content: nothing reads it.\n(\n    upkeep_turns: {turns},\n    units: [\n"
    );
    let mut nums: Vec<u16> = ratings.units.iter().map(|r| r.num).collect();
    nums.sort_unstable();
    for num in nums {
        let Some((id, rating, cost)) = rated(num) else {
            continue;
        };
        if cost <= 0.0 {
            continue;
        }
        let per_100 = rating / cost * 100.0;
        ron += &format!(
            "        (num: {num}, id: \"{id}\", rating: {}, cost: {cost:.0}, per_100: {per_100:.2}, relative: {:.2}),\n",
            sig3(rating),
            per_100 / pawn
        );
    }
    ron += "    ],\n)\n";
    std::fs::write(path, ron).map_err(|e| e.to_string())?;
    println!("the efficiency: {}", path.display());
    Ok(())
}

const MADE_FOR: [&str; 6] = [
    "abilities.ron",
    "heroes.ron",
    "level_paths.ron",
    "rules.ron",
    "spells.ron",
    "units.ron",
];

fn made_for(content_dir: &Path) -> String {
    let record = content_dir
        .parent()
        .map(|p| p.join("content.sha256"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    let mut text = String::from(
        "// Made for these rule files (SHA-256 as `content.sha256` records them; a different hash means the\n// ratings may be stale; nothing checks it):\n",
    );
    for name in MADE_FOR {
        let hash = record
            .lines()
            .filter_map(|l| l.split_once("  "))
            .find(|(_, path)| *path == format!("content/{name}"))
            .map_or("unknown", |(hash, _)| hash);
        text += &format!("//   {name}  {hash}\n");
    }
    text
}

fn sig3(x: f64) -> String {
    let digits = if x >= 100.0 {
        0
    } else if x >= 10.0 {
        1
    } else {
        2
    };
    format!("{x:.digits$}")
}

fn parse_levels(text: &str) -> Result<Vec<usize>, String> {
    let bad = || format!("bad --levels {text:?}");
    if let Some((from, to)) = text.split_once('-') {
        let (from, to): (usize, usize) = (
            from.trim().parse().map_err(|_| bad())?,
            to.trim().parse().map_err(|_| bad())?,
        );
        return Ok((from..=to).collect());
    }
    text.split(',')
        .map(|n| n.trim().parse().map_err(|_| bad()))
        .collect()
}

pub fn run(args: &[String]) -> Result<(), String> {
    let (mut report, mut normal, mut levels_given) = (false, false, false);
    let (mut cross, mut combine) = (None::<Vec<usize>>, None::<Vec<usize>>);
    let (mut ratings, mut efficiency, mut prior_dir) =
        (None::<PathBuf>, None::<PathBuf>, None::<PathBuf>);
    let (mut estimate, mut measured) = (None::<PathBuf>, PathBuf::from(RATINGS));
    let (mut levels, mut units, mut seeds, mut jobs) =
        (vec![1usize], Vec::<u16>::new(), 10u64, 4usize);
    let (mut out, mut dir) = (
        PathBuf::from("target/ladder"),
        PathBuf::from(f4x_def::SHIPPED_CONTENT),
    );
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().cloned().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--levels" => {
                levels = parse_levels(&value("--levels")?)?;
                levels_given = true;
            }
            "--units" => {
                for n in value("--units")?.split(',') {
                    units.push(n.trim().parse().map_err(|_| "bad unit number")?);
                }
            }
            "--seeds" => seeds = value("--seeds")?.parse().map_err(|_| "bad --seeds")?,
            "--jobs" => jobs = value("--jobs")?.parse().map_err(|_| "bad --jobs")?,
            "--out" => out = value("--out")?.into(),
            "--report" => report = true,
            "--normal" => normal = true,
            "--cross" => cross = Some(parse_levels(&value("--cross")?)?),
            "--combine" => combine = Some(parse_levels(&value("--combine")?)?),
            "--prior" => prior_dir = Some(PathBuf::from(value("--prior")?)),
            "--ratings" => ratings = Some(PathBuf::from(value("--ratings")?)),
            "--efficiency" => efficiency = Some(PathBuf::from(value("--efficiency")?)),
            "--estimate" => estimate = Some(PathBuf::from(value("--estimate")?)),
            "--measured" => measured = PathBuf::from(value("--measured")?),
            "--content" => dir = value("--content")?.into(),
            other => return Err(format!("unknown option {other:?}\n{USAGE}")),
        }
    }
    if (cross.is_some() || combine.is_some() || efficiency.is_some() || estimate.is_some())
        && !levels_given
    {
        levels.clear();
    }
    if seeds == 0 || seeds % 2 != 0 {
        return Err("--seeds must be even, so that each side moves first as often".into());
    }
    if levels.iter().any(|l| !(1..=9).contains(l)) {
        return Err("--levels are 1 to 9".into());
    }
    let content = Arc::new(
        f4x_def::load::load_content_layers(&[&dir, Path::new(f4x_def::SHIPPED_CONTENT)])
            .map_err(|e| e.to_string())?,
    );
    let (set, left_out) = if report {
        (Vec::new(), Vec::new())
    } else {
        unit_set(&content, &units, normal)
    };
    println!(
        "{} units, {} pairs per level; left out (no attack or not in a battle): {:?}",
        set.len(),
        set.len() * set.len().saturating_sub(1) / 2,
        left_out
    );
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let prior = match &prior_dir {
        Some(dir) => Prior::load(dir)?,
        None => Prior::default(),
    };
    let mut ranking: BTreeMap<u16, Vec<f64>> = BTreeMap::new();
    let mut failed = 0;
    for &level in &levels {
        let (set, pairs, errors) = if report {
            let file = out.join(format!("ladder_{level}.csv"));
            let text =
                std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            let pairs = read_pairs(&text)?;
            let mut set: Vec<u16> = pairs.iter().flat_map(|p| [p.a, p.b]).collect();
            set.sort_unstable();
            set.dedup();
            (set, pairs, Vec::new())
        } else {
            let level_6 = if level > 6 {
                let file = out.join("ladder_6.csv");
                let text = std::fs::read_to_string(&file)
                    .map_err(|e| format!("level {level} needs {}: {e}", file.display()))?;
                read_pairs(&text)?
            } else {
                Vec::new()
            };
            let (pairs, errors) = run_level(&content, &set, level, seeds, jobs, &prior, &level_6);
            (set.clone(), pairs, errors)
        };
        failed += errors.len();
        for e in errors.iter().take(20) {
            eprintln!("ERROR {e}");
        }
        let strength = strengths(&set, &pairs);
        for (&u, &s) in &strength {
            ranking.entry(u).or_default().push(s);
        }
        for (file, text) in [
            (format!("ladder_{level}.csv"), pairs_csv(&content, &pairs)),
            (
                format!("ladder_{level}_misfits.csv"),
                misfits_csv(&content, &strength, &pairs),
            ),
            (
                format!("ladder_{level}_rank.csv"),
                rank_csv(&content, &strength, &pairs),
            ),
            (
                format!("ladder_{level}.html"),
                html(&content, level, &strength, &pairs),
            ),
        ] {
            std::fs::write(out.join(&file), text).map_err(|e| e.to_string())?;
        }
        let (tested, right, error) = holdout(&set, &pairs);
        println!(
            "level {level}: the fit predicts the winner of {:.1}% of {tested} pairs it has not seen (mean error of a flip {:.2} in the log, a factor {:.2})",
            right * 100.0,
            error,
            error.exp()
        );
        let count = |k: Kind| pairs.iter().filter(|p| p.kind == k).count();
        println!(
            "level {level}: {} pairs, {} flips, {} even, {} wipeouts, {} stalemates, written to {}",
            pairs.len(),
            count(Kind::Flip),
            count(Kind::Even),
            count(Kind::Wipeout),
            count(Kind::Stalemate),
            out.display()
        );
    }
    if report {
        for entry in std::fs::read_dir(&out)
            .map_err(|e| e.to_string())?
            .flatten()
        {
            let file = entry.file_name().to_string_lossy().into_owned();
            if file.starts_with("cross_") && file.ends_with(".csv") {
                let text = std::fs::read_to_string(entry.path()).map_err(|e| e.to_string())?;
                let pairs = read_pairs(&text)?;
                std::fs::write(entry.path(), pairs_csv(&content, &pairs))
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    if let Some(range) = &cross {
        let (set, _) = unit_set(&content, &units, true);
        for (i, &la) in range.iter().enumerate() {
            for &lb in &range[i + 1..] {
                let file = out.join(format!("cross_{la}_{lb}.csv"));
                if file.exists() {
                    println!("levels {la} and {lb}: {} is there", file.display());
                    continue;
                }
                let (pairs, errors) = run_cross(&content, &set, (la, lb), seeds, jobs, &prior);
                failed += errors.len();
                for e in errors.iter().take(20) {
                    eprintln!("ERROR {e}");
                }
                std::fs::write(&file, pairs_csv(&content, &pairs)).map_err(|e| e.to_string())?;
                println!(
                    "levels {la} and {lb}: {} pairs, written to {}",
                    pairs.len(),
                    file.display()
                );
            }
        }
    }
    if let Some(range) = &combine {
        combine_levels(&content, &dir, range, &out, ratings.as_deref())?;
    }
    if efficiency.is_some() || estimate.is_some() {
        let ratings = Ratings::load(&measured)?;
        if let Some(path) = &efficiency {
            write_efficiency(&content, &ratings, path)?;
        }
        if let Some(path) = &estimate {
            crate::estimate::write_estimate(&content, &ratings, path)?;
        }
    }
    if levels.len() > 1 {
        let mut text = String::from("unit,name,kind");
        for l in &levels {
            text += &format!(",worth_{l}");
        }
        text += "\n";
        let floors: Vec<f64> = (0..levels.len())
            .map(|i| ranking.values().map(|v| v[i]).fold(f64::MAX, f64::min))
            .collect();
        for (u, v) in &ranking {
            text += &format!("{u},{},{}", name(&content, *u), kind_name(&content, *u));
            for (i, s) in v.iter().enumerate() {
                text += &format!(",{:.2}", (s - floors[i]).exp());
            }
            text += "\n";
        }
        std::fs::write(out.join("ladder_ranking.csv"), text).map_err(|e| e.to_string())?;
    }
    if failed > 0 {
        return Err(format!("{failed} fights failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content() -> Arc<Content> {
        Arc::new(crate::testutil::shipped().clone())
    }

    #[test]
    fn a_unit_against_its_own_kind_is_even_or_a_standoff() {
        let c = content();
        let (set, _) = unit_set(&c, &[], false);
        let u = set[0];
        let mut errors = Vec::new();
        let p = ladder(&c, u, u, (1, 1), 6, None, &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(
            matches!(p.kind, Kind::Even | Kind::Stalemate | Kind::Flip),
            "{p:?}"
        );
        assert!(p.na <= MOST && p.nb <= MOST);
    }

    #[test]
    fn a_ladder_is_repeatable() {
        let c = content();
        let (set, _) = unit_set(&c, &[], false);
        let (a, b) = (set[0], set[set.len() / 2]);
        let (mut e1, mut e2) = (Vec::new(), Vec::new());
        assert_eq!(
            ladder(&c, a, b, (1, 1), 2, None, &mut e1),
            ladder(&c, a, b, (1, 1), 2, None, &mut e2)
        );
    }

    #[test]
    fn a_ladder_started_at_its_old_result_ends_where_the_old_one_did() {
        let c = content();
        let (set, _) = unit_set(&c, &[], false);
        let a = set[0];
        let mut kinds = std::collections::BTreeSet::new();
        for &b in set.iter().step_by(set.len() / 12 + 1) {
            let mut errors = Vec::new();
            let fresh = ladder(&c, a, b, (1, 1), 2, None, &mut errors);
            let again = ladder(&c, a, b, (1, 1), 2, Some(&fresh), &mut errors);
            assert!(errors.is_empty(), "{errors:?}");
            assert_eq!(fresh, again, "units {a} and {b}");
            kinds.insert(format!("{:?}", fresh.kind));
        }
        assert!(
            kinds.len() > 1,
            "the sample has one kind of result: {kinds:?}"
        );
    }

    #[test]
    fn four_heroes_of_one_kind_fight_with_rolls_of_their_own() {
        let c = content();
        let hero = c
            .rules
            .units
            .iter()
            .map(|(_, d)| d)
            .find(|d| d.kind == UnitKind::Hero && rolled_hero(&c, d.num, 1).is_some())
            .map(|d| d.num);
        let Some(hero) = hero else {
            panic!("no hero type in the content");
        };
        let one = fight(&c, (hero, 4), (hero, 4), (3, 3), true, 7);
        assert!(one.is_ok(), "{one:?}");
        assert_eq!(one, fight(&c, (hero, 4), (hero, 4), (3, 3), true, 7));
    }

    #[test]
    fn a_step_that_stops_at_a_majority_has_the_verdict_of_the_whole_step() {
        let c = content();
        let (set, _) = unit_set(&c, &[], false);
        let a = set[0];
        for &b in set.iter().step_by(set.len() / 8 + 1) {
            let mut errors = Vec::new();
            let short = step(&c, (a, 4), (b, 4), (1, 1), 10, None, &mut errors);
            let mut whole = Step::default();
            for i in 0..10u64 {
                let seed = mix(&[17, u64::from(a), u64::from(b), 4, 4, i]);
                match fight(&c, (a, 4), (b, 4), (1, 1), i % 2 == 0, seed) {
                    Ok(Outcome::A) => whole.a += 1,
                    Ok(Outcome::B) => whole.b += 1,
                    _ => whole.draws += 1,
                }
            }
            assert!(errors.is_empty(), "{errors:?}");
            assert_eq!(short.verdict(), whole.verdict(), "units {a} and {b}");
        }
    }

    #[test]
    fn a_pair_row_names_the_winner_at_its_cell_and_the_cell_before() {
        let flip = Pair {
            a: 1,
            b: 2,
            kind: Kind::Flip,
            first: Verdict::A,
            na: 3,
            nb: 5,
        };
        assert_eq!(
            (flip.winner_at_cell(), flip.held_cell().as_str()),
            ("b", "4:5")
        );
        let seen_from_b = flip.flipped();
        assert_eq!(
            (
                seen_from_b.winner_at_cell(),
                seen_from_b.held_cell().as_str()
            ),
            ("a", "5:4")
        );
        let wipeout = Pair {
            kind: Kind::Wipeout,
            na: 1,
            nb: 9,
            ..flip
        };
        assert_eq!(
            (wipeout.winner_at_cell(), wipeout.held_cell().as_str()),
            ("a", "1:9")
        );
        let opening = Pair {
            kind: Kind::Even,
            na: 4,
            nb: 4,
            first: Verdict::Even,
            ..flip
        };
        assert_eq!(
            (opening.winner_at_cell(), opening.held_cell().as_str()),
            ("even", "")
        );
    }

    #[test]
    fn a_pair_seen_from_the_other_side_has_the_opposite_ratio() {
        let p = Pair {
            a: 1,
            b: 2,
            kind: Kind::Flip,
            first: Verdict::A,
            na: 4,
            nb: 5,
        };
        let q = p.flipped();
        assert_eq!((q.na, q.nb, q.first), (5, 4, Verdict::B));
        assert!((p.log_ratio().unwrap_or(0.0) + q.log_ratio().unwrap_or(0.0)).abs() < 1e-9);
    }

    #[test]
    fn the_fit_ranks_the_winner_above_the_loser() {
        let pairs = [
            Pair {
                a: 1,
                b: 2,
                kind: Kind::Flip,
                first: Verdict::A,
                na: 3,
                nb: 5,
            },
            Pair {
                a: 2,
                b: 3,
                kind: Kind::Flip,
                first: Verdict::A,
                na: 4,
                nb: 5,
            },
        ];
        let s = strengths(&[1, 2, 3], &pairs);
        assert!(s[&1] > s[&2] && s[&2] > s[&3]);
    }
}
