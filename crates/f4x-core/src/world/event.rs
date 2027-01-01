//! Events and refusals of commands.

use crate::hero::HeroError;
use crate::{
    battle, city, diplomacy, feature, item, map, player, rules, unit, wizard, world, world_event,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LossCause {
    Food,
    Gold,
    Mana,
    Wounds,
    Crowded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortage {
    Mana,
    Gold,
    Food,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DispelSite {
    City,
    Unit,
    BattleUnit,
    Field,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Shortage {
        player: player::PlayerId,
        what: Shortage,
    },
    ShipLanded {
        player: player::PlayerId,
        units: u32,
        at: map::Position,
    },
    ShipStranded {
        player: player::PlayerId,
        units: u32,
        at: map::Position,
    },
    HeroLeft {
        player: player::PlayerId,
        hero: rules::UnitId,
    },
    ProductionBought {
        player: player::PlayerId,
        city: hecs::Entity,
        cost: u32,
    },
    TurnStarted {
        turn: u32,
    },
    CityFounded {
        city: hecs::Entity,
        pos: map::Position,
    },
    ProductionCompleted {
        city: hecs::Entity,
        item: city::production::ProductionItem,
    },
    ProductionBlocked {
        city: hecs::Entity,
        item: city::production::ProductionItem,
    },
    QueueDropped {
        city: hecs::Entity,
        item: city::production::ProductionItem,
    },
    ProductionImpossible {
        city: hecs::Entity,
        item: city::production::ProductionItem,
    },
    ChaosRiftStrikes {
        city: hecs::Entity,
        units_lost: u32,
        building: Option<rules::BuildingId>,
    },
    CityGrew {
        city: hecs::Entity,
        figures: u32,
    },
    CityShrank {
        city: hecs::Entity,
        figures: u32,
    },
    UnitLost {
        player: player::PlayerId,
        unit: rules::UnitId,
        cause: LossCause,
    },
    UnitsDisbanded {
        player: player::PlayerId,
        units: u32,
    },
    FortressPlaced {
        player: player::PlayerId,
        pos: map::Position,
    },
    FortressMoved {
        player: player::PlayerId,
        pos: map::Position,
    },
    SummoningCircleMoved {
        player: player::PlayerId,
        pos: map::Position,
    },
    WizardBanished {
        player: player::PlayerId,
        by: player::PlayerId,
    },
    WizardReturned {
        player: player::PlayerId,
        pos: map::Position,
    },
    ConquestSpells {
        winner: player::PlayerId,
        loser: player::PlayerId,
        spells: Vec<rules::SpellId>,
    },
    /// The winner took a book, or the retort for one realm above all others.
    ConquestBook {
        winner: player::PlayerId,
        loser: player::PlayerId,
        realm: Option<rules::Realm>,
        retort: Option<wizard::magic::Retort>,
    },
    WizardDefeated {
        player: player::PlayerId,
    },
    GameOver {
        winner: player::PlayerId,
        kind: world::endgame::EndKind,
        turn: u32,
    },
    CityCaptured {
        city: hecs::Entity,
        from: player::PlayerId,
        to: player::PlayerId,
    },
    CityDestroyed {
        pos: map::Position,
    },
    CityLooted {
        city: hecs::Entity,
        gold: i32,
        citizens_lost: u32,
        buildings_lost: Vec<rules::BuildingId>,
        fame_lost: i32,
        fame_gained: i32,
    },
    CityRazed {
        player: player::PlayerId,
        gold: i32,
        fame_lost: i32,
    },
    VolcanoRaised {
        player: player::PlayerId,
        pos: map::Position,
    },
    BuildingsCollapsed {
        city: hecs::Entity,
        count: u32,
    },
    TerrainChanged {
        pos: map::Position,
    },
    SpellLearned {
        player: player::PlayerId,
        spell: rules::SpellId,
    },
    SpellCast {
        player: player::PlayerId,
        spell: rules::SpellId,
    },
    SpellCastAt {
        player: player::PlayerId,
        spell: rules::SpellId,
        at: map::Position,
    },
    MarchLaunched {
        player: player::PlayerId,
        target: map::Position,
        units: u32,
    },
    WarPlanChanged {
        player: player::PlayerId,
        goal: bool,
    },
    MarchCalledOff {
        player: player::PlayerId,
        target: map::Position,
        units: u32,
        turns: u32,
        target_changed: bool,
    },
    RolesAudited {
        player: player::PlayerId,
        adrift: u32,
        unassigned: u32,
        unregistered: u32,
        reset: u32,
        waiting: u32,
        bridges: u32,
        waiting_bridge: u32,
    },
    PlaneShifted {
        player: player::PlayerId,
        from: map::Position,
        to: map::Position,
        units: Vec<hecs::Entity>,
    },
    SpellCastOnWizard {
        player: player::PlayerId,
        spell: rules::SpellId,
        victim: player::PlayerId,
    },
    Dispelled {
        player: player::PlayerId,
        removed: u32,
    },
    EnchantmentDispelled {
        victim: player::PlayerId,
        spell: rules::SpellId,
        site: DispelSite,
    },
    DispelFailed {
        player: player::PlayerId,
        spell: rules::SpellId,
    },
    GlobalSpellRemoved {
        player: player::PlayerId,
        victim: player::PlayerId,
        spell: rules::SpellId,
    },
    GlobalSpellTaken {
        player: player::PlayerId,
        victim: player::PlayerId,
        spell: rules::SpellId,
    },
    SpellBlasted {
        player: player::PlayerId,
        victim: player::PlayerId,
        spell: rules::SpellId,
        mana: i32,
    },
    PowerDrained {
        player: player::PlayerId,
        victim: player::PlayerId,
        amount: f4x_def::half_int::HalfInt,
    },
    SkillDestroyed {
        player: player::PlayerId,
        victim: player::PlayerId,
        amount: i32,
    },
    UnitsSlain {
        player: player::PlayerId,
        spell: rules::SpellId,
        count: u32,
    },
    UnitTransformed {
        unit: hecs::Entity,
        from: rules::UnitId,
        to: rules::UnitId,
    },
    EarthquakeStruck {
        city: hecs::Entity,
        units_lost: u32,
        buildings_lost: u32,
    },
    MasteryStarted {
        caster: player::PlayerId,
    },
    FinalWarStarted,
    StasisEnded {
        unit: hecs::Entity,
    },
    UnitMutated {
        unit: hecs::Entity,
        mutation: unit::mutation::Mutation,
    },
    WorldSpellStruck {
        spell: rules::SpellId,
        victim: Option<player::PlayerId>,
        units_lost: u32,
        buildings_lost: u32,
        population_lost: u32,
    },
    SpellSuppressed {
        player: player::PlayerId,
        spell: rules::SpellId,
        by: player::PlayerId,
        counter: rules::SpellId,
    },
    SpellFailed {
        player: player::PlayerId,
        spell: rules::SpellId,
        reason: crate::spell::target_error::TargetError,
        refunded: i32,
    },
    SpellFizzled {
        player: player::PlayerId,
        spell: rules::SpellId,
        city: hecs::Entity,
    },
    NoTargetForCast {
        player: player::PlayerId,
        spell: rules::SpellId,
    },
    SpellReady {
        player: player::PlayerId,
        spell: rules::SpellId,
    },
    ItemMade {
        player: player::PlayerId,
        item: item::Item,
        placed: item::armory::Placed,
    },
    ItemsAwarded {
        player: player::PlayerId,
        items: Vec<String>,
        lost: u32,
    },
    SpellHasNoEffectYet {
        spell: rules::SpellId,
    },
    HeroJoined {
        player: player::PlayerId,
        unit: hecs::Entity,
        kind: usize,
    },
    HeroSummoned {
        player: player::PlayerId,
        kind: usize,
    },
    OfferMade {
        player: player::PlayerId,
        offer: player::offer::Offer,
    },
    ItemSold {
        player: player::PlayerId,
        item: item::Item,
        gold: i32,
    },
    ItemScrapped {
        player: player::PlayerId,
        item: item::Item,
        mana: i32,
    },
    MercenariesHired {
        player: player::PlayerId,
        units: Vec<hecs::Entity>,
    },
    HeroSpellFailed {
        player: player::PlayerId,
        spell: rules::SpellId,
    },
    EnchantmentLapsed {
        player: player::PlayerId,
        spell: rules::SpellId,
    },
    BattleStarted {
        attacker: player::PlayerId,
        defender: player::PlayerId,
        site: map::Position,
    },
    Battle(battle::BattleEvent),
    BattleCasualties {
        player: player::PlayerId,
        units: u32,
    },
    UnitsLostFleeing {
        player: player::PlayerId,
        units: u32,
    },
    UndeadRaised {
        player: player::PlayerId,
        units: u32,
        zombies: bool,
        creator: Option<rules::UnitId>,
    },
    BattleSpoils {
        player: player::PlayerId,
        experience: u32,
        fame: i32,
        loser_fame: i32,
        gold: i32,
    },
    BattleEnded {
        winner: player::PlayerId,
        loser: player::PlayerId,
    },
    LandCorrupted {
        pos: map::Position,
    },
    LandPurified {
        pos: map::Position,
    },
    NodeWarped {
        pos: map::Position,
    },
    RoadBuilt {
        pos: map::Position,
    },
    RoadsEnchanted {
        pos: map::Position,
    },
    UnitsDrowned {
        player: player::PlayerId,
        units: u32,
    },
    NodeMelded {
        player: player::PlayerId,
        pos: map::Position,
    },
    MeldFailed {
        player: player::PlayerId,
        pos: map::Position,
    },
    RandomEvent(world_event::EventNotice),
    UnitCreated {
        unit: hecs::Entity,
        pos: map::Position,
    },
    UnitsMoved {
        units: Vec<hecs::Entity>,
        from: map::Position,
        to: map::Position,
    },
    OrderOver {
        player: player::PlayerId,
        units: Vec<hecs::Entity>,
        at: map::Position,
        why: unit::OrderEnd,
    },
    OrderFailed {
        player: player::PlayerId,
        units: Vec<hecs::Entity>,
        at: map::Position,
        to: map::Position,
        why: unit::movement::MoveError,
    },
    PassengerLeft {
        player: player::PlayerId,
        unit: world::serial::Serial,
        faults: Vec<unit::voyage_walk::PassengerFault>,
    },
    BoardingBlocked {
        player: player::PlayerId,
        units: Vec<world::serial::Serial>,
        tile: map::Position,
        why: unit::pathing::failure::NoPath,
    },
    HelperOrderFailed {
        player: player::PlayerId,
        order: Box<world::Command>,
        why: Option<world::Rejection>,
    },
    AttackRequested {
        attackers: Vec<hecs::Entity>,
        from: map::Position,
        to: map::Position,
        defenders: Vec<hecs::Entity>,
    },
    SiteEncounter {
        units: Vec<hecs::Entity>,
        from: map::Position,
        to: map::Position,
        lair: hecs::Entity,
    },
    RaidersRaised {
        city: hecs::Entity,
        owner: player::PlayerId,
        count: u32,
    },
    SeaRaidLanded {
        owner: player::PlayerId,
        at: map::Position,
        count: u32,
    },
    MonstersSettled {
        pos: map::Position,
        site: map::FeatureId,
        count: u32,
    },
    MonstersRaided {
        pos: map::Position,
        site: map::FeatureId,
        count: u32,
    },
    CityRampaged {
        pos: map::Position,
        name: String,
        owner: player::PlayerId,
        ruined: bool,
    },
    SiteCleared {
        player: player::PlayerId,
        pos: map::Position,
        site: map::FeatureId,
        guarded: bool,
        loot: feature::lair::Loot,
    },
    Diplomacy(diplomacy::DiplomacyEvent),
    Rejected(Rejection),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    Diplomacy(diplomacy::DiplomacyError),
    Site(feature::lair::SiteError),
    FoundCity(city::FoundCityError),
    Move(unit::movement::MoveError),
    NoPath(unit::pathing::failure::NoPath),
    Production(city::production::ProductionError),
    Magic(wizard::magic::MagicError),
    Fortress(wizard::fortress::FortressError),
    Meld(feature::node::MeldError),
    Road(map::road::RoadError),
    Purify(map::corruption::PurifyError),
    BattleStart(battle::world::BattleStartError),
    Raze(city::conquest::RazeError),
    Battle(battle::BattleError),
    Item(item::armory::ItemError),
    Craft(item::crafting::CraftingError),
    Hero(HeroError),
    Offer(player::offer::OfferError),
    GameOver,
    NoSuchPlayer,
    NotYourCommand,
    SetupOnly,
    NotYourTurn,
    NoSuchLocation,
}

impl Rejection {
    pub fn key(self) -> &'static str {
        match self {
            Self::Diplomacy(e) => e.key(),
            Self::Site(e) => e.key(),
            Self::FoundCity(e) => e.key(),
            Self::Move(e) => e.key(),
            Self::NoPath(e) => e.key(),
            Self::Production(e) => e.key(),
            Self::Magic(e) => e.key(),
            Self::Fortress(e) => e.key(),
            Self::Meld(e) => e.key(),
            Self::Road(e) => e.key(),
            Self::Purify(e) => e.key(),
            Self::BattleStart(e) => e.key(),
            Self::Raze(e) => e.key(),
            Self::Battle(e) => e.key(),
            Self::Item(e) => e.key(),
            Self::Craft(e) => e.key(),
            Self::Hero(e) => e.key(),
            Self::Offer(e) => e.key(),
            Self::GameOver => "refuse_map.game_over",
            Self::NoSuchPlayer => "refuse_map.no_such_player",
            Self::NotYourCommand => "refuse_map.not_your_command",
            Self::SetupOnly => "refuse_map.setup_only",
            Self::NotYourTurn => "refuse_map.not_your_turn",
            Self::NoSuchLocation => "refuse_map.no_such_location",
        }
    }
}
