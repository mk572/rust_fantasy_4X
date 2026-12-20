//! What a city is building, buying it, and finishing it.
//!
//! The checks and the costs are methods of [`Economy`]: what a city may build, what
//! it costs, how far it is, what a purchase or a sale would do, what finishing an item gives
//! and what the auto-builder picks (`city/autobuild.rs`). They need only the world, the map, the
//! content and the players. `World` makes the changes that need more (the owner's gold, the new
//! unit, the treasury for the Vizier).
//!
//! Tests: `tests/it/c9_city.rs`, `tests/it/c9_queue.rs`.

use crate::world::rng::GameRng;
use f4x_def::half_int::HalfInt;

use crate::city::economy::{Buildings, CityRace, Economy};
use crate::city::City;
use crate::map::terrain::TerrainClass;
use crate::map::Position;
use crate::player::PlayerId;
use crate::rules::{BuildingId, Stat, UnitId, UnitKind};
use crate::spell::global_enchantment::GlobalEffect;
use crate::unit::Experience;
use crate::world::{Event, World};
use f4x_def::rules::Discount;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ProductionItem {
    Building(BuildingId),
    Unit(UnitId),
    /// Turn production into gold (two production for one gold).
    TradeGoods,
    /// Speed up population growth instead of building anything.
    Housing,
}

impl ProductionItem {
    /// Trade Goods and Housing are never finished, so nothing can come after them.
    pub fn is_endless(self) -> bool {
        matches!(self, Self::TradeGoods | Self::Housing)
    }
}

/// What a city builds after its current item ([`Production`]), in order. Only a city with such
/// items has the component, and only while it works on one that can be finished. The list is
/// set by [`World::set_build_queue`]; its rules are those of [`Economy::can_queue`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BuildQueue(pub Vec<ProductionItem>);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Production {
    pub item: Option<ProductionItem>,
    /// Production points gathered, in halves.
    pub progress: HalfInt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductionError {
    NotACity,
    AlreadyBuilt,
    /// The race cannot build it.
    WrongRace,
    /// The building cannot be started this early in the game.
    TooEarly,
    /// A building it needs is missing.
    MissingBuilding,
    NothingToBuy,
    NotEnoughGold,
    /// Coastal cities only (ships).
    NotCoastal,
    /// The city's area holds none of the terrains the building needs (`BuildingDef::terrain`).
    WrongTerrain,
    NotBuilt,
    /// The city has sold a building this turn already.
    AlreadySold,
    /// Settlers need a city of two citizens: one stays.
    TooSmall,
    /// Something would come after Trade Goods or Housing in a build queue.
    EndlessNotLast,
    /// The wizard has not opened the building tree (`BuildingDef::needs_building_tree`).
    TreeClosed,
}

impl ProductionError {
    /// The key of its sentence in `content/text`.
    pub fn key(self) -> &'static str {
        match self {
            Self::NotACity => "refuse_wizard.production_error_not_a_city",
            Self::AlreadyBuilt => "refuse_wizard.production_error_already_built",
            Self::WrongRace => "refuse_wizard.production_error_wrong_race",
            Self::TooEarly => "refuse_wizard.production_error_too_early",
            Self::MissingBuilding => "refuse_wizard.production_error_missing_building",
            Self::NothingToBuy => "refuse_wizard.production_error_nothing_to_buy",
            Self::NotEnoughGold => "refuse_wizard.production_error_not_enough_gold",
            Self::NotCoastal => "refuse_wizard.production_error_not_coastal",
            Self::WrongTerrain => "refuse_wizard.production_error_wrong_terrain",
            Self::NotBuilt => "refuse_wizard.production_error_not_built",
            Self::AlreadySold => "refuse_wizard.production_error_already_sold",
            Self::TooSmall => "refuse_wizard.production_error_too_small",
            Self::EndlessNotLast => "refuse_wizard.production_error_endless_not_last",
            Self::TreeClosed => "refuse_wizard.production_error_tree_closed",
        }
    }
}

/// What a finished item leaves behind (`World::apply_production`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    pub item: ProductionItem,
    /// Queued items that were dropped because the city can no longer build them.
    pub dropped: Vec<ProductionItem>,
}

/// A reason that takes a queued item off a city's list for good. A city too small for
/// Settlers is not one: it grows.
fn is_lost(error: ProductionError) -> bool {
    matches!(
        error,
        ProductionError::AlreadyBuilt
            | ProductionError::MissingBuilding
            | ProductionError::WrongRace
            | ProductionError::NotCoastal
    )
}

/// What a building brings when sold: its cost over `sale_divisor` (a third), city walls that
/// over `walls_sale_divisor` again, at least 1 (`City_Sell_Building_Value`).
pub(crate) fn sale_value(rules: &f4x_def::rules::CityRules, cost: u32, walls: bool) -> u32 {
    let third = cost / rules.sale_divisor.max(1);
    (if walls {
        third / rules.walls_sale_divisor.max(1)
    } else {
        third
    })
    .max(1)
}

/// The city has sold this building since the turn began: it may sell one a turn
/// (`sold_building` in the original, cleared when the turn changes). The city picture shows
/// rubble in its place until then (`bs_Removed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoldBuilding(pub BuildingId);

/// What buying the current item takes (`Economy::buy_plan`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BuyPlan {
    pub cost: HalfInt,
    /// The production that is added, which completes the item.
    pub remaining: HalfInt,
    pub owner: PlayerId,
}

/// What this turn's production did to the current item (`Economy::advance_production`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Advance {
    /// Short of the cost: the progress to keep.
    Waiting(Production),
    /// Covered: what was built, with the progress as it stands, and where and for whom.
    Done {
        item: ProductionItem,
        production: Production,
        at: Position,
        owner: PlayerId,
    },
}

/// Take a building out of a city. Fails when the city has none or does not have this one.
pub(crate) fn remove_building(
    ecs: &hecs::World,
    city: hecs::Entity,
    building: BuildingId,
) -> Result<(), ProductionError> {
    let mut b = ecs
        .get::<&mut Buildings>(city)
        .map_err(|_| ProductionError::NotACity)?;
    let before = b.0.len();
    b.0.retain(|&x| x != building);
    if b.0.len() == before {
        return Err(ProductionError::NotBuilt);
    }
    Ok(())
}

impl Economy<'_> {
    /// Whether the city may start building `item`.
    pub fn can_build(
        &self,
        city: hecs::Entity,
        item: ProductionItem,
    ) -> Result<(), ProductionError> {
        self.can_build_after(city, item, &[])
    }

    /// Whether the city could start `item` once it has finished the buildings among `earlier`
    /// (the items before it in a build queue).
    pub fn can_build_after(
        &self,
        city: hecs::Entity,
        item: ProductionItem,
        earlier: &[ProductionItem],
    ) -> Result<(), ProductionError> {
        let rules = &self.content.rules;
        let race_id = self
            .ecs
            .get::<&CityRace>(city)
            .map(|r| r.0)
            .map_err(|_| ProductionError::NotACity)?;
        let built = self.built_after(city, earlier)?;
        match item {
            ProductionItem::TradeGoods | ProductionItem::Housing => Ok(()),
            ProductionItem::Building(b) => {
                let def = rules.buildings.get(b);
                if built.contains(&b) {
                    return Err(ProductionError::AlreadyBuilt);
                }
                if !def.buildable_by(race_id) {
                    return Err(ProductionError::WrongRace);
                }
                if self.round < def.not_before_turn {
                    return Err(ProductionError::TooEarly);
                }
                if def.coastal && !self.city_is_coastal(city) {
                    return Err(ProductionError::NotCoastal);
                }
                if !self.city_has_terrain(city, &def.terrain)
                    || (def.river && !self.city_has_river(city))
                {
                    return Err(ProductionError::WrongTerrain);
                }
                if def.needs_building_tree
                    && !self
                        .city_owner(city)
                        .is_some_and(|o| self.keeps_global(o, GlobalEffect::BuildingTree))
                {
                    return Err(ProductionError::TreeClosed);
                }
                self.requirements_met(&built, &def.requires)
            }
            ProductionItem::Unit(u) => {
                let at = self
                    .ecs
                    .get::<&Position>(city)
                    .map(|p| *p)
                    .map_err(|_| ProductionError::NotACity)?;
                let figures = self
                    .ecs
                    .get::<&super::economy::Population>(city)
                    .map_or(0, |p| p.figures);
                self.can_build_unit_at(race_id, at, figures, &built, u)
            }
        }
    }

    /// Whether a city of `race` at `at` with `figures` citizens and the buildings `built` could
    /// make unit `u`: [`Economy::can_build`] for a unit, asked also of a city not yet founded.
    pub(crate) fn can_build_unit_at(
        &self,
        race: crate::rules::RaceId,
        at: Position,
        figures: u32,
        built: &[BuildingId],
        u: crate::rules::UnitId,
    ) -> Result<(), ProductionError> {
        let rules = &self.content.rules;
        let def = rules.units.get(u);
        let allowed = match def.kind {
            UnitKind::Normal => rules.races.get(race).units.contains(&u),
            // A construct of no race is built anywhere that has its buildings.
            UnitKind::Construct | UnitKind::Ship => def
                .race
                .is_none_or(|_| rules.races.get(race).units.contains(&u)),
            UnitKind::Hero | UnitKind::Summoned | UnitKind::Undead => false,
        };
        if !allowed {
            return Err(ProductionError::WrongRace);
        }
        if figures < def.min_citizens {
            return Err(ProductionError::TooSmall);
        }
        if (!def.terrain.is_empty() || def.or_river)
            && !(def.or_river && self.site_has_river(at))
            && (def.terrain.is_empty() || !self.site_has_terrain(at, &def.terrain))
        {
            return Err(ProductionError::WrongTerrain);
        }
        if def.movement == crate::rules::MovementType::Sailing && !self.site_is_coastal(at) {
            return Err(ProductionError::NotCoastal);
        }
        if self.costs_a_citizen(u) && figures < 2 {
            return Err(ProductionError::TooSmall);
        }
        self.requirements_met(built, &def.requires)
    }

    /// The city's buildings and those among `earlier`.
    fn built_after(
        &self,
        city: hecs::Entity,
        earlier: &[ProductionItem],
    ) -> Result<Vec<BuildingId>, ProductionError> {
        let mut built = self
            .ecs
            .get::<&Buildings>(city)
            .map(|b| b.0.clone())
            .map_err(|_| ProductionError::NotACity)?;
        built.extend(earlier.iter().filter_map(|i| match i {
            ProductionItem::Building(b) => Some(*b),
            _ => None,
        }));
        Ok(built)
    }

    /// The items queued after the current one.
    pub fn city_queue(&self, city: hecs::Entity) -> Vec<ProductionItem> {
        self.ecs
            .get::<&BuildQueue>(city)
            .map(|q| q.0.clone())
            .unwrap_or_default()
    }

    /// Everything the city is to build, the current item first.
    pub fn build_list(&self, city: hecs::Entity) -> Vec<ProductionItem> {
        let mut list: Vec<_> = self.city_production(city).item.into_iter().collect();
        list.extend(self.city_queue(city));
        list
    }

    /// Whether the city may take `items` as its build list, the current item first. Each item
    /// must be one the city could start after those before it (so a building is in the list
    /// once), and nothing comes after Trade Goods or Housing. Settlers the list holds already
    /// may stay in a city that has become too small for them.
    pub fn can_queue(
        &self,
        city: hecs::Entity,
        items: &[ProductionItem],
    ) -> Result<(), ProductionError> {
        if self.ecs.get::<&Buildings>(city).is_err() {
            return Err(ProductionError::NotACity);
        }
        let held = self.build_list(city);
        items
            .iter()
            .enumerate()
            .try_for_each(|(i, &item)| self.fits_queue(city, &items[..i], item, &held))
    }

    /// `items` without those that cannot be where they are (`can_queue`), in order: what
    /// needed a building that is gone from the list goes with it.
    pub fn valid_queue(&self, city: hecs::Entity, items: &[ProductionItem]) -> Vec<ProductionItem> {
        let held = self.build_list(city);
        let mut kept = Vec::new();
        for &item in items {
            if self.fits_queue(city, &kept, item, &held).is_ok() {
                kept.push(item);
            }
        }
        kept
    }

    /// Whether `item` may follow `earlier` in the city's build list, which is `held` now.
    fn fits_queue(
        &self,
        city: hecs::Entity,
        earlier: &[ProductionItem],
        item: ProductionItem,
        held: &[ProductionItem],
    ) -> Result<(), ProductionError> {
        if earlier.iter().any(|e| e.is_endless()) {
            return Err(ProductionError::EndlessNotLast);
        }
        match self.can_build_after(city, item, earlier) {
            // What the city holds already may stay: settlers in a city that has become too
            // small, a building whose land has changed since (`docs/game-flow.md`, "Allowed").
            Err(ProductionError::TooSmall | ProductionError::WrongTerrain)
                if held.contains(&item) =>
            {
                Ok(())
            }
            other => other,
        }
    }

    fn requirements_met(
        &self,
        built: &[BuildingId],
        requires: &[BuildingId],
    ) -> Result<(), ProductionError> {
        if requires.iter().all(|r| built.contains(r)) {
            Ok(())
        } else {
            Err(ProductionError::MissingBuilding)
        }
    }

    /// Whether the city's area holds a square, not corrupted, of one of `classes`; true for none
    /// (`BuildingDef::terrain`, `Get_Useable_City_Area` and `City_Check_Terrain_Requisite` in
    /// ReMoM).
    pub fn city_has_terrain(&self, city: hecs::Entity, classes: &[TerrainClass]) -> bool {
        if classes.is_empty() {
            return true;
        }
        self.ecs
            .get::<&Position>(city)
            .is_ok_and(|at| self.site_has_terrain(*at, classes))
    }

    /// [`Economy::city_has_terrain`] for a city at `at`, founded or not, with classes to look for.
    fn site_has_terrain(&self, at: Position, classes: &[TerrainClass]) -> bool {
        let Some(map) = self.map else {
            return false;
        };
        let grid = map.plane(at.plane);
        self.city_area(at).into_iter().any(|(p, _)| {
            let (x, y) = (p.x as i32, p.y as i32);
            !grid.is_corrupted(x, y)
                && grid
                    .get(x, y)
                    .and_then(|t| self.content.terrains.get(t))
                    .is_some_and(|d| classes.contains(&d.class))
        })
    }

    /// The percent of its full cost a unit costs in this city (`ProdCost.CAS`): the cut of the ores in
    /// reach and the city's buildings, the unit's own cuts (`UnitDef::cuts`), the settlers' cut for each
    /// city its wizard owns, and the difficulty's cut of a computer wizard; held to the floor of the
    /// rules (the lower one for a wizard that has a cut of its own); then `UnitDef::ore_left`; never
    /// below `unit_cost_least_percent`. More than 100 where a cut is negative.
    pub fn unit_cost_percent(&self, city: hecs::Entity, def: &f4x_def::rules::UnitDef) -> i32 {
        use f4x_def::rules::UnitCut;
        let config = &self.content.rules.config.city;
        let race = self.city_race(city);
        let owner = self.city_owner(city);
        let mut cut = self.city_economy(city).map_or(0, |e| e.unit_cut);
        for c in &def.cuts {
            cut += match *c {
                UnitCut::Race(r, percent) if race == Some(r) => percent,
                UnitCut::Building(b, percent) if self.city_has_building(city, b) => percent,
                _ => 0,
            };
        }
        let bonus = owner
            .and_then(|o| crate::player::component::<crate::player::Bonus>(self.ecs, o))
            .map_or_else(crate::player::Bonus::default, |b| *b);
        if def.is_settler() {
            let cities = owner.map_or(0, |o| self.cities_of(o).len() as i32);
            cut -= config.settler_cut_per_city_percent * cities;
        }
        cut += bonus.unit_cost_cut;
        let floor = if bonus.unit_cost_cut > 0 {
            config.unit_cost_floor_ai_percent
        } else {
            config.unit_cost_floor_percent
        };
        let mut percent = (100 - cut).max(floor);
        if let Some(row) = def
            .ore_left
            .iter()
            .find(|row| row.ores.iter().all(|&f| self.city_ore_veins(city, f) > 0))
        {
            percent = percent * row.percent / 100;
        }
        percent.max(config.unit_cost_least_percent)
    }

    /// The percent off a building's cost in this city.
    fn building_discount(&self, city: hecs::Entity, discounts: &[Discount]) -> u32 {
        if discounts.is_empty() {
            return 0;
        }
        let race = self.city_race(city);
        let wizard = self.city_owner(city).and_then(|o| self.wizard(o));
        discounts
            .iter()
            .map(|d| match *d {
                Discount::Race(r, percent) if race == Some(r) => percent,
                Discount::Retort(r, percent) if wizard.is_some_and(|w| w.has(r)) => percent,
                _ => 0,
            })
            .sum()
    }

    /// Whether a square of the city's area, not corrupted, has a river.
    pub fn city_has_river(&self, city: hecs::Entity) -> bool {
        self.ecs
            .get::<&Position>(city)
            .is_ok_and(|at| self.site_has_river(*at))
    }

    /// [`Economy::city_has_river`] for a city at `at`, founded or not.
    fn site_has_river(&self, at: Position) -> bool {
        let Some(map) = self.map else {
            return false;
        };
        let grid = map.plane(at.plane);
        self.city_area(at).into_iter().any(|(p, _)| {
            let (x, y) = (p.x as i32, p.y as i32);
            !grid.is_corrupted(x, y) && grid.has_river(x, y)
        })
    }

    pub fn city_is_coastal(&self, city: hecs::Entity) -> bool {
        self.ecs
            .get::<&Position>(city)
            .is_ok_and(|p| self.site_is_coastal(*p))
    }

    /// Whether a square has an ocean square beside it (or is one).
    pub(crate) fn site_is_coastal(&self, at: Position) -> bool {
        let Some(map) = self.map else {
            return false;
        };
        let grid = map.plane(at.plane);
        (-1i32..=1).any(|dy| {
            (-1i32..=1).any(|dx| {
                grid.get(at.x as i32 + dx, at.y as i32 + dy)
                    .and_then(|t| self.content.terrains.get(t))
                    .is_some_and(|d| d.class == TerrainClass::Ocean)
            })
        })
    }

    /// Production points the item needs in this city.
    pub fn item_cost(&self, city: hecs::Entity, item: ProductionItem) -> u32 {
        let rules = &self.content.rules;
        match item {
            ProductionItem::Building(b) => {
                let def = rules.buildings.get(b);
                let cut = self.building_discount(city, &def.discounts);
                def.cost * (100 - cut.min(100)) / 100
            }
            ProductionItem::Unit(u) => {
                let def = rules.units.get(u);
                def.cost * self.unit_cost_percent(city, def) as u32 / 100
            }
            ProductionItem::TradeGoods | ProductionItem::Housing => 0,
        }
    }

    pub fn city_production(&self, city: hecs::Entity) -> Production {
        self.ecs
            .get::<&Production>(city)
            .map(|p| *p)
            .unwrap_or_default()
    }

    /// Production still needed for the current item.
    pub fn production_remaining(&self, city: hecs::Entity) -> HalfInt {
        let p = self.city_production(city);
        match p.item {
            Some(item) => (HalfInt::from_int(self.item_cost(city, item) as i32) - p.progress)
                .max(HalfInt::ZERO),
            None => HalfInt::ZERO,
        }
    }

    /// Gold to finish the current item now: what is left times the first of `buy_factor` from
    /// scratch, the second with less than half of the remainder already done, otherwise the third.
    pub fn buy_cost(&self, city: hecs::Entity) -> Option<HalfInt> {
        let p = self.city_production(city);
        let item = p.item?;
        if matches!(item, ProductionItem::TradeGoods | ProductionItem::Housing) {
            return None;
        }
        let remaining = self.production_remaining(city);
        if remaining == HalfInt::ZERO {
            return None;
        }
        let [fresh, begun, most] = self.content.rules.config.city.buy_factor;
        Some(if p.progress == HalfInt::ZERO {
            remaining * fresh as i32
        } else if p.progress * 2 < remaining {
            remaining * begun as i32
        } else {
            remaining * most as i32
        })
    }

    /// The built building that needs `building`, directly or down a chain of requirements:
    /// the one a sale is refused for (`City_Building_Has_Requirement`).
    pub fn first_dependant(&self, city: hecs::Entity, building: BuildingId) -> Option<BuildingId> {
        let rules = &self.content.rules;
        let mut needed = vec![building];
        let mut i = 0;
        while let Some(need) = needed.get(i).copied() {
            i += 1;
            for (id, b) in rules.buildings.iter() {
                if !b.requires.contains(&need) || needed.contains(&id) {
                    continue;
                }
                if self.has_building(city, id) {
                    return Some(id);
                }
                needed.push(id);
            }
        }
        None
    }

    /// Whether what the city is building needs `building`: selling it ends that production
    /// (`City_Building_Is_Currently_Required`).
    pub fn production_needs(&self, city: hecs::Entity, building: BuildingId) -> bool {
        let rules = &self.content.rules;
        match self.city_production(city).item {
            Some(ProductionItem::Building(b)) => {
                rules.buildings.get(b).requires.contains(&building)
            }
            Some(ProductionItem::Unit(u)) => rules.units.get(u).requires.contains(&building),
            _ => false,
        }
    }

    pub fn has_building(&self, city: hecs::Entity, building: BuildingId) -> bool {
        self.ecs
            .get::<&Buildings>(city)
            .is_ok_and(|b| b.0.contains(&building))
    }

    /// The weapons units trained in the city get (`Terrain.c`'s `City_Best_Weapon`): normal
    /// without an alchemists guild (built or replaced), magic with one, mithril or adamantium
    /// when the city works such an ore on a square not spoiled by corruption (adamantium wins).
    pub fn city_weapon_quality(&self, city: hecs::Entity) -> u8 {
        self.city_weapon_quality_with(city, false)
    }

    /// [`city_weapon_quality`](Self::city_weapon_quality), with the guild not needed when
    /// `without_guild` (Adamant Alchemy: the city's owner has Alchemy).
    pub fn city_weapon_quality_with(&self, city: hecs::Entity, without_guild: bool) -> u8 {
        use crate::unit::{WEAPON_ADAMANTIUM, WEAPON_MAGIC, WEAPON_MITHRIL};
        // `evil_presence_calm`: the guild trains nothing.
        if self
            .content
            .rules
            .config
            .spell_effects
            .changes
            .evil_presence_calm
            && self.evil_presence_active(city)
        {
            return 0;
        }
        if !without_guild
            && !self.city_has_building(
                city,
                crate::rules::BuildingId::new(16), /* alchemists_guild */
            )
        {
            return 0;
        }
        let (Some(map), Ok(at)) = (self.map, self.ecs.get::<&Position>(city).map(|p| *p)) else {
            return WEAPON_MAGIC;
        };
        let grid = map.plane(at.plane);
        let mut quality = WEAPON_MAGIC;
        for (p, _) in self.city_area(at) {
            if self
                .map
                .is_some_and(|m| m.plane(p.plane).is_corrupted(p.x as i32, p.y as i32))
            {
                continue;
            }
            let id = grid
                .mineral(p.x as i32, p.y as i32)
                .and_then(|f| self.content.features.try_get(f))
                .map(|f| f.id.as_str());
            match id {
                Some("adamantium_ore") => quality = WEAPON_ADAMANTIUM,
                Some("mithril_ore") if quality != WEAPON_ADAMANTIUM => quality = WEAPON_MITHRIL,
                _ => {}
            }
        }
        quality
    }

    /// Experience a unit built in this city starts with (guilds that train recruits).
    pub fn city_starting_xp(&self, city: hecs::Entity) -> u32 {
        crate::rules::stats::compute(Stat::StartingXp, 0, &self.city_modifiers(city)).max(0) as u32
    }

    /// What buying the current item would take: the gold, the production it adds and who pays.
    pub(crate) fn buy_plan(&self, city: hecs::Entity) -> Result<BuyPlan, ProductionError> {
        let cost = self.buy_cost(city).ok_or(ProductionError::NothingToBuy)?;
        let owner = self.city_owner(city).ok_or(ProductionError::NotACity)?;
        Ok(BuyPlan {
            cost,
            remaining: self.production_remaining(city),
            owner,
        })
    }

    /// Whether the city has sold a building this turn.
    pub fn sold_this_turn(&self, city: hecs::Entity) -> bool {
        self.sold_building(city).is_some()
    }

    /// The building the city has sold this turn, which its picture shows as rubble.
    pub fn sold_building(&self, city: hecs::Entity) -> Option<BuildingId> {
        self.ecs.get::<&SoldBuilding>(city).ok().map(|s| s.0)
    }

    /// What selling `building` would bring, or why it cannot be sold.
    pub fn sale_price(
        &self,
        city: hecs::Entity,
        building: BuildingId,
    ) -> Result<u32, ProductionError> {
        self.sell_plan(city, building).map(|(_, cost)| cost)
    }

    /// Who is paid, and what, for selling a building: refused while a built building needs it.
    pub(crate) fn sell_plan(
        &self,
        city: hecs::Entity,
        building: BuildingId,
    ) -> Result<(PlayerId, u32), ProductionError> {
        if self.sold_this_turn(city) {
            return Err(ProductionError::AlreadySold);
        }
        if self.first_dependant(city, building).is_some() {
            return Err(ProductionError::MissingBuilding);
        }
        let def = self.content.rules.buildings.get(building);
        let config = &self.content.rules.config;
        let walls = def.num == config.spell_effects.city_walls.num();
        let cost = sale_value(&config.city, def.cost, walls);
        let owner = self.city_owner(city).ok_or(ProductionError::NotACity)?;
        Ok((owner, cost))
    }

    /// This turn's production added to the current item: still short of its cost, or done.
    /// `None` when there is nothing to build (or only trade goods and housing).
    pub(crate) fn advance_production(
        &self,
        city: hecs::Entity,
        production: HalfInt,
    ) -> Option<Advance> {
        let mut p = self.city_production(city);
        let item = p.item?;
        if matches!(item, ProductionItem::TradeGoods | ProductionItem::Housing) {
            return None;
        }
        p.progress += production.max(HalfInt::ZERO);
        if p.progress < HalfInt::from_int(self.item_cost(city, item) as i32) {
            return Some(Advance::Waiting(p));
        }
        let at = *self.ecs.get::<&Position>(city).ok()?;
        let owner = self.city_owner(city)?;
        Some(Advance::Done {
            item,
            production: p,
            at,
            owner,
        })
    }

    /// The weapons the guild and the ores of a city give the units of `owner` trained there:
    /// [`city_weapon_quality`](Self::city_weapon_quality), without the guild for an Alchemy
    /// wizard under the setting `adamant_alchemy`.
    pub(crate) fn city_ore_weapons(
        &self,
        city: hecs::Entity,
        owner: PlayerId,
        adamant_alchemy: bool,
    ) -> u8 {
        let alchemist = adamant_alchemy
            && self.wizard(owner).is_some_and(|m| {
                m.stat(&self.content.rules, crate::rules::Stat::StartingWeapons, 0) >= 1
            });
        self.city_weapon_quality_with(city, alchemist)
    }

    /// The abilities the ores of a city give the units of `owner` trained there (Orihalcon
    /// armor): none where the city's recruits get no special weapons at all.
    pub(crate) fn city_ore_abilities(
        &self,
        city: hecs::Entity,
        owner: PlayerId,
        adamant_alchemy: bool,
    ) -> Vec<crate::rules::Ability> {
        if self.city_ore_weapons(city, owner, adamant_alchemy) == 0 {
            return Vec::new();
        }
        let (Some(map), Ok(at)) = (self.map, self.ecs.get::<&Position>(city).map(|p| *p)) else {
            return Vec::new();
        };
        let grid = map.plane(at.plane);
        let mut found = Vec::new();
        for (p, _) in self.city_area(at) {
            if map.plane(p.plane).is_corrupted(p.x as i32, p.y as i32) {
                continue;
            }
            let ability = grid
                .mineral(p.x as i32, p.y as i32)
                .and_then(|f| self.content.features.try_get(f))
                .and_then(|f| f.city.recruit_ability)
                .map(crate::rules::Ability::new);
            if let Some(a) = ability {
                if !found.contains(&a) {
                    found.push(a);
                }
            }
        }
        found
    }

    /// How many veins of a mineral `feature` lie in the range of the city, on land that is not
    /// corrupted.
    pub fn city_ore_veins(&self, city: hecs::Entity, feature: f4x_def::map::FeatureId) -> i32 {
        let (Some(map), Ok(at)) = (self.map, self.ecs.get::<&Position>(city).map(|p| *p)) else {
            return 0;
        };
        self.city_area(at)
            .into_iter()
            .filter(|(p, _)| {
                let grid = map.plane(p.plane);
                !grid.is_corrupted(p.x as i32, p.y as i32)
                    && grid.mineral(p.x as i32, p.y as i32) == Some(feature)
            })
            .count() as i32
    }

    /// What a unit finished in this city starts with: its experience and the quality of its
    /// weapons (a wizard with Alchemy gives every unit at least magic weapons: `StartingWeapons`).
    /// With `adamant_alchemy` (the setting) an Alchemy wizard's cities work the ores without the
    /// guild.
    pub(crate) fn new_unit_start(
        &self,
        city: hecs::Entity,
        owner: PlayerId,
        adamant_alchemy: bool,
    ) -> (u32, u8) {
        let mut weapons = self.city_ore_weapons(city, owner, adamant_alchemy);
        if let Some(m) = self.wizard(owner) {
            let better = m.stat(
                &self.content.rules,
                crate::rules::Stat::StartingWeapons,
                i32::from(weapons),
            );
            weapons = u8::try_from(better).unwrap_or(weapons);
        }
        // Uranus' Blessing: magic weapons at least.
        if self.city_has_effect(city, crate::spell::city::CityEffect::UranusBlessing) {
            weapons = weapons.max(1);
        }
        (self.city_starting_xp(city), weapons)
    }
}

impl World {
    pub fn set_production(
        &mut self,
        city: hecs::Entity,
        item: ProductionItem,
    ) -> Result<(), ProductionError> {
        self.economy().can_build(city, item)?;
        let mut p = self.economy().city_production(city);
        p.item = Some(item);
        self.put(city, p);
        // The queue stays, less a building that is now the current item; nothing waits behind
        // Trade Goods or Housing.
        let mut queue = self.economy().city_queue(city);
        if item.is_endless() {
            queue.clear();
        } else if matches!(item, ProductionItem::Building(_)) {
            queue.retain(|&q| q != item);
        }
        self.put_queue(city, queue);
        self.note_production_change(city);
        Ok(())
    }

    /// Give the city its build list: the first item is the one it works on, the rest follow in
    /// order. The production gathered stays with the city. An empty list leaves it with nothing
    /// to build.
    pub fn set_build_queue(
        &mut self,
        city: hecs::Entity,
        mut items: Vec<ProductionItem>,
    ) -> Result<(), ProductionError> {
        self.economy().can_queue(city, &items)?;
        let mut p = self.economy().city_production(city);
        p.item = (!items.is_empty()).then(|| items.remove(0));
        self.put(city, p);
        self.put_queue(city, items);
        self.note_production_change(city);
        Ok(())
    }

    fn put_queue(&mut self, city: hecs::Entity, queue: Vec<ProductionItem>) {
        if queue.is_empty() {
            self.strip::<BuildQueue>(city);
        } else {
            self.put(city, BuildQueue(queue));
        }
    }

    /// Take the next item off the queue that the city can still build: that item, and those
    /// before it that were dropped.
    fn next_queued(&mut self, city: hecs::Entity) -> (Option<ProductionItem>, Vec<ProductionItem>) {
        let mut queue = self.economy().city_queue(city).into_iter();
        let mut dropped = Vec::new();
        let mut next = None;
        for item in queue.by_ref() {
            if self.economy().can_build(city, item).is_err_and(is_lost) {
                dropped.push(item);
            } else {
                next = Some(item);
                break;
            }
        }
        self.put_queue(city, queue.collect());
        (next, dropped)
    }

    /// Pay to complete the current item at the next turn change.
    pub fn buy_production(&mut self, city: hecs::Entity) -> Result<HalfInt, ProductionError> {
        let plan = self.economy().buy_plan(city)?;
        let treasury = self
            .treasury_mut(plan.owner)
            .ok_or(ProductionError::NotACity)?;
        if treasury.gold < plan.cost {
            return Err(ProductionError::NotEnoughGold);
        }
        treasury.gold -= plan.cost;
        let mut p = self.economy().city_production(city);
        p.progress += plan.remaining;
        self.put(city, p);
        Ok(plan.cost)
    }

    /// A new turn of `player`: each of their cities may sell a building again.
    pub(crate) fn reopen_sales(&mut self, player: crate::player::PlayerId) {
        let sold: Vec<hecs::Entity> = self
            .ecs
            .query::<(hecs::Entity, (&City, &SoldBuilding))>()
            .iter()
            .map(|(e, _)| e)
            .filter(|&e| self.economy().city_owner(e) == Some(player))
            .collect();
        for e in sold {
            self.strip::<SoldBuilding>(e);
        }
    }

    /// Sell a building for a third of its construction cost, unless a built building needs it
    /// (directly or through a chain of requirements) or the city has sold one this turn.
    pub fn sell_building(
        &mut self,
        city: hecs::Entity,
        building: BuildingId,
    ) -> Result<u32, ProductionError> {
        self.sell_and_move_on(city, building)
            .map(|(price, _)| price)
    }

    /// [`sell_building`](Self::sell_building), with the queued items that were dropped when the
    /// sale ended what the city was building.
    pub(crate) fn sell_and_move_on(
        &mut self,
        city: hecs::Entity,
        building: BuildingId,
    ) -> Result<(u32, Vec<ProductionItem>), ProductionError> {
        let (owner, cost) = self.economy().sell_plan(city, building)?;
        let ends_production = self.economy().production_needs(city, building);
        remove_building(&self.ecs, city, building)?;
        self.put(city, SoldBuilding(building));
        let mut dropped = Vec::new();
        if ends_production {
            // The next of the queue, else Housing.
            let (next, lost) = self.next_queued(city);
            dropped = lost;
            let mut p = self.economy().city_production(city);
            p.item = Some(next.unwrap_or(ProductionItem::Housing));
            self.put(city, p);
        }
        if let Some(t) = self.treasury_mut(owner) {
            t.gold += cost as i32;
        }
        Ok((cost, dropped))
    }

    /// When the city can no longer build its current item (a building it needs is gone, or the
    /// like) it goes on to the next of its queue, else falls back to Trade Goods. What
    /// happened, as events.
    pub(crate) fn production_impossible(&mut self, city: hecs::Entity) -> Vec<Event> {
        let Some(item) = self.economy().city_production(city).item else {
            return Vec::new();
        };
        let gone = matches!(
            self.economy().can_build(city, item),
            Err(ProductionError::MissingBuilding
                | ProductionError::WrongRace
                | ProductionError::NotCoastal)
        );
        if !gone {
            return Vec::new();
        }
        let (next, dropped) = self.next_queued(city);
        let mut p = self.economy().city_production(city);
        p.item = Some(next.unwrap_or(ProductionItem::TradeGoods));
        self.put(city, p);
        let first = match next {
            Some(_) => Event::QueueDropped { city, item },
            None => Event::ProductionImpossible { city, item },
        };
        std::iter::once(first)
            .chain(
                dropped
                    .into_iter()
                    .map(|item| Event::QueueDropped { city, item }),
            )
            .collect()
    }

    /// A unit that would be finished now but cannot leave the city (it takes a citizen the city
    /// does not have to spare) waits with its cost paid: once covered, nothing more is added to
    /// it. Returns the unit.
    pub(crate) fn production_blocked(
        &mut self,
        city: hecs::Entity,
        production: HalfInt,
    ) -> Option<ProductionItem> {
        let Some(Advance::Done {
            item: item @ ProductionItem::Unit(_),
            production: p,
            ..
        }) = self.economy().advance_production(city, production)
        else {
            return None;
        };
        let ProductionItem::Unit(u) = item else {
            return None;
        };
        let too_small = self.economy().costs_a_citizen(u) && self.city_population(city).figures < 2;
        if !too_small {
            return None;
        }
        let paid = HalfInt::from_int(self.economy().item_cost(city, item) as i32);
        if self.economy().city_production(city).progress < paid {
            self.put(city, p);
        }
        Some(item)
    }

    /// What the buildings of a city, and the global enchantments of its owner, give a unit
    /// finished there, for good (`BuildingDef::trained`, `SpellDef::trained`).
    fn give_trained_gifts(&mut self, city: hecs::Entity, unit: hecs::Entity, owner: PlayerId) {
        use crate::rules::exec::Target;
        use f4x_def::rules::{ModOp, Modifier, Source, Stat, UnitGift};
        let content = self.content().clone();
        let own = self.units().unit_def(unit).map(|d| d.stats.clone());
        let mut givers: Vec<(Source, Vec<UnitGift>)> = Vec::new();
        for b in self.city_buildings(city) {
            givers.push((
                Source::Building(b),
                content.rules.buildings.get(b).trained.clone(),
            ));
        }
        for (s, def) in content.rules.spells.iter() {
            if !def.trained.is_empty() && self.has_global(owner, s) {
                givers.push((Source::Spell(s), def.trained.clone()));
            }
        }
        // A generic unit (a machine or a ship every race builds) is of the race of the city and has
        // what the race gives such units (`RaceDef::generic_gifts`, task 1156); a settler is not generic.
        if let (Some(def), Some(race)) = (self.units().unit_def(unit), self.city_race(city)) {
            if def.race.is_none() && !def.is_settler() {
                let gifts: Vec<UnitGift> = content
                    .rules
                    .races
                    .get(race)
                    .generic_gifts
                    .iter()
                    .filter(|g| {
                        let id = f4x_def::rules::Id::new(def.num);
                        (g.only.is_empty() || g.only.contains(&id))
                            && !g.except.contains(&id)
                            && (g.kinds.is_empty() || g.kinds.contains(&def.kind))
                            && g.needs.is_none_or(|n| def.stat(n) > 0.0)
                    })
                    .map(|g| g.gift.clone())
                    .collect();
                givers.push((Source::Race(race), gifts));
            }
        }
        // What the wizard's retorts give the units trained for them (`RetortDef::trained`).
        if let (Some(def), Some(wizard)) = (self.units().unit_def(unit), self.wizard(owner)) {
            for retort in wizard.retorts() {
                let gifts: Vec<UnitGift> = content
                    .rules
                    .retorts
                    .get(retort)
                    .trained
                    .iter()
                    .filter(|g| {
                        let id = f4x_def::rules::Id::new(def.num);
                        (g.only.is_empty() || g.only.contains(&id))
                            && !g.except.contains(&id)
                            && (g.kinds.is_empty() || g.kinds.contains(&def.kind))
                            && g.needs.is_none_or(|n| def.stat(n) > 0.0)
                            && g.with.is_none_or(|a| {
                                def.abilities.contains(&crate::rules::Ability::new(a.num()))
                            })
                    })
                    .map(|g| g.gift.clone())
                    .collect();
                givers.push((Source::Retort(retort), gifts));
            }
        }
        for (from, gifts) in givers {
            for gift in &gifts {
                let change: Option<(Stat, ModOp, i32)> = match gift {
                    UnitGift::Grant(a) => {
                        self.grant_temp_ability(
                            Target::Unit(unit),
                            crate::rules::Ability::new(a.num()),
                        );
                        None
                    }
                    UnitGift::Revoke(a) => {
                        self.revoke_temp_ability(
                            Target::Unit(unit),
                            crate::rules::Ability::new(a.num()),
                        );
                        None
                    }
                    UnitGift::Cast { spell, charges } => {
                        self.grant_temp_cast(
                            Target::Unit(unit),
                            crate::rules::SpellId::new(spell.num()),
                        );
                        Some((Stat::Charges, ModOp::Add, *charges))
                    }
                    UnitGift::Modify {
                        stat,
                        op,
                        value,
                        needs,
                    } => {
                        let has = needs.is_none_or(|n| {
                            own.as_ref()
                                .is_some_and(|stats| stats.get(&n).is_some_and(|v| v.floor() > 0))
                        });
                        has.then(|| (*stat, *op, value.floor()))
                    }
                    UnitGift::ByOre {
                        stat,
                        op,
                        per,
                        divide,
                    } => {
                        let amount: i32 = per
                            .iter()
                            .map(|&(feature, each)| {
                                each * self.economy().city_ore_veins(city, feature)
                            })
                            .sum::<i32>()
                            / (*divide).max(1);
                        (amount != 0).then_some((*stat, *op, amount))
                    }
                };
                if let Some((stat, op, amount)) = change {
                    let value = match gift {
                        UnitGift::Modify { value, .. } => *value,
                        _ => HalfInt::from_int(amount),
                    };
                    crate::spell::temp_effect::add_modifier(
                        &mut self.ecs,
                        Target::Unit(unit),
                        Modifier {
                            stat,
                            op,
                            value,
                            source: from,
                            types: Default::default(),
                        },
                    );
                }
            }
        }
    }

    /// Add this turn's production and complete the item if it is covered: the city goes on to
    /// the next item of its queue, else the auto-builder's choice, else nothing. With the
    /// setting `keep_surplus_production` what was made above the cost stays for that item,
    /// else it is lost. Returns what was completed.
    pub fn apply_production(
        &mut self,
        city: hecs::Entity,
        production: HalfInt,
        rng: &mut GameRng,
    ) -> Option<Finished> {
        let (item, p, at, owner) = match self.economy().advance_production(city, production)? {
            Advance::Waiting(p) => {
                self.put(city, p);
                return None;
            }
            Advance::Done {
                item,
                production,
                at,
                owner,
            } => (item, production, at, owner),
        };
        let cost = self.economy().item_cost(city, item);
        let kept = if self.settings.rules.keep_surplus_production
            || self.content.rules.config.city.keep_surplus
        {
            (p.progress - HalfInt::from_int(cost as i32)).max(HalfInt::ZERO)
        } else {
            HalfInt::ZERO
        };
        match item {
            ProductionItem::Building(b) => {
                if let Ok(mut buildings) = self.ecs.get::<&mut Buildings>(city) {
                    buildings.0.push(b);
                }
            }
            ProductionItem::Unit(u) => {
                let (xp, weapons) =
                    self.economy()
                        .new_unit_start(city, owner, self.settings.rules.adamant_alchemy);
                if self.economy().costs_a_citizen(u) {
                    self.change_population(city, |p| {
                        p.figures = p.figures.saturating_sub(1).max(1)
                    });
                }
                let unit = self.spawn_unit(owner, at, u);
                self.doom_mastery_mutates(unit, owner, rng);
                self.put(unit, Experience(xp));
                if weapons > 0 {
                    self.put(unit, crate::unit::WeaponQuality(weapons));
                }
                for ability in self.economy().city_ore_abilities(
                    city,
                    owner,
                    self.settings.rules.adamant_alchemy,
                ) {
                    self.grant_temp_ability(crate::rules::exec::Target::Unit(unit), ability);
                }
                self.give_trained_gifts(city, unit, owner);
            }
            ProductionItem::TradeGoods | ProductionItem::Housing => return None,
        }
        self.autobuild_spent(city, item, cost);
        // The new building's upkeep, or the unit's (and the citizen it cost), is in the net
        // gold the auto-builder's choice below reads.
        self.note_production_change(city);
        let (queued, dropped) = self.next_queued(city);
        // The city has nothing in hand until its owner chooses again, unless the queue or the
        // auto-builder (a human's helper) has the next item.
        let next = queued.or_else(|| self.autobuild_choice(city, owner, rng));
        self.put(
            city,
            Production {
                item: next,
                progress: kept,
            },
        );
        Some(Finished { item, dropped })
    }

    /// Turning the Vizier on: cities with nothing to build (or housing) get a building now.
    pub(crate) fn vizier_fills_idle_cities(&mut self, player: PlayerId, rng: &mut GameRng) {
        for (city, c, _) in self.economy().cities() {
            if c.owner != player {
                continue;
            }
            let idle = matches!(
                self.economy().city_production(city).item,
                None | Some(ProductionItem::Housing)
            );
            if !idle {
                continue;
            }
            if let Some(item) = self.autobuild_choice(city, player, rng) {
                let mut p = self.economy().city_production(city);
                p.item = Some(item);
                self.put(city, p);
            }
        }
    }
}
