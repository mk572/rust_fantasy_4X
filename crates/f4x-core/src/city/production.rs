//! What a city builds, buys and finishes.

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
    TradeGoods,
    Housing,
}

impl ProductionItem {
    pub fn is_endless(self) -> bool {
        matches!(self, Self::TradeGoods | Self::Housing)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BuildQueue(pub Vec<ProductionItem>);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Production {
    pub item: Option<ProductionItem>,
    pub progress: HalfInt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductionError {
    NotACity,
    AlreadyBuilt,
    WrongRace,
    TooEarly,
    MissingBuilding,
    NothingToBuy,
    NotEnoughGold,
    NotCoastal,
    WrongTerrain,
    NotBuilt,
    AlreadySold,
    TooSmall,
    EndlessNotLast,
    TreeClosed,
}

impl ProductionError {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    pub item: ProductionItem,
    pub dropped: Vec<ProductionItem>,
}

fn is_lost(error: ProductionError) -> bool {
    matches!(
        error,
        ProductionError::AlreadyBuilt
            | ProductionError::MissingBuilding
            | ProductionError::WrongRace
            | ProductionError::NotCoastal
    )
}

pub(crate) fn sale_value(rules: &f4x_def::rules::CityRules, cost: u32, walls: bool) -> u32 {
    let third = cost / rules.sale_divisor.max(1);
    (if walls {
        third / rules.walls_sale_divisor.max(1)
    } else {
        third
    })
    .max(1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoldBuilding(pub BuildingId);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BuyPlan {
    pub cost: HalfInt,
    pub remaining: HalfInt,
    pub owner: PlayerId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Advance {
    Waiting(Production),
    Done {
        item: ProductionItem,
        production: Production,
        at: Position,
        owner: PlayerId,
    },
}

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
    pub fn can_build(
        &self,
        city: hecs::Entity,
        item: ProductionItem,
    ) -> Result<(), ProductionError> {
        self.can_build_after(city, item, &[])
    }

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

    pub fn city_queue(&self, city: hecs::Entity) -> Vec<ProductionItem> {
        self.ecs
            .get::<&BuildQueue>(city)
            .map(|q| q.0.clone())
            .unwrap_or_default()
    }

    pub fn build_list(&self, city: hecs::Entity) -> Vec<ProductionItem> {
        let mut list: Vec<_> = self.city_production(city).item.into_iter().collect();
        list.extend(self.city_queue(city));
        list
    }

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

    /// `Get_Useable_City_Area`, `City_Check_Terrain_Requisite` in ReMoM.
    pub fn city_has_terrain(&self, city: hecs::Entity, classes: &[TerrainClass]) -> bool {
        if classes.is_empty() {
            return true;
        }
        self.ecs
            .get::<&Position>(city)
            .is_ok_and(|at| self.site_has_terrain(*at, classes))
    }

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

    /// `ProdCost.CAS`.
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

    fn building_discount(&self, city: hecs::Entity, discounts: &[Discount]) -> u32 {
        let race = self.city_race(city);
        let wizard = self.city_owner(city).and_then(|o| self.wizard(o));
        let everywhere = wizard.as_ref().map_or(0, |w| {
            w.stat(&self.content.rules, Stat::BuildingDiscountPercent, 0)
        });
        let named: u32 = discounts
            .iter()
            .map(|d| match *d {
                Discount::Race(r, percent) if race == Some(r) => percent,
                Discount::Retort(r, percent) if wizard.is_some_and(|w| w.has(r)) => percent,
                _ => 0,
            })
            .sum();
        named + everywhere.max(0) as u32
    }

    pub fn city_has_river(&self, city: hecs::Entity) -> bool {
        self.ecs
            .get::<&Position>(city)
            .is_ok_and(|at| self.site_has_river(*at))
    }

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

    pub fn production_remaining(&self, city: hecs::Entity) -> HalfInt {
        let p = self.city_production(city);
        match p.item {
            Some(item) => (HalfInt::from_int(self.item_cost(city, item) as i32) - p.progress)
                .max(HalfInt::ZERO),
            None => HalfInt::ZERO,
        }
    }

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

    pub fn city_weapon_quality(&self, city: hecs::Entity) -> u8 {
        self.city_weapon_quality_with(city, false)
    }

    pub fn city_weapon_quality_with(&self, city: hecs::Entity, without_guild: bool) -> u8 {
        use crate::unit::WEAPON_MAGIC;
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
        if !without_guild && !self.city_has_tag(city, crate::rules::BuildingTag::Weapons) {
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
            let ore = grid
                .mineral(p.x as i32, p.y as i32)
                .and_then(|f| self.content.features.try_get(f))
                .map_or(0, |f| f.weapons);
            quality = quality.max(ore);
        }
        quality
    }

    pub fn city_starting_xp(&self, city: hecs::Entity) -> u32 {
        crate::rules::stats::compute(Stat::StartingXp, 0, &self.city_modifiers(city)).max(0) as u32
    }

    pub(crate) fn buy_plan(&self, city: hecs::Entity) -> Result<BuyPlan, ProductionError> {
        let cost = self.buy_cost(city).ok_or(ProductionError::NothingToBuy)?;
        let owner = self.city_owner(city).ok_or(ProductionError::NotACity)?;
        Ok(BuyPlan {
            cost,
            remaining: self.production_remaining(city),
            owner,
        })
    }

    pub fn sold_this_turn(&self, city: hecs::Entity) -> bool {
        self.sold_building(city).is_some()
    }

    pub fn sold_building(&self, city: hecs::Entity) -> Option<BuildingId> {
        self.ecs.get::<&SoldBuilding>(city).ok().map(|s| s.0)
    }

    pub fn sale_price(
        &self,
        city: hecs::Entity,
        building: BuildingId,
    ) -> Result<u32, ProductionError> {
        self.sell_plan(city, building).map(|(_, cost)| cost)
    }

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
        let own = self.city_weapon_quality_with(city, alchemist);
        let shares = self.wizard(owner).is_some_and(|m| {
            m.stat(&self.content.rules, crate::rules::Stat::SharesMinerals, 0) > 0
        });
        if !shares {
            return own;
        }
        self.cities()
            .into_iter()
            .filter(|(_, info, _)| info.owner == owner)
            .map(|(c, _, _)| self.city_weapon_quality_with(c, alchemist))
            .max()
            .unwrap_or(own)
            .max(own)
    }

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

    pub fn city_ore_veins(&self, city: hecs::Entity, feature: f4x_def::map::FeatureId) -> i32 {
        self.ore_squares(city, feature).len() as i32
    }

    /// Two for each square with the ore, one for a square that another city works too.
    pub fn city_ore_halves(&self, city: hecs::Entity, feature: f4x_def::map::FeatureId) -> i32 {
        let halves = |shared: bool| if shared { 1 } else { 2 };
        self.ore_squares(city, feature)
            .into_iter()
            .map(halves)
            .sum()
    }

    /// The clean squares of the city's land with the ore, and whether each is shared.
    fn ore_squares(&self, city: hecs::Entity, feature: f4x_def::map::FeatureId) -> Vec<bool> {
        let (Some(map), Ok(at)) = (self.map, self.ecs.get::<&Position>(city).map(|p| *p)) else {
            return Vec::new();
        };
        self.city_area(at)
            .into_iter()
            .filter(|(p, _)| {
                let grid = map.plane(p.plane);
                !grid.is_corrupted(p.x as i32, p.y as i32)
                    && grid.mineral(p.x as i32, p.y as i32) == Some(feature)
            })
            .map(|(_, shared)| shared)
            .collect()
    }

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

    pub fn sell_building(
        &mut self,
        city: hecs::Entity,
        building: BuildingId,
    ) -> Result<u32, ProductionError> {
        self.sell_and_move_on(city, building)
            .map(|(price, _)| price)
    }

    pub(crate) fn sell_and_move_on(
        &mut self,
        city: hecs::Entity,
        building: BuildingId,
    ) -> Result<(u32, Vec<ProductionItem>), ProductionError> {
        let (owner, cost) = self.economy().sell_plan(city, building)?;
        let ends_production = self.economy().production_needs(city, building);
        remove_building(&self.ecs, city, building)?;
        self.put(city, SoldBuilding(building));
        // What a wizard takes down of their own, the enchantment that raised it does not raise again.
        for (spell, by) in self.economy().city_spells(city) {
            if by == owner && self.raises(spell) == Some(building) {
                self.remove_city_enchantment(city, spell, by);
            }
        }
        let mut dropped = Vec::new();
        if ends_production {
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

    fn give_trained_gifts(
        &mut self,
        city: hecs::Entity,
        unit: hecs::Entity,
        owner: PlayerId,
        rng: &mut GameRng,
    ) {
        use f4x_def::rules::{Source, UnitGift};
        let content = self.shared_content();
        let own = self.units().unit_def(unit).map(|d| d.stats.clone());
        let mut givers: Vec<(Source, Vec<UnitGift>)> = Vec::new();
        for b in self.city_buildings(city) {
            givers.push((
                Source::Building(b),
                content.rules.buildings.get(b).trained.clone(),
            ));
        }
        for (s, def) in content.rules.spells.iter() {
            if def.trained.is_empty() {
                continue;
            }
            let kept = self.has_global(owner, s)
                || (def.reform && self.wizard(owner).is_some_and(|w| w.knows(s)));
            if kept {
                givers.push((Source::Spell(s), def.trained.clone()));
            }
        }
        for (s, _) in self.economy().city_spells(city) {
            let def = content.rules.spells.get(s);
            if !def.trained.is_empty() {
                givers.push((Source::Spell(s), def.trained.clone()));
            }
        }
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
        let short = content
            .rules
            .config
            .city
            .hungry_recruits
            .as_ref()
            .filter(|hungry| {
                self.economy().city_economy(city).is_some_and(|e| {
                    e.food < HalfInt::from_int((e.figures * hungry.food_per_citizen) as i32)
                })
            });
        if let Some(hungry) = short {
            givers.push((Source::Other, hungry.gifts.clone()));
        }
        for (from, gifts) in givers {
            self.apply_gifts(city, unit, owner, from, &gifts, own.as_ref(), rng);
        }
    }

    /// What the wizard's reforms give each unit as a turn passes.
    pub(crate) fn rearm_units(&mut self, player: PlayerId, rng: &mut GameRng) {
        use f4x_def::rules::{Source, UnitGift};
        let content = self.shared_content();
        let known: Vec<_> = content
            .rules
            .spells
            .iter()
            .filter(|&(s, def)| def.reform && self.wizard(player).is_some_and(|w| w.knows(s)))
            .collect();
        let each: Vec<(crate::rules::SpellId, &UnitGift)> = known
            .iter()
            .flat_map(|&(s, def)| def.each_turn.iter().map(move |g| (s, g)))
            .collect();
        if each.is_empty() {
            return;
        }
        let Some(city) = self.player_cities(player).first().copied() else {
            return;
        };
        for unit in self.units().player_units(player) {
            let Some(def) = self.units().unit_def(unit) else {
                continue;
            };
            if !def.kind.is_normal() {
                continue;
            }
            let own = def.stats.clone();
            for &(spell, gift) in &each {
                if *gift == UnitGift::Rearm {
                    for &(reform, def) in &known {
                        if self.lacks_reform_gifts(unit, &def.trained) {
                            let from = Source::Spell(reform);
                            let gifts = &def.trained;
                            self.apply_gifts(city, unit, player, from, gifts, Some(&own), rng);
                        }
                    }
                } else if self.lacks_reform_gifts(unit, std::slice::from_ref(gift)) {
                    let from = Source::Spell(spell);
                    let gifts = std::slice::from_ref(gift);
                    self.apply_gifts(city, unit, player, from, gifts, Some(&own), rng);
                }
            }
        }
    }

    /// Whether the gifts name an ability or enchantment the unit has not got: what else they
    /// give cannot be told apart once given, so such gifts are not given late.
    fn lacks_reform_gifts(&self, unit: hecs::Entity, gifts: &[f4x_def::rules::UnitGift]) -> bool {
        use f4x_def::rules::UnitGift;
        gifts.iter().any(|mut gift| {
            while let UnitGift::When { gift: inner, .. }
            | UnitGift::Afloat(inner)
            | UnitGift::IfUndead(inner)
            | UnitGift::Ashore(inner)
            | UnitGift::Only { gift: inner, .. }
            | UnitGift::Except { gift: inner, .. } = gift
            {
                gift = inner;
            }
            match gift {
                UnitGift::Grant(a) => !self
                    .units()
                    .unit_abilities(unit)
                    .contains(&crate::rules::Ability::new(a.num())),
                UnitGift::Enchant(spell) => !self
                    .units()
                    .unit_enchantment_ids(unit)
                    .contains(&crate::rules::SpellId::new(spell.num())),
                _ => false,
            }
        })
    }

    /// What the global enchantments give a ship trained while they last, a summoned ship gets too.
    pub(crate) fn give_summoned_gifts(&mut self, unit: hecs::Entity, owner: PlayerId) {
        use crate::rules::exec::Target;
        use f4x_def::rules::{Source, UnitGift};
        let sails = self
            .units()
            .unit_def(unit)
            .is_some_and(|d| d.movement == crate::rules::MovementType::Sailing);
        if !sails {
            return;
        }
        let content = self.shared_content();
        for (s, def) in content.rules.spells.iter() {
            if !self.has_global(owner, s) {
                continue;
            }
            for gift in &def.trained {
                let UnitGift::Afloat(inner) = gift else {
                    continue;
                };
                if let UnitGift::Modify {
                    stat,
                    op,
                    value,
                    needs: None,
                } = **inner
                {
                    crate::spell::temp_effect::add_modifier(
                        &mut self.ecs,
                        Target::Unit(unit),
                        f4x_def::rules::Modifier {
                            stat,
                            op,
                            value,
                            source: Source::Spell(s),
                            types: Default::default(),
                        },
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_gifts(
        &mut self,
        city: hecs::Entity,
        unit: hecs::Entity,
        owner: PlayerId,
        from: f4x_def::rules::Source,
        gifts: &[f4x_def::rules::UnitGift],
        own: Option<&std::collections::BTreeMap<f4x_def::rules::Stat, f4x_def::half_int::HalfInt>>,
        rng: &mut GameRng,
    ) {
        use crate::rules::exec::Target;
        use f4x_def::rules::{ModOp, Modifier, Stat, UnitGift};
        let content = self.shared_content();
        let num = self.units().unit_def(unit).map(|d| d.num);
        let sails = self
            .units()
            .unit_def(unit)
            .is_some_and(|d| d.movement == crate::rules::MovementType::Sailing);
        'gifts: for mut gift in gifts {
            loop {
                let (holds, inner) = match gift {
                    UnitGift::When { condition, gift } => {
                        let facts = f4x_def::rules::facts::Facts {
                            abilities: self.units().unit_abilities(unit),
                            kind: self.units().unit_def(unit).map(|d| d.kind),
                            ..Default::default()
                        };
                        (f4x_def::rules::facts::eval(condition, &facts), gift)
                    }
                    UnitGift::IfUndead(gift) => (self.units().unit_is_undead(unit), gift),
                    UnitGift::AtFortress(gift) => (self.economy().is_fortress_city(city), gift),
                    UnitGift::Chance { percent, gift } => (rng.roll(100) <= *percent, gift),
                    UnitGift::WithBuilding { building, gift } => {
                        (self.economy().city_has_building(city, *building), gift)
                    }
                    UnitGift::Only { units, gift } => (
                        num.is_some_and(|n| units.contains(&f4x_def::rules::Id::new(n))),
                        gift,
                    ),
                    UnitGift::Except { units, gift } => (
                        num.is_some_and(|n| !units.contains(&f4x_def::rules::Id::new(n))),
                        gift,
                    ),
                    UnitGift::Ashore(gift) => (!sails, gift),
                    UnitGift::WithOres { ores, gift } => (
                        ores.iter()
                            .all(|&o| self.economy().city_ore_veins(city, o) > 0),
                        gift,
                    ),
                    UnitGift::Afloat(gift) => (sails, gift),
                    _ => break,
                };
                if !holds {
                    continue 'gifts;
                }
                gift = inner;
            }
            let change: Option<(Stat, ModOp, i32)> = match gift {
                // Unwrapped above.
                UnitGift::When { .. }
                | UnitGift::Chance { .. }
                | UnitGift::WithBuilding { .. }
                | UnitGift::Only { .. }
                | UnitGift::Except { .. }
                | UnitGift::Ashore(_)
                | UnitGift::WithOres { .. }
                | UnitGift::AtFortress(_)
                | UnitGift::IfUndead(_)
                | UnitGift::Rearm
                | UnitGift::Afloat(_) => None,
                UnitGift::BetterWeapons(finer) => {
                    let had = self
                        .ecs
                        .get::<&crate::unit::WeaponQuality>(unit)
                        .map_or(0, |w| w.0);
                    self.put(unit, crate::unit::WeaponQuality(had.saturating_add(*finer)));
                    None
                }
                UnitGift::Channel => {
                    let m = content.rules.config.abilities.mutation.clone();
                    let (marker, ability, change) = match rng.roll(3) {
                        1 => (
                            m.armor_marker,
                            None,
                            Some((Stat::Defense, ModOp::Add, m.armor_defense)),
                        ),
                        2 => (
                            m.wings_marker,
                            Some(m.wings_ability),
                            Some((Stat::Moves, ModOp::Min, m.wings_moves)),
                        ),
                        _ => (
                            m.breath_marker,
                            Some(m.breath_ability),
                            Some((Stat::Thrown, ModOp::Set, m.breath_strength)),
                        ),
                    };
                    for a in [Some(m.mutated), Some(marker), ability]
                        .into_iter()
                        .flatten()
                    {
                        self.grant_temp_ability(
                            Target::Unit(unit),
                            crate::rules::Ability::new(a.num()),
                        );
                    }
                    change
                }
                UnitGift::Undead => {
                    self.make_undead(unit);
                    None
                }
                UnitGift::Weapons(quality) => {
                    let had = self
                        .ecs
                        .get::<&crate::unit::WeaponQuality>(unit)
                        .map_or(0, |q| q.0);
                    self.put(unit, crate::unit::WeaponQuality(had.max(*quality)));
                    None
                }
                UnitGift::PerReligiousBuilding { stat, value } => {
                    let religious = self
                        .city_buildings(city)
                        .into_iter()
                        .filter(|&b| {
                            content
                                .rules
                                .buildings
                                .get(b)
                                .tags
                                .contains(&crate::rules::BuildingTag::Religious)
                        })
                        .count() as i32;
                    (religious > 0).then_some((*stat, ModOp::Add, value * religious))
                }
                UnitGift::PerStat { stat, from } => {
                    let amount = own
                        .and_then(|stats| stats.get(from))
                        .map_or(0, |v| v.floor());
                    (amount != 0).then_some((*stat, ModOp::Add, amount))
                }
                UnitGift::Enchant(spell) => {
                    self.add_unit_enchantment(unit, crate::rules::SpellId::new(spell.num()), owner);
                    None
                }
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
                            each * self.economy().city_ore_halves(city, feature)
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
                self.give_trained_gifts(city, unit, owner, rng);
            }
            ProductionItem::TradeGoods | ProductionItem::Housing => return None,
        }
        self.autobuild_spent(city, item, cost);
        self.note_production_change(city);
        let (queued, dropped) = self.next_queued(city);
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
