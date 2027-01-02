//! What a city produces each turn, after the original's formulas plus content modifiers.

use crate::spell::city::CityEffect;
use crate::spell::global_enchantment::GlobalEffect;
use f4x_def::half_int::HalfInt;
use f4x_def::quarter_int::QuarterInt;
use f4x_def::rules::CityCount;
use std::borrow::Cow;
use std::collections::HashSet;

use crate::city::{City, CityInfo};
use crate::map::ground::{Changed, Ground, SquareChange};
use crate::map::terrain::TerrainClass;
use crate::map::{Map, Plane, Position};
use crate::player::MONSTERS;
use crate::player::{Owner, PlayerId};
use f4x_def::content::Content;

use crate::rules::stats::{compute, compute_half, passive_modifiers, Modifier, Source};
use crate::rules::{CityRules, RaceDef, Realm, Stat};
use crate::unit::UnitView;

use crate::world::World;

mod breakdown;
pub use breakdown::{Breakdown, Item, Line, Resource};

pub const TENS_PER_FIGURE: u32 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Population {
    pub figures: u32,
    pub tens: u32,
}

struct Land {
    blighted: i32,
    terrain_food: QuarterInt,
    production_percent: i32,
    mine_mana: HalfInt,
    mine_gold: HalfInt,
    wild_food: HalfInt,
    cost_reduction: i32,
}

fn scale(
    scaled: &[crate::rules::Scaled],
    source: Source,
    built: &[crate::rules::BuildingId],
    count_of: impl Fn(CityCount) -> Option<u32>,
) -> Vec<Modifier> {
    let mut mods = Vec::new();
    for s in scaled {
        if s.needs.is_some_and(|n| !built.contains(&n)) {
            continue;
        }
        let Some(count) = count_of(s.per) else {
            continue;
        };
        // Land comes in halves of a square.
        let parts = if s.per.in_half_squares() { 2 } else { 1 };
        let count = s.cap.map_or(count, |c| count.min(c * parts));
        let (num, den) = match s.better_with {
            Some((with, num, den)) if built.contains(&with) => (num, den),
            _ => s.ratio.unwrap_or((1, 1)),
        };
        let den = den.max(1) * parts;
        let round = if s.up { den - 1 } else { 0 };
        let value = s.times.unwrap_or(1) * ((count * num + round) / den) as i32;
        if value != 0 {
            let value = if s.halves {
                HalfInt::from_raw(value)
            } else {
                HalfInt::from_int(value)
            };
            mods.push(Modifier::amount(
                s.stat,
                crate::rules::ModOp::Add,
                value,
                source,
            ));
        }
    }
    mods
}

/// Farmers bring half of what goes beyond `limit`.
fn food_with(
    mods: &[Modifier],
    farmer_rate: HalfInt,
    limit: HalfInt,
    wild_food: HalfInt,
    farmers: u32,
) -> HalfInt {
    let farmer_rate = compute_half(Stat::FarmerFood, farmer_rate, mods);
    let mut food = compute_half(Stat::CityFood, farmer_rate * farmers as i32, mods);
    if food > limit {
        let over = food - limit;
        let kept = over / 2;
        let back = compute(Stat::OverfarmingReturnPercent, 0, mods).max(0);
        food = limit + kept + (over - kept).percent(back);
    }
    let more = |food: HalfInt, stat| food + food.percent(compute(stat, 0, mods).max(-100));
    let land = more(
        more(food, Stat::CityFoodAfterPercent) + wild_food,
        Stat::CityFoodLandPercent,
    );
    let flat = compute_half(Stat::CityFoodFlat, HalfInt::ZERO, mods);
    let eaten = compute_half(Stat::CityFoodEaten, HalfInt::ZERO, mods);
    (more(land + flat, Stat::CityFoodTotalPercent) - eaten).max(HalfInt::ZERO)
}

/// The share of an output a siege takes: `squares` out of `of`.
fn siege_loss(amount: HalfInt, (squares, of): (u32, u32)) -> HalfInt {
    if amount > HalfInt::ZERO && squares > 0 {
        amount.scaled(i64::from(squares), i64::from(of))
    } else {
        HalfInt::ZERO
    }
}

pub(crate) fn remote_loss(amount: HalfInt, percent: i32) -> HalfInt {
    if amount > HalfInt::ZERO && percent > 0 {
        amount.scaled(i64::from(percent), 100)
    } else {
        HalfInt::ZERO
    }
}

pub(crate) fn food_after_remote(food: HalfInt, figures: u32, percent: i32) -> HalfInt {
    food - remote_loss(food - HalfInt::from_int(figures as i32), percent)
}

/// A city's food after what the difficulty adds, a siege, the distance and what the difficulty takes.
fn food_of_level(
    food: HalfInt,
    figures: u32,
    siege: (u32, u32),
    remote: i32,
    bonus: &crate::player::Bonus,
) -> HalfInt {
    let gross = food + HalfInt::from_int(bonus.city_food);
    let gross = gross - siege_loss(gross, siege);
    let left = food_after_remote(gross, figures, remote);
    // Food is counted in halves by the scripts.
    left - left.percent(bonus.cuts.food)
}

pub struct FoodBasis {
    figures: u32,
    rebels: u32,
    mods: Vec<Modifier>,
    race_id: Option<crate::rules::RaceId>,
    farm_limit: HalfInt,
    wild_food: HalfInt,
    max_size: u32,
    built: Vec<crate::rules::BuildingId>,
    bonus: crate::player::Bonus,
    remote: i32,
    siege: (u32, u32),
}

impl Population {
    pub fn people(self) -> u32 {
        self.figures * 1000 + self.tens * 10
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Farmers(pub u32);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Buildings(pub Vec<crate::rules::BuildingId>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CityRace(pub crate::rules::RaceId);

/// What a wizard's reforms add to minerals, in percent of what the mineral gives by itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OreBonus {
    /// To its gold and to what it takes off the cost of units.
    pub goods: i32,
    pub power: i32,
    /// To what a miners guild adds, to all of them.
    pub guild: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SquareCtx {
    pub gaia: bool,
    pub blight_proof: bool,
    pub miners: bool,
    pub ore: OreBonus,
    pub dwarf: bool,
    pub half_ore: bool,
    pub owner: Option<(PlayerId, crate::map::Plane)>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SquareYield {
    pub terrain_food: QuarterInt,
    pub wild_food: HalfInt,
    pub production: i32,
    pub gold: HalfInt,
    pub mana: HalfInt,
    pub cost_reduction: i32,
    pub corrupted: bool,
    pub spoiled: bool,
}

/// A square of the ocean's terrain; a lake that no river runs into counts as shore.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Water {
    RiverLake,
    Mouth,
    Shore,
    Open,
}

impl SquareCtx {
    pub const SITE: SquareCtx = SquareCtx {
        gaia: false,
        blight_proof: false,
        miners: false,
        ore: OreBonus {
            goods: 0,
            power: 0,
            guild: 0,
        },
        half_ore: false,
        dwarf: false,
        owner: None,
    };
}

impl SquareYield {
    pub fn food(&self) -> HalfInt {
        self.terrain_food.floor_half() + self.wild_food
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CityEconomy {
    pub figures: u32,
    pub farmers: u32,
    pub workers: u32,
    pub rebels: u32,
    pub max_size: u32,
    pub food: HalfInt,
    pub production: HalfInt,
    pub gold: HalfInt,
    pub gold_upkeep: HalfInt,
    pub research: i32,
    pub mana: HalfInt,
    pub growth_tens: i32,
    pub unit_cut: i32,
}

/// Whether a city works the square so far from it: the block around it, `radius` squares each way, without its
/// corners.
pub fn in_area(radius: u32, dx: i32, dy: i32) -> bool {
    let (dx, dy) = (dx.unsigned_abs(), dy.unsigned_abs());
    dx <= radius && dy <= radius && (dx, dy) != (radius, radius)
}

pub fn area_offsets(radius: u32) -> impl Iterator<Item = (i32, i32)> {
    let side = -(radius as i32)..=radius as i32;
    side.clone()
        .flat_map(move |dy| side.clone().map(move |dx| (dx, dy)))
        .filter(move |&(dx, dy)| in_area(radius, dx, dy))
}

pub fn works(radius: u32, width: u32, city: Position, at: Position) -> bool {
    let dx = wrap_distance(width, city.x, at.x) as i32;
    city.plane == at.plane && in_area(radius, dx, city.y.abs_diff(at.y) as i32)
}

fn wrap_distance(width: u32, a: u32, b: u32) -> u32 {
    let d = a.abs_diff(b);
    d.min(width - d)
}

#[derive(Clone, Copy)]
pub struct Economy<'a> {
    pub(crate) ecs: &'a hecs::World,
    pub(crate) map: Option<&'a Map>,
    pub(crate) content: &'a Content,
    pub(crate) events: &'a crate::world_event::Events,
    pub(crate) trade_pacts: Option<&'a crate::diplomacy::Diplomacy>,
    /// Who is at war with whom, for a city's siege.
    pub(crate) wars: Option<&'a crate::diplomacy::Diplomacy>,
    pub(crate) diagonal_extra: bool,
    pub(crate) river_roads: bool,
    pub(crate) settlers_cost_citizen: bool,
    pub(crate) max_tile: usize,
    pub(crate) max_city_size: u32,
    pub(crate) round: u32,
    pub(crate) min_city_distance: u32,
    pub(crate) max_battle_side: usize,
    pub(crate) miners_half_ore: bool,
    pub(crate) ship_room: Option<(PlayerId, &'a crate::fast::FastSet<Position>)>,
    pub(crate) own_cities: Option<(PlayerId, &'a crate::fast::FastSet<Position>)>,
    pub(crate) supposed: Option<Supposed>,
    pub(crate) supposed_tax: Option<(PlayerId, u8)>,
    pub(crate) occupancy: Option<&'a crate::unit::occupancy::Occupancy>,
    pub(crate) city_index: Option<&'a crate::city::index::CityIndex>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supposed {
    City(hecs::Entity, crate::rules::SpellId, PlayerId),
    Global(PlayerId, crate::rules::SpellId),
    LiftedCity(hecs::Entity, crate::rules::SpellId),
    LiftedGlobal(PlayerId, crate::rules::SpellId),
    Square(SquareChange),
    Fortress {
        player: PlayerId,
        race: Option<crate::rules::RaceId>,
        plane: Plane,
    },
    /// One more building, and nothing in production: Housing or Trade Goods would blur what it gives.
    Building(hecs::Entity, crate::rules::BuildingId),
    Producing(
        hecs::Entity,
        Option<crate::city::production::ProductionItem>,
    ),
}

/// What stands in a city, with the building supposed to stand there.
pub(crate) enum Built<'a> {
    Held(hecs::Ref<'a, Buildings>),
    Supposed(Vec<crate::rules::BuildingId>),
}

impl std::ops::Deref for Built<'_> {
    type Target = [crate::rules::BuildingId];

    fn deref(&self) -> &Self::Target {
        match self {
            Built::Held(b) => &b.0,
            Built::Supposed(b) => b,
        }
    }
}

impl<'a> Economy<'a> {
    fn producing(&self, city: hecs::Entity) -> Option<crate::city::production::ProductionItem> {
        match self.supposed {
            Some(Supposed::Producing(c, item)) if c == city => item,
            Some(Supposed::Building(c, _)) if c == city => None,
            _ => self.city_production(city).item,
        }
    }

    pub(crate) fn built(&self, city: hecs::Entity) -> Option<Built<'a>> {
        let held = self.ecs.get::<&Buildings>(city).ok()?;
        let more = match self.supposed {
            Some(Supposed::Building(c, more)) if c == city => Some(more),
            Some(Supposed::City(c, spell, _)) if c == city => {
                self.content.rules.spells.get(spell).builds
            }
            _ => None,
        };
        Some(match more {
            Some(more) if !held.0.contains(&more) => {
                Built::Supposed(held.0.iter().copied().chain([more]).collect())
            }
            _ => Built::Held(held),
        })
    }

    pub fn max_battle_side(&self) -> usize {
        self.max_battle_side
    }

    /// With the choices of a new game as the content has them; a world puts its own in their place.
    pub fn new(ecs: &'a hecs::World, map: Option<&'a Map>, content: &'a Content) -> Self {
        let rules = content.settings.new_game_rules();
        Economy {
            ecs,
            map,
            content,
            events: &crate::world_event::NONE,
            trade_pacts: None,
            wars: None,
            diagonal_extra: false,
            river_roads: false,
            settlers_cost_citizen: true,
            max_tile: rules.max_tile,
            max_city_size: u32::from(rules.max_city_size),
            min_city_distance: u32::from(rules.min_city_distance),
            round: 0,
            max_battle_side: rules.max_battle_side,
            miners_half_ore: false,
            ship_room: None,
            own_cities: None,
            supposed: None,
            supposed_tax: None,
            occupancy: None,
            city_index: None,
        }
    }

    pub fn with_tax(mut self, player: PlayerId, rate: u8) -> Self {
        self.supposed_tax = Some((player, rate));
        self
    }

    fn tax_rate(&self, owner: PlayerId) -> usize {
        match self.supposed_tax {
            Some((player, rate)) if player == owner => rate as usize,
            _ => crate::player::component::<crate::player::Tax>(self.ecs, owner).map_or(1, |t| t.0)
                as usize,
        }
    }

    pub fn with_supposed(mut self, supposed: Supposed) -> Self {
        self.supposed = Some(supposed);
        self
    }

    pub(crate) fn city_spells(&self, city: hecs::Entity) -> Vec<(crate::rules::SpellId, PlayerId)> {
        let mut spells = crate::spell::instance::Spells::new(self.ecs).city_enchantments(city);
        match self.supposed {
            Some(Supposed::City(c, spell, caster))
                if c == city && !spells.iter().any(|&(s, _)| s == spell) =>
            {
                spells.push((spell, caster));
            }
            Some(Supposed::LiftedCity(c, spell)) if c == city => {
                spells.retain(|&(s, _)| s != spell)
            }
            _ => {}
        }
        spells
    }

    pub(crate) fn keeps_global(&self, player: PlayerId, effect: GlobalEffect) -> bool {
        self.keeps_global_as(player, self.wizard(player), effect)
    }

    fn keeps_global_as(
        &self,
        player: PlayerId,
        wizard: Option<crate::wizard::entity::Wizard<'_>>,
        effect: GlobalEffect,
    ) -> bool {
        let rules = &self.content.rules;
        if matches!(self.supposed, Some(Supposed::LiftedGlobal(p, spell))
            if p == player && effect.is_in(rules.spells.get(spell)))
        {
            return false;
        }
        wizard
            .is_some_and(|m| crate::spell::global_enchantment::magic_has_effect(&m, rules, effect))
            || matches!(self.supposed, Some(Supposed::Global(p, spell))
            if p == player && effect.is_in(rules.spells.get(spell)))
    }

    pub(crate) fn ground<'m>(&self, map: &'m Map, plane: Plane) -> Changed<'m> {
        let change = match self.supposed {
            Some(Supposed::Square(c)) if c.at.plane == plane => Some(c),
            _ => None,
        };
        Changed {
            grid: map.plane(plane),
            change,
        }
    }

    fn capital_race(&self, player: PlayerId) -> Option<crate::rules::RaceId> {
        if let Some(Supposed::Fortress {
            player: p,
            race: Some(r),
            ..
        }) = self.supposed
        {
            if p == player {
                return Some(r);
            }
        }
        if let Some(crate::player::PlayerKind::Race(r)) =
            crate::player::component::<crate::player::PlayerKind>(self.ecs, player).map(|k| *k)
        {
            return Some(r);
        }
        crate::wizard::entity::find(self.ecs, player).and_then(|w| w.capital_race())
    }

    pub fn with_wars(mut self, wars: &'a crate::diplomacy::Diplomacy) -> Self {
        self.wars = Some(wars);
        self
    }

    pub fn with_trade_pacts(mut self, pacts: Option<&'a crate::diplomacy::Diplomacy>) -> Self {
        self.trade_pacts = pacts;
        self
    }

    pub fn with_max_tile(mut self, max: usize) -> Self {
        self.max_tile = max;
        self
    }

    pub fn with_round(mut self, round: u32) -> Self {
        self.round = round;
        self
    }

    pub fn with_city_limits(mut self, max_size: u32, min_distance: u32) -> Self {
        self.max_city_size = max_size;
        self.min_city_distance = min_distance;
        self
    }

    pub fn max_city_size(&self) -> u32 {
        self.max_city_size
    }

    pub fn min_city_distance(&self) -> u32 {
        self.min_city_distance
    }

    pub fn with_max_battle_side(mut self, max: usize) -> Self {
        self.max_battle_side = max;
        self
    }

    pub fn farmer_food(&self, race: Option<&RaceDef>) -> HalfInt {
        race.and_then(|r| r.farmer_food)
            .unwrap_or(self.content.rules.config.city.farmer_food)
    }

    pub fn worker_production(&self, race: Option<&RaceDef>) -> HalfInt {
        race.and_then(|r| r.worker_production)
            .unwrap_or(self.content.rules.config.city.worker_production)
    }

    pub fn with_miners_half_ore(mut self, half: bool) -> Self {
        self.miners_half_ore = half;
        self
    }

    pub fn with_settlers_cost_citizen(mut self, cost: bool) -> Self {
        self.settlers_cost_citizen = cost;
        self
    }

    pub fn costs_a_citizen(&self, unit: crate::rules::UnitId) -> bool {
        self.settlers_cost_citizen && self.content.rules.units.get(unit).is_settler()
    }

    pub fn with_river_roads(mut self, on: bool) -> Self {
        self.river_roads = on;
        self
    }

    pub fn with_diagonal_extra(mut self, extra: bool) -> Self {
        self.diagonal_extra = extra;
        self
    }

    pub fn with_ship_room(
        mut self,
        owner: PlayerId,
        squares: &'a crate::fast::FastSet<Position>,
    ) -> Self {
        self.ship_room = Some((owner, squares));
        self
    }

    pub fn own_city_squares(&self, owner: PlayerId) -> crate::fast::FastSet<Position> {
        let mut squares = crate::fast::FastSet::default();
        let Some(player) = crate::player::find_entity(self.ecs, owner) else {
            return squares;
        };
        for row in self.city_rows().iter() {
            if row.owner == player {
                squares.insert(row.at);
            }
        }
        squares
    }

    pub fn with_own_cities(
        mut self,
        owner: PlayerId,
        squares: &'a crate::fast::FastSet<Position>,
    ) -> Self {
        self.own_cities = Some((owner, squares));
        self
    }

    pub(crate) fn city_of_owner_at(&self, pos: Position, owner: Option<PlayerId>) -> bool {
        if let (Some((o, squares)), Some(owner)) = (self.own_cities, owner) {
            if o == owner {
                return squares.contains(&pos);
            }
        }
        self.city_at(pos)
            .is_some_and(|c| self.city_owner(c) == owner)
    }

    pub fn with_events(mut self, events: &'a crate::world_event::Events) -> Self {
        self.events = events;
        self
    }

    pub(crate) fn units(&self) -> UnitView<'a> {
        let view = UnitView::new(self.ecs, self.content);
        match self.occupancy {
            Some(index) => view.with_occupancy(index),
            None => view,
        }
    }

    pub(crate) fn with_occupancy(
        mut self,
        occupancy: &'a crate::unit::occupancy::Occupancy,
    ) -> Self {
        self.occupancy = Some(occupancy);
        self
    }

    pub(crate) fn with_city_index(mut self, index: &'a crate::city::index::CityIndex) -> Self {
        self.city_index = Some(index);
        self
    }

    pub(crate) fn wizard(&self, id: PlayerId) -> Option<crate::wizard::entity::Wizard<'a>> {
        crate::wizard::entity::find(self.ecs, id)
    }

    pub(crate) fn city_rows(&self) -> std::borrow::Cow<'_, [crate::city::index::CityRow]> {
        match self.city_index {
            Some(index) => std::borrow::Cow::Borrowed(index.rows(self.ecs)),
            None => std::borrow::Cow::Owned(crate::city::index::scan_rows(self.ecs)),
        }
    }

    pub fn cities(&self) -> Vec<(hecs::Entity, CityInfo, Position)> {
        let mut rows = self.city_rows().into_owned();
        rows.sort_by_key(|row| row.key);
        rows.into_iter()
            .filter_map(|row| {
                let owner = crate::player::id_of(self.ecs, row.owner)?;
                let name = self.ecs.get::<&City>(row.city).ok()?.name.clone();
                Some((row.city, CityInfo { name, owner }, row.at))
            })
            .collect()
    }

    pub fn city_positions(&self) -> Vec<Position> {
        self.city_rows().iter().map(|row| row.at).collect()
    }

    pub fn city_places(
        &self,
        keep: impl Fn(PlayerId, Position) -> bool,
    ) -> Vec<(hecs::Entity, PlayerId, Position)> {
        let rows = self.city_rows();
        let mut out: Vec<_> = rows
            .iter()
            .filter_map(|row| {
                let owner = crate::player::id_of(self.ecs, row.owner)?;
                keep(owner, row.at).then_some((row.key, row.city, owner, row.at))
            })
            .collect();
        out.sort_by_key(|&(key, ..)| key);
        out.into_iter()
            .map(|(_, city, owner, at)| (city, owner, at))
            .collect()
    }

    pub fn cities_of(&self, owner: PlayerId) -> Vec<(hecs::Entity, Position)> {
        let Some(player) = crate::player::find_entity(self.ecs, owner) else {
            return Vec::new();
        };
        let rows = self.city_rows();
        let mut out: Vec<_> = rows
            .iter()
            .filter(|row| row.owner == player)
            .map(|row| (row.key, row.city, row.at))
            .collect();
        out.sort_by_key(|&(key, ..)| key);
        out.into_iter().map(|(_, city, at)| (city, at)).collect()
    }

    pub fn city_area(&self, at: Position) -> Vec<(Position, bool)> {
        let Some(map) = self.map else {
            return Vec::new();
        };
        let (w, h) = (map.width() as i32, map.height() as i32);
        let radius = self.content.rules.config.city.area_radius;
        let reach = 2 * radius;
        let others: Vec<Position> = self
            .city_rows()
            .iter()
            .map(|row| row.at)
            .filter(|p| {
                p.plane == at.plane
                    && *p != at
                    && wrap_distance(map.width(), p.x, at.x) <= reach
                    && p.y.abs_diff(at.y) <= reach
            })
            .collect();
        let mut out = Vec::new();
        for (dx, dy) in area_offsets(radius) {
            let y = at.y as i32 + dy;
            if !(0..h).contains(&y) {
                continue;
            }
            let x = (at.x as i32 + dx).rem_euclid(w) as u32;
            let square = Position {
                plane: at.plane,
                x,
                y: y as u32,
            };
            let shared = others
                .iter()
                .any(|&o| works(radius, map.width(), o, square));
            out.push((square, shared));
        }
        out
    }

    pub(crate) fn another_keeps(&self, owner: Option<PlayerId>, effect: GlobalEffect) -> bool {
        self.ecs.query::<&PlayerId>().iter().any(|&id| {
            id != crate::player::MONSTERS && Some(id) != owner && self.keeps_global(id, effect)
        })
    }

    fn others_keep_curses(&self, owner: Option<PlayerId>) -> (bool, bool, bool) {
        let (mut armageddon, mut wasting, mut doomsday) = (false, false, false);
        for (player, &id) in self.ecs.query::<(hecs::Entity, &PlayerId)>().iter() {
            if id == crate::player::MONSTERS || Some(id) == owner {
                continue;
            }
            let wizard = crate::wizard::entity::of_player(self.ecs, player)
                .map(|w| crate::wizard::entity::Wizard::new(self.ecs, w));
            let keeps = |effect| self.keeps_global_as(id, wizard, effect);
            armageddon = armageddon || keeps(GlobalEffect::Armageddon);
            wasting = wasting || keeps(GlobalEffect::GreatWasting);
            doomsday = doomsday || keeps(GlobalEffect::Doomsday);
        }
        (armageddon, wasting && !armageddon, doomsday)
    }

    pub fn city_modifiers(&self, city: hecs::Entity) -> Vec<Modifier> {
        let rules = &self.content.rules;
        let mut mods = Vec::new();
        if let Ok(race) = self.ecs.get::<&CityRace>(city) {
            let def = rules.races.get(race.0);
            mods.extend(passive_modifiers(&def.effects, Source::Race(race.0)));
            let built = self.built(city);
            let built = built.as_deref().unwrap_or_default();
            mods.extend(scale(&def.scaled, Source::Race(race.0), built, |per| {
                self.held_count(city, built, (0, 0), per)
            }));
        }
        mods.extend(self.relation_modifiers(city));
        if let Some(buildings) = self.built(city) {
            let evil = self.evil_presence_active(city);
            let owner = self.city_owner(city);
            let devout = owner.and_then(|o| self.wizard(o)).map_or(100, |m| {
                m.stat(&self.content.rules, Stat::ReligiousPercent, 100)
            });
            let (mut power, mut pacify) = (0, 0);
            let (armageddon, wasting, doomsday) = self.others_keep_curses(owner);
            for &b in buildings.iter() {
                let def = rules.buildings.get(b);
                let mut found = passive_modifiers(&def.effects, Source::Building(b));
                if let Some(m) = owner.and_then(|o| self.wizard(o)) {
                    for re in def.reformed.iter().filter(|re| m.knows(re.reform)) {
                        let from = Source::Spell(re.reform);
                        found.extend(passive_modifiers(&re.effects, from));
                        found.extend(scale(&re.scaled, from, &buildings, |per| {
                            self.held_count(city, &buildings, (0, 0), per)
                        }));
                    }
                }
                found.extend(self.scaled_modifiers(&buildings, b, |per| {
                    self.held_count(city, &buildings, (0, 0), per)
                }));
                let calm_only = rules.config.spell_effects.changes.evil_presence_calm;
                if evil && calm_only {
                    let religious = def.tags.contains(&crate::rules::BuildingTag::Religious);
                    found.retain(|m| {
                        m.stat != Stat::StartingXp
                            && !(m.stat == Stat::CityUnrest && religious && m.value.floor() < 0)
                    });
                }
                if evil && !calm_only && def.tags.contains(&crate::rules::BuildingTag::Religious) {
                    found.retain(|m| m.stat != Stat::CityMana);
                }
                if def.tags.contains(&crate::rules::BuildingTag::Religious) {
                    for m in &found {
                        match m.stat {
                            Stat::CityMana => power += m.value.floor(),
                            Stat::CityUnrest => pacify -= m.value.floor(),
                            _ => {}
                        }
                    }
                }
                mods.extend(found);
            }
            mods.extend(owner.map_or_else(Vec::new, |o| self.book_modifiers(o)));
            mods.extend(owner.map_or_else(Vec::new, |o| self.admin_modifiers(o)));
            mods.extend(owner.map_or_else(Vec::new, |o| self.realm_wide_modifiers(city, o)));
            let changes = &rules.config.spell_effects.changes;
            if changes.life_force_power_a_citizen != 0
                && owner.is_some_and(|o| self.keeps_global(o, GlobalEffect::LifeForce))
            {
                let figures = self.ecs.get::<&Population>(city).map_or(0, |p| p.figures);
                mods.push(Modifier::new(
                    Stat::CityMana,
                    crate::rules::ModOp::Add,
                    changes.life_force_power_a_citizen * figures as i32,
                    Source::Other,
                ));
            }
            if changes.heavenly_light_power != 0
                && self.city_has_effect(city, CityEffect::HeavenlyLight)
            {
                mods.push(Modifier::new(
                    Stat::CityMana,
                    crate::rules::ModOp::Add,
                    changes.heavenly_light_power,
                    Source::Other,
                ));
            }
            if owner.is_some_and(|o| self.keeps_global(o, GlobalEffect::Enlightenment)) {
                let figures = self.ecs.get::<&Population>(city).map_or(0, |p| p.figures);
                mods.push(Modifier::new(
                    Stat::CityResearch,
                    crate::rules::ModOp::Add,
                    rules.config.spell_effects.enlightenment_research * figures as i32,
                    Source::Other,
                ));
            }
            let calm = owner
                .and_then(|o| self.wizard(o))
                .map_or(0, |m| m.stat(&self.content.rules, Stat::CityUnrest, 0));
            if calm != 0 {
                mods.push(Modifier::new(
                    Stat::CityUnrest,
                    crate::rules::ModOp::Add,
                    calm,
                    Source::Other,
                ));
            }
            let unit_cost = owner
                .and_then(|o| self.wizard(o))
                .map_or(0, |m| m.stat(&self.content.rules, Stat::UnitCostPercent, 0));
            if unit_cost != 0 {
                mods.push(Modifier::new(
                    Stat::UnitCostPercent,
                    crate::rules::ModOp::Add,
                    unit_cost,
                    Source::Other,
                ));
            }
            if armageddon || wasting {
                mods.push(Modifier::new(
                    Stat::CityUnrest,
                    crate::rules::ModOp::Add,
                    if armageddon {
                        self.content.rules.config.spell_effects.armageddon_unrest
                    } else {
                        self.content.rules.config.spell_effects.wasting_unrest
                    },
                    Source::Other,
                ));
            }
            if doomsday {
                mods.push(Modifier::new(
                    Stat::CityUnrest,
                    crate::rules::ModOp::Add,
                    rules.config.spell_effects.doomsday_unrest,
                    Source::Other,
                ));
            }
            let rituals = self.city_has_effect(city, CityEffect::DarkRituals);
            let factor = if self.city_has_effect(city, CityEffect::DarkRitual) {
                rules.config.spell_effects.dark_ritual_percent
            } else if rituals {
                200
            } else {
                100
            };
            let dimmed = match rules.config.spell_effects.changes.eternal_night {
                Some(kept) if self.another_keeps(owner, GlobalEffect::EternalNight) => kept as i32,
                _ => 100,
            };
            if dimmed < 100 {
                mods.push(Modifier::new(
                    Stat::CityMana,
                    crate::rules::ModOp::Add,
                    power * dimmed / 100 - power,
                    Source::Other,
                ));
            }
            let missions = self.missions_of(city);
            let less = compute(Stat::ReligiousPowerPercent, 0, &mods).max(-100);
            if less != 0 {
                mods.push(Modifier::new(
                    Stat::CityMana,
                    crate::rules::ModOp::Add,
                    (power + missions) * less / 100,
                    Source::Other,
                ));
            }
            let study = compute(Stat::BuildingResearchPercent, 0, &mods).max(-100);
            if study != 0 {
                let of_buildings: i32 = mods
                    .iter()
                    .filter(|m| m.stat == Stat::CityResearch)
                    .filter(|m| matches!(m.source, Source::Building(_)))
                    .map(|m| m.value.floor())
                    .sum();
                mods.push(Modifier::new(
                    Stat::CityResearch,
                    crate::rules::ModOp::Add,
                    of_buildings * study / 100,
                    Source::Other,
                ));
            }
            let scaled = self.spell_scaled(city, &buildings, |per| {
                self.held_count(city, &buildings, self.religion_of(&buildings), per)
            });
            mods.extend(scaled);
            let percent = devout * factor / 100;
            let religious = power * percent / 100 + missions * devout / 100;
            if religious > power {
                mods.push(Modifier::new(
                    Stat::CityMana,
                    crate::rules::ModOp::Add,
                    religious - power,
                    Source::Other,
                ));
            }
            let calming = owner.and_then(|o| self.wizard(o)).map_or(devout, |m| {
                m.stat(&self.content.rules, Stat::ReligiousPacifyPercent, devout)
            });
            if calming > 100 && pacify > 0 {
                mods.push(Modifier::new(
                    Stat::CityUnrest,
                    crate::rules::ModOp::Add,
                    -(pacify * calming / 100 - pacify),
                    Source::Other,
                ));
            }
            let books = |realm| {
                owner
                    .and_then(|o| self.wizard(o))
                    .is_some_and(|m| m.books_in(realm) > 0)
            };
            let moon = self.events.moon_mana(
                &self.content.rules.config.events,
                religious,
                books(Realm::Life),
                books(Realm::Death),
            );
            if moon != 0 {
                mods.push(Modifier::new(
                    Stat::CityMana,
                    crate::rules::ModOp::Add,
                    moon,
                    Source::Other,
                ));
            }
        }
        for (spell, _) in self.city_spells(city) {
            mods.extend(passive_modifiers(
                &rules.spells.get(spell).effects,
                Source::Spell(spell),
            ));
        }
        for running in self.events.running(&rules.config.events) {
            mods.extend(running.city_percent.iter().map(|&(stat, percent)| {
                Modifier::new(stat, crate::rules::ModOp::Percent, percent, Source::Other)
            }));
        }
        if self.events.on_city(
            crate::world_event::EventKind::PopulationBoom,
            self.units().serial_of(city),
        ) {
            mods.push(Modifier::new(
                Stat::CityGrowthPercent,
                crate::rules::ModOp::Add,
                100,
                Source::Other,
            ));
        }
        mods.extend(self.units().temp_modifiers(city));
        mods
    }

    /// What the global enchantments and reforms of every wizard give a city of `owner`
    /// (`TargetSel::AllOwnCities` of its own, `AllEnemyCities` of the others).
    fn realm_wide_modifiers(&self, city: hecs::Entity, owner: PlayerId) -> Vec<Modifier> {
        use crate::rules::effects::{Effect, TargetSel, Trigger};
        let rules = &self.content.rules;
        let race = self.ecs.get::<&CityRace>(city).ok().map(|r| r.0);
        let facts = f4x_def::rules::facts::Facts {
            of_home_race: race.is_some() && self.capital_race(owner) == race,
            ..Default::default()
        };
        let holds = |rule: &f4x_def::rules::effects::EffectRule| {
            f4x_def::rules::facts::eval(&rule.condition, &facts)
        };
        let mut mods = Vec::new();
        let mut once = std::collections::BTreeSet::new();
        for (entity, &player) in self.ecs.query::<(hecs::Entity, &PlayerId)>().iter() {
            if player == crate::player::MONSTERS {
                continue;
            }
            let Some(wizard) = crate::wizard::entity::of_player(self.ecs, entity)
                .map(|w| crate::wizard::entity::Wizard::new(self.ecs, w))
            else {
                continue;
            };
            let wanted = if player == owner {
                TargetSel::AllOwnCities
            } else {
                TargetSel::AllEnemyCities
            };
            let reforms = wizard.known_reforms(rules);
            for spell in wizard.global().into_iter().chain(reforms) {
                let def = rules.spells.get(spell);
                let first: &[_] = if once.insert((spell, player == owner)) {
                    &def.once
                } else {
                    &[]
                };
                for rule in def.effects.iter().chain(first) {
                    if rule.when != Trigger::Passive || rule.target != wanted || !holds(rule) {
                        continue;
                    }
                    if let Effect::Modify {
                        stat,
                        op,
                        value,
                        types,
                    } = rule.effect
                    {
                        mods.push(
                            Modifier::amount(stat, op, value, Source::Spell(spell)).of_types(types),
                        );
                    }
                }
            }
        }
        mods
    }

    fn book_modifiers(&self, owner: PlayerId) -> Vec<Modifier> {
        let Some(m) = self.wizard(owner) else {
            return Vec::new();
        };
        let mut mods = Vec::new();
        for r in m.retorts() {
            let Some(per) = self
                .content
                .rules
                .retorts
                .try_get(r)
                .and_then(|d| d.per_book)
            else {
                continue;
            };
            for (realm, stat) in [
                (Realm::Life, Stat::CityGold),
                (Realm::Sorcery, Stat::CityResearch),
                (Realm::Chaos, Stat::CityMana),
                (Realm::Death, Stat::CityProduction),
            ] {
                let percent = per.percent(m.books_in(realm));
                if percent != 0 {
                    mods.push(Modifier::new(
                        stat,
                        crate::rules::ModOp::Percent,
                        percent,
                        Source::Retort(r),
                    ));
                }
            }
        }
        mods
    }

    /// The wizard's percent of administrative skill in a realm, and whose it is.
    pub(crate) fn admin_percent(&self, owner: PlayerId, realm: Realm) -> Option<(i32, Source)> {
        let rule = self.content.rules.config.city.admin_skill.as_ref()?;
        let m = self.wizard(owner)?;
        let books = m.books_in(realm);
        if books <= 0 {
            return None;
        }
        let best = m
            .retorts()
            .iter()
            .filter_map(|&r| {
                let def = self.content.rules.retorts.try_get(r)?;
                Some((r, def.admin_skill.as_ref()?))
            })
            .max_by_key(|(_, a)| a.times);
        let (times, again, source) = best.map_or((1, false, Source::Other), |(r, a)| {
            (a.times, a.again.contains(&realm), Source::Retort(r))
        });
        let once = (books + rule.extra_books) * times;
        Some((if again { once * 2 } else { once }, source))
    }

    fn admin_modifiers(&self, owner: PlayerId) -> Vec<Modifier> {
        let Some(rule) = self.content.rules.config.city.admin_skill.as_ref() else {
            return Vec::new();
        };
        rule.gives
            .iter()
            .filter_map(|&(realm, stat)| {
                let (percent, source) = self.admin_percent(owner, realm)?;
                let op = crate::rules::ModOp::Percent;
                Some(Modifier::new(stat, op, percent, source))
            })
            .collect()
    }

    /// The percent of administrative skill that power gets.
    pub(crate) fn admin_power_percent(&self, owner: PlayerId) -> i32 {
        let rule = self.content.rules.config.city.admin_skill.as_ref();
        let realm = rule.and_then(|r| r.gives.iter().find(|(_, stat)| *stat == Stat::CityMana));
        realm
            .and_then(|&(realm, _)| self.admin_percent(owner, realm))
            .map_or(0, |(percent, _)| percent)
    }

    /// How much more the cities' combat casting skill is worth to this wizard.
    pub(crate) fn admin_casting_percent(&self, owner: PlayerId) -> i32 {
        let Some(wizard) = self.wizard(owner) else {
            return 0;
        };
        wizard
            .retorts()
            .iter()
            .filter_map(|&r| self.content.rules.retorts.try_get(r))
            .filter_map(|d| d.admin_skill.as_ref()?.casting)
            .filter_map(|realm| Some(self.admin_percent(owner, realm)?.0))
            .sum()
    }

    /// Citizens the administrative skill makes room for, in parts of so many to one.
    fn admin_room(&self, owner: PlayerId, whole: u32) -> u32 {
        let Some(rule) = self.content.rules.config.city.admin_skill.as_ref() else {
            return 0;
        };
        let Some(m) = self.wizard(owner) else {
            return 0;
        };
        let times = m
            .retorts()
            .iter()
            .filter_map(|&r| self.content.rules.retorts.try_get(r))
            .filter_map(|d| d.admin_skill.as_ref())
            .map(|a| a.times)
            .max()
            .unwrap_or(1);
        // A quarter of a citizen for every two books.
        u32::try_from(m.books_in(rule.room) * times).unwrap_or(0) * whole / 8
    }

    /// Room for citizens from what the wizard is, in parts of so many to one.
    fn retort_room(
        &self,
        city: hecs::Entity,
        race: Option<crate::rules::RaceId>,
        whole: u32,
    ) -> u32 {
        let Some(owner) = self.city_owner(city) else {
            return 0;
        };
        let Some(m) = self.wizard(owner) else {
            return 0;
        };
        let home = race.is_some() && self.capital_race(owner) == race;
        let of_retorts: u32 = m
            .retorts()
            .iter()
            .filter_map(|&r| self.content.rules.retorts.try_get(r))
            .map(|d| {
                let books = d
                    .per_book
                    .map_or(0, |p| p.people(m.books_in(Realm::Nature)));
                books + if home { d.home_race_size } else { 0 }
            })
            .sum();
        of_retorts * whole + self.admin_room(owner, whole)
    }

    pub fn city_has_building(
        &self,
        city: hecs::Entity,
        building: crate::rules::BuildingId,
    ) -> bool {
        self.built(city).is_some_and(|b| b.contains(&building))
    }

    pub fn city_has_tag(&self, city: hecs::Entity, tag: crate::rules::BuildingTag) -> bool {
        self.built(city).is_some_and(|b| {
            b.iter()
                .any(|&b| self.content.rules.buildings.get(b).tags.contains(&tag))
        })
    }

    fn road_trade(
        &self,
        city: hecs::Entity,
        at: Position,
        race: Option<crate::rules::RaceId>,
    ) -> i32 {
        let Some(map) = self.map else {
            return 0;
        };
        let grid = map.plane(at.plane);
        let Some(net) = grid.road_net(at.x as i32, at.y as i32) else {
            return 0;
        };
        let owner = self.city_owner(city);
        let pact_percent = self.content.rules.config.diplomacy.trade_pact_percent;
        let mut total = 0;
        for row in self.city_rows().iter() {
            let (e, p) = (row.city, row.at);
            if e == city
                || p.plane != at.plane
                || grid.road_net(p.x as i32, p.y as i32) != Some(net)
            {
                continue;
            }
            let Some(c_owner) = crate::player::id_of(self.ecs, row.owner) else {
                continue;
            };
            let pop = self.ecs.get::<&Population>(e).map_or(0, |p| p.figures) as i32;
            let other = self.ecs.get::<&CityRace>(e).ok().map(|r| r.0);
            let partner = self
                .trade_pacts
                .zip(owner)
                .is_some_and(|(pacts, o)| pacts.has_trade_pact(o, c_owner));
            total += if partner {
                pop * pact_percent
            } else if other == race {
                pop / 2
            } else {
                pop
            };
        }
        total
    }

    pub fn square_food(&self, grid: &impl Ground, x: i32, y: i32) -> HalfInt {
        let Some(def) = grid.get(x, y).and_then(|t| self.content.terrains.get(t)) else {
            return HalfInt::ZERO;
        };
        let food = def.food;
        if def.class == TerrainClass::Ocean {
            return food.max(match self.water_at(grid, x, y) {
                Water::RiverLake => HalfInt::from_int(2),
                Water::Mouth => self.content.rules.config.city.river_mouth_food,
                Water::Shore => HalfInt::HALF,
                Water::Open => HalfInt::ZERO,
            });
        }
        if grid.has_river(x, y) {
            return food.max(HalfInt::from_int(2));
        }
        food
    }

    /// What kind of water a square of the ocean's terrain is.
    fn water_at(&self, grid: &impl Ground, x: i32, y: i32) -> Water {
        let land = |dx: i32, dy: i32| {
            grid.get(x + dx, y + dy)
                .and_then(|t| self.content.terrains.get(t))
                .is_some_and(|d| d.class != TerrainClass::Ocean)
        };
        let mut shore = 0;
        let mut river_in = false;
        for (dx, dy) in [
            (-1, -1),
            (0, -1),
            (1, -1),
            (-1, 0),
            (1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ] {
            if !land(dx, dy) {
                continue;
            }
            if (dx == 0 || dy == 0) && grid.has_river(x + dx, y + dy) {
                river_in = true;
            } else {
                shore += 1;
            }
        }
        if river_in && grid.is_lake(x, y) {
            Water::RiverLake
        } else if river_in && shore <= 3 {
            Water::Mouth
        } else if shore > 0 || river_in {
            Water::Shore
        } else {
            Water::Open
        }
    }

    pub fn square_ctx(&self, city: hecs::Entity) -> Option<SquareCtx> {
        let owner = self.city_owner(city)?;
        let race = self
            .ecs
            .get::<&CityRace>(city)
            .ok()
            .map(|r| self.content.rules.races.get(r.0));
        let blight_proof = self.keeps_global(owner, GlobalEffect::GreatWasting);
        Some(SquareCtx {
            gaia: self.city_has_effect(city, CityEffect::GaiasBlessing),
            blight_proof,
            miners: self.city_has_building(city, self.content.rules.config.targets.miners_guild),
            dwarf: race.is_some_and(|r| r.double_mining),
            half_ore: self.miners_half_ore || self.content.rules.config.city.miners_guild_half_ore,
            ore: OreBonus {
                goods: self.wizard_stat_of(owner, Stat::MineralBonusPercent),
                power: self.wizard_stat_of(owner, Stat::MineralPowerPercent),
                guild: self.wizard_stat_of(owner, Stat::MinersGuildPercent),
            },
            owner: self
                .ecs
                .get::<&Position>(city)
                .ok()
                .map(|p| (owner, p.plane)),
        })
    }

    pub fn square_yield(
        &self,
        grid: &impl Ground,
        x: i32,
        y: i32,
        shared: bool,
        ctx: SquareCtx,
    ) -> SquareYield {
        let mut out = SquareYield::default();
        if grid
            .get(x, y)
            .and_then(|t| self.content.terrains.get(t))
            .is_none()
        {
            return out;
        }
        out.corrupted = grid.is_corrupted(x, y);
        out.spoiled = out.corrupted && !ctx.blight_proof;
        if out.spoiled {
            return out;
        }
        out.terrain_food = QuarterInt::from_half(self.square_food(grid, x, y));
        out.production = self.square_production(grid, x, y, ctx.gaia);
        if let Some(own) = self.volcano_production(grid, x, y, ctx) {
            out.production = own;
        }
        if shared {
            out.terrain_food = QuarterInt::half_of(self.square_food(grid, x, y));
            out.production /= 2;
        }
        if let Some(f) = grid
            .mineral(x, y)
            .and_then(|f| self.content.features.try_get(f))
        {
            let b = f.city;
            let scale = |mut v: HalfInt, miners_factor: (i64, i64)| {
                if ctx.half_ore {
                    // `EcoGold.CAS`, `EcoPower.CAS`.
                    let own = v;
                    if ctx.dwarf {
                        v += own;
                    }
                    if ctx.miners {
                        v += own.scaled(miners_factor.0 - miners_factor.1, miners_factor.1);
                    }
                } else {
                    if ctx.dwarf {
                        v = v * 2;
                    }
                    if ctx.miners {
                        v = v.scaled(miners_factor.0, miners_factor.1);
                    }
                }
                if shared {
                    v = v / 2;
                }
                v
            };
            let guild = if ctx.miners { ctx.ore.guild } else { 0 };
            let halved = |v: HalfInt| if shared { v / 2 } else { v };
            let more = |v: HalfInt, percent: i32| halved(v.percent((percent + guild).max(0)));
            out.gold = scale(b.gold, (3, 2)) + more(b.gold, ctx.ore.goods);
            out.mana = scale(b.mana, (3, 2)) + more(b.mana, ctx.ore.power);
            out.wild_food = if shared { b.food / 2 } else { b.food };
            // With `miners_guild_half_ore` (1.50 note 251) the guild adds half instead of doubling.
            let mut cut = b.unit_cost_percent;
            if ctx.half_ore {
                // `ProdCost.CAS`.
                let own = cut;
                if ctx.dwarf {
                    cut += own;
                }
                if ctx.miners {
                    cut += own / 2;
                }
            } else {
                if ctx.dwarf {
                    cut *= 2;
                }
                if ctx.miners {
                    cut *= 2;
                }
            }
            if shared {
                cut /= 2;
            }
            let own = if shared {
                b.unit_cost_percent / 2
            } else {
                b.unit_cost_percent
            };
            out.cost_reduction = cut + own * (ctx.ore.goods + guild) / 100;
        }
        out
    }

    pub(crate) fn square_production(&self, grid: &impl Ground, x: i32, y: i32, gaia: bool) -> i32 {
        let Some(def) = grid.get(x, y).and_then(|t| self.content.terrains.get(t)) else {
            return 0;
        };
        let base = if grid.has_river(x, y) {
            0
        } else {
            def.production_percent
        };
        if gaia && def.class.is_forest() {
            let factor = self
                .content
                .rules
                .config
                .spell_effects
                .changes
                .gaia_forest_factor;
            base * factor.max(2) as i32
        } else {
            base
        }
    }

    pub fn site_square(&self, player: PlayerId, at: Position) -> SquareYield {
        let Some(map) = self.map else {
            return SquareYield::default();
        };
        let grid = &self.ground(map, at.plane);
        let ctx = SquareCtx {
            owner: Some((player, at.plane)),
            ..SquareCtx::SITE
        };
        self.square_yield(grid, at.x as i32, at.y as i32, false, ctx)
    }

    fn volcano_production(
        &self,
        grid: &impl Ground,
        x: i32,
        y: i32,
        ctx: SquareCtx,
    ) -> Option<i32> {
        let rule = self.content.rules.config.city.volcano_production?;
        let (city_owner, plane) = ctx.owner?;
        let volcano = match grid.volcano_change(x, y) {
            Some(changed) => changed,
            None => self.volcano_at(Position {
                plane,
                x: x.rem_euclid(self.map?.width() as i32) as u32,
                y: u32::try_from(y).ok()?,
            }),
        }?;
        Some(if volcano == city_owner {
            rule.owner
        } else {
            rule.other
        })
    }

    pub fn site_max_size(&self, at: Position) -> u32 {
        let Some(map) = self.map else {
            return 0;
        };
        let grid = &self.ground(map, at.plane);
        let ctx = SquareCtx::SITE;
        let (mut food, mut wild_food) = (QuarterInt::ZERO, HalfInt::ZERO);
        for (p, shared) in self.city_area(at) {
            let sq = self.square_yield(grid, p.x as i32, p.y as i32, shared, ctx);
            food += sq.terrain_food;
            wild_food += sq.wild_food;
        }
        ((food + wild_food).floor().max(0) as u32).min(self.max_city_size)
    }

    pub fn site_ore_value(&self, at: Position) -> u32 {
        let Some(map) = self.map else {
            return 0;
        };
        let grid = map.plane(at.plane);
        self.city_area(at)
            .iter()
            .filter_map(|(p, _)| grid.mineral(p.x as i32, p.y as i32))
            .filter_map(|f| self.content.features.try_get(f))
            .map(|f| f.start_value)
            .sum()
    }

    pub fn city_min_farmers(&self, city: hecs::Entity) -> u32 {
        let figures = self.ecs.get::<&Population>(city).map_or(0, |p| p.figures);
        let Some(basis) = self.food_basis(city) else {
            return figures;
        };
        let feeds = |f: u32| self.food_at(&basis, f) >= HalfInt::from_int(figures as i32);
        let (mut low, mut high) = (0, figures);
        while low < high {
            let mid = low + (high - low) / 2;
            if feeds(mid) {
                high = mid;
            } else {
                low = mid + 1;
            }
        }
        low
    }

    pub fn city_economy(&self, city: hecs::Entity) -> Option<CityEconomy> {
        let farmers = self.ecs.get::<&Farmers>(city).map_or(0, |f| f.0);
        self.city_economy_with(city, farmers)
    }

    /// Power from the missions `owner` keeps in other wizards' cities.
    pub fn mission_power(&self, owner: PlayerId) -> i32 {
        self.cities()
            .into_iter()
            .flat_map(|(c, _, _)| self.city_spells(c))
            .filter(|&(_, by)| by == owner)
            .filter_map(|(s, _)| self.content.rules.spells.get(s).mission)
            .map(|m| m.power)
            .sum()
    }

    /// The power of its wizard's missions, which comes to the city of the fortress as power of religion.
    fn missions_of(&self, city: hecs::Entity) -> i32 {
        let sends = |o: &PlayerId| {
            self.wizard(*o).is_some_and(|w| {
                let known = w.known();
                known
                    .iter()
                    .any(|&s| self.content.rules.spells.get(s).mission.is_some())
            })
        };
        match self.city_owner(city).filter(sends) {
            Some(owner) if self.is_fortress_city(city) => self.mission_power(owner),
            _ => 0,
        }
    }

    /// Power from each forest square of the world, for a wizard with Roots of Genesis.
    pub fn forest_power(&self, owner: PlayerId) -> i32 {
        let each = self.content.rules.config.spell_effects.roots_forest_power;
        let kept = each != 0 && self.keeps_global(owner, GlobalEffect::RootsOfGenesis);
        let Some(map) = self.map.filter(|_| kept) else {
            return 0;
        };
        let mut forests = 0;
        for plane in [Plane::Arcanus, Plane::Myrror] {
            let grid = map.plane(plane);
            for y in 0..grid.height() {
                for x in 0..grid.width() {
                    let at = Position { plane, x, y };
                    forests += i32::from(self.terrain_class_at(at) == Some(TerrainClass::Forest));
                }
            }
        }
        forests * each
    }

    pub fn blight_power(&self, owner: PlayerId) -> i32 {
        let kept = self.keeps_global(owner, GlobalEffect::GreatWasting);
        let Some(map) = self.map.filter(|_| kept) else {
            return 0;
        };
        let mut squares: Vec<Position> = Vec::new();
        for (_, city, at) in self.cities() {
            if city.owner != owner {
                continue;
            }
            for (p, _) in self.city_area(at) {
                if self
                    .ground(map, p.plane)
                    .is_corrupted(p.x as i32, p.y as i32)
                    && !squares.contains(&p)
                {
                    squares.push(p);
                }
            }
        }
        squares.len() as i32
    }

    fn land_of(&self, city: hecs::Entity, at: Position, ctx: SquareCtx) -> Option<Land> {
        let map = self.map?;
        let grid = &self.ground(map, at.plane);
        let area = self.city_area(at);
        let mut blighted = 0i32;
        let (mut terrain_food, mut production_percent) = (QuarterInt::ZERO, 0i32);
        let (mut mine_mana, mut cost_reduction) = (HalfInt::ZERO, 0);
        let mut mine_gold = HalfInt::ZERO;
        let mut wild_food = HalfInt::ZERO;
        for &(p, shared) in &area {
            let sq = self.square_yield(grid, p.x as i32, p.y as i32, shared, ctx);
            blighted += i32::from(sq.corrupted);
            terrain_food += sq.terrain_food;
            production_percent += sq.production;
            mine_gold += sq.gold;
            mine_mana += sq.mana;
            wild_food += sq.wild_food;
            cost_reduction += sq.cost_reduction;
        }
        cost_reduction += self.shared_mineral_cut(city);
        let gaia = &self.content.rules.config.spell_effects.changes;
        if gaia.gaia_size_percent.is_none() && self.city_has_effect(city, CityEffect::GaiasBlessing)
        {
            terrain_food = terrain_food.percent(150);
        }
        Some(Land {
            blighted,
            terrain_food,
            production_percent,
            mine_mana,
            mine_gold,
            wild_food,
            cost_reduction,
        })
    }

    fn wizard_stat_of(&self, player: PlayerId, stat: Stat) -> i32 {
        self.wizard(player)
            .map_or(0, |m| m.stat(&self.content.rules, stat, 0))
    }

    /// The minerals in the land of a city.
    fn minerals_near(&self, city: hecs::Entity) -> std::collections::BTreeSet<u16> {
        let (Some(map), Ok(at)) = (self.map, self.ecs.get::<&Position>(city).map(|p| *p)) else {
            return Default::default();
        };
        let grid = map.plane(at.plane);
        self.city_area(at)
            .into_iter()
            .filter_map(|(p, _)| grid.mineral(p.x as i32, p.y as i32))
            .filter_map(|f| self.content.features.try_get(f))
            .map(|f| f.num)
            .collect()
    }

    /// Minerals another city of the wizard holds count half where the city has none itself.
    fn shared_mineral_cut(&self, city: hecs::Entity) -> i32 {
        let Some(owner) = self.city_owner(city) else {
            return 0;
        };
        if self.wizard_stat_of(owner, Stat::SharesMinerals) <= 0 {
            return 0;
        }
        let own = self.minerals_near(city);
        let others: std::collections::BTreeSet<u16> = self
            .cities()
            .into_iter()
            .filter(|(c, info, _)| info.owner == owner && *c != city)
            .flat_map(|(c, _, _)| self.minerals_near(c))
            .filter(|n| !own.contains(n))
            .collect();
        self.content
            .features
            .iter()
            .filter(|(_, f)| others.contains(&f.num))
            .map(|(_, f)| f.city.unit_cost_percent / 2)
            .sum()
    }

    #[allow(clippy::too_many_arguments)]
    fn city_rebels(
        &self,
        city: hecs::Entity,
        at: Position,
        owner: PlayerId,
        race_id: Option<crate::rules::RaceId>,
        figures: u32,
        blighted: i32,
        blight_proof: bool,
        mods: &[Modifier],
    ) -> u32 {
        let rules = &self.content.rules;
        let tax_rate = self.tax_rate(owner);
        let capital = self.capital_race(owner);
        let racial = match (capital, race_id) {
            (Some(c), Some(r)) if compute(Stat::NoRacialUnrest, 0, mods) <= 0 => {
                rules
                    .config
                    .unrest_between(c.num(), r.num())
                    .map_or(0, i32::from)
                    * 10
            }
            _ => 0,
        };
        let tax_unrest = rules
            .config
            .tax_unrest_percent
            .get(tax_rate)
            .copied()
            .unwrap_or(0) as i32;
        let unrest_percent = compute(
            Stat::CityUnrestPercent,
            racial + tax_unrest + self.bonus_of(owner).unrest,
            mods,
        );
        let blight_unrest = if blight_proof { 0 } else { blighted };
        let raw_rebels = (figures as i32 * unrest_percent / 100 + blight_unrest).max(0);
        let mut pacify = -compute(Stat::CityUnrest, 0, mods);
        // The wiki and the original's code say two; its help text does not.
        if self.city_has_effect(city, CityEffect::GaiasBlessing) {
            pacify += 2;
        }
        if self.keeps_global(owner, GlobalEffect::JustCause) {
            pacify += 1;
        }
        if pacify < raw_rebels {
            let police = self
                .units()
                .units_at(at)
                .into_iter()
                .filter(|&u| self.units().unit_owner(u) == Some(owner))
                .filter(|&u| {
                    self.units().unit_def(u).is_some_and(|d| {
                        d.kind.is_normal() || d.kind == crate::rules::UnitKind::Hero
                    })
                })
                .count()
                .min(self.max_battle_side()) as i32;
            let police = police.max(compute(Stat::PoliceAtLeast, 0, mods));
            pacify += self.police_order(city, owner, police);
        }
        let stream = self.city_has_effect(city, CityEffect::StreamOfLife);
        let calmed = match self.content.rules.config.spell_effects.changes.stream_calms {
            _ if !stream => 0,
            Some(calmed) => calmed,
            None => return 0,
        };
        let mut left = (raw_rebels - pacify - calmed).max(0);
        if left > 0 && race_id.is_some() && capital == race_id {
            for b in self.built(city).iter().flat_map(|b| b.iter()) {
                let stays = rules.buildings.get(*b).home_unrest_percent;
                left = left * stays.unwrap_or(100) / 100;
            }
        }
        left.min(figures as i32) as u32
    }

    fn scaled_modifiers(
        &self,
        built: &[crate::rules::BuildingId],
        b: crate::rules::BuildingId,
        count_of: impl Fn(CityCount) -> Option<u32>,
    ) -> Vec<Modifier> {
        let scaled = &self.content.rules.buildings.get(b).scaled;
        scale(scaled, Source::Building(b), built, count_of)
    }

    /// The neighbouring squares that enemies hold, out of how many it takes to take it all.
    fn siege(&self, at: Position, owner: PlayerId) -> (u32, u32) {
        let Some(of) = self.content.rules.config.city.siege_squares else {
            return (0, 1);
        };
        let Some(map) = self.map.as_ref() else {
            return (0, of);
        };
        let grid = map.plane(at.plane);
        let mut held = 0;
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                let y = at.y as i32 + dy;
                if (dx, dy) == (0, 0) || !(0..grid.height() as i32).contains(&y) {
                    continue;
                }
                let near = Position {
                    plane: at.plane,
                    x: grid.wrap_x(at.x as i32 + dx),
                    y: y as u32,
                };
                let enemy = self
                    .units()
                    .units_at(near)
                    .into_iter()
                    // The guards of a lair keep to it.
                    .find(|&u| !self.units().unit_is_hiding(u))
                    .and_then(|u| self.units().unit_owner(u))
                    .is_some_and(|them| {
                        them == MONSTERS
                            || them != owner
                                && self.wars.is_some_and(|d| {
                                    d.treaty(owner, them) == crate::diplomacy::Treaty::War
                                })
                    });
                held += u32::from(enemy);
            }
        }
        (held.min(of), of)
    }

    /// The count of what a city holds, as far as it is known before its people are set to work.
    fn held_count(
        &self,
        city: hecs::Entity,
        built: &[crate::rules::BuildingId],
        (power, calm): (i32, i32),
        per: CityCount,
    ) -> Option<u32> {
        match per {
            CityCount::Citizens => Some(self.ecs.get::<&Population>(city).map_or(0, |p| p.figures)),
            CityCount::Mineral(n) => Some(self.mineral_squares(city, n)),
            CityCount::WaterSquares => Some(self.water_squares(city, false)),
            CityCount::ShoreSquares => Some(self.water_squares(city, true)),
            CityCount::City => Some(1),
            CityCount::Terrain(class) => Some(self.terrain_squares(city, class)),
            CityCount::Volcanoes => Some(self.volcano_squares(city)),
            CityCount::RetortCitizens(retort) => Some(
                if self
                    .city_owner(city)
                    .and_then(|o| self.wizard(o))
                    .is_some_and(|w| w.retorts().contains(&retort))
                {
                    self.citizens(city)
                } else {
                    0
                },
            ),
            CityCount::Building(b) => Some(u32::from(built.contains(&b))),
            CityCount::ReligiousBuildings => Some(
                built
                    .iter()
                    .filter(|&&b| {
                        let def = self.content.rules.buildings.get(b);
                        def.tags.contains(&crate::rules::BuildingTag::Religious)
                    })
                    .count() as u32,
            ),
            CityCount::ReligiousPower(beyond) => {
                let power = power + self.missions_of(city);
                Some((power.max(0) as u32).saturating_sub(beyond))
            }
            CityCount::ReligiousCalm => Some(calm.max(0) as u32),
            _ => None,
        }
    }

    /// How many of it the city has; a square of land that two cities work is whole for each.
    pub fn count_in_city(&self, city: hecs::Entity, per: CityCount) -> u32 {
        let Some(built) = self.built(city) else {
            return 0;
        };
        let count = self
            .held_count(city, &built, self.religion_of(&built), per)
            .unwrap_or(0);
        if per.in_half_squares() {
            count.div_ceil(2)
        } else {
            count
        }
    }

    /// Power of the city's religious buildings and the rebels they calm.
    fn religion_of(&self, built: &[crate::rules::BuildingId]) -> (i32, i32) {
        let (mut power, mut calm) = (0, 0);
        for &b in built {
            let def = self.content.rules.buildings.get(b);
            if !def.tags.contains(&crate::rules::BuildingTag::Religious) {
                continue;
            }
            for m in passive_modifiers(&def.effects, Source::Building(b)) {
                match m.stat {
                    Stat::CityMana => power += m.value.floor(),
                    Stat::CityUnrest => calm -= m.value.floor(),
                    _ => {}
                }
            }
        }
        (power, calm)
    }

    /// The scaled bonuses of the city's enchantments and of its wizard's global ones.
    fn relation_modifiers(&self, city: hecs::Entity) -> Vec<Modifier> {
        let mut mods = Vec::new();
        let (Some(owner), Some(wars)) = (self.city_owner(city), self.wars) else {
            return mods;
        };
        for (spell, _) in self.city_spells(city) {
            let Some(by) = self.content.rules.spells.get(spell).by_relations else {
                continue;
            };
            let standings: Vec<i32> = crate::player::ids(self.ecs)
                .into_iter()
                .filter(|&p| p != owner && self.wizard(p).is_some() && wars.have_met(owner, p))
                .map(|p| match wars.treaty(owner, p) {
                    crate::diplomacy::Treaty::War => by.war,
                    crate::diplomacy::Treaty::None => by.no_treaty,
                    crate::diplomacy::Treaty::Pact => by.pact,
                    crate::diplomacy::Treaty::Alliance => by.alliance,
                })
                .collect();
            let standing = match standings.len() {
                0 => by.no_treaty,
                n => standings.iter().sum::<i32>() / n as i32,
            };
            let sides = [(by.friendly, standing), (by.hostile, -standing)];
            for ((stat, base, more), toward) in sides {
                if toward >= 0 {
                    mods.push(Modifier::new(
                        stat,
                        crate::rules::ModOp::Add,
                        base + toward * more / 100,
                        Source::Spell(spell),
                    ));
                }
            }
        }
        mods
    }

    fn spell_scaled(
        &self,
        city: hecs::Entity,
        built: &[crate::rules::BuildingId],
        count_of: impl Fn(CityCount) -> Option<u32>,
    ) -> Vec<Modifier> {
        let rules = &self.content.rules;
        let mut kept: Vec<_> = self.city_spells(city).into_iter().map(|(s, _)| s).collect();
        if let Some(wizard) = self.city_owner(city).and_then(|o| self.wizard(o)) {
            kept.extend(wizard.global());
        }
        let mut found: Vec<Modifier> = kept
            .iter()
            .flat_map(|&s| {
                scale(
                    &rules.spells.get(s).scaled,
                    Source::Spell(s),
                    built,
                    &count_of,
                )
            })
            .collect();
        if let Some(owner) = self.city_owner(city) {
            let mut against: Vec<_> = crate::wizard::entity::by_player(self.ecs)
                .into_iter()
                .filter(|&(p, _)| p != owner)
                .flat_map(|(_, w)| w.global())
                .filter(|&s| !rules.spells.get(s).enemy_scaled.is_empty() && !kept.contains(&s))
                .collect();
            against.sort_unstable();
            against.dedup();
            for s in against {
                found.extend(scale(
                    &rules.spells.get(s).enemy_scaled,
                    Source::Spell(s),
                    built,
                    &count_of,
                ));
            }
        }
        found
    }

    fn staffed_modifiers<'m>(
        &self,
        mods: &'m [Modifier],
        built: &[crate::rules::BuildingId],
        figures: u32,
        farmers: u32,
        workers: u32,
        max_size: u32,
    ) -> Cow<'m, [Modifier]> {
        let mut out = Cow::Borrowed(mods);
        for &b in built {
            let more = self.scaled_modifiers(built, b, |per| match per {
                CityCount::Farmers => Some(farmers),
                CityCount::NonFarmers => Some(figures - farmers),
                CityCount::Workers => Some(workers),
                CityCount::MaxSize => Some(max_size),
                _ => None,
            });
            if !more.is_empty() {
                out.to_mut().extend(more);
            }
        }
        out
    }

    /// Halves of a square: two for a square of the city's land, one for a square it shares with another city.
    /// What the race of an outpost makes of the land: more people a turn, and more percent to shrink.
    pub fn outpost_land(&self, city: hecs::Entity) -> (i32, i32) {
        use f4x_def::settings::score_option::Land;
        let rows = &self.content.rules.config.outpost.race_land;
        let race = self.city_race(city);
        let Some(row) = rows.iter().find(|r| Some(r.race) == race) else {
            return (0, 0);
        };
        let (Some(map), Ok(at)) = (self.map, self.ecs.get::<&Position>(city).map(|p| *p)) else {
            return (0, 0);
        };
        let land = |p: Position| {
            if self.volcano_at(p).is_some() {
                return Some(Land::Volcano);
            }
            if map.plane(p.plane).has_river(p.x as i32, p.y as i32) {
                return Some(Land::River);
            }
            Some(match self.terrain_class_at(p)? {
                TerrainClass::Ocean => Land::Water,
                class => Land::Terrain(class),
            })
        };
        let of = |likes: &[(Land, i32)], p: Position| {
            let here = land(p);
            let points = likes.iter().filter(|(l, _)| Some(*l) == here);
            points.map(|(_, n)| n).sum::<i32>()
        };
        let area = self.city_area(at);
        let around: i32 = area.into_iter().map(|(p, _)| of(&row.around, p)).sum();
        (
            of(&row.below, at),
            around.div_euclid(2) + around.rem_euclid(2),
        )
    }

    fn squares_of(&self, city: hecs::Entity, keep: impl Fn(&Changed<'_>, i32, i32) -> bool) -> u32 {
        let (Some(map), Ok(at)) = (self.map, self.ecs.get::<&Position>(city).map(|p| *p)) else {
            return 0;
        };
        let grid = self.ground(map, at.plane);
        self.city_area(at)
            .into_iter()
            .filter(|&(p, _)| {
                let (x, y) = (p.x as i32, p.y as i32);
                !grid.is_corrupted(x, y) && keep(&grid, x, y)
            })
            .map(|(_, shared)| if shared { 1 } else { 2 })
            .sum()
    }

    fn mineral_squares(&self, city: hecs::Entity, num: u16) -> u32 {
        self.squares_of(city, |grid, x, y| {
            grid.mineral(x, y)
                .and_then(|f| self.content.features.try_get(f))
                .is_some_and(|f| f.num == num)
        })
    }

    fn terrain_squares(&self, city: hecs::Entity, class: TerrainClass) -> u32 {
        self.squares_of(city, |grid, x, y| {
            grid.get(x, y)
                .and_then(|t| self.content.terrains.get(t))
                .is_some_and(|d| d.class == class)
        })
    }

    fn volcano_squares(&self, city: hecs::Entity) -> u32 {
        let (Some(map), Ok(at)) = (self.map, self.ecs.get::<&Position>(city).map(|p| *p)) else {
            return 0;
        };
        self.squares_of(city, |grid, x, y| {
            let made = match grid.volcano_change(x, y) {
                Some(changed) => changed,
                None => u32::try_from(y).ok().and_then(|y| {
                    self.volcano_at(Position {
                        plane: at.plane,
                        x: x.rem_euclid(map.width() as i32) as u32,
                        y,
                    })
                }),
            };
            made.is_some()
        })
    }

    fn water_squares(&self, city: hecs::Entity, shore_only: bool) -> u32 {
        self.squares_of(city, |grid, x, y| {
            grid.get(x, y)
                .and_then(|t| self.content.terrains.get(t))
                .is_some_and(|d| d.class == TerrainClass::Ocean)
                && match self.water_at(grid, x, y) {
                    Water::RiverLake => false,
                    Water::Mouth | Water::Open => !shore_only,
                    Water::Shore => !grid.is_lake(x, y),
                }
        })
    }

    /// What farmers can bring before the rest counts half.
    fn farm_limit(&self, terrain_food: HalfInt, max_size: u32) -> HalfInt {
        if self.content.rules.config.city.by_full_size {
            HalfInt::from_int(max_size as i32)
        } else {
            terrain_food
        }
    }

    fn size_limit(
        &self,
        city: hecs::Entity,
        race_id: Option<crate::rules::RaceId>,
        terrain_food: HalfInt,
        wild_food: HalfInt,
        mods: &[Modifier],
    ) -> u32 {
        let flat = compute_half(Stat::CityFoodFlat, HalfInt::ZERO, mods);
        let pre_cap_adds = compute_half(Stat::CityFood, HalfInt::ZERO, mods);
        let mut max_size = terrain_food;
        if self.city_has_effect(city, CityEffect::Famine) {
            max_size = max_size / 2;
        }
        let city_rules = &self.content.rules.config.city;
        let built = if city_rules.food_buildings_raise_size {
            pre_cap_adds + flat
        } else {
            HalfInt::ZERO
        };
        // In sixteenths of a citizen, so that what each source gives is not cut off by itself.
        let whole = 16;
        let max_size = (max_size + built + wild_food).raw().max(0) as u32 * (whole / 2);
        let percent = compute(Stat::CityLandSizePercent, 0, mods).max(0) as u32;
        let max_size = max_size * (100 + percent) / 100;
        let of_race: u32 = race_id
            .map(|r| self.content.rules.races.get(r))
            .map_or(0, |race| {
                race.room_per_terrain
                    .iter()
                    .map(|&(class, each)| {
                        each * self.squares_of(city, |grid, x, y| {
                            grid.get(x, y)
                                .and_then(|t| self.content.terrains.get(t))
                                .is_some_and(|d| d.class == class)
                        })
                    })
                    .sum()
            });
        let max_size = max_size + of_race;
        let max_size = match race_id
            .map(|r| self.content.rules.races.get(r))
            .and_then(|race| race.room_bonus)
        {
            Some(more) => max_size + (max_size * more.percent / 100).max(more.least * whole),
            None => max_size,
        };
        let spells = &self.content.rules.config.spell_effects;
        let dry = if self.city_has_effect(city, CityEffect::Drought) {
            spells.drought_size_penalty
        } else {
            0
        };
        let (max_size, dry) = match spells.changes.gaia_size_percent {
            Some(more) if more > 0 && self.city_has_effect(city, CityEffect::GaiasBlessing) => {
                let land = (max_size / whole).saturating_sub(dry);
                (land * (100 + more) / 100 * whole, 0)
            }
            _ => (max_size, dry),
        };
        // Buildings and curses come last, on whole citizens.
        let (built, magic): (Vec<_>, Vec<_>) = mods
            .iter()
            .copied()
            .filter(|m| m.stat == Stat::CityMaxSize)
            .partition(|m| matches!(m.source, Source::Building(_)));
        let half = whole / 2;
        let halves = HalfInt::from_raw((max_size / half) as i32);
        let halves = compute_half(Stat::CityMaxSize, halves, &magic).raw();
        let max_size = halves.max(0) as u32 * half + max_size % half;
        let max_size = (max_size + self.retort_room(city, race_id, whole)) / whole;
        let max_size = compute(Stat::CityMaxSize, max_size as i32, &built).max(0) as u32;
        max_size.saturating_sub(dry).min(self.max_city_size)
    }

    fn police_order(&self, city: hecs::Entity, owner: PlayerId, police: i32) -> i32 {
        let rules = &self.content.rules;
        let per_rebel = rules.config.city.police_per_rebel.max(1);
        let halls: Vec<_> = rules
            .buildings
            .iter()
            .filter_map(|(id, d)| d.garrison_hall.as_ref().map(|h| (id, h)))
            .collect();
        if halls
            .iter()
            .any(|&(hall, _)| self.city_has_building(city, hall))
        {
            return police * 2 / per_rebel;
        }
        let Some(&(hall, def)) = halls.iter().find(|(_, h)| h.share > 0) else {
            return police / per_rebel;
        };
        let shared = self
            .capital_race(owner)
            .is_some_and(|r| def.races.contains(&r))
            || self
                .wizard(owner)
                .is_some_and(|w| def.retorts.iter().any(|&r| w.has(r)));
        let mut order = police / per_rebel;
        if shared {
            let (mut halls, mut others) = (0, 0);
            for (other, info, _) in self.cities() {
                if info.owner != owner {
                    continue;
                }
                if self.city_has_building(other, hall) {
                    halls += 1;
                } else {
                    others += 1;
                }
            }
            order += halls * def.share as i32 / (1 + others) / 2;
        }
        order
    }

    pub fn building_total(&self, owner: PlayerId, stat: Stat) -> i32 {
        let rules = &self.content.rules;
        let mut total = 0;
        for (city, info, _) in self.cities() {
            if info.owner != owner {
                continue;
            }
            let Ok(built) = self.ecs.get::<&Buildings>(city) else {
                continue;
            };
            let mut found = self.spell_scaled(city, &built.0, |per| {
                self.held_count(city, &built.0, self.religion_of(&built.0), per)
            });
            for &b in &built.0 {
                let def = rules.buildings.get(b);
                found.extend(passive_modifiers(&def.effects, Source::Building(b)));
                if let Some(m) = self.wizard(owner) {
                    for re in def.reformed.iter().filter(|re| m.knows(re.reform)) {
                        found.extend(passive_modifiers(&re.effects, Source::Spell(re.reform)));
                    }
                }
            }
            {
                total += found
                    .iter()
                    .filter(|m| m.stat == stat)
                    .map(|m| m.value.floor())
                    .sum::<i32>();
            }
        }
        total
    }

    fn bonus_of(&self, player: PlayerId) -> crate::player::Bonus {
        crate::player::component::<crate::player::Bonus>(self.ecs, player)
            .map_or_else(crate::player::Bonus::default, |b| *b)
    }

    /// People a turn a city of a computer wizard gains for being of the other plane than the human's wizard.
    pub(crate) fn rival_growth(&self, city: hecs::Entity) -> i32 {
        let Some(owner) = self.city_owner(city) else {
            return 0;
        };
        let bonus = self.bonus_of(owner);
        if bonus.myrran_growth == 0 && bonus.arcanian_growth == 0 {
            return 0;
        }
        let rules = &self.content.rules;
        let myrran = rules.config.targets.myrran_retort;
        let Some(race) = self.city_race(city) else {
            return 0;
        };
        let rival = self.wizard(owner).is_some_and(|w| w.has(myrran));
        let other_plane = (self.ecs)
            .query::<(&PlayerId, &crate::player::PlayerKind)>()
            .iter()
            .filter(|(_, kind)| kind.is_human())
            .filter_map(|(&id, _)| self.wizard(id))
            .any(|w| w.has(myrran) != rival);
        match (other_plane, rival, rules.races.get(race).myrror) {
            (true, true, true) => bonus.myrran_growth,
            (true, false, false) => bonus.arcanian_growth,
            _ => 0,
        }
    }

    pub fn food_basis(&self, city: hecs::Entity) -> Option<FoodBasis> {
        let at = *self.ecs.get::<&Position>(city).ok()?;
        let owner = self.city_owner(city)?;
        let figures = self
            .ecs
            .get::<&Population>(city)
            .map(|p| p.figures)
            .unwrap_or_default();
        let race_id = self.ecs.get::<&CityRace>(city).ok().map(|r| r.0);
        self.map?;
        let mods = self.city_modifiers(city);
        let ctx = self.square_ctx(city)?;
        let land = self.land_of(city, at, ctx)?;
        let rebels = self.city_rebels(
            city,
            at,
            owner,
            race_id,
            figures,
            land.blighted,
            ctx.blight_proof,
            &mods,
        );
        let built = self.built(city).map(|b| b.to_vec()).unwrap_or_default();
        let terrain_food = land.terrain_food.floor_half();
        let max_size = self.size_limit(city, race_id, terrain_food, land.wild_food, &mods);
        Some(FoodBasis {
            figures,
            rebels,
            max_size,
            built,
            mods,
            race_id,
            farm_limit: self.farm_limit(terrain_food, max_size),
            wild_food: land.wild_food,
            bonus: self.bonus_of(owner),
            remote: self.remote_penalty(city),
            siege: self.siege(at, owner),
        })
    }

    /// The food `city_economy_with` gives for so many farmers, without working out the rest.
    pub fn food_at(&self, basis: &FoodBasis, farmers: u32) -> HalfInt {
        let loyal = basis.figures - basis.rebels.min(basis.figures);
        let farmers = farmers.min(loyal);
        let race = basis.race_id.map(|r| self.content.rules.races.get(r));
        let mods = self.staffed_modifiers(
            &basis.mods,
            &basis.built,
            basis.figures,
            farmers,
            loyal - farmers,
            basis.max_size,
        );
        let food = food_with(
            &mods,
            self.farmer_food(race),
            basis.farm_limit,
            basis.wild_food,
            farmers,
        );
        let food = food_of_level(food, basis.figures, basis.siege, basis.remote, &basis.bonus);
        crate::player::Bonus::of_half(basis.bonus.food, food)
    }

    pub fn remote_penalty(&self, city: hecs::Entity) -> i32 {
        let rules = &self.content.rules;
        let Some(rule) = rules.config.city.distance_penalty else {
            return 0;
        };
        let (Some(owner), Ok(at)) = (self.city_owner(city), self.ecs.get::<&Position>(city)) else {
            return 0;
        };
        let at = *at;
        let Some(wizard) = self.wizard(owner) else {
            return 0;
        };
        let percent = if wizard.is_banished() {
            rule.banished
        } else if let Some(fortress) = wizard.fortress() {
            if fortress == at {
                return 0;
            }
            let Some(map) = self.map else {
                return 0;
            };
            if fortress.plane != at.plane {
                rule.cap
            } else {
                let dx = wrap_distance(map.width(), fortress.x, at.x);
                let dy = fortress.y.abs_diff(at.y);
                let far = (dx * dx + dy * dy).isqrt();
                (far as i32).min(rule.cap)
            }
        } else {
            return 0;
        };
        let more = wizard.stat(rules, Stat::RemotePenaltyPercent, 0);
        let penalty = (percent * (100 + more) / 100).max(0);
        match wizard.stat(rules, Stat::RemotePenaltyCap, 0) {
            0 => penalty,
            cap => penalty.min(cap),
        }
    }

    pub fn remote_penalty_on(&self, city: hecs::Entity, resource: Resource) -> i32 {
        let linked = resource == Resource::Power
            && self
                .city_owner(city)
                .is_some_and(|o| self.keeps_global(o, GlobalEffect::PowerLink));
        if linked {
            0
        } else {
            self.remote_penalty(city)
        }
    }

    pub fn city_economy_with(&self, city: hecs::Entity, farmers: u32) -> Option<CityEconomy> {
        let at = *self.ecs.get::<&Position>(city).ok()?;
        let owner = self.city_owner(city)?;
        let pop = self
            .ecs
            .get::<&Population>(city)
            .map(|p| *p)
            .unwrap_or_default();
        let race_id = self.ecs.get::<&CityRace>(city).ok().map(|r| r.0);
        let rules = &self.content.rules;
        let race: Option<&RaceDef> = race_id.map(|r| rules.races.get(r));
        self.map?;
        let mods = self.city_modifiers(city);
        let figures = pop.figures;
        let farmers = farmers.min(figures);

        let has = |b: crate::rules::BuildingId| self.city_has_building(city, b);
        let ctx = self.square_ctx(city)?;
        let SquareCtx {
            gaia: _,
            blight_proof,
            miners: _,
            dwarf: _,
            half_ore: _,
            owner: _,
            ore: _,
        } = ctx;

        let Land {
            blighted,
            terrain_food,
            production_percent,
            mine_mana,
            mine_gold,
            wild_food,
            cost_reduction,
        } = self.land_of(city, at, ctx)?;
        let terrain_food = terrain_food.floor_half();

        let max_size = self.size_limit(city, race_id, terrain_food, wild_food, &mods);
        let farm_limit = self.farm_limit(terrain_food, max_size);
        let tax_rate = self.tax_rate(owner);
        let mods = {
            let mut mods = mods;
            let food = food_with(
                &mods,
                self.farmer_food(race),
                farm_limit,
                wild_food,
                farmers,
            );
            let surplus = u32::try_from(food.floor() - figures as i32).unwrap_or(0);
            let built = self.built(city).map(|b| b.to_vec()).unwrap_or_default();
            mods.extend(self.spell_scaled(city, &built, |per| {
                (per == CityCount::SurplusFood).then_some(surplus)
            }));
            mods
        };
        let rebels = self.city_rebels(
            city,
            at,
            owner,
            race_id,
            figures,
            blighted,
            blight_proof,
            &mods,
        );
        let farmers = farmers.min(figures - rebels.min(figures));
        let workers = figures - farmers - rebels;
        let mods = {
            let mut mods = mods;
            let built = self.built(city).map(|b| b.to_vec()).unwrap_or_default();
            mods.extend(self.spell_scaled(city, &built, |per| {
                (per == CityCount::Rebels).then_some(rebels)
            }));
            mods
        };

        let spells = &self.content.rules.config.spell_effects;
        let drought = self.city_has_effect(city, CityEffect::Drought);
        let built = self.built(city).map(|b| b.to_vec()).unwrap_or_default();
        let trade_again = built.iter().any(|&b| rules.buildings.get(b).trade_again);
        let mods = self
            .staffed_modifiers(&mods, &built, figures, farmers, workers, max_size)
            .into_owned();
        let food = food_with(
            &mods,
            self.farmer_food(race),
            farm_limit,
            wild_food,
            farmers,
        );
        let remote = self.remote_penalty(city);
        let bonus = self.bonus_of(owner);
        let siege = self.siege(at, owner);
        let food = food_of_level(food, figures, siege, remote, &bonus);
        let mut mods = mods;
        // Said in people; growth is in tens of them. No percent of growth counts it.
        let surplus_tens = {
            let surplus = (food - HalfInt::from_int(figures as i32)).max(HalfInt::ZERO);
            surplus
                .scaled(i64::from(compute(Stat::GrowthPerSurplusFood, 0, &mods)), 10)
                .floor()
        };

        let per_worker = self.worker_production(race);
        let growth = self
            .content
            .rules
            .config
            .city
            .admin_skill
            .as_ref()
            .zip(self.city_owner(city))
            .and_then(|(rule, o)| self.admin_percent(o, rule.growth))
            .map(|(percent, _)| percent);

        let rival = self.rival_growth(city);
        if rival != 0 {
            mods.push(Modifier::new(
                Stat::CityGrowth,
                crate::rules::ModOp::Add,
                rival,
                Source::Other,
            ));
        }

        let base_production = per_worker * workers as i32 + HalfInt::HALF * farmers as i32;
        let mut production_mods = mods.clone();
        production_mods.push(Modifier::new(
            Stat::CityProduction,
            crate::rules::ModOp::Percent,
            production_percent,
            Source::Other,
        ));
        if drought {
            production_mods
                .retain(|m| m.stat != Stat::CityProduction || m.op != crate::rules::ModOp::Percent);
        }
        let production = compute_half(Stat::CityProduction, base_production, &production_mods);
        // A siege keeps the city from its land, not its people from their work.
        let from_land = if drought {
            HalfInt::ZERO
        } else {
            production - compute_half(Stat::CityProduction, base_production, &mods)
        };
        let production = production - siege_loss(from_land.max(HalfInt::ZERO), siege);
        let production =
            production - remote_loss(production, remote) + HalfInt::from_int(bonus.city_production);
        let production = crate::player::Cuts::left(bonus.cuts.production, production);
        // Part of the work may go to making power instead.
        let taxed = compute(Stat::ProductionToPowerPercent, 0, &mods).clamp(0, 100);
        let spent = production.percent(taxed);
        let production = production - spent;
        let per_power = compute(Stat::ProductionPerPower, 0, &mods);
        let made = if per_power > 0 {
            HalfInt::from_int(spent.floor() / per_power)
        } else {
            HalfInt::ZERO
        };

        let taxes = self.taxes(tax_rate, figures - rebels.min(figures));
        let gold = Self::race_taxes(taxes, race, self.capital_race(owner) == race_id) + mine_gold;
        let site_bonus = self.site_trade_percent(city, at, race_id, figures)
            + compute(Stat::TradeGoldPercent, 0, &mods);
        let mut gold_mods = mods.clone();
        gold_mods.push(Modifier::new(
            Stat::CityGold,
            crate::rules::ModOp::Percent,
            site_bonus,
            Source::Other,
        ));
        if trade_again {
            gold_mods.push(Modifier::new(
                Stat::CityGold,
                crate::rules::ModOp::Percent,
                (site_bonus - race.map_or(0, |r| r.trade_percent)).max(0),
                Source::Other,
            ));
        }
        let mut gold = compute_half(Stat::CityGold, gold, &gold_mods);
        let producing = self.producing(city);
        if producing == Some(crate::city::production::ProductionItem::TradeGoods) {
            gold += production;
        }
        let research = compute(
            Stat::CityResearch,
            Self::citizen_research(race, figures),
            &mods,
        );
        let research = research - remote_loss(HalfInt::from_int(research), remote).floor();
        let research = research - research.max(0) * bonus.cuts.research / 100;
        let idle = self.content.rules.config.city.idle_research_gold_percent;
        if idle > 0
            && self
                .wizard(owner)
                .is_some_and(|w| w.researching().is_none())
        {
            gold += HalfInt::from_int(research.max(0) * idle / 100);
        }
        let gold = gold - siege_loss(gold, siege);
        let gold = gold - remote_loss(gold, remote);
        let gold = crate::player::Cuts::left(bonus.cuts.gold, gold);

        let gold_upkeep = HalfInt::from_int(self.city_building_upkeep(city) as i32);
        let citizen_mana = race.map_or(HalfInt::ZERO, |r| r.mana_per_citizen) * figures as i32;
        // A race whose people cost power may cost more than its city makes.
        let least = citizen_mana.min(HalfInt::ZERO);
        let mana = compute_half(Stat::CityMana, citizen_mana + mine_mana, &mods).max(least);
        let mana = mana - remote_loss(mana, self.remote_penalty_on(city, Resource::Power));
        let mana = mana + made;
        // A sink takes its share of what religion does not give, past nothing if need be.
        let drain = compute(Stat::PowerDrainPercent, 0, &mods);
        let least = compute(Stat::PowerDrainLeast, 0, &mods);
        let mana = if drain > 0 || least > 0 {
            let religion = self.religion_of(&built).0 + self.missions_of(city);
            let other = mana - HalfInt::from_int(religion);
            let share = HalfInt::from_int((other.floor().max(0)) * drain / 100);
            mana - share.max(HalfInt::from_int(least))
        } else {
            mana
        };

        let building_housing = producing == Some(crate::city::production::ProductionItem::Housing);
        let city_rules = &self.content.rules.config.city;
        let mut housing_percent = 0;
        let mut housing_tens = 0;
        match city_rules.housing_formula {
            _ if !building_housing => {}
            None => {
                housing_percent = if figures == 1 {
                    city_rules.housing_one_citizen
                } else if figures > 1 {
                    (figures as i32 - rebels as i32 - farmers as i32) * 100 / figures as i32
                } else {
                    0
                };
                for (building, def) in self.content.rules.buildings.iter() {
                    if def.housing_percent != 0 && has(building) {
                        housing_percent += def.housing_percent;
                    }
                }
            }
            Some(formula) => {
                let land = if city_rules.by_full_size {
                    max_size
                } else {
                    let mut land = terrain_food.floor().max(0) as u32;
                    if let Some(more) = spells.changes.gaia_size_percent {
                        if self.city_has_effect(city, CityEffect::GaiasBlessing) {
                            land = land * (100 + more) / 100;
                        }
                    }
                    if drought {
                        land = land.saturating_sub(spells.drought_size_penalty);
                    }
                    land
                };
                let race_tens = mods
                    .iter()
                    .filter(|m| m.stat == Stat::CityGrowth && matches!(m.source, Source::Race(_)))
                    .map(|m| m.value.floor())
                    .sum::<i32>()
                    / 10;
                let spare = farmers.saturating_sub(self.city_min_farmers(city));
                let idle = rebels + spare;
                let at_work = figures.saturating_sub(idle);
                housing_tens = formula.tens(land, race_tens, figures, at_work);
            }
        }
        // The farmers are counted with the bonus (`food_at`), so the city goes hungry by the same food.
        let fed = crate::player::Bonus::of_half(bonus.food, food);
        let growth_tens = growth_rate(
            city_rules,
            self.max_city_size,
            figures,
            fed,
            max_size,
            &mods,
            (housing_percent, housing_tens + surplus_tens),
        );
        let mut excess_shrink = 0;
        if figures > max_size {
            if drought {
                excess_shrink += spells.drought_shrink;
            }
            if self.others_keep_curses(Some(owner)).2 {
                excess_shrink += spells.doomsday_shrink;
            }
        }
        let growth_tens = match compute(Stat::FixedGrowth, 0, &mods) {
            0 => growth_tens - excess_shrink,
            // Said in people; the rate is in tens of them.
            fixed if building_housing && figures < max_size.min(self.max_city_size) => {
                (fixed + 5) / 10
            }
            _ => 0,
        };
        let growth_tens = if growth_tens < 0 {
            apply_percents(city_rules, growth_tens, Stat::CityShrinkPercent, &mods)
        } else {
            growth_tens
        };
        let fixed = compute(Stat::FixedGrowth, 0, &mods) != 0;
        let growth_tens = match growth {
            // On what is left of growth or shrinking, housing apart, and never less than so many people.
            Some(percent) if !fixed && (growth_tens < 0 || figures < max_size) => {
                let own = (growth_tens - housing_tens).abs();
                growth_tens + (own * percent + 50).max(percent * 10 + 50) / 100
            }
            _ => growth_tens,
        };

        // Difficulty bonuses come last, as in `Do_City_Calculations`.
        let of = crate::player::Bonus::of;
        let growth_tens = if growth_tens > 0 {
            of(bonus.growth, growth_tens)
        } else {
            growth_tens
        };
        Some(CityEconomy {
            figures,
            farmers,
            workers,
            rebels,
            max_size,
            food: fed,
            production: crate::player::Bonus::of_half(bonus.production, production),
            gold: crate::player::Bonus::of_half(bonus.gold, gold)
                + HalfInt::from_int(self.fortress_gifts(city).map(|g| g.gold).sum()),
            gold_upkeep: crate::player::Bonus::of_half(bonus.maintenance, gold_upkeep),
            research: of(bonus.research, research),
            mana: crate::player::Bonus::of_half(bonus.mana, mana),
            growth_tens,
            unit_cut: cost_reduction - compute(Stat::UnitCostPercent, 0, &mods),
        })
    }

    pub(crate) fn taxes(&self, rate: usize, citizens: u32) -> HalfInt {
        let quarters = self
            .content
            .rules
            .config
            .tax_gold_quarters
            .get(rate)
            .copied()
            .unwrap_or(0);
        HalfInt::HALF * (citizens * quarters / 2) as i32
    }

    pub(crate) fn race_taxes(taxes: HalfInt, race: Option<&RaceDef>, home: bool) -> HalfInt {
        taxes.scaled(
            i64::from(race.map_or(100, |r| r.tax_percent_for(home))),
            100,
        )
    }

    pub(crate) fn citizen_research(race: Option<&RaceDef>, figures: u32) -> i32 {
        race.map_or(0, |r| r.research_per_citizen) * figures as i32
    }

    pub fn site_trade_percent(
        &self,
        city: hecs::Entity,
        at: Position,
        race_id: Option<crate::rules::RaceId>,
        figures: u32,
    ) -> i32 {
        let Some(map) = self.map else {
            return 0;
        };
        let grid = map.plane(at.plane);
        let race: Option<&RaceDef> = race_id.map(|r| self.content.rules.races.get(r));
        let coast = (-1i32..=1).any(|dy| {
            (-1i32..=1).any(|dx| {
                (dx != 0 || dy != 0)
                    && grid
                        .get(at.x as i32 + dx, at.y as i32 + dy)
                        .and_then(|t| self.content.terrains.get(t))
                        .is_some_and(|d| d.class == TerrainClass::Ocean)
            })
        });
        let river = grid.has_river(at.x as i32, at.y as i32);
        let land_trade: i32 = self
            .city_area(at)
            .iter()
            .filter_map(|(square, _)| {
                let t = grid.get(square.x as i32, square.y as i32)?;
                Some(self.content.terrains.get(t)?.trade_percent)
            })
            .sum();
        let of_race = race.map_or(0, |r| r.trade_percent);
        let (within, beyond) = if self.content.rules.config.city.race_trade_over_cap {
            (0, of_race)
        } else {
            (of_race, 0)
        };
        (site_trade(&self.content.rules.config.city, river, coast)
            + land_trade
            + self.road_trade(city, at, race_id)
            + within)
            .min(figures as i32 * self.trade_cap_per_citizen(city))
            + beyond
    }

    fn trade_cap_per_citizen(&self, city: hecs::Entity) -> i32 {
        let rules = &self.content.rules.config.diplomacy;
        let pacts = self
            .trade_pacts
            .zip(self.city_owner(city))
            .map_or(0, |(d, owner)| d.trade_partners(owner).count());
        rules.trade_cap_percent + rules.trade_pact_cap_percent * pacts as i32
    }

    /// What the options of the game give this city, if it is a fortress.
    fn fortress_gifts(
        &self,
        city: hecs::Entity,
    ) -> impl Iterator<Item = &f4x_def::settings::score_option::FortressGift> {
        let gifts = &self.content.rules.config.city.fortress_gifts;
        let owner = (!gifts.is_empty() && self.is_fortress_city(city))
            .then(|| self.city_owner(city))
            .flatten();
        let kind = owner.and_then(|o| {
            crate::player::component::<crate::player::PlayerKind>(self.ecs, o).map(|k| *k)
        });
        let human = kind == Some(crate::player::PlayerKind::Wizard { human: true });
        (gifts.iter()).filter(move |g| owner.is_some() && g.is_for(human))
    }

    /// The same of a player's fortress.
    pub fn gifts_of(
        &self,
        player: PlayerId,
    ) -> impl Iterator<Item = &f4x_def::settings::score_option::FortressGift> {
        let none = self.content.rules.config.city.fortress_gifts.is_empty();
        let city = (!none).then(|| self.fortress_city(player)).flatten();
        city.into_iter().flat_map(|c| self.fortress_gifts(c))
    }

    pub fn city_building_upkeep(&self, city: hecs::Entity) -> u32 {
        let rules = &self.content.rules;
        let Some(buildings) = self.built(city) else {
            return 0;
        };
        let mut free: HashSet<_> = buildings
            .iter()
            .filter_map(|&b| rules.buildings.get(b).replaces)
            .collect();
        free.extend(
            self.city_spells(city)
                .into_iter()
                .filter_map(|(s, _)| rules.spells.get(s).keeps_up),
        );
        free.extend(
            self.fortress_gifts(city)
                .flat_map(|g| g.free_buildings.iter().copied()),
        );
        buildings
            .iter()
            .filter(|b| !free.contains(b))
            .map(|&b| rules.buildings.get(b).upkeep_gold)
            .sum()
    }

    pub fn terrain_class_at(&self, at: Position) -> Option<crate::map::terrain::TerrainClass> {
        let map = self.map?;
        let id = map.plane(at.plane).get(at.x as i32, at.y as i32)?;
        self.content.terrains.get(id).map(|d| d.class)
    }

    pub fn city_at(&self, pos: Position) -> Option<hecs::Entity> {
        match self.city_index {
            Some(index) => index.at(self.ecs, pos),
            None => self
                .ecs
                .query::<(hecs::Entity, (&City, &Position))>()
                .iter()
                .find(|(_, (_, p))| **p == pos)
                .map(|(e, _)| e),
        }
    }

    pub fn city_race(&self, city: hecs::Entity) -> Option<crate::rules::RaceId> {
        self.ecs.get::<&CityRace>(city).ok().map(|r| r.0)
    }

    pub fn city_owner(&self, city: hecs::Entity) -> Option<PlayerId> {
        crate::player::id_of(self.ecs, self.city_owner_entity(city)?)
    }

    pub fn city_owner_entity(&self, city: hecs::Entity) -> Option<hecs::Entity> {
        self.ecs.get::<&Owner>(city).ok().map(|o| o.0)
    }

    pub fn garrison(&self, at: Position) -> Vec<hecs::Entity> {
        self.units()
            .units_at(at)
            .into_iter()
            .filter(|&u| self.ecs.get::<&Owner>(u).is_ok())
            .collect()
    }
}

impl World {
    pub(crate) fn kept_city_economy(&self, city: hecs::Entity) -> Option<CityEconomy> {
        use crate::unit::kept;
        if let Some(economy) = kept::city_economy(&self.ecs, city) {
            if kept::checking_cities() {
                assert_eq!(
                    economy,
                    self.economy().city_economy(city),
                    "the kept economy of {city:?} is stale"
                );
            }
            return economy;
        }
        let economy = self.economy().city_economy(city);
        kept::keep_city_economy(&self.ecs, city, &economy);
        economy
    }

    pub fn economy(&self) -> Economy<'_> {
        Economy::new(&self.ecs, self.map.as_ref(), &self.content)
            .with_occupancy(&self.occupancy)
            .with_city_index(&self.city_index)
            .with_events(&self.events)
            .with_wars(&self.diplomacy)
            .with_trade_pacts(
                self.settings
                    .rules
                    .expanded_diplomacy
                    .then_some(&self.diplomacy),
            )
            .with_diagonal_extra(self.settings.basic.diagonal_extra_cost)
            .with_river_roads(self.settings.rules.river_roads)
            .with_settlers_cost_citizen(self.settings.rules.settlers_cost_citizen)
            .with_max_tile(self.settings.rules.max_tile)
            .with_max_battle_side(self.settings.rules.max_battle_side)
            .with_city_limits(
                self.settings.rules.max_city_size.into(),
                self.settings.rules.min_city_distance.into(),
            )
            .with_miners_half_ore(self.settings.rules.miners_guild_half_ore)
            .with_round(self.round())
    }

    pub fn city_economy_supposing(
        &self,
        city: hecs::Entity,
        supposed: Supposed,
    ) -> Option<CityEconomy> {
        self.economy().with_supposed(supposed).city_economy(city)
    }

    pub fn city_starting_xp_supposing(&self, city: hecs::Entity, supposed: Supposed) -> u32 {
        self.economy()
            .with_supposed(supposed)
            .city_starting_xp(city)
    }

    pub fn max_tile(&self) -> usize {
        self.settings.rules.max_tile
    }

    pub fn tile_limit(&self, at: crate::map::Position) -> usize {
        self.economy().tile_limit(at)
    }

    pub fn max_battle_side(&self) -> usize {
        self.settings.rules.max_battle_side
    }
}

pub(crate) fn site_trade(rules: &f4x_def::rules::CityRules, river: bool, coast: bool) -> i32 {
    match (river, coast) {
        (false, false) => 0,
        (false, true) => rules.shore_trade,
        (true, false) => rules.river_trade,
        (true, true) => rules.river_mouth_trade,
    }
}

/// The amount with each percent of the stat on it: one after the other, or their sum at once.
fn apply_percents(rules: &CityRules, amount: i32, stat: Stat, mods: &[Modifier]) -> i32 {
    if !rules.growth_percents_multiply {
        return amount * (100 + compute(stat, 0, mods)).max(0) / 100;
    }
    mods.iter()
        .filter(|m| m.stat == stat && m.op == crate::rules::ModOp::Add)
        .fold(amount, |left, m| {
            left * (100 + m.value.floor()).max(0) / 100
        })
}

fn growth_rate(
    rules: &CityRules,
    max_city_size: u32,
    figures: u32,
    food: HalfInt,
    max_size: u32,
    mods: &[Modifier],
    (housing_percent, housing_tens): (i32, i32),
) -> i32 {
    if figures == 0 {
        return 0;
    }
    if max_size == 0 {
        return -(figures as i32);
    }
    let eaten = HalfInt::from_int(figures as i32);
    if food < eaten {
        return (food - eaten).scaled(rules.starve_tens, 1).ceil();
    }
    if figures == max_size {
        return 0;
    }
    let rate = (max_size as i32 - figures as i32 + 1) / 2;
    let rate = compute(Stat::CityGrowth, rate * 10, mods) / 10;
    let mut rate = if rules.growth_percents_multiply {
        apply_percents(rules, rate, Stat::CityGrowthPercent, mods) * (100 + housing_percent) / 100
    } else {
        let percent = compute(Stat::CityGrowthPercent, 0, mods) + housing_percent;
        rate * (100 + percent) / 100
    };
    if rate > 0 {
        rate += housing_tens;
    }
    if figures > max_size || figures >= max_city_size {
        return rate.min(0);
    }
    rate
}
