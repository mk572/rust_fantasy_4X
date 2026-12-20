//! What a city produces each turn. Base amounts follow the original game's formulas
//! (farmers and workers, the worked area, mines, trade); everything content defines
//! (buildings, race traits, city enchantments) arrives as stat modifiers.
//!
//! The rules are in [`Economy`]: a read handle over the world, the map, the content
//! and the players, made by `World::economy()`. A city's yields are worked out from those alone,
//! so a test needs a world, a map and the content, no `World`. `World` has thin methods that
//! ask it.
//!
//! Units: population is in citizens ("figures", 1000 people each) with a fractional part
//! in tens of people; growth is in tens of people per turn; food in whole food; production
//! and gold in whole points.
//!
//! Tests: `tests/it/c9_city.rs`, `tests/it/c6_setting.rs` (the settings of farmers, workers, settlers).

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
use crate::player::{Owner, PlayerId};
use f4x_def::content::Content;

use crate::rules::stats::{compute, compute_half, passive_modifiers, Modifier, Source};
use crate::rules::{RaceDef, Realm, Stat};
use crate::unit::UnitView;

use crate::world::World;

mod breakdown;
pub use breakdown::{Breakdown, Item, Line, Resource};

/// Tens of people to a citizen (a figure): [`Population::tens`] runs up to it.
pub const TENS_PER_FIGURE: u32 = 100;

/// Citizens plus tens of people (0..100), so one citizen is 100 tens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Population {
    pub figures: u32,
    pub tens: u32,
}

/// What the squares of a city's area give, summed.
struct Land {
    blighted: i32,
    /// The food of the land in quarters, with Gaia's Blessing.
    terrain_food: QuarterInt,
    production_percent: i32,
    mine_mana: HalfInt,
    mine_gold: HalfInt,
    wild_food: HalfInt,
    cost_reduction: i32,
}

/// The food of a city with `farmers` farming (already no more than the citizens who are not
/// rebels) and its flat food: the farmers' food through the modifiers, halved beyond what the land
/// feeds, plus the flat food and the wild food.
fn food_with(
    mods: &[Modifier],
    farmer_rate: HalfInt,
    terrain_food: HalfInt,
    wild_food: HalfInt,
    farmers: u32,
) -> (HalfInt, HalfInt) {
    let farmer_rate = compute_half(Stat::FarmerFood, farmer_rate, mods);
    let mut food = compute_half(Stat::CityFood, farmer_rate * farmers as i32, mods);
    if food > terrain_food {
        food = terrain_food + (food - terrain_food) / 2;
    }
    let flat = compute_half(Stat::CityFoodFlat, HalfInt::ZERO, mods);
    let eaten = compute_half(Stat::CityFoodEaten, HalfInt::ZERO, mods);
    ((food + flat + wild_food - eaten).max(HalfInt::ZERO), flat)
}

/// What a city loses of `amount` at `percent` of remoteness (`Economy::remote_penalty`), rounded down.
pub(crate) fn remote_loss(amount: HalfInt, percent: i32) -> HalfInt {
    if amount > HalfInt::ZERO && percent > 0 {
        amount.scaled(i64::from(percent), 100)
    } else {
        HalfInt::ZERO
    }
}

/// The food of a city after its remoteness took its share of what it has beyond what its
/// `figures` citizens eat.
pub(crate) fn food_after_remote(food: HalfInt, figures: u32, percent: i32) -> HalfInt {
    food - remote_loss(food - HalfInt::from_int(figures as i32), percent)
}

/// The part of a city's economy that does not depend on its farmers, kept to work out its food
/// for many numbers of them (`World::balance_farmers`).
pub struct FoodBasis {
    figures: u32,
    rebels: u32,
    mods: Vec<Modifier>,
    race_id: Option<crate::rules::RaceId>,
    terrain_food: HalfInt,
    wild_food: HalfInt,
    /// The city's maximum size, for what its buildings give by it.
    max_size: u32,
    built: Vec<crate::rules::BuildingId>,
    /// The difficulty bonus on food of a computer wizard, in percent (100: none).
    food_bonus: i32,
    /// The percent its remoteness takes (`Economy::remote_penalty`).
    remote: i32,
}

impl Population {
    pub fn people(self) -> u32 {
        self.figures * 1000 + self.tens * 10
    }
}

/// Citizens set to farm. Everyone else works, unless rebelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Farmers(pub u32);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Buildings(pub Vec<crate::rules::BuildingId>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CityRace(pub crate::rules::RaceId);

/// What decides a square's yield for one city (see `Economy::square_yield`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SquareCtx {
    /// Gaia's Blessing doubles forests and nature nodes.
    pub gaia: bool,
    /// The owner keeps Great Wasting going: corrupted land still yields.
    pub blight_proof: bool,
    /// A miners' guild: mine yields up by half.
    pub miners: bool,
    /// A race that mines well: mine yields doubled.
    pub dwarf: bool,
    /// The setting `miners_guild_half_ore`: a miners' guild adds half to the saving of iron and
    /// coal, not double.
    pub half_ore: bool,
    /// The city's wizard and plane, to tell a volcano that is theirs (`volcano_production`).
    pub owner: Option<(PlayerId, crate::map::Plane)>,
}

/// What one square gives a city that works it, from `Economy::square_yield`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SquareYield {
    /// The terrain's food, in quarters so that a shared square stays exact.
    pub terrain_food: QuarterInt,
    /// The wild game's food, in halves.
    pub wild_food: HalfInt,
    /// Percent added to the production.
    pub production: i32,
    pub gold: HalfInt,
    pub mana: HalfInt,
    /// Percent off the cost of military units.
    pub cost_reduction: i32,
    /// The square is corrupted.
    pub corrupted: bool,
    /// The square is corrupted and gives nothing.
    pub spoiled: bool,
}

impl SquareCtx {
    /// A site with no city yet: no enchantment, building or race, and the blight spoils the land.
    pub const SITE: SquareCtx = SquareCtx {
        gaia: false,
        blight_proof: false,
        miners: false,
        half_ore: false,
        dwarf: false,
        owner: None,
    };
}

impl SquareYield {
    /// The food shown for the square: the terrain's and the wild game's.
    pub fn food(&self) -> HalfInt {
        self.terrain_food.floor_half() + self.wild_food
    }
}

/// Everything a city yields this turn.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CityEconomy {
    pub figures: u32,
    pub farmers: u32,
    pub workers: u32,
    pub rebels: u32,
    /// Largest population the surroundings and buildings feed.
    pub max_size: u32,
    pub food: HalfInt,
    pub production: HalfInt,
    pub gold: HalfInt,
    pub gold_upkeep: HalfInt,
    pub research: i32,
    pub mana: HalfInt,
    /// Change in tens of people this turn.
    pub growth_tens: i32,
    /// Percent off what units cost here from the ores in reach and the city's buildings (a
    /// negative number makes them dearer); `item_cost` adds the unit's own cuts and holds it to
    /// the floors of the rules.
    pub unit_cut: i32,
}

/// How far the worked area of a city reaches from it.
pub const AREA_RADIUS: i32 = 2;

/// Whether the square (`dx`, `dy`) away from a city is in its worked area: the square of
/// `AREA_RADIUS` round it without the corners.
pub fn in_area(dx: i32, dy: i32) -> bool {
    let (dx, dy) = (dx.abs(), dy.abs());
    dx <= AREA_RADIUS && dy <= AREA_RADIUS && !(dx == AREA_RADIUS && dy == AREA_RADIUS)
}

/// Offsets of the worked area, row by row.
pub fn area_offsets() -> impl Iterator<Item = (i32, i32)> {
    let side = -AREA_RADIUS..=AREA_RADIUS;
    side.clone()
        .flat_map(move |dy| side.clone().map(move |dx| (dx, dy)))
        .filter(|&(dx, dy)| in_area(dx, dy))
}

/// Whether the square `at` is in the worked area of a city on `city`, on a map `width` squares
/// round.
pub fn works(width: u32, city: Position, at: Position) -> bool {
    let dx = wrap_distance(width, city.x, at.x) as i32;
    city.plane == at.plane && in_area(dx, city.y.abs_diff(at.y) as i32)
}

fn wrap_distance(width: u32, a: u32, b: u32) -> u32 {
    let d = a.abs_diff(b);
    d.min(width - d)
}

/// The economy rules' view of the game: the world, the map, the content and the players (for the
/// owner's tax rate, capital race and retorts).
#[derive(Clone, Copy)]
pub struct Economy<'a> {
    pub(crate) ecs: &'a hecs::World,
    pub(crate) map: Option<&'a Map>,
    pub(crate) content: &'a Content,
    /// The world events going on; none unless [`Economy::with_events`] says otherwise.
    pub(crate) events: &'a crate::world_event::Events,
    /// Who has trade pacts with whom; none unless the expanded diplomacy options are on.
    pub(crate) trade_pacts: Option<&'a crate::diplomacy::Diplomacy>,
    /// A diagonal step costs half as much again (`BasicSettings::diagonal_extra_cost`).
    pub(crate) diagonal_extra: bool,
    /// A step between two river squares costs what a road step does (`RuleSettings::river_roads`).
    pub(crate) river_roads: bool,
    /// Settlers cost a citizen (`RuleSettings::settlers_cost_citizen`).
    pub(crate) settlers_cost_citizen: bool,
    /// Most units on one square (`RuleSettings::max_tile`).
    pub(crate) max_tile: usize,
    /// The size at which a city stops growing (`RuleSettings::max_city_size`).
    pub(crate) max_city_size: u32,
    /// The round the view is of (`BuildingDef::not_before_turn`).
    pub(crate) round: u32,
    /// The least distance between two cities (`RuleSettings::min_city_distance`).
    pub(crate) min_city_distance: u32,
    /// Most units one side fights with in a battle (`RuleSettings::max_battle_side`).
    pub(crate) max_battle_side: usize,
    /// A miners' guild adds half to iron and coal, not double (`RuleSettings::miners_guild_half_ore`).
    pub(crate) miners_half_ore: bool,
    /// For a path search: the squares where this player has a ship with a free place, worked
    /// out once, so the search need not look for ships at every sea square.
    pub(crate) ship_room: Option<(PlayerId, &'a crate::fast::FastSet<Position>)>,
    /// For a grid: the squares of this player's cities, worked out once (a ship may stand in
    /// them), so the grid need not scan the cities for each square of land.
    pub(crate) own_cities: Option<(PlayerId, &'a crate::fast::FastSet<Position>)>,
    /// A lasting spell counted as if it were cast, for a preview (task 875); none in play.
    pub(crate) supposed: Option<Supposed>,
    /// A tax rate counted for a player in place of its own, for a preview (task 906); none in play.
    pub(crate) supposed_tax: Option<(PlayerId, u8)>,
    /// The world's index of who stands where (task 901); see [`UnitView::with_occupancy`].
    pub(crate) occupancy: Option<&'a crate::unit::occupancy::Occupancy>,
    /// The world's index of the city on each square (task 966).
    pub(crate) city_index: Option<&'a crate::city::index::CityIndex>,
}

/// A lasting spell the economy counts as cast though it is not: what a city would make with it
/// (`World::city_economy_supposing`), for the AI to weigh the spell as the battle AI weighs a
/// cast with the game's own previews.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supposed {
    /// A city enchantment on the city, cast by the player.
    City(hecs::Entity, crate::rules::SpellId, PlayerId),
    /// A global enchantment kept by the player.
    Global(PlayerId, crate::rules::SpellId),
    /// A lasting spell taken away (task 892: what a dispel would end): the enchantment on the
    /// city, or the global enchantment the player keeps.
    LiftedCity(hecs::Entity, crate::rules::SpellId),
    LiftedGlobal(PlayerId, crate::rules::SpellId),
    /// One square changed by a land spell (task 888: Change Terrain, Transmute, Raise Volcano,
    /// Corruption, Warp Node), read through [`Changed`].
    Square(SquareChange),
    /// The player's fortress moved to a city of `plane` whose race (if it has one) becomes the
    /// capital race (task 888: Move Fortress).
    Fortress {
        player: PlayerId,
        race: Option<crate::rules::RaceId>,
        plane: Plane,
    },
}

impl<'a> Economy<'a> {
    /// Most units one side fights with in a battle in this game.
    pub fn max_battle_side(&self) -> usize {
        self.max_battle_side
    }

    pub fn new(ecs: &'a hecs::World, map: Option<&'a Map>, content: &'a Content) -> Self {
        Economy {
            ecs,
            map,
            content,
            events: &crate::world_event::NONE,
            trade_pacts: None,
            diagonal_extra: false,
            river_roads: false,
            settlers_cost_citizen: true,
            max_tile: f4x_def::settings::DEFAULT_MAX_TILE,
            max_city_size: u32::from(f4x_def::settings::DEFAULT_MAX_CITY_SIZE),
            min_city_distance: u32::from(f4x_def::settings::DEFAULT_MIN_CITY_DISTANCE),
            round: 0,
            max_battle_side: crate::unit::MAX_STACK,
            miners_half_ore: false,
            ship_room: None,
            own_cities: None,
            supposed: None,
            supposed_tax: None,
            occupancy: None,
            city_index: None,
        }
    }

    /// The same view counting `rate` as `player`'s tax rate (a preview, task 906).
    pub fn with_tax(mut self, player: PlayerId, rate: u8) -> Self {
        self.supposed_tax = Some((player, rate));
        self
    }

    /// The tax rate of `owner`: its own, or the one supposed for it.
    fn tax_rate(&self, owner: PlayerId) -> usize {
        match self.supposed_tax {
            Some((player, rate)) if player == owner => rate as usize,
            _ => crate::player::component::<crate::player::Tax>(self.ecs, owner).map_or(1, |t| t.0)
                as usize,
        }
    }

    /// The same view counting a lasting spell as cast (a preview, task 875).
    pub fn with_supposed(mut self, supposed: Supposed) -> Self {
        self.supposed = Some(supposed);
        self
    }

    /// The enchantments on a city with the player who cast each, oldest first, with the supposed
    /// one last (once).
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

    /// Whether the player keeps a global enchantment with this effect, the supposed one too, not
    /// the one supposed lifted.
    pub(crate) fn keeps_global(&self, player: PlayerId, effect: GlobalEffect) -> bool {
        self.keeps_global_as(player, self.wizard(player), effect)
    }

    /// [`Economy::keeps_global`] for a player whose wizard is found already (task 902).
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

    /// A plane of the map as the economy reads it: with the supposed square changed, if any.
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

    /// The capital race of the player, the supposed one of a moved fortress first.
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
        // The player of a race has its fortress, as it were, in a city of its race.
        if let Some(crate::player::PlayerKind::Race(r)) =
            crate::player::component::<crate::player::PlayerKind>(self.ecs, player).map(|k| *k)
        {
            return Some(r);
        }
        crate::wizard::entity::find(self.ecs, player).and_then(|w| w.capital_race())
    }

    /// The same view with the trade pacts of the game.
    pub fn with_trade_pacts(mut self, pacts: Option<&'a crate::diplomacy::Diplomacy>) -> Self {
        self.trade_pacts = pacts;
        self
    }

    /// The same view with the game's limit of units on one square.
    pub fn with_max_tile(mut self, max: usize) -> Self {
        self.max_tile = max;
        self
    }

    /// The same view with the game's city limits: the size at which a city stops growing and the
    /// least distance between two cities.
    /// The same view in the round `round`, for what may not be built before a turn.
    pub fn with_round(mut self, round: u32) -> Self {
        self.round = round;
        self
    }

    pub fn with_city_limits(mut self, max_size: u32, min_distance: u32) -> Self {
        self.max_city_size = max_size;
        self.min_city_distance = min_distance;
        self
    }

    /// The size at which a city stops growing in this game.
    pub fn max_city_size(&self) -> u32 {
        self.max_city_size
    }

    /// The least distance between two cities in this game.
    pub fn min_city_distance(&self) -> u32 {
        self.min_city_distance
    }

    /// The same view with the game's limit of units on one side of a battle.
    pub fn with_max_battle_side(mut self, max: usize) -> Self {
        self.max_battle_side = max;
        self
    }

    /// The food each farmer of `race` grows (a city with no race: the base): the race's own
    /// value, else `rules::FARMER_FOOD`.
    pub fn farmer_food(&self, race: Option<&RaceDef>) -> HalfInt {
        race.and_then(|r| r.farmer_food)
            .unwrap_or(f4x_def::rules::FARMER_FOOD)
    }

    /// The production each worker of `race` makes (a city with no race: the base): the race's
    /// own value, else `rules::WORKER_PRODUCTION`.
    pub fn worker_production(&self, race: Option<&RaceDef>) -> HalfInt {
        race.and_then(|r| r.worker_production)
            .unwrap_or(f4x_def::rules::WORKER_PRODUCTION)
    }

    /// The same view with the game's rule for a miners' guild on iron and coal.
    pub fn with_miners_half_ore(mut self, half: bool) -> Self {
        self.miners_half_ore = half;
        self
    }

    /// The same view with Settlers costing a citizen, or not.
    pub fn with_settlers_cost_citizen(mut self, cost: bool) -> Self {
        self.settlers_cost_citizen = cost;
        self
    }

    /// Whether building this unit takes a citizen from the city: Settlers do, unless the setting
    /// says they cost none.
    pub fn costs_a_citizen(&self, unit: crate::rules::UnitId) -> bool {
        self.settlers_cost_citizen && self.content.rules.units.get(unit).is_settler()
    }

    /// The same view with a step from river to river costing half a move, or not.
    pub fn with_river_roads(mut self, on: bool) -> Self {
        self.river_roads = on;
        self
    }

    /// The same view with diagonal steps costing half as much again, or not.
    pub fn with_diagonal_extra(mut self, extra: bool) -> Self {
        self.diagonal_extra = extra;
        self
    }

    /// The same view with the squares where `owner` has a ship with room (from
    /// [`Economy::ship_room_squares`]; the world must not change while it is used).
    pub fn with_ship_room(
        mut self,
        owner: PlayerId,
        squares: &'a crate::fast::FastSet<Position>,
    ) -> Self {
        self.ship_room = Some((owner, squares));
        self
    }

    /// The squares of the cities `owner` holds.
    pub fn own_city_squares(&self, owner: PlayerId) -> crate::fast::FastSet<Position> {
        let mut squares = crate::fast::FastSet::default();
        // A player id is on one entity only: compare the owner entity, not each owner's id.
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

    /// The same view with the squares of `owner`'s cities (from [`Economy::own_city_squares`];
    /// the world must not change while it is used).
    pub fn with_own_cities(
        mut self,
        owner: PlayerId,
        squares: &'a crate::fast::FastSet<Position>,
    ) -> Self {
        self.own_cities = Some((owner, squares));
        self
    }

    /// Whether `owner` holds a city on `pos`.
    pub(crate) fn city_of_owner_at(&self, pos: Position, owner: Option<PlayerId>) -> bool {
        if let (Some((o, squares)), Some(owner)) = (self.own_cities, owner) {
            if o == owner {
                return squares.contains(&pos);
            }
        }
        self.city_at(pos)
            .is_some_and(|c| self.city_owner(c) == owner)
    }

    /// The same view with the world events that are going on.
    pub fn with_events(mut self, events: &'a crate::world_event::Events) -> Self {
        self.events = events;
        self
    }

    /// The unit rules over the same pieces.
    pub(crate) fn units(&self) -> UnitView<'a> {
        let view = UnitView::new(self.ecs, self.content);
        match self.occupancy {
            Some(index) => view.with_occupancy(index),
            None => view,
        }
    }

    /// Answer the questions about a square from the world's index (task 901).
    pub(crate) fn with_occupancy(
        mut self,
        occupancy: &'a crate::unit::occupancy::Occupancy,
    ) -> Self {
        self.occupancy = Some(occupancy);
        self
    }

    /// Answer `city_at` from the world's index (task 966).
    pub(crate) fn with_city_index(mut self, index: &'a crate::city::index::CityIndex) -> Self {
        self.city_index = Some(index);
        self
    }

    pub(crate) fn wizard(&self, id: PlayerId) -> Option<crate::wizard::entity::Wizard<'a>> {
        crate::wizard::entity::find(self.ecs, id)
    }

    /// Every city with its square and owner, in no order: from the world's city index (task 967).
    pub(crate) fn city_rows(&self) -> std::borrow::Cow<'_, [crate::city::index::CityRow]> {
        match self.city_index {
            Some(index) => std::borrow::Cow::Borrowed(index.rows(self.ecs)),
            None => std::borrow::Cow::Owned(crate::city::index::scan_rows(self.ecs)),
        }
    }

    /// All cities with their positions, oldest first.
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

    /// Where the cities of every player stand (no names, no owners, no order): for a test of the
    /// squares round them.
    pub fn city_positions(&self) -> Vec<Position> {
        self.city_rows().iter().map(|row| row.at).collect()
    }

    /// The cities `keep` accepts (given the owner and the position), with owner and position,
    /// oldest first: what `cities` gives, without the names, and with the filter before the
    /// sort, so a caller who wants the few cities of others does not clone and sort them all.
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

    /// The cities of one player with their positions, oldest first: what `cities` gives for one
    /// owner, without the names and without looking up every city's owner.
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

    /// Tiles a city at `at` works, with whether another city works each too.
    pub fn city_area(&self, at: Position) -> Vec<(Position, bool)> {
        let Some(map) = self.map else {
            return Vec::new();
        };
        let (w, h) = (map.width() as i32, map.height() as i32);
        // Only a city within twice the radius each way can work a square of this area.
        let reach = 2 * AREA_RADIUS as u32;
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
        for (dx, dy) in area_offsets() {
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
            let shared = others.iter().any(|&o| works(map.width(), o, square));
            out.push((square, shared));
        }
        out
    }

    /// Whether a wizard other than `owner` keeps Armageddon, and whether one keeps Great Wasting
    /// (`city_modifiers`: the unrest it brings to the city). One pass over the players, no list
    /// of them made or sorted: the answer does not depend on the order.
    /// Whether a wizard other than `owner` keeps the global spell going.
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
            // The player's own entity: no lookup of it by id for each spell.
            let wizard = crate::wizard::entity::of_player(self.ecs, player)
                .map(|w| crate::wizard::entity::Wizard::new(self.ecs, w));
            let keeps = |effect| self.keeps_global_as(id, wizard, effect);
            armageddon = armageddon || keeps(GlobalEffect::Armageddon);
            wasting = wasting || keeps(GlobalEffect::GreatWasting);
            doomsday = doomsday || keeps(GlobalEffect::Doomsday);
        }
        (armageddon, wasting && !armageddon, doomsday)
    }

    /// Modifiers from the city's race, buildings and enchantments.
    pub fn city_modifiers(&self, city: hecs::Entity) -> Vec<Modifier> {
        let rules = &self.content.rules;
        let mut mods = Vec::new();
        if let Ok(race) = self.ecs.get::<&CityRace>(city) {
            let def = rules.races.get(race.0);
            mods.extend(passive_modifiers(&def.effects, Source::Race(race.0)));
        }
        if let Ok(buildings) = self.ecs.get::<&Buildings>(city) {
            let evil = self.evil_presence_active(city);
            // Divine and Infernal Power add half again to the power and the pacifying of the
            // religious buildings.
            let owner = self.city_owner(city);
            let devout = owner.and_then(|o| self.wizard(o)).map_or(100, |m| {
                m.stat(&self.content.rules, Stat::ReligiousPercent, 100)
            });
            let (mut power, mut pacify) = (0, 0);
            // While another wizard keeps Armageddon going, the city has two more rebels' worth of
            // unrest (the buildings still calm it, as in the community patch).
            let (armageddon, wasting, doomsday) = self.others_keep_curses(owner);
            for &b in &buildings.0 {
                let def = rules.buildings.get(b);
                let mut found = passive_modifiers(&def.effects, Source::Building(b));
                // What the building gives while its owner knows a reform.
                if let Some(m) = owner.and_then(|o| self.wizard(o)) {
                    for re in def.reformed.iter().filter(|re| m.knows(re.reform)) {
                        found.extend(passive_modifiers(&re.effects, Source::Spell(re.reform)));
                    }
                }
                found.extend(self.scaled_modifiers(&buildings.0, b, |per| match per {
                    CityCount::Citizens => {
                        Some(self.ecs.get::<&Population>(city).map_or(0, |p| p.figures))
                    }
                    CityCount::Mineral(n) => Some(self.mineral_squares(city, n)),
                    CityCount::WaterSquares => Some(self.water_squares(city)),
                    _ => None,
                }));
                // Evil Presence destroys the magic power of the religious buildings, or under
                // `evil_presence_calm` what they pacify and what training buildings give.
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
            // The wizard's retorts that calm or stir every city (Charismatic: one rebel less).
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
            // What a wizard's reforms do to the price of every unit its cities train (Warlord's
            // Conscription).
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
            // Great Wasting adds one.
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
            // Divine and Infernal Power take 150 percent (`ReligiousPercent`) of the religious buildings' power,
            // Dark Rituals doubles it, and the two together make 300 percent (`CITYCALC.c`).
            let rituals = self.city_has_effect(city, CityEffect::DarkRituals);
            let factor = if self.city_has_effect(city, CityEffect::DarkRitual) {
                rules.config.spell_effects.dark_ritual_percent
            } else if rituals {
                200
            } else {
                100
            };
            let dimmed = match rules.config.spell_effects.changes.eternal_night {
                Some((kept, _)) if self.another_keeps(owner, GlobalEffect::EternalNight) => {
                    kept as i32
                }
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
            let percent = devout * factor / 100;
            let religious = power * percent / 100;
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
            // A moon in the sky changes what the religious buildings give.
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
        // A population boom doubles the growth, as Stream of Life does.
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

    /// What the owner's books give each of its cities (Omniscient).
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

    /// People a city holds beyond the land's limit by its owner's retorts: Guardian for the
    /// cities of the home race, Omniscient for the Nature books.
    fn retort_room(&self, city: hecs::Entity, race: Option<crate::rules::RaceId>) -> u32 {
        let Some(owner) = self.city_owner(city) else {
            return 0;
        };
        let Some(m) = self.wizard(owner) else {
            return 0;
        };
        let home = race.is_some() && self.capital_race(owner) == race;
        m.retorts()
            .iter()
            .filter_map(|&r| self.content.rules.retorts.try_get(r))
            .map(|d| {
                let books = d
                    .per_book
                    .map_or(0, |p| p.people(m.books_in(Realm::Nature)));
                books + if home { d.home_race_size } else { 0 }
            })
            .sum()
    }

    pub fn city_has_building(
        &self,
        city: hecs::Entity,
        building: crate::rules::BuildingId,
    ) -> bool {
        self.ecs
            .get::<&Buildings>(city)
            .is_ok_and(|b| b.0.contains(&building))
    }

    /// The trade of the cities road-connected to `at`, in percent: one for each citizen of another
    /// race and half for the same race, or `trade_pact_percent` for each citizen of a city whose
    /// owner has a trade pact with the owner of this one.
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
        // A sum: the cities in any order (task 902).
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

    /// What one square gives a city that works it (the original's `Square_Food_x2`, here an
    /// amount in halves): the terrain's own food (a magic node's square has its own terrain); a
    /// river square gives two food whatever it is laid on; water next to land (the shore) gives
    /// half a food, open sea none.
    pub fn square_food(&self, grid: &impl Ground, x: i32, y: i32) -> HalfInt {
        let Some(def) = grid.get(x, y).and_then(|t| self.content.terrains.get(t)) else {
            return HalfInt::ZERO;
        };
        let food = def.food;
        if def.class == TerrainClass::Ocean {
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
            // Where a river runs into a lake, or into the sea at a shore with at most three other
            // land squares around it, the water gives two food. A shore hemmed in by four or more
            // takes the plain shore's half food.
            if river_in && grid.is_lake(x, y) {
                return food.max(HalfInt::from_int(2));
            }
            if river_in && shore <= 3 {
                return food.max(self.content.rules.config.city.river_mouth_food);
            }
            return food.max(if shore > 0 || river_in {
                HalfInt::HALF
            } else {
                HalfInt::ZERO
            });
        }
        if grid.has_river(x, y) {
            return food.max(HalfInt::from_int(2));
        }
        food
    }

    /// What decides a square's yield for one city: the one place the economy and the city
    /// screen's map both read it from.
    pub fn square_ctx(&self, city: hecs::Entity) -> Option<SquareCtx> {
        let owner = self.city_owner(city)?;
        let race = self
            .ecs
            .get::<&CityRace>(city)
            .ok()
            .map(|r| self.content.rules.races.get(r.0));
        // A wizard who keeps Great Wasting going is proof against the blight: their corrupted
        // squares still yield and add no unrest (and add power, see `blight_power`).
        let blight_proof = self.keeps_global(owner, GlobalEffect::GreatWasting);
        Some(SquareCtx {
            gaia: self.city_has_effect(city, CityEffect::GaiasBlessing),
            blight_proof,
            miners: self.city_has_building(city, self.content.rules.config.targets.miners_guild),
            dwarf: race.is_some_and(|r| r.double_mining),
            half_ore: self.miners_half_ore || self.content.rules.config.city.miners_guild_half_ore,
            owner: self
                .ecs
                .get::<&Position>(city)
                .ok()
                .map(|p| (owner, p.plane)),
        })
    }

    /// What the square (`x`, `y`) gives a city that works it (`shared` with another city: half),
    /// with corruption and the mineral counted. The city's totals add these up and the city
    /// screen's map draws them, so the two cannot differ.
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
        // Corrupted land gives nothing at all.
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
                    // Warlord adds them up: the ore's own yield, all of it again for Dwarves and
                    // the guild's share of it (`EcoGold.CAS`, `EcoPower.CAS`).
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
            out.gold = scale(b.gold, (3, 2));
            out.mana = scale(b.mana, (3, 2));
            out.wild_food = if shared { b.food / 2 } else { b.food };
            // A miners' guild doubles the saving of iron and coal (the original); with
            // `miners_guild_half_ore` (1.50 note 251) it adds half, as it does to gold and mana.
            let mut cut = b.unit_cost_percent;
            if ctx.half_ore {
                // Warlord adds them up: the ore's cut, plus half of it for the guild, plus all of it
                // for Dwarves (`ProdCost.CAS`).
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
            out.cost_reduction = cut;
        }
        out
    }

    /// What one square adds to the production of a city that works it, in percent (the
    /// original's `Square_Production_Bonus`): the terrain's own, a magic node's square having
    /// its own terrain. A river square adds nothing, being a river and not the land it crosses.
    /// Gaia's Blessing doubles forests and nature nodes.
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

    /// What a square would give a city of `player` founded on `at`'s plane: the same
    /// `square_yield` the city's economy adds up (a site has no buildings, race or enchantments),
    /// so a survey and the game cannot differ.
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

    /// What the volcano on a square gives the production of a city of `ctx` (`volcano_production`
    /// of the city rules): its owner's city one amount, any other the other. None: the square has
    /// no volcano, the rule is off, or the city is not known.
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

    /// What a city at `at` could grow to on its land alone, with no buildings, race or
    /// enchantments: the estimate the original's new-game placement judges a home site by.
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

    /// What the minerals of the area of a city at `at` count for when a start is judged
    /// (`FeatureDef::start_value`, `WizardRules::start_ore_max`).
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

    /// Citizens needed on farms so the city feeds itself (all of them if it cannot). The food of
    /// a city never falls with another farmer (`city_economy_with`: the farmers' food is
    /// `compute_half` of a rate times their number, the farmers capped by the citizens who are
    /// not rebels), so the smallest number is found by halving; the economy is worked out about
    /// five times and not once for each farmer from none up. A test holds it to the linear search.
    pub fn city_min_farmers(&self, city: hecs::Entity) -> u32 {
        let figures = self.ecs.get::<&Population>(city).map_or(0, |p| p.figures);
        // A city with no economy (no basis) feeds no one: all its citizens farm.
        let Some(basis) = self.food_basis(city) else {
            return figures;
        };
        let feeds = |f: u32| self.food_at(&basis, f) >= HalfInt::from_int(figures as i32);
        // The smallest `f` in `0..=figures` that feeds the city, `figures` when none does.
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

    /// Magic power from the corrupted squares in the areas of `owner`'s cities, one for each
    /// square (counted once however many of the cities work it): what Great Wasting gives
    /// its wizard. Nothing for anyone not keeping the spell. It joins the power base like a
    /// volcano's, outside the cities' own mana.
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

    /// What the squares of the city's area give, summed (`city_economy_with`): the same for any
    /// number of farmers.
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
        let gaia = &self.content.rules.config.spell_effects.changes;
        if gaia.gaia_size_percent.is_none() && self.city_has_effect(city, CityEffect::GaiasBlessing)
        {
            terrain_food = terrain_food.percent(150);
        }
        // The land's food in quarters of a food to start with (a tile's halves doubled), so a
        // shared tile's half stays exact: 18 is 4.5 food.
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

    /// The rebels of a city (`city_economy_with`): they do not depend on the farmers.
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
            (Some(c), Some(r)) => {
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
        let unrest_percent = compute(Stat::CityUnrestPercent, racial + tax_unrest, mods);
        // Each corrupted square in the city's area stirs one more citizen to unrest.
        let blight_unrest = if blight_proof { 0 } else { blighted };
        let raw_rebels = (figures as i32 * unrest_percent / 100 + blight_unrest).max(0);
        // Pacification: negative CityUnrest modifiers calm the city; troops help if still short.
        let mut pacify = -compute(Stat::CityUnrest, 0, mods);
        // Gaia's Blessing pacifies two (the wiki and the original's code say so; its help text
        // does not).
        if self.city_has_effect(city, CityEffect::GaiasBlessing) {
            pacify += 2;
        }
        // Just Cause calms every city of its wizard by one.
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
                // A square holds more than a battle side does; the extra units keep no order.
                .min(self.max_battle_side()) as i32;
            pacify += self.police_order(city, owner, police);
        }
        // Stream of Life: the citizens are so pleased that unrest disappears (see B8).
        let stream = self.city_has_effect(city, CityEffect::StreamOfLife);
        match self.content.rules.config.spell_effects.changes.stream_calms {
            _ if !stream => (raw_rebels - pacify).clamp(0, figures as i32) as u32,
            Some(calmed) => (raw_rebels - pacify - calmed).clamp(0, figures as i32) as u32,
            None => 0,
        }
    }

    /// What building `b` gives a city with these buildings by the counts `count_of` knows.
    fn scaled_modifiers(
        &self,
        built: &[crate::rules::BuildingId],
        b: crate::rules::BuildingId,
        count_of: impl Fn(CityCount) -> Option<u32>,
    ) -> Vec<Modifier> {
        let mut mods = Vec::new();
        for s in &self.content.rules.buildings.get(b).scaled {
            if s.needs.is_some_and(|n| !built.contains(&n)) {
                continue;
            }
            let Some(count) = count_of(s.per) else {
                continue;
            };
            let (num, den) = match s.better_with {
                Some((with, num, den)) if built.contains(&with) => (num, den),
                _ => s.ratio.unwrap_or((1, 1)),
            };
            let den = den.max(1);
            let round = if s.up { den - 1 } else { 0 };
            let value = s.times.unwrap_or(1) * ((count * num + round) / den) as i32;
            if value != 0 {
                mods.push(Modifier::new(
                    s.stat,
                    crate::rules::ModOp::Add,
                    value,
                    Source::Building(b),
                ));
            }
        }
        mods
    }

    /// `mods` with what the buildings give by the citizens at work and the maximum size.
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

    /// The squares of the city's area, not corrupted, that pass `keep`.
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
            .count() as u32
    }

    fn mineral_squares(&self, city: hecs::Entity, num: u16) -> u32 {
        self.squares_of(city, |grid, x, y| {
            grid.mineral(x, y)
                .and_then(|f| self.content.features.try_get(f))
                .is_some_and(|f| f.num == num)
        })
    }

    fn water_squares(&self, city: hecs::Entity) -> u32 {
        let ocean = |grid: &Changed<'_>, x: i32, y: i32| {
            grid.get(x, y)
                .and_then(|t| self.content.terrains.get(t))
                .is_some_and(|d| d.class == TerrainClass::Ocean)
        };
        self.squares_of(city, |grid, x, y| {
            ocean(grid, x, y)
                || (grid.has_river(x, y)
                    && (-1..=1).any(|dy| (-1..=1).any(|dx| ocean(grid, x + dx, y + dy))))
        })
    }

    /// The most citizens the city can have: what its land feeds, its race's room on the land,
    /// its spells and buildings.
    fn size_limit(
        &self,
        city: hecs::Entity,
        race_id: Option<crate::rules::RaceId>,
        terrain_food: HalfInt,
        wild_food: HalfInt,
        flat: HalfInt,
        mods: &[Modifier],
    ) -> u32 {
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
        let max_size = (max_size + built + wild_food).floor().max(0) as u32;
        let percent = compute(Stat::CityLandSizePercent, 0, mods).max(0) as u32;
        let max_size = max_size * (100 + percent) / 100;
        let eighths: u32 = race_id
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
        let max_size = max_size + eighths / 8;
        let max_size = match race_id
            .map(|r| self.content.rules.races.get(r))
            .and_then(|race| race.room_bonus)
        {
            Some(more) => max_size + (max_size * more.percent / 100).max(more.least),
            None => max_size,
        };
        let spells = &self.content.rules.config.spell_effects;
        let max_size = if self.city_has_effect(city, CityEffect::Drought) {
            max_size.saturating_sub(spells.drought_size_penalty)
        } else {
            max_size
        };
        let max_size = match spells.changes.gaia_size_percent {
            Some(more) if self.city_has_effect(city, CityEffect::GaiasBlessing) => {
                max_size * (100 + more) / 100
            }
            _ => max_size,
        };
        let added = compute(Stat::CityMaxSize, 0, mods);
        let max_size = max_size.saturating_add_signed(added);
        (max_size + self.retort_room(city, race_id)).min(self.max_city_size)
    }

    /// The citizens `police` garrison units keep in order, with what a garrison hall
    /// (`BuildingDef::garrison_hall`) adds: twice as many in its city, and a share of its order
    /// in the other cities of a wizard who shares it.
    fn police_order(&self, city: hecs::Entity, owner: PlayerId, police: i32) -> i32 {
        let rules = &self.content.rules;
        let per_rebel = rules.config.city.police_per_rebel.max(1);
        let Some((hall, def)) = rules
            .buildings
            .iter()
            .find_map(|(id, d)| d.garrison_hall.as_ref().map(|h| (id, h)))
        else {
            return police / per_rebel;
        };
        if self.city_has_building(city, hall) {
            return police * 2 / per_rebel;
        }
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

    /// What the buildings of a wizard's cities add to a stat of the wizard.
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
            for &b in &built.0 {
                let effects = &rules.buildings.get(b).effects;
                total += passive_modifiers(effects, Source::Building(b))
                    .iter()
                    .filter(|m| m.stat == stat)
                    .map(|m| m.value.floor())
                    .sum::<i32>();
            }
        }
        total
    }

    /// The farmer-independent figures of a city's food (`FoodBasis`), by the same helpers
    /// `city_economy_with` uses.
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
        let built = self
            .ecs
            .get::<&Buildings>(city)
            .map(|b| b.0.clone())
            .unwrap_or_default();
        let terrain_food = land.terrain_food.floor_half();
        let (_, flat) = food_with(
            &mods,
            self.farmer_food(race_id.map(|r| self.content.rules.races.get(r))),
            terrain_food,
            land.wild_food,
            0,
        );
        let max_size = self.size_limit(city, race_id, terrain_food, land.wild_food, flat, &mods);
        Some(FoodBasis {
            figures,
            rebels,
            max_size,
            built,
            mods,
            race_id,
            terrain_food: land.terrain_food.floor_half(),
            wild_food: land.wild_food,
            food_bonus: crate::player::component::<crate::player::Bonus>(self.ecs, owner)
                .map_or_else(crate::player::Bonus::default, |b| *b)
                .food,
            remote: self.remote_penalty(city),
        })
    }

    /// The food of the city with `farmers` farming: what `city_economy_with(city, farmers).food`
    /// is, for a basis taken while nothing else about the city changed.
    pub fn food_at(&self, basis: &FoodBasis, farmers: u32) -> HalfInt {
        let farmers = farmers
            .min(basis.figures)
            .min(basis.figures - basis.rebels.min(basis.figures));
        let race = basis.race_id.map(|r| self.content.rules.races.get(r));
        // No rule of food counts workers, so none are given.
        let mods = self.staffed_modifiers(
            &basis.mods,
            &basis.built,
            basis.figures,
            farmers,
            0,
            basis.max_size,
        );
        let (food, _) = food_with(
            &mods,
            self.farmer_food(race),
            basis.terrain_food,
            basis.wild_food,
            farmers,
        );
        let food = food_after_remote(food, basis.figures, basis.remote);
        crate::player::Bonus::of_half(basis.food_bonus, food)
    }

    /// The percent of its gold, surplus food, production, power and research a city loses for its
    /// distance from the fortress of its wizard, or for the wizard's banishment (`DistancePenalty`).
    /// Nothing in a game without the rule, in the fortress city, and for a player with no wizard
    /// or whose wizard has no fortress yet.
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
        (percent * (100 + more) / 100).max(0)
    }

    /// [`Self::remote_penalty`] on `resource`: a wizard who keeps Power Link loses no power by distance.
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

    /// Compute the city's yields as if `farmers` citizens farmed.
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
        } = ctx;

        // Worked tiles: food, production bonus, mines.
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

        // Rebels.
        let tax_rate = self.tax_rate(owner);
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

        // Food.
        let (_, flat) = food_with(
            &mods,
            self.farmer_food(race),
            terrain_food,
            wild_food,
            farmers,
        );
        // The city feeds as many as its land, farm work and buildings allow.
        let max_size = self.size_limit(city, race_id, terrain_food, wild_food, flat, &mods);
        let spells = &self.content.rules.config.spell_effects;
        let drought = self.city_has_effect(city, CityEffect::Drought);
        let built = self
            .ecs
            .get::<&Buildings>(city)
            .map(|b| b.0.clone())
            .unwrap_or_default();
        let trade_again = built.iter().any(|&b| rules.buildings.get(b).trade_again);
        let mods = self
            .staffed_modifiers(&mods, &built, figures, farmers, workers, max_size)
            .into_owned();
        let (food, _) = food_with(
            &mods,
            self.farmer_food(race),
            terrain_food,
            wild_food,
            farmers,
        );
        let remote = self.remote_penalty(city);
        let food = food_after_remote(food, figures, remote);

        // Production.
        let per_worker = self.worker_production(race);
        // A farmer makes half a production point.
        let base_production = per_worker * workers as i32 + HalfInt::HALF * farmers as i32;
        let mut production_mods = mods.clone();
        production_mods.push(Modifier::new(
            Stat::CityProduction,
            crate::rules::ModOp::Percent,
            production_percent,
            Source::Other,
        ));
        // Drought leaves no production bonus in percent, whatever gave it.
        if drought {
            production_mods
                .retain(|m| m.stat != Stat::CityProduction || m.op != crate::rules::ModOp::Percent);
        }
        let production = compute_half(Stat::CityProduction, base_production, &production_mods);
        let production = production - remote_loss(production, remote);

        // Gold: taxes, trade bonus, mines, then percentage buildings.
        let taxes = self.taxes(tax_rate, figures - rebels.min(figures));
        let gold = Self::race_taxes(taxes, race, self.capital_race(owner) == race_id) + mine_gold;
        let site_bonus = self.site_trade_percent(city, at, race_id, figures);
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
        if let Ok(p) = self.ecs.get::<&crate::city::production::Production>(city) {
            if p.item == Some(crate::city::production::ProductionItem::TradeGoods) {
                // Half a gold for each production point.
                gold += production;
            }
        }
        let gold = gold - remote_loss(gold, remote);

        let gold_upkeep = HalfInt::from_int(self.city_building_upkeep(city) as i32);
        let research = compute(
            Stat::CityResearch,
            Self::citizen_research(race, figures),
            &mods,
        );
        let research = research - remote_loss(HalfInt::from_int(research), remote).floor();
        let citizen_mana = race.map_or(HalfInt::ZERO, |r| r.mana_per_citizen) * figures as i32;
        let mana = compute_half(Stat::CityMana, citizen_mana + mine_mana, &mods).max(HalfInt::ZERO);
        let mana = mana - remote_loss(mana, self.remote_penalty_on(city, Resource::Power));

        // Growth, with a bonus while the city builds housing.
        let building_housing = self
            .ecs
            .get::<&crate::city::production::Production>(city)
            .is_ok_and(|p| p.item == Some(crate::city::production::ProductionItem::Housing));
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
                // The land alone, with the spells that change it: no building, no wild game.
                let mut land = terrain_food.floor().max(0) as u32;
                if let Some(more) = spells.changes.gaia_size_percent {
                    if self.city_has_effect(city, CityEffect::GaiasBlessing) {
                        land = land * (100 + more) / 100;
                    }
                }
                if drought {
                    land = land.saturating_sub(spells.drought_size_penalty);
                }
                let race_tens = mods
                    .iter()
                    .filter(|m| m.stat == Stat::CityGrowth && matches!(m.source, Source::Race(_)))
                    .map(|m| m.value.floor())
                    .sum::<i32>()
                    / 10;
                // The farmers the city cannot do without do not count against the workers.
                let spare = farmers.saturating_sub(self.city_min_farmers(city));
                let idle = rebels + spare;
                let at_work = figures.saturating_sub(idle);
                housing_tens = formula.tens(land, race_tens, figures, at_work);
            }
        }
        let growth_tens = growth_rate(
            city_rules.starve_tens,
            self.max_city_size,
            figures,
            food,
            max_size,
            &mods,
            (housing_percent, housing_tens),
        );
        // A city over its limit under Drought or another's Doomsday loses more people.
        let mut excess_shrink = 0;
        if figures > max_size {
            if drought {
                excess_shrink += spells.drought_shrink;
            }
            if self.others_keep_curses(Some(owner)).2 {
                excess_shrink += spells.doomsday_shrink;
            }
        }
        let growth_tens = growth_tens - excess_shrink;
        let growth_tens = if growth_tens < 0 {
            let percent = compute(Stat::CityShrinkPercent, 0, &mods).max(-100);
            growth_tens * (100 + percent) / 100
        } else {
            growth_tens
        };

        // A computer wizard's difficulty bonuses come last, on the finished figures, as in the
        // original's `Do_City_Calculations`.
        let bonus = crate::player::component::<crate::player::Bonus>(self.ecs, owner)
            .map_or_else(crate::player::Bonus::default, |b| *b);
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
            food: crate::player::Bonus::of_half(bonus.food, food),
            production: crate::player::Bonus::of_half(bonus.production, production),
            gold: crate::player::Bonus::of_half(bonus.gold, gold),
            gold_upkeep: crate::player::Bonus::of_half(bonus.maintenance, gold_upkeep),
            research: of(bonus.research, research),
            mana: crate::player::Bonus::of_half(bonus.mana, mana),
            growth_tens,
            unit_cut: cost_reduction - compute(Stat::UnitCostPercent, 0, &mods),
        })
    }

    /// The gold `citizens` who are not rebels pay at tax rate `rate`, the half gold rounded down.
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

    /// `taxes` as a city of `race` collects them; `home`: the owner's capital is of that race too.
    pub(crate) fn race_taxes(taxes: HalfInt, race: Option<&RaceDef>, home: bool) -> HalfInt {
        taxes.scaled(
            i64::from(race.map_or(100, |r| r.tax_percent_for(home))),
            100,
        )
    }

    /// The research the citizens of a city of `race` make by themselves.
    pub(crate) fn citizen_research(race: Option<&RaceDef>, figures: u32) -> i32 {
        race.map_or(0, |r| r.research_per_citizen) * figures as i32
    }

    /// The percent of the gold a site's trade adds: shore, river or river mouth ([`site_trade`],
    /// `Square_Gold_Bonus` in the original), the terrain of its area that adds trade, the roads and the race, at most `trade_cap_percent`
    /// for each citizen, and `trade_pact_cap_percent` more for each trade pact of the owner.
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
        // Terrain that adds trade to a city with it in its area (`tilegoldbonus`, task 1242).
        let land_trade: i32 = self
            .city_area(at)
            .iter()
            .filter_map(|(square, _)| {
                let t = grid.get(square.x as i32, square.y as i32)?;
                Some(self.content.terrains.get(t)?.trade_percent)
            })
            .sum();
        (site_trade(&self.content.rules.config.city, river, coast)
            + land_trade
            + self.road_trade(city, at, race_id)
            + race.map_or(0, |r| r.trade_percent))
        .min(figures as i32 * self.trade_cap_per_citizen(city))
    }

    fn trade_cap_per_citizen(&self, city: hecs::Entity) -> i32 {
        let rules = &self.content.rules.config.diplomacy;
        let pacts = self
            .trade_pacts
            .zip(self.city_owner(city))
            .map_or(0, |(d, owner)| d.trade_partners(owner).count());
        rules.trade_cap_percent + rules.trade_pact_cap_percent * pacts as i32
    }

    /// Gold the buildings of a city cost to maintain (replaced buildings are free).
    pub fn city_building_upkeep(&self, city: hecs::Entity) -> u32 {
        let rules = &self.content.rules;
        let Ok(buildings) = self.ecs.get::<&Buildings>(city) else {
            return 0;
        };
        let replaced: HashSet<_> = buildings
            .0
            .iter()
            .filter_map(|&b| rules.buildings.get(b).replaces)
            .collect();
        buildings
            .0
            .iter()
            .filter(|b| !replaced.contains(b))
            .map(|&b| rules.buildings.get(b).upkeep_gold)
            .sum()
    }

    /// The terrain class of a square.
    pub fn terrain_class_at(&self, at: Position) -> Option<crate::map::terrain::TerrainClass> {
        let map = self.map?;
        let id = map.plane(at.plane).get(at.x as i32, at.y as i32)?;
        self.content.terrains.get(id).map(|d| d.class)
    }

    /// The city standing at `pos`.
    pub fn city_at(&self, pos: Position) -> Option<hecs::Entity> {
        match self.city_index {
            Some(index) => index.at(self.ecs, pos),
            // A view over a bare `hecs::World`: one city per square, no list to build and sort.
            None => self
                .ecs
                .query::<(hecs::Entity, (&City, &Position))>()
                .iter()
                .find(|(_, (_, p))| **p == pos)
                .map(|(e, _)| e),
        }
    }

    /// The race of a city.
    pub fn city_race(&self, city: hecs::Entity) -> Option<crate::rules::RaceId> {
        self.ecs.get::<&CityRace>(city).ok().map(|r| r.0)
    }

    /// The player owning a city.
    pub fn city_owner(&self, city: hecs::Entity) -> Option<PlayerId> {
        crate::player::id_of(self.ecs, self.city_owner_entity(city)?)
    }

    /// The player entity owning a city.
    pub fn city_owner_entity(&self, city: hecs::Entity) -> Option<hecs::Entity> {
        self.ecs.get::<&Owner>(city).ok().map(|o| o.0)
    }

    /// Whether any unit of `owner` could be a garrison here (used by display code).
    pub fn garrison(&self, at: Position) -> Vec<hecs::Entity> {
        self.units()
            .units_at(at)
            .into_iter()
            .filter(|&u| self.ecs.get::<&Owner>(u).is_ok())
            .collect()
    }
}

impl World {
    /// The economy rules over the world, the map, the content and the players.
    /// [`Economy::city_economy`], kept while a computer wizard's turn is kept and the world does
    /// not change (`unit::kept`, task 902).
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
            .with_round(self.tally.round)
    }

    /// What the city would make with a lasting spell it does not have counted as cast (task 875):
    /// the AI's preview of a city or global enchantment, as `preview_spell_damage` is the battle
    /// AI's of a blow. The farmers stay as they are.
    pub fn city_economy_supposing(
        &self,
        city: hecs::Entity,
        supposed: Supposed,
    ) -> Option<CityEconomy> {
        self.economy().with_supposed(supposed).city_economy(city)
    }

    /// The experience a unit built in the city would start with, with a lasting spell it does not
    /// have counted as cast (task 875; Altar of Battle).
    pub fn city_starting_xp_supposing(&self, city: hecs::Entity, supposed: Supposed) -> u32 {
        self.economy()
            .with_supposed(supposed)
            .city_starting_xp(city)
    }

    /// Most units that may stand on one square in this game (the `max_tile` setting).
    pub fn max_tile(&self) -> usize {
        self.settings.rules.max_tile
    }

    /// How many units may stand on `at` when a stack walks in: `max_tile`, twice that on a tower
    /// (`Economy::tile_limit`).
    pub fn tile_limit(&self, at: crate::map::Position) -> usize {
        self.economy().tile_limit(at)
    }

    /// Most units one side fights with in a battle (the `max_battle_side` setting).
    pub fn max_battle_side(&self) -> usize {
        self.settings.rules.max_battle_side
    }
}

/// The percent of gold a city's site adds by its water (`city` of `rules.ron`): a shore, a river,
/// both (a river mouth), or nothing.
pub(crate) fn site_trade(rules: &f4x_def::rules::CityRules, river: bool, coast: bool) -> i32 {
    match (river, coast) {
        (false, false) => 0,
        (false, true) => rules.shore_trade,
        (true, false) => rules.river_trade,
        (true, true) => rules.river_mouth_trade,
    }
}

/// Population change for a turn, in tens of people (negative when starving or over the limit).
///
/// The original returns zero early for a city at its maximum size and for one at the largest
/// size a city can have, which also stopped such cities shrinking from starvation or from being
/// over their limit (drake178's bugs 1 to 3 in `City_Growth_Rate`). Here those cases only stop
/// growth; shrinking always applies.
fn growth_rate(
    starve_tens: i64,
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
        // `starve_tens` tens of people starve for each missing food.
        return (food - eaten).scaled(starve_tens, 1).ceil();
    }
    if figures == max_size {
        return 0;
    }
    // Half the room left, plus what the race and buildings add (a ten is ten people).
    let rate = (max_size as i32 - figures as i32 + 1) / 2;
    let rate = compute(Stat::CityGrowth, rate * 10, mods) / 10;
    let percent = compute(Stat::CityGrowthPercent, 0, mods) + housing_percent;
    let mut rate = rate * (100 + percent) / 100;
    if rate > 0 {
        rate += housing_tens;
    }
    // Never grow past the limit, whatever the bonuses add.
    if figures > max_size || figures >= max_city_size {
        return rate.min(0);
    }
    rate
}
