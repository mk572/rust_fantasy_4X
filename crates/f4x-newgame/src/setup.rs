//! Starts a game without the client: map, wizards, fortresses and starting units.

use f4x_core::rules::Rules;
use f4x_def::half_int::HalfInt;
use std::collections::{BTreeMap, BTreeSet};

mod original;

use crate::error::NewGameError;
use crate::mapgen::{generate, GenParams, PlaneParams};
use f4x_core::map::{Plane, Position};
use f4x_core::player::PlayerId;
use f4x_core::rules::Realm;
use f4x_core::world::rng::GameRng;
use f4x_core::world::setting::GameSettings;
use f4x_def::content::Content;

use crate::computer_wizard::Humans;
use f4x_core::wizard::magic::Retort;
use f4x_core::wizard::WizardBuild;
use f4x_core::world::{Command, World};

pub const HUMAN: PlayerId = PlayerId(0);
pub const RIVAL: PlayerId = PlayerId(1);

pub fn parse_retort(rules: &f4x_core::rules::Rules, text: &str) -> Option<Retort> {
    let squash = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let key = squash(text);
    rules
        .retorts
        .iter()
        .find(|(_, def)| squash(&def.id) == key)
        .map(|(id, _)| id)
}

/// What a person after the first chose, in a game of several.
#[derive(Debug, Clone)]
pub struct HumanChoice {
    pub build: WizardBuild,
    pub preset: Option<u16>,
    pub race: Option<u16>,
}

#[derive(Debug, Clone, Default)]
pub struct NewGame {
    pub seed: u64,
    pub all_ai: bool,
    pub preset: Option<u16>,
    pub name: Option<String>,
    pub gender: f4x_def::text::Gender,
    pub books: BTreeMap<Realm, u8>,
    pub retorts: BTreeSet<Retort>,
    pub race: Option<u16>,
    pub build: Option<WizardBuild>,
    /// The people after the first, who play the wizards after it and count among its opponents.
    pub more_humans: Vec<HumanChoice>,
    pub settings: GameSettings,
    pub names: f4x_def::names::NameBundle,
}

impl NewGame {
    pub fn with_wizards(wizards: u8) -> Self {
        let mut spec = Self::default();
        spec.settings.basic.opponents = wizards.saturating_sub(1);
        spec
    }

    /// How many of the wizards people play: the first ones.
    pub fn humans(&self) -> usize {
        if self.all_ai {
            0
        } else {
            1 + self.more_humans.len()
        }
    }

    fn race_of(&self, k: usize) -> Option<u16> {
        match k.checked_sub(1) {
            None => self.race,
            Some(more) => self.more_humans.get(more)?.race,
        }
    }
}

pub fn gen_params(settings: &GameSettings) -> GenParams {
    let plane = |k: usize, percent: u8| PlaneParams {
        mineral_percent: percent,
        node_count: settings.node_count(k),
    };
    GenParams {
        width: settings.basic.map_width.into(),
        height: settings.basic.map_height.into(),
        land_percent: settings.basic.land_percent,
        difficulty: settings.basic.difficulty,
        magic_strength: settings.basic.magic_strength,
        mineral_level: settings.world.mineral_level,
        mineral_bonus: settings.world.mineral_bonus,
        climates: [Plane::Arcanus, Plane::Myrror].map(|p| settings.climate_of(p)),
        single_continent: settings.world.single_continent,
        max_continent_percent: settings.world.max_continent_percent,
        inland_lakes: settings.world.inland_lakes,
        polar_caps: settings.world.polar_caps,
        original_generator: settings.basic.original_map_generator,
        extend_tiny_islands: settings.rules.extend_tiny_islands,
        lair_guard_percent: settings.world.lair_guard_percent,
        lair_treasure_percent: settings.world.lair_treasure_percent,
        tower_guard_percent: settings.world.tower_guard_percent,
        strong_guard_percent: settings.world.strong_guard_percent,
        weak_guard_percent: settings.world.weak_guard_percent,
        lair_style: f4x_core::rules::lair::LairStyle {
            stronger: settings.rules.stronger_lairs,
            treasure: settings.rules.treasure_patch_150,
            no_heroes: !settings.world.heroes_enabled,
            realms_off: settings.world.lair_realms_off,
        },
        tower_count: settings.basic.tower_count(),
        strong_sites: settings.strong_site_count(),
        weak_sites: settings.weak_site_count(),
        planes: [
            plane(0, settings.world.mineral_percent_arcanus),
            plane(1, settings.world.mineral_percent_myrror),
        ],
        counts: settings.basic.counts,
    }
}

pub fn new_game(
    content: &std::sync::Arc<Content>,
    spec: &NewGame,
) -> Result<(World, GameRng), NewGameError> {
    let content = content.loaded.as_ref().unwrap_or(content);
    let mut problems = spec.settings.validate();
    problems.extend(f4x_def::settings::difficulty_problem(
        spec.settings.basic.difficulty,
        &content.settings,
        "settings",
        "basic",
    ));
    problems.extend(f4x_def::settings::arcane_cap_problem(
        spec.settings.rules.arcane_candidate_cap,
        &content.rules,
        "settings",
        "rules",
    ));
    if !problems.is_empty() {
        return Err(NewGameError::Settings(problems));
    }
    let hooks = f4x_core::hook::problems(&content.rules);
    if !hooks.is_empty() {
        return Err(NewGameError::Content(hooks));
    }
    if spec.settings.basic.opponents > content.settings.max_opponents {
        return Err(NewGameError::TooManyOpponents {
            asked: spec.settings.basic.opponents,
            most: content.settings.max_opponents,
        });
    }
    // An all-AI game has no player 0; its choices (race included) are refused, not half taken.
    if spec.all_ai
        && (spec.preset.is_some()
            || spec.build.is_some()
            || spec.race.is_some()
            || spec.name.is_some()
            || !spec.books.is_empty()
            || !spec.retorts.is_empty()
            || !spec.more_humans.is_empty())
    {
        return Err(NewGameError::ChoicesWithoutHuman);
    }
    let settings = spec.settings;
    let wizards = settings.basic.opponents + 1;
    let humans = spec.humans();
    if humans > usize::from(wizards) {
        return Err(NewGameError::TooManyHumans {
            asked: humans,
            most: wizards,
        });
    }
    let options = content.settings.option_rules(&settings);
    let mut params = gen_params(&settings);
    if let Some(percent) = options.tower_guard_percent {
        let whole = u32::from(params.tower_guard_percent) * u32::from(percent) / 100;
        params.tower_guard_percent = u16::try_from(whole).unwrap_or(u16::MAX);
    }
    let mut changed = content.copy_to_change();
    let rank = content.settings.rank(settings.basic.difficulty);
    f4x_core::world::option_effect::change_content(&mut changed, &options, rank);
    let map = generate(spec.seed, &params, &changed)?;
    let mut rng = GameRng::new(spec.seed);
    let mut world = World::begin_world(
        settings,
        content,
        spec.names.clone(),
        map.map,
        map.placements,
    );
    world.raise_wild_volcanoes(&mut rng);
    for k in 0..wizards {
        let name = match (k, spec.all_ai) {
            (0, false) => "player".to_string(),
            _ => format!("wizard_{}", k + 1),
        };
        world.add_player(PlayerId(k), name);
    }
    let fixed = || WizardBuild {
        name: String::new(),
        gender: Default::default(),
        books: Default::default(),
        retorts: Default::default(),
        spells: Vec::new(),
        banner: None,
        portrait: None,
        preset: true,
    };
    let preset_ids: Vec<u16> = world
        .content()
        .rules
        .wizards
        .defs()
        .iter()
        .map(|w| w.num)
        .collect();
    let mut taken: Vec<u16> = Vec::new();
    let mut builds = Vec::new();
    let mut made: Option<std::collections::VecDeque<WizardBuild>> = None;
    let myrran_retort = world.content().rules.config.targets.myrran_retort;
    let myrran_build = |b: &WizardBuild| b.retorts.contains(&myrran_retort);
    let sides = |builds: &[WizardBuild]| Humans {
        count: humans,
        myrrans: builds
            .iter()
            .take(humans)
            .filter(|b| myrran_build(b))
            .count(),
    };
    for k in 0..wizards as usize {
        let more = k.checked_sub(1).and_then(|k| spec.more_humans.get(k));
        let build = if let Some(human) = more {
            taken.extend(human.preset.filter(|_| human.build.preset));
            human.build.clone()
        } else if k == 0 && !spec.all_ai {
            if let Some(build) = &spec.build {
                if let Some(id) = build.preset.then_some(spec.preset).flatten() {
                    taken.push(id);
                }
                build.clone()
            } else if let Some(&num) = spec.preset.as_ref() {
                taken.push(num);
                let mut build = world
                    .preset_build(num)
                    .ok_or(NewGameError::NoPreset { num })?;
                build.trim_books(settings.wizards.max_books_per_realm);
                build
            } else if !spec.books.is_empty() {
                WizardBuild {
                    name: spec.name.clone().unwrap_or_else(|| "Wizard".into()),
                    gender: spec.gender,
                    books: spec.books.clone(),
                    retorts: spec.retorts.clone(),
                    spells: Vec::new(),
                    banner: None,
                    portrait: None,
                    preset: false,
                }
            } else {
                fixed()
            }
        } else if let Some(build) = settings
            .ai
            .wizards
            .randomise
            .then(|| {
                made.get_or_insert_with(|| {
                    let computers = usize::from(wizards) - humans;
                    let content = world.content().clone();
                    let rules = &content.rules;
                    let plain: Vec<WizardBuild> = (0..computers)
                        .map(|i| plain_computer_build(rules, &spec.names, &mut rng, humans + i))
                        .collect();
                    let sides = sides(&builds);
                    let presets = world.content().rules.wizards.defs().to_vec();
                    crate::computer_wizard::make(
                        &mut world,
                        &presets,
                        &settings,
                        &mut taken,
                        computers,
                        sides,
                        &|i| plain[i].clone(),
                        &mut rng,
                    )
                    .into()
                })
                .pop_front()
            })
            .flatten()
        {
            build
        } else {
            let free: Vec<&u16> = preset_ids.iter().filter(|id| !taken.contains(id)).collect();
            let pick = free
                .get(seed_offset(spec.seed, k) % free.len().max(1))
                .and_then(|&&id| world.preset_build(id).map(|b| (id, b)));
            match pick {
                Some((id, mut b)) => {
                    taken.push(id);
                    crate::computer_wizard::fit_books_and_refill(&mut world, &mut b, &mut rng);
                    b
                }
                None => plain_computer_build(&world.content().rules, &spec.names, &mut rng, k),
            }
        };
        builds.push(build);
    }
    if !settings.ai.wizards.randomise {
        let sides = sides(&builds);
        crate::computer_wizard::balance_planes(
            &mut world,
            &mut builds[humans..],
            sides,
            usize::from(wizards),
            settings.wizards.picks.ai,
            settings.rules.ban_life_and_death,
            &mut rng,
        );
    }
    for (k, build) in builds.iter_mut().enumerate() {
        if k >= humans {
            crate::main_realm_spell::choose_main_realm_spell(&world, build);
        }
        world.create_wizard(PlayerId(k as u8), build, &mut rng)?;
    }
    let mut used = BTreeSet::new();
    for k in 0..wizards {
        let id = PlayerId(k);
        let mut banner = world.player(id).map_or(0, |p| p.banner());
        while used.len() < usize::from(f4x_core::player::BANNER_CHOICES) && used.contains(&banner) {
            banner = (banner + 1) % f4x_core::player::BANNER_CHOICES;
        }
        used.insert(banner);
        if let Some(mut w) = world.wizard_mut(id) {
            w.put(Some(f4x_core::wizard::entity::Banner(banner)));
        }
    }
    let pictures: Vec<u8> = (world.content().rules.wizards.defs().iter())
        .map(|w| f4x_core::wizard::entity::portrait_of(w.num))
        .collect();
    let mut shown = BTreeSet::new();
    for k in 0..wizards {
        let id = PlayerId(k);
        let mut portrait = world.player(id).map_or(0, |p| p.portrait());
        while shown.len() < pictures.len() && shown.contains(&portrait) {
            let at = pictures.iter().position(|&p| p == portrait).unwrap_or(0);
            portrait = pictures[(at + 1) % pictures.len()];
        }
        shown.insert(portrait);
        if let Some(mut w) = world.wizard_mut(id) {
            w.put(Some(f4x_core::wizard::entity::Portrait(portrait)));
        }
    }
    let people: Vec<PlayerId> = (0..wizards).take(humans).map(PlayerId).collect();
    world.set_humans(&people);
    crate::outlander::make_outlanders(&mut world, &people, &mut rng)
        .map_err(|e| NewGameError::Content(vec![format!("the outlanders: {e:?}")]))?;
    world.apply_wizard_settings();
    for k in 0..wizards {
        crate::main_realm_spell::give_main_realm_spell(&mut world, PlayerId(k), &mut rng);
    }
    for k in 0..wizards {
        let id = PlayerId(k);
        let human = world.is_human(id);
        let (gold, mana) = (
            settings.wizards.starting_gold.of(human),
            settings.wizards.starting_mana.of(human),
        );
        if let Some(t) = world.treasury_mut(id) {
            t.gold = HalfInt::from_int(gold);
            t.mana = HalfInt::from_int(mana);
        }
    }
    let race_defs = world.content().rules.races.defs().to_vec();
    let mut races: Vec<u16> = Vec::new();
    for k in 0..wizards as usize {
        let myrran = is_myrran(&world, PlayerId(k as u8));
        let on_plane =
            |r: &&f4x_core::rules::RaceDef| world.content().rules.race_lives_on(r, myrran);
        let id = match spec.race_of(k) {
            Some(want) => {
                let ok = race_defs.iter().filter(on_plane).any(|r| r.num == want);
                if !ok {
                    return Err(NewGameError::RaceNotOnPlane {
                        race: want,
                        myrror: myrran,
                    });
                }
                want
            }
            None => {
                let limited = settings.rules.limit_ai_races
                    && !myrran
                    && world.difficulty() >= world.content().rules.config.limited_ai_races_from;
                let computer = k >= humans;
                let banned = |r: &&f4x_core::rules::RaceDef| {
                    computer && options.ai_races_banned.contains(&r.num)
                };
                // With every race of the plane banned a wizard takes one of the other plane.
                let elsewhere = race_defs.iter().filter(on_plane).all(|r| banned(&r));
                let mut open: Vec<_> = (race_defs.iter())
                    .filter(|r| on_plane(r) != elsewhere && !banned(r))
                    .collect();
                if open.is_empty() {
                    open = race_defs.iter().filter(on_plane).collect();
                }
                let mut all: Vec<u16> = open.into_iter().map(|r| r.num).collect();
                if limited && computer && !elsewhere {
                    let few = &world.content().rules.config.limited_ai_races;
                    let kept: Vec<u16> = (all.iter().copied())
                        .filter(|n| few.iter().any(|r| r.num() == *n))
                        .collect();
                    // With all of them switched off the limit has nothing to choose from.
                    if !kept.is_empty() {
                        all = kept;
                    }
                }
                let free: Vec<u16> = all.iter().copied().filter(|r| !races.contains(r)).collect();
                let pool = if free.is_empty() { all } else { free };
                pool.get(seed_offset(spec.seed, k * 3) % pool.len().max(1))
                    .copied()
                    .ok_or(NewGameError::NoRaces)?
            }
        };
        races.push(id);
    }
    let rolled = settings.basic.original_map_generator.then(|| {
        let planes: Vec<Plane> = (0..wizards)
            .map(|k| {
                if is_myrran(&world, PlayerId(k)) {
                    Plane::Myrror
                } else {
                    Plane::Arcanus
                }
            })
            .collect();
        let lands: Vec<_> = (planes.iter().take(humans))
            .map(|&plane| human_land(&world, plane))
            .collect();
        original::fortress_sites(&mut world, &planes, &lands, &mut rng)
    });
    for k in 0..wizards {
        let site = rolled.clone().flatten().map(|v| v[k as usize]);
        start_player(
            &mut world,
            PlayerId(k),
            wizards,
            races[k as usize],
            site,
            &mut rng,
        )?;
        if settings.rules.extend_tiny_islands {
            build_out_start_island(&mut world, PlayerId(k), &mut rng);
        }
        // After the island is built out: that can turn water next to a capital into land.
        if settings.starting_units.trireme {
            launch_start_ship(&mut world, PlayerId(k), &mut rng);
        }
        reveal_start(&mut world, PlayerId(k), settings.world.start_reveal_radius);
    }
    for &spell in &options.spells_cast_at_start {
        for k in 0..wizards {
            world.start_with_global(PlayerId(k), spell);
        }
    }
    crate::treasure::hand_out(&mut world, &mut rng);
    crate::start_lair::place_start_lairs(&mut world, &mut rng);
    for plane in [Plane::Arcanus, Plane::Myrror] {
        crate::neutral::generate_neutral_cities(&mut world, plane, &mut rng);
    }
    if settings.rules.roads_at_start {
        for plane in [Plane::Arcanus, Plane::Myrror] {
            world.lay_start_roads(plane);
        }
    }
    crate::temperament::assign_temperaments(&mut world, &mut rng);
    // Heroes' abilities are rolled last, so the map and start stay as they were.
    init_heroes(&mut world, &mut rng);
    world.start_with_options(&mut rng);
    world.start_relations();
    world.turn_all_against_human();
    Ok((world, rng))
}

fn seed_offset(seed: u64, k: usize) -> usize {
    seed.wrapping_add(k as u64) as usize
}

fn init_heroes(world: &mut World, rng: &mut GameRng) {
    for kind in 0..world.content().rules.hero_templates.len() {
        world.add_hero(kind, rng);
    }
}

fn plain_computer_build(
    rules: &Rules,
    names: &f4x_def::names::NameBundle,
    rng: &mut GameRng,
    k: usize,
) -> WizardBuild {
    let plain = &rules.config.fallback_wizards;
    let plain = &plain[k % plain.len()];
    let (name, gender) = fallback_name(names, rng, k);
    WizardBuild {
        name,
        gender,
        books: plain.books.iter().copied().collect(),
        retorts: plain.retorts.iter().copied().collect(),
        spells: Vec::new(),
        banner: None,
        portrait: None,
        preset: true,
    }
}

fn fallback_name(
    names: &f4x_def::names::NameBundle,
    rng: &mut GameRng,
    k: usize,
) -> (String, f4x_def::text::Gender) {
    let lists = &names.rivals;
    let Some(list) = lists
        .get(k.saturating_sub(1).min(lists.len().saturating_sub(1)))
        .filter(|l| !l.is_empty())
    else {
        return (format!("rival_{k}"), Default::default());
    };
    list[rand::RngExt::random_range(rng, 0..list.len())].clone()
}

fn is_myrran(world: &World, player: PlayerId) -> bool {
    world
        .wizard(player)
        .is_some_and(|w| w.has(world.content().rules.config.targets.myrran_retort))
}

/// `sin(PI)` is not exactly 0, which on an odd map size decided the rounding of the start row.
fn exact(t: f64) -> f64 {
    [-1.0, 0.0, 1.0]
        .into_iter()
        .find(|snap| (t - snap).abs() < 1e-9)
        .unwrap_or(t)
}

fn round_half_up(v: f64) -> f64 {
    if (v - v.floor() - 0.5).abs() < 1e-9 {
        v.floor() + 1.0
    } else {
        v.round()
    }
}

fn anchor(width: u32, height: u32, k: u8, n: u8) -> (u32, u32) {
    let (w, h) = (f64::from(width), f64::from(height));
    let angle = std::f64::consts::PI + std::f64::consts::TAU * f64::from(k) / f64::from(n);
    (
        round_half_up(w / 2.0 + exact(angle.cos()) * w / 4.0) as u32 % width,
        round_half_up(h / 2.0 + exact(angle.sin()) * h / 3.0).clamp(2.0, h - 3.0) as u32,
    )
}

fn reveal_start(world: &mut World, player: PlayerId, radius: HalfInt) {
    let Some(fortress) = world.wizard(player).and_then(|w| w.fortress()) else {
        return;
    };
    world.restrict_view(player, fortress, radius);
}

fn launch_start_ship(world: &mut World, player: PlayerId, rng: &mut GameRng) {
    let Some(at) = world.wizard(player).and_then(|w| w.fortress()) else {
        return;
    };
    let Some(map) = world.map() else {
        return;
    };
    let grid = map.plane(at.plane);
    let mut best: Option<(usize, Position)> = None;
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            let y = at.y as i32 + dy;
            if y < 0 || y >= grid.height() as i32 {
                continue;
            }
            let pos = Position {
                plane: at.plane,
                x: grid.wrap_x(at.x as i32 + dx),
                y: y as u32,
            };
            let taken = world.economy().lair_at(pos).is_some()
                || world
                    .units()
                    .units_at(pos)
                    .into_iter()
                    .any(|u| world.units().unit_owner(u) != Some(player));
            if taken {
                continue;
            }
            let size = crate::island::water_body(map, world.content(), pos).len();
            if size > best.map_or(0, |(most, _)| most) {
                best = Some((size, pos));
            }
        }
    }
    let rules = &world.content().rules;
    let ship = rules
        .units
        .try_get(rules.config.wizard.start_ship)
        .map(|_| rules.config.wizard.start_ship);
    if let (Some((_, pos)), Some(unit)) = (best, ship) {
        world.apply(
            Command::CreateUnit {
                owner: player,
                pos,
                unit,
            },
            rng,
        );
    }
}

fn build_out_start_island(world: &mut World, player: PlayerId, rng: &mut GameRng) {
    let Some(at) = world.wizard(player).and_then(|w| w.fortress()) else {
        return;
    };
    crate::island::build_out(world, at, rng);
}

/// The land a human is to start on, where the options of the game say so.
fn human_land(world: &World, plane: Plane) -> Option<std::collections::HashSet<(u32, u32)>> {
    let asked = world.human().is_some() && world.option_rules().human_on_largest_land;
    asked.then_some(())?;
    let land = crate::island::largest_land(world.map()?, world.content(), plane);
    Some(land)
}

fn start_player(
    world: &mut World,
    player: PlayerId,
    count: u8,
    race: u16,
    site: Option<Position>,
    rng: &mut GameRng,
) -> Result<(), NewGameError> {
    let rules = &world.content().rules;
    let race_def = rules
        .races
        .by_num(race)
        .ok_or(NewGameError::NoRace { race })?;
    let race_id = rules.races.id_numbered(race_def.num);
    let name = world.names().city(race_def.num, &race_def.id, 0);
    let mut army = race_def.start_army.clone();
    if !world.is_human(player) {
        if let Some(&first) = race_def.start_army.first() {
            army.extend(std::iter::repeat_n(
                first,
                usize::from(world.settings().ai.extra_defenders),
            ));
        }
    }
    let extra = world.settings().starting_units;
    if extra.settler {
        army.extend(
            race_def
                .units
                .iter()
                .copied()
                .find(|&u| rules.units.get(u).is_settler()),
        );
    }
    if extra.magic_spirit {
        army.extend(
            rules
                .units
                .try_get(rules.config.wizard.start_spirit)
                .map(|_| rules.config.wizard.start_spirit),
        );
    }
    let buildings: Vec<_> = world
        .content()
        .rules
        .buildings_tagged(f4x_def::rules::BuildingTag::CapitalStart);
    let plane = if is_myrran(world, player) {
        Plane::Myrror
    } else {
        Plane::Arcanus
    };
    let (width, height) = world
        .map()
        .map(|m| (m.width(), m.height()))
        .ok_or(NewGameError::NoMap)?;
    let (mates, index) = {
        let same: Vec<u8> = (0..count)
            .filter(|&k| is_myrran(world, PlayerId(k)) == (plane == Plane::Myrror))
            .collect();
        let index = same.iter().position(|&k| k == player.0).unwrap_or(0);
        (same.len().max(1) as u8, index as u8)
    };
    let (cx, cy) = anchor(width, height, index, mates);
    let wrap = |a: u32, b: u32| {
        let d = a.abs_diff(b);
        d.min(width - d)
    };
    let mut spots: Vec<(u32, u32)> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .collect();
    spots.sort_by_key(|&(x, y)| (wrap(x, cx).pow(2) + y.abs_diff(cy).pow(2), y, x));
    let fortresses: Vec<Position> = world
        .player_ids()
        .into_iter()
        .filter_map(|p| world.wizard(p)?.fortress())
        .filter(|f| f.plane == plane)
        .collect();
    let wizard_rules = &world.content().rules.config.wizard;
    let climate = usize::from(world.settings().climate_of(plane));
    let need = wizard_rules
        .start_food
        .get(climate)
        .or(wizard_rules.start_food.last())
        .copied()
        .unwrap_or(8 - u32::from(player.0) / 3);
    let ore_max = wizard_rules.start_ore_max;
    let passes: Vec<(u32, u32, u32)> = if site.is_some() {
        vec![(0, 0, 0)]
    } else {
        vec![
            (wizard_rules.start_apart.0, wizard_rules.start_clear.0, need),
            (wizard_rules.start_apart.1, wizard_rules.start_clear.0, need),
            (wizard_rules.start_apart.1, wizard_rules.start_clear.1, need),
            // 1.60: a starting city always has a maximum population of at least 5.
            (0, 0, world.content().rules.config.wizard.min_start_size),
            (0, 0, 0),
        ]
    };
    if let Some(site) = site {
        spots = vec![(site.x, site.y)];
    }
    let mut tries = vec![spots];
    if world.is_human(player) {
        if let Some(land) = human_land(world, plane) {
            let on_it = |at: &(u32, u32)| land.contains(at);
            let first = tries[0].iter().copied().filter(on_it).collect();
            // Where nothing on it will do, the rest of the plane stands behind it.
            tries.insert(0, first);
        }
    }
    let rounds = tries
        .iter()
        .flat_map(|spots| passes.iter().map(move |&pass| (spots, pass)));
    for (spots, (apart, clear, size)) in rounds {
        for &(x, y) in spots {
            let pos = Position { plane, x, y };
            if fortresses
                .iter()
                .any(|f| wrap(f.x, x).max(f.y.abs_diff(y)) < apart)
                || world.can_found_city(pos).is_err()
                || !crate::neutral::clear_of_sites(world, pos, clear)
                || world.economy().site_max_size(pos) < size
                || (size >= need
                    && ore_max.is_some_and(|m| world.economy().site_ore_value(pos) > m))
            {
                continue;
            }
            let events = world.apply(
                Command::PlaceFortress {
                    player,
                    pos,
                    name: name.clone(),
                    race: race_id,
                    population: world.content().rules.config.wizard.capital_figures,
                },
                rng,
            );
            let Some(city) = events.iter().find_map(|e| match e {
                f4x_core::world::Event::FortressPlaced { .. } => None,
                f4x_core::world::Event::CityFounded { city, .. } => Some(*city),
                _ => None,
            }) else {
                continue;
            };
            world.apply(
                Command::SetFarmers {
                    city,
                    farmers: world.content().rules.config.wizard.capital_farmers,
                },
                rng,
            );
            for building in buildings {
                world.scenario_set_building(city, building, true);
            }
            for &unit in &army {
                world.apply(
                    Command::CreateUnit {
                        owner: player,
                        pos,
                        unit,
                    },
                    rng,
                );
            }
            return Ok(());
        }
    }
    Err(NewGameError::NoFortressPlace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::shipped;
    use f4x_def::testdir::TestResult;

    fn spec(seed: u64, wizards: u8) -> NewGame {
        let mut spec = NewGame::with_wizards(wizards);
        spec.seed = seed;
        spec.all_ai = true;
        spec
    }

    #[test]
    fn a_game_is_dealt_its_names_from_the_bundle_and_falls_back_to_ids_without_one() -> TestResult {
        let content = shipped();
        let capital_race = |w: &World| {
            w.economy()
                .cities()
                .into_iter()
                .find(|(_, c, _)| c.owner == PlayerId(0))
                .map(|(_, c, _)| c.name)
        };
        let bare = new_game(content, &spec(3, 2))?.0;
        let race_id = |w: &World| {
            w.wizard(PlayerId(0))
                .and_then(|wizard| wizard.capital_race())
                .map(|r| w.content().rules.races.get(r).id.clone())
        };
        let id = race_id(&bare).ok_or("no capital race")?;
        assert_eq!(capital_race(&bare), Some(format!("{id}_city_00")));
        assert_eq!(bare.units().hero_type_name(0).as_deref(), Some("dwarf"));
        let mut named = spec(3, 2);
        for race in content.rules.races.defs() {
            named
                .names
                .cities
                .insert(race.num, vec![format!("Town of {}", race.id)]);
        }
        named.names.heroes.insert(0, vec!["Brax".into()]);
        let w = new_game(content, &named)?.0;
        assert_eq!(capital_race(&w), Some(format!("Town of {id}")));
        assert_eq!(w.units().hero_type_name(0).as_deref(), Some("Brax"));
        assert_eq!(w.names().heroes[&0], ["Brax"]);
        Ok(())
    }

    #[test]
    fn above_normal_arcanus_computer_wizards_are_limited_to_five_races_unless_the_switch_is_off(
    ) -> TestResult {
        let content = shipped();
        let arcanus_races = |difficulty: u8, limit: bool| -> Result<Vec<u16>, String> {
            let mut out = Vec::new();
            for seed in 0..30 {
                let mut sp = spec(seed, 5);
                sp.settings.basic.difficulty = difficulty;
                sp.settings.rules.limit_ai_races = limit;
                let w = new_game(content, &sp)?.0;
                for k in 0..5 {
                    let race = w
                        .wizard(PlayerId(k))
                        .and_then(|wizard| wizard.capital_race())
                        .ok_or("no race")?;
                    let def = w.content().rules.races.get(race);
                    if !def.myrror {
                        out.push(def.num);
                    }
                }
            }
            Ok(out)
        };
        let limited = arcanus_races(3, true)?;
        assert!(!limited.is_empty());
        assert!(
            limited.iter().all(|n| content
                .rules
                .config
                .limited_ai_races
                .iter()
                .any(|r| r.num() == *n)),
            "{limited:?}"
        );
        assert!(arcanus_races(3, false)?.iter().any(|n| !content
            .rules
            .config
            .limited_ai_races
            .iter()
            .any(|r| r.num() == *n)));
        assert!(arcanus_races(2, true)?.iter().any(|n| !content
            .rules
            .config
            .limited_ai_races
            .iter()
            .any(|r| r.num() == *n)));
        Ok(())
    }

    #[test]
    fn a_retort_is_found_by_name_whatever_the_case_and_punctuation() {
        let rules = &shipped().rules;
        for (id, def) in rules.retorts.iter() {
            for typed in [
                def.id.to_uppercase(),
                def.id.replace('_', " "),
                def.id.replace('_', "-"),
                def.id.replace('_', " ").to_uppercase(),
            ] {
                assert_eq!(parse_retort(rules, &typed), Some(id), "{typed}");
            }
        }
        assert_eq!(parse_retort(rules, "no such retort"), None);
        assert_eq!(parse_retort(rules, ""), None);
        for (id, def) in rules.retorts.iter() {
            assert_eq!(parse_retort(rules, &def.id), Some(id), "{}", def.id);
        }
    }

    fn every_start_spot_case() -> impl Iterator<Item = (u32, u32, u8, u8)> {
        let most = shipped().settings.max_opponents + 1;
        f4x_def::settings::GameSettings::range_of::<u16>("basic.map_width").flat_map(move |w| {
            f4x_def::settings::GameSettings::range_of::<u16>("basic.map_height").flat_map(
                move |h| {
                    (1..=most)
                        .flat_map(move |n| (0..n).map(move |k| (u32::from(w), u32::from(h), k, n)))
                },
            )
        })
    }

    #[test]
    fn the_start_spots_are_inside_the_map_and_apart_for_every_size_and_number_of_wizards() {
        let most = shipped().settings.max_opponents + 1;
        for w in f4x_def::settings::GameSettings::range_of::<u16>("basic.map_width").map(u32::from)
        {
            for h in
                f4x_def::settings::GameSettings::range_of::<u16>("basic.map_height").map(u32::from)
            {
                for n in 1..=most {
                    let spots: Vec<_> = (0..n).map(|k| anchor(w, h, k, n)).collect();
                    assert!(
                        spots.iter().all(|&(x, y)| x < w && (2..h - 2).contains(&y)),
                        "{w}x{h} {n} wizards: {spots:?}"
                    );
                    let mut unique = spots.clone();
                    unique.sort_unstable();
                    unique.dedup();
                    assert_eq!(unique.len(), spots.len(), "{w}x{h} {n} wizards: {spots:?}");
                }
            }
        }
        assert!(anchor(60, 40, 0, 2).0 < anchor(60, 40, 1, 2).0);
    }

    #[test]
    fn the_start_spot_is_stable_over_every_size() {
        for (w, h, k, n) in every_start_spot_case() {
            let angle = std::f64::consts::PI + std::f64::consts::TAU * f64::from(k) / f64::from(n);
            let (fw, fh) = (f64::from(w), f64::from(h));
            let values = [
                fw / 2.0 + exact(angle.cos()) * fw / 4.0,
                fh / 2.0 + exact(angle.sin()) * fh / 3.0,
            ];
            for v in values {
                let off = (v - v.floor() - 0.5).abs();
                assert!(
                    off < 1e-9 || off > 1e-4,
                    "{w}x{h} {k}/{n}: {v} is {off} from a half"
                );
            }
            let a32 = std::f32::consts::PI + std::f32::consts::TAU * f32::from(k) / f32::from(n);
            let (w32, h32) = (w as f32, h as f32);
            let x32 = (w32 / 2.0 + a32.cos() * w32 / 4.0).round() as u32 % w;
            let y32 = (h32 / 2.0 + a32.sin() * h32 / 3.0)
                .round()
                .clamp(2.0, h32 - 3.0) as u32;
            let (x, y) = anchor(w, h, k, n);
            let near_half = |v: f64| (v - v.floor() - 0.5).abs() < 1e-9;
            if !near_half(values[0]) {
                assert_eq!(x, x32, "{w}x{h} {k}/{n}");
            }
            if !near_half(values[1]) {
                assert_eq!(y, y32, "{w}x{h} {k}/{n}");
            }
        }
    }

    #[test]
    fn a_start_row_that_is_exactly_a_half_goes_up_on_every_odd_height() {
        for h in f4x_def::settings::GameSettings::range_of::<u16>("basic.map_height")
            .map(u32::from)
            .filter(|h| h % 2 == 1)
        {
            let y = anchor(60, h, 0, 5).1;
            assert_eq!(y, h / 2 + 1, "height {h}");
        }
    }

    #[test]
    fn the_rivals_names_come_from_the_seed_and_the_slot_and_are_not_empty() {
        let list = |tag: &str| -> Vec<(String, f4x_def::text::Gender)> {
            (0..10)
                .map(|i| (format!("{tag}{i}"), Default::default()))
                .collect()
        };
        let names = f4x_def::names::NameBundle {
            rivals: vec![list("a"), list("b"), list("c"), list("d")],
            ..Default::default()
        };
        let name = |seed, k| fallback_name(&names, &mut GameRng::new(seed), k).0;
        assert_eq!(name(5, 1), name(5, 1));
        assert!(!name(5, 1).is_empty());
        let distinct: std::collections::BTreeSet<_> = (0..40).map(|s| name(s, 1)).collect();
        assert!(distinct.len() > 1, "the seed picks among the ten");
        assert!(name(3, 1).starts_with('a') && name(3, 2).starts_with('b'));
        assert!(
            name(3, 9).starts_with('d'),
            "the last list serves the later slots"
        );
        let none = f4x_def::names::NameBundle::default();
        assert_eq!(fallback_name(&none, &mut GameRng::new(5), 2).0, "rival_2");
    }

    #[test]
    fn the_plain_computer_wizards_take_the_fallback_builds_in_turn() {
        let rules = &f4x_def::testdir::shipped().rules;
        let builds = &rules.config.fallback_wizards;
        for k in 0..2 * builds.len() {
            let made = plain_computer_build(rules, &Default::default(), &mut GameRng::new(4), k);
            let build = &builds[k % builds.len()];
            assert_eq!(made.books, build.books.iter().copied().collect());
            assert_eq!(made.retorts, build.retorts.iter().copied().collect());
            assert!(made.preset);
        }
    }

    #[test]
    fn a_game_is_refused_for_bad_settings_or_too_many_rivals() {
        let c = shipped();
        let mut bad = spec(1, 3);
        bad.settings.basic.difficulty = 9;
        assert!(new_game(c, &bad).is_err());
        let mut many = spec(1, 3);
        many.settings.basic.opponents = c.settings.max_opponents + 1;
        let err = new_game(c, &many).err();
        let refused = match &err {
            Some(NewGameError::TooManyOpponents { .. }) => true,
            Some(NewGameError::Settings(issues)) => issues
                .iter()
                .any(|i| i.detail.first().map(String::as_str) == Some("opponents")),
            _ => false,
        };
        assert!(refused, "{err:?}");
    }

    #[test]
    fn with_the_setting_every_start_town_stands_on_land_enough_to_play_on() -> TestResult {
        for seed in 0..40 {
            let mut spec = spec(seed, 4);
            spec.settings.rules.extend_tiny_islands = true;
            let w = new_game(shipped(), &spec)?.0;
            let map = w.map().ok_or("no map")?;
            for k in 0..4 {
                let at = w
                    .wizard(PlayerId(k))
                    .and_then(|wizard| wizard.fortress())
                    .ok_or("no fortress")?;
                let mass = crate::island::land_mass(map, w.content(), at, usize::MAX);
                assert!(
                    mass.len() >= w.content().rules.config.map.start_land as usize,
                    "seed {seed}, wizard {k}: {} squares",
                    mass.len()
                );
            }
        }
        Ok(())
    }

    #[test]
    fn with_the_setting_no_city_at_the_start_is_cramped() -> TestResult {
        for seed in 0..30 {
            let mut spec = spec(seed, 3);
            spec.settings.rules.extend_tiny_islands = true;
            let w = new_game(shipped(), &spec)?.0;
            let map = w.map().ok_or("no map")?;
            let cities: Vec<Position> = w
                .economy()
                .cities()
                .iter()
                .map(|(_, _, c)| Position {
                    plane: c.plane,
                    x: c.x,
                    y: c.y,
                })
                .collect();
            assert!(cities.len() > 3, "seed {seed}: neutral cities were placed");
            for at in cities {
                let mass = crate::island::land_mass(map, w.content(), at, usize::MAX);
                assert!(
                    mass.len() >= w.content().rules.config.map.start_land as usize,
                    "seed {seed}, {at:?}: {} squares",
                    mass.len()
                );
                let near = crate::island::land_near(map, w.content(), at);
                assert!(
                    near >= w.content().rules.config.map.start_land_near as usize,
                    "seed {seed}, {at:?}: {near} squares to work"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn without_the_setting_the_map_is_left_as_generated() -> TestResult {
        let content = shipped();
        let land = |on: bool| -> Result<usize, Box<dyn std::error::Error>> {
            let mut total = 0;
            for seed in 0..10 {
                let mut spec = spec(seed, 4);
                spec.settings.rules.extend_tiny_islands = on;
                let w = new_game(content, &spec)?.0;
                let map = w.map().ok_or("no map")?;
                for plane in [Plane::Arcanus, Plane::Myrror] {
                    for y in 0..map.height() {
                        for x in 0..map.width() {
                            let t = map.plane(plane).get(x as i32, y as i32);
                            let class = t.and_then(|t| content.terrains.get(t)).map(|d| d.class);
                            total += usize::from(
                                class != Some(f4x_core::map::terrain::TerrainClass::Ocean),
                            );
                        }
                    }
                }
            }
            Ok(total)
        };
        assert!(
            land(true)? > land(false)?,
            "building out adds land somewhere"
        );
        Ok(())
    }

    #[test]
    fn every_wizard_starts_with_a_capital_an_army_and_a_small_view() -> TestResult {
        let w = new_game(shipped(), &spec(2, 3))?.0;
        for k in 0..3 {
            let p = PlayerId(k);
            let fortress = w
                .wizard(p)
                .and_then(|wizard| wizard.fortress())
                .ok_or("no fortress")?;
            let city = w.economy().city_at(fortress).ok_or("no capital")?;
            let start = &w.content().rules.config.wizard;
            assert_eq!(w.city_population(city).figures, start.capital_figures);
            assert_eq!(w.city_farmers(city), start.capital_farmers);
            let built = w.city_buildings(city);
            for b in w
                .content()
                .rules
                .buildings_tagged(f4x_def::rules::BuildingTag::CapitalStart)
            {
                assert!(built.contains(&b), "wizard {k} lacks building {}", b.num());
            }
            let army = w.units().units_at(fortress);
            assert!(!army.is_empty() && army.len() <= 2, "{} units", army.len());
            assert!(w.is_explored(p, fortress));
            let seen = w.explored_squares(p);
            let all = 2
                * w.map().ok_or("no map")?.width() as usize
                * w.map().ok_or("no map")?.height() as usize;
            assert!(
                seen > 0 && seen < all / 4,
                "wizard {k} sees {seen} of {all}"
            );
        }
        Ok(())
    }

    #[test]
    fn a_myrran_wizard_starts_on_myrror_and_the_others_on_arcanus() -> TestResult {
        let mut s = spec(2, 3);
        s.retorts.insert(Retort::new(9 /* myrran */));
        s.all_ai = false;
        s.books.insert(Realm::Nature, 8);
        s.settings.ai.wizards.randomise = false;
        let w = new_game(shipped(), &s)?.0;
        let plane = |k| {
            w.wizard(PlayerId(k))
                .and_then(|wizard| wizard.fortress())
                .map(|f| f.plane)
        };
        assert_eq!(plane(0), Some(Plane::Myrror));
        assert_eq!(plane(1), Some(Plane::Arcanus));
        assert_eq!(plane(2), Some(Plane::Arcanus));
        Ok(())
    }

    #[test]
    fn the_same_seed_makes_the_same_world_and_another_seed_another() -> TestResult {
        let game = |seed| -> Result<(String, u64), Box<dyn std::error::Error>> {
            let (world, rng) = new_game(shipped(), &spec(seed, 3))?;
            Ok((world.snapshot().to_text()?, rng.draws()))
        };
        assert_eq!(game(4)?, game(4)?);
        assert_ne!(game(4)?.0, game(5)?.0);
        Ok(())
    }
}
