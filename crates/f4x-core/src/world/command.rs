//! The commands: the one way to change the game.

use crate::{battle, city, diplomacy, item, map, player, rules, spell, unit, world};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Command {
    CreateUnit {
        owner: player::PlayerId,
        pos: map::Position,
        unit: rules::UnitId,
    },
    MoveStack {
        #[serde(with = "world::stable_ref::many")]
        units: Vec<hecs::Entity>,
        to: map::Position,
    },
    GoTo {
        #[serde(with = "world::stable_ref::many")]
        units: Vec<hecs::Entity>,
        to: map::Position,
    },
    WalkTasks {
        player: player::PlayerId,
        #[serde(with = "world::stable_ref::many")]
        units: Vec<hecs::Entity>,
        door: Option<map::Position>,
    },
    CheckTasks {
        player: player::PlayerId,
        check: unit::task_walk::Check,
        door: Option<map::Position>,
    },
    ClearOrders {
        #[serde(with = "world::stable_ref::many")]
        units: Vec<hecs::Entity>,
    },
    SetBridge {
        #[serde(with = "world::stable_ref::one")]
        unit: hecs::Entity,
        on: bool,
    },
    SetStandby {
        #[serde(with = "world::stable_ref::many")]
        units: Vec<hecs::Entity>,
        standby: Option<unit::Standby>,
    },
    BeginBattle {
        #[serde(with = "world::stable_ref::many")]
        attackers: Vec<hecs::Entity>,
        #[serde(with = "world::stable_ref::many")]
        defenders: Vec<hecs::Entity>,
    },
    Defend {
        #[serde(with = "world::stable_ref::many")]
        attackers: Vec<hecs::Entity>,
        #[serde(with = "world::stable_ref::many")]
        fighters: Vec<hecs::Entity>,
        auto: bool,
        #[serde(default)]
        mana: Option<u32>,
    },
    Anyway(Box<Command>),
    Battle(battle::BattleCommand),
    AutoResolve {
        #[serde(with = "world::stable_ref::many")]
        attackers: Vec<hecs::Entity>,
        #[serde(with = "world::stable_ref::many")]
        defenders: Vec<hecs::Entity>,
        #[serde(default)]
        mana_budget: Option<(player::PlayerId, u32)>,
    },
    EnterSite {
        #[serde(with = "world::stable_ref::many")]
        units: Vec<hecs::Entity>,
        to: map::Position,
    },
    Purify {
        #[serde(with = "world::stable_ref::many")]
        units: Vec<hecs::Entity>,
    },
    BuildRoad {
        #[serde(with = "world::stable_ref::many")]
        units: Vec<hecs::Entity>,
        path: Vec<map::Position>,
    },
    Meld {
        #[serde(with = "world::stable_ref::many")]
        units: Vec<hecs::Entity>,
    },
    ShiftPlane {
        #[serde(with = "world::stable_ref::many")]
        units: Vec<hecs::Entity>,
    },
    EarthGate {
        #[serde(with = "world::stable_ref::many")]
        units: Vec<hecs::Entity>,
        to: map::Position,
    },
    FoundCity {
        owner: player::PlayerId,
        pos: map::Position,
        name: String,
        race: Option<rules::RaceId>,
        population: u32,
    },
    DismissUnit {
        #[serde(with = "world::stable_ref::one")]
        unit: hecs::Entity,
    },
    TurnOffUnitSpell {
        player: player::PlayerId,
        #[serde(with = "world::stable_ref::one")]
        unit: hecs::Entity,
        spell: rules::SpellId,
    },
    MoveItem {
        player: player::PlayerId,
        from: item::armory::ItemSpot,
        to: item::armory::ItemSpot,
        pay: bool,
    },
    CraftItem {
        player: player::PlayerId,
        craft: item::crafting::Craft,
        design: item::crafting::ItemDesign,
    },
    ScrapItem {
        player: player::PlayerId,
        from: item::armory::Spot,
    },
    SellItem {
        player: player::PlayerId,
        from: item::armory::Spot,
    },
    AcceptOffer {
        player: player::PlayerId,
        index: usize,
        name: Option<String>,
        #[serde(default)]
        at: Option<crate::map::Position>,
    },
    RejectOffer {
        player: player::PlayerId,
        index: usize,
    },
    SettleOutpost {
        #[serde(with = "world::stable_ref::one")]
        unit: hecs::Entity,
        name: String,
    },
    SetProduction {
        #[serde(with = "world::stable_ref::one")]
        city: hecs::Entity,
        item: city::production::ProductionItem,
    },
    SetBuildQueue {
        #[serde(with = "world::stable_ref::one")]
        city: hecs::Entity,
        items: Vec<city::production::ProductionItem>,
    },
    BuyProduction {
        #[serde(with = "world::stable_ref::one")]
        city: hecs::Entity,
    },
    SetFarmers {
        #[serde(with = "world::stable_ref::one")]
        city: hecs::Entity,
        farmers: u32,
    },
    Task {
        player: player::PlayerId,
        change: unit::task::Change,
    },
    BalanceFarmers {
        player: player::PlayerId,
    },
    PlaceFortress {
        player: player::PlayerId,
        pos: map::Position,
        name: String,
        race: Option<rules::RaceId>,
        population: u32,
    },
    SetAutoBuild {
        #[serde(with = "world::stable_ref::one")]
        city: hecs::Entity,
        plan: Option<city::autobuild::BuildPlan>,
    },
    Resign {
        player: player::PlayerId,
    },
    SellBuilding {
        #[serde(with = "world::stable_ref::one")]
        city: hecs::Entity,
        building: rules::BuildingId,
    },
    RenameCity {
        #[serde(with = "world::stable_ref::one")]
        city: hecs::Entity,
        name: String,
    },
    RazeCity {
        player: player::PlayerId,
        #[serde(with = "world::stable_ref::one")]
        city: hecs::Entity,
    },
    SetTaxRate {
        player: player::PlayerId,
        rate: u8,
    },
    SetGrandVizier {
        player: player::PlayerId,
        on: bool,
    },
    SetPowerSplit {
        player: player::PlayerId,
        mana: u8,
        research: u8,
        skill: u8,
    },
    ReleaseUpkeep {
        player: player::PlayerId,
        items: Vec<spell::cast::UpkeepKind>,
    },
    ReleaseTroops {
        player: player::PlayerId,
        #[serde(with = "world::stable_ref::many")]
        units: Vec<hecs::Entity>,
        scrap: Vec<item::armory::ItemSpot>,
    },
    SetResearch {
        player: player::PlayerId,
        spell: rules::SpellId,
    },
    CastSpell {
        player: player::PlayerId,
        spell: rules::SpellId,
        target: Option<rules::exec::Target>,
        #[serde(default)]
        extra: i32,
    },
    ResolveCast {
        player: player::PlayerId,
        target: rules::exec::Target,
    },
    CancelCast {
        player: player::PlayerId,
    },
    TurnOffSpell {
        player: player::PlayerId,
        spell: rules::SpellId,
    },
    TurnOffCitySpell {
        player: player::PlayerId,
        #[serde(with = "world::stable_ref::one")]
        city: hecs::Entity,
        spell: rules::SpellId,
    },
    Alchemy {
        player: player::PlayerId,
        amount: i32,
        gold_to_mana: bool,
    },
    /// Marks a place on the player's map, to go back to it by its number.
    SaveLocation {
        player: player::PlayerId,
        slot: u8,
        at: map::Position,
    },
    Diplomacy(diplomacy::DiplomacyCommand),
}

impl Command {
    pub fn is_fight(&self) -> bool {
        match self {
            Self::Anyway(inner) => inner.is_fight(),
            Self::BeginBattle { .. }
            | Self::AutoResolve { .. }
            | Self::Defend { .. }
            | Self::EnterSite { .. }
            | Self::Battle(_) => true,
            _ => false,
        }
    }

    pub fn is_setup(&self) -> bool {
        match self {
            Self::Anyway(inner) => inner.is_setup(),
            Self::CreateUnit { .. } | Self::FoundCity { .. } | Self::PlaceFortress { .. } => true,
            _ => false,
        }
    }
}
