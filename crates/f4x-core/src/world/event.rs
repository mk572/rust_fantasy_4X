//! What the game reports back from a command, and why it can refuse one.
//!
//! Tests: none, because it only declares the event types.

use crate::hero::HeroError;
use crate::{
    battle, city, diplomacy, feature, item, map, player, rules, unit, wizard, world, world_event,
};

/// Why a unit left its owner's army (at the turn change, or when its hit points ran out).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LossCause {
    /// Deserted for lack of food.
    Food,
    /// Deserted for lack of gold.
    Gold,
    /// A summoned creature dispelled for lack of mana.
    Mana,
    /// No hit points left: what it had taken was more than it can stand once a spell that gave
    /// it hit points was gone.
    Wounds,
    /// Disbanded because its square held more units than the game allows at all
    /// (`unit::TILE_SANITY_LIMIT`).
    Crowded,
}

/// What a wizard could not pay for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortage {
    Mana,
    Gold,
    Food,
}

/// What a dispel took an enchantment off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DispelSite {
    City,
    Unit,
    /// A unit in a battle: its spells of the fight.
    BattleUnit,
    /// A battlefield spell (a wall, True Light, Darkness and the like).
    Field,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A wizard's reserve could not pay the upkeep, so something had to go; announced to the
    /// wizards in contact with them.
    Shortage {
        player: player::PlayerId,
        what: Shortage,
    },
    /// A ship let go for lack of gold reached the shore and put its passengers on land.
    ShipLanded {
        player: player::PlayerId,
        units: u32,
        at: map::Position,
    },
    /// A ship on land lost the movement that took it there (flight, Wraith Form): it is
    /// destroyed and its passengers stand on the square.
    ShipStranded {
        player: player::PlayerId,
        units: u32,
        at: map::Position,
    },
    /// A hero was let go for lack of gold or food; the hero is free to hire again.
    HeroLeft {
        player: player::PlayerId,
        hero: rules::UnitId,
    },
    /// A wizard paid gold to finish what a city is building (`Command::BuyProduction`); `cost` is
    /// the whole gold paid, rounded down.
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
    /// A unit is finished but the city is too small for it (Settlers take a citizen): it waits.
    ProductionBlocked {
        city: hecs::Entity,
        item: city::production::ProductionItem,
    },
    /// A queued item the city can no longer build is taken off its build queue.
    QueueDropped {
        city: hecs::Entity,
        item: city::production::ProductionItem,
    },
    /// The city's current item cannot be built any more (a building it needs was lost, say): it
    /// goes back to Trade Goods.
    ProductionImpossible {
        city: hecs::Entity,
        item: city::production::ProductionItem,
    },
    /// A Chaos Rift struck the city: units it destroyed, and a building that fell.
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
    /// One unit let go at the turn change, for the Chancellor's report; the
    /// `UnitsDisbanded` of the same turn counts them.
    UnitLost {
        player: player::PlayerId,
        unit: rules::UnitId,
        cause: LossCause,
    },
    /// Units dismissed because their owner could not feed or pay them.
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
    /// The fortress city fell; the wizard now casts the Spell of Return.
    WizardBanished {
        player: player::PlayerId,
        by: player::PlayerId,
    },
    WizardReturned {
        player: player::PlayerId,
        pos: map::Position,
    },
    /// `winner` takes up to two spells from the wizard it banished or defeated (`Conquest_Spells`);
    /// `spells` is empty when the loser knew none that the winner lacked.
    ConquestSpells {
        winner: player::PlayerId,
        loser: player::PlayerId,
        spells: Vec<rules::SpellId>,
    },
    /// The wizard lost their last city.
    WizardDefeated {
        player: player::PlayerId,
    },
    /// The game is over: `winner` won, by conquest or by the Spell of Mastery.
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
    /// A city fell: what its taker looted, and the citizens and buildings the fighting cost it.
    CityLooted {
        city: hecs::Entity,
        gold: i32,
        citizens_lost: u32,
        /// The buildings the fighting destroyed.
        buildings_lost: Vec<rules::BuildingId>,
        /// The fame the old owner lost and the taker gained.
        fame_lost: i32,
        fame_gained: i32,
    },
    /// The taker razed the city they had just won.
    CityRazed {
        player: player::PlayerId,
        gold: i32,
        /// The fame it cost the one who razed it.
        fame_lost: i32,
    },
    VolcanoRaised {
        player: player::PlayerId,
        pos: map::Position,
    },
    /// Buildings lost when a volcano rose under a city.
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
    /// Follows [`Event::SpellCast`] when the spell was aimed at a city, a unit or a square: where
    /// it landed (the client's square animations and city scroll).
    SpellCastAt {
        player: player::PlayerId,
        spell: rules::SpellId,
        at: map::Position,
    },
    /// The AI sent `units` soldiers on a march against the city at `target` (not a command's
    /// result: the AI reports it so that a soak can count the marches).
    MarchLaunched {
        player: player::PlayerId,
        target: map::Position,
        units: u32,
    },
    /// The AI's war plan changed its goal (`goal` true) or its next target (false) from one town
    /// to another (not a command's result: a soak counts them to see a plan that swings).
    WarPlanChanged {
        player: player::PlayerId,
        goal: bool,
    },
    /// The AI called a march off: it had gone on `turns` turns without a fight (`target_changed`
    /// false), or its target was dropped for another (`true`). `units` soldiers were on it.
    MarchCalledOff {
        player: player::PlayerId,
        target: map::Position,
        units: u32,
        turns: u32,
        target_changed: bool,
    },
    /// The AI's end-of-turn check of what its units are for found `adrift` soldiers awaiting
    /// orders (they stay where they stand), `unassigned` ships and other units awaiting orders,
    /// and `unregistered` units that came into being during the turn with no entry in the
    /// registry (a summon, a hire; they are treated as awaiting orders, and the code that makes
    /// them should register them), and `reset` units whose mission was over (target gone, order
    /// stopped) and that await orders again, and `waiting` units tagged for a ship that has not
    /// yet taken them aboard (`f4x-ai/src/dispatch.rs`, `roles.rs`, `pickup.rs`), `bridges` ships
    /// that hold the post of a bridge (on their way to it or parked, task 738) and
    /// `waiting_bridge` units tagged for a bridge that does not yet lead to their target
    /// (`f4x-ai/src/bridge.rs`).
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
    /// A Plane Shift took the stack `units` from the square `from` to the same square `to` on the
    /// other plane (the client fades the one into the other).
    PlaneShifted {
        player: player::PlayerId,
        from: map::Position,
        to: map::Position,
        units: Vec<hecs::Entity>,
    },
    /// Follows [`Event::SpellCast`] when the spell was aimed at another wizard (Spell Blast, Drain
    /// Power, Cruel Unminding, Subversion): the client plays its picture on that wizard's portrait.
    SpellCastOnWizard {
        player: player::PlayerId,
        spell: rules::SpellId,
        victim: player::PlayerId,
    },
    /// A dispel took `removed` enchantments off its target.
    Dispelled {
        player: player::PlayerId,
        removed: u32,
    },
    /// A dispel removed `victim`'s enchantment `spell` from a unit, a city or a battlefield.
    EnchantmentDispelled {
        victim: player::PlayerId,
        spell: rules::SpellId,
        site: DispelSite,
    },
    /// A dispel against the global enchantment `spell` failed.
    DispelFailed {
        player: player::PlayerId,
        spell: rules::SpellId,
    },
    /// Disjunction ended `victim`'s global enchantment.
    GlobalSpellRemoved {
        player: player::PlayerId,
        victim: player::PlayerId,
        spell: rules::SpellId,
    },
    /// Spell Binding took `victim`'s global enchantment.
    GlobalSpellTaken {
        player: player::PlayerId,
        victim: player::PlayerId,
        spell: rules::SpellId,
    },
    /// Spell Blast ended the spell `victim` was casting, for `mana` of the caster's own.
    SpellBlasted {
        player: player::PlayerId,
        victim: player::PlayerId,
        spell: rules::SpellId,
        mana: i32,
    },
    /// Drain Power took `amount` mana from `victim`.
    PowerDrained {
        player: player::PlayerId,
        victim: player::PlayerId,
        amount: f4x_def::half_int::HalfInt,
    },
    /// Cruel Unminding took `amount` points of casting skill from `victim` for good.
    SkillDestroyed {
        player: player::PlayerId,
        victim: player::PlayerId,
        amount: i32,
    },
    /// A spell that strikes units across the map (Great Unsummoning, Death Wish) slew `count`.
    UnitsSlain {
        player: player::PlayerId,
        spell: rules::SpellId,
        count: u32,
    },
    /// A unit became another kind of unit (Lycanthropy).
    UnitTransformed {
        unit: hecs::Entity,
        from: rules::UnitId,
        to: rules::UnitId,
    },
    /// An Earthquake shook `city`.
    EarthquakeStruck {
        city: hecs::Entity,
        units_lost: u32,
        buildings_lost: u32,
    },
    /// A wizard has started casting the Spell of Mastery (`World::mastery_casters`): every wizard is
    /// told.
    MasteryStarted {
        caster: player::PlayerId,
    },
    /// A unit broke free of Stasis.
    StasisEnded {
        unit: hecs::Entity,
    },
    /// A unit was mutated by chaos (Chaos Channels or Doom Mastery).
    UnitMutated {
        unit: hecs::Entity,
        mutation: unit::mutation::Mutation,
    },
    /// A world-scale spell struck: Meteor Storm (no victim), Call the Void on a city, or
    /// Nature's Wrath on the wizard (`victim`) who cast a death or chaos spell.
    WorldSpellStruck {
        spell: rules::SpellId,
        victim: Option<player::PlayerId>,
        units_lost: u32,
        buildings_lost: u32,
        population_lost: u32,
    },
    /// Another wizard's Suppress Magic, Life Force or Tranquility (`counter`) stopped the spell.
    SpellSuppressed {
        player: player::PlayerId,
        spell: rules::SpellId,
        by: player::PlayerId,
        counter: rules::SpellId,
    },
    /// The spell could not take effect when it came to it (Plane Shift into a square an enemy
    /// has taken since): `refunded` mana is back in the reserve.
    SpellFailed {
        player: player::PlayerId,
        spell: rules::SpellId,
        reason: crate::spell::target_error::TargetError,
        refunded: i32,
    },
    /// A spell aimed at a city was turned away by the city's nightshade.
    SpellFizzled {
        player: player::PlayerId,
        spell: rules::SpellId,
        city: hecs::Entity,
    },
    /// The spell being cast has nothing to aim at (no rival global enchantment for Disjunction,
    /// say). It is not paid for at the turn change; its wizard may stop casting it.
    NoTargetForCast {
        player: player::PlayerId,
        spell: rules::SpellId,
    },
    /// A spell has been paid for and waits for a target.
    SpellReady {
        player: player::PlayerId,
        spell: rules::SpellId,
    },
    /// The spell was cast but part of what it does is not implemented.
    /// An item a wizard made is ready: where it went.
    ItemMade {
        player: player::PlayerId,
        item: item::Item,
        placed: item::armory::Placed,
    },
    /// Items fell to a wizard from heroes that were slain; `lost` did not fit the armory.
    ItemsAwarded {
        player: player::PlayerId,
        items: Vec<String>,
        lost: u32,
    },
    SpellHasNoEffectYet {
        spell: rules::SpellId,
    },
    /// A hero joined the army at the summoning circle (`kind` is its roster index).
    HeroJoined {
        player: player::PlayerId,
        unit: hecs::Entity,
        kind: usize,
    },
    /// Summon Hero or Summon Champion found the hero `kind` for the human wizard, who is asked
    /// to accept it (an `Offer::Summoned` waits); `HeroJoined` follows when it does.
    HeroSummoned {
        player: player::PlayerId,
        kind: usize,
    },
    /// The turn change made the wizard an offer (`World::offers` lists the ones waiting).
    OfferMade {
        player: player::PlayerId,
        offer: player::offer::Offer,
    },
    /// A wizard sold an item for `gold`; it is offered to the others next.
    ItemSold {
        player: player::PlayerId,
        item: item::Item,
        gold: i32,
    },
    /// A wizard broke an item up at the anvil for `mana`.
    ItemScrapped {
        player: player::PlayerId,
        item: item::Item,
        mana: i32,
    },
    /// A company of mercenaries joined the army at the summoning circle.
    MercenariesHired {
        player: player::PlayerId,
        units: Vec<hecs::Entity>,
    },
    /// A summoning spell was cast and found no hero to bring.
    HeroSpellFailed {
        player: player::PlayerId,
        spell: rules::SpellId,
    },
    /// A lasting spell ended because its upkeep could not be paid.
    EnchantmentLapsed {
        player: player::PlayerId,
        spell: rules::SpellId,
    },
    BattleStarted {
        attacker: player::PlayerId,
        defender: player::PlayerId,
        site: map::Position,
    },
    /// Something happened in the battle being fought.
    Battle(battle::BattleEvent),
    /// Units of the army that fell in a battle that has just ended (not the creatures a wizard
    /// summoned for the fight): counted by a soak for the side that lost them.
    BattleCasualties {
        player: player::PlayerId,
        units: u32,
    },
    /// Units of a side that fled a battle were lost on the way.
    UnitsLostFleeing {
        player: player::PlayerId,
        units: u32,
    },
    /// Units that fell in a battle rose again as undead for the winner: turned to zombies by
    /// Zombie Mastery (`zombies`), or drained to death (then `creator` is the winner's unit with
    /// Life Steal or Create Undead that dearest to keep, as the original's scene shows it).
    UndeadRaised {
        player: player::PlayerId,
        units: u32,
        zombies: bool,
        creator: Option<rules::UnitId>,
    },
    /// What a won battle gave the winner: experience for each of its surviving units, and fame.
    BattleSpoils {
        player: player::PlayerId,
        experience: u32,
        fame: i32,
        /// The fame the loser lost (nothing or less than nothing): a hero that fell.
        loser_fame: i32,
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
    /// Land units lost at sea without a ship.
    UnitsDrowned {
        player: player::PlayerId,
        units: u32,
    },
    NodeMelded {
        player: player::PlayerId,
        pos: map::Position,
    },
    /// A spirit died against a guardian: the node stays as it was.
    MeldFailed {
        player: player::PlayerId,
        pos: map::Position,
    },
    /// A random event happened or ended, and the player is told.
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
    /// A standing order ended before it was done, with no step refused: its unit saw an enemy.
    OrderOver {
        player: player::PlayerId,
        units: Vec<hecs::Entity>,
        at: map::Position,
        why: unit::OrderEnd,
    },
    /// A standing order stopped before its end because a step was refused (the
    /// square filled up, the ground changed, or, at the end of a turn, the step would start a
    /// fight); the order is gone and the units stand where they are. Running out of moves is not
    /// a failure: the order goes on at the end of the next turn.
    OrderFailed {
        player: player::PlayerId,
        units: Vec<hecs::Entity>,
        at: map::Position,
        to: map::Position,
        why: unit::movement::MoveError,
    },
    /// The movement helper took a unit off the list of the ship booked for it
    /// (`unit/voyage_walk.rs`).
    PassengerLeft {
        player: player::PlayerId,
        unit: world::serial::Serial,
        faults: Vec<unit::voyage_walk::PassengerFault>,
    },
    /// No walk leads these units to their boarding tile: they are off their ship's list.
    BoardingBlocked {
        player: player::PlayerId,
        units: Vec<world::serial::Serial>,
        tile: map::Position,
        why: unit::pathing::failure::NoPath,
    },
    /// An order the movement helper gave for the player (a walk of a voyage, a ship to park)
    /// that the game refused or stopped. A refusal is `why`: the command that gave the order is
    /// not refused for it, since its other orders may have moved units (task 919, the record
    /// keeps it). A stop is the game's own `OrderFailed`, which comes before it.
    HelperOrderFailed {
        player: player::PlayerId,
        order: Box<world::Command>,
        why: Option<world::Rejection>,
    },
    /// Moving into hostile units or a hostile city: the attack is for the combat layer.
    AttackRequested {
        attackers: Vec<hecs::Entity>,
        from: map::Position,
        to: map::Position,
        defenders: Vec<hecs::Entity>,
    },
    /// Moving onto a guarded site: its guards must be fought first (`Command::EnterSite`).
    SiteEncounter {
        units: Vec<hecs::Entity>,
        from: map::Position,
        to: map::Position,
        lair: hecs::Entity,
    },
    /// An independent city raised a raiding party: free troops in the city, and the city goes to
    /// war (`threat/raider.rs`).
    RaidersRaised {
        city: hecs::Entity,
        owner: player::PlayerId,
        count: u32,
    },
    /// A party of a random race came from the sea and landed on a coast (`threat/sea_raid.rs`):
    /// `count` fighters and a settler, with their ship beside them.
    SeaRaidLanded {
        owner: player::PlayerId,
        at: map::Position,
        count: u32,
    },
    /// Roaming monsters settled in a stand nobody held.
    MonstersSettled {
        pos: map::Position,
        /// The site's feature.
        site: map::FeatureId,
        count: u32,
    },
    /// A raid: `count` monsters of a lair's realm appeared beside the lair at `pos` and await
    /// orders (`threat/monster.rs`).
    MonstersRaided {
        pos: map::Position,
        /// The lair's feature.
        site: map::FeatureId,
        count: u32,
    },
    /// Monsters beat the defenders of a city. It stays its owner's, wrecked, or (`ruined`) it is
    /// razed and monsters settle in the ruins.
    CityRampaged {
        pos: map::Position,
        name: String,
        owner: player::PlayerId,
        ruined: bool,
    },
    /// A site was cleared and its treasure taken.
    SiteCleared {
        player: player::PlayerId,
        pos: map::Position,
        /// The site's feature (ruins, a node, a tower).
        site: map::FeatureId,
        /// The site had guards, which were fought; an unguarded site is taken on arrival.
        guarded: bool,
        loot: feature::lair::Loot,
    },
    /// Something happened between wizards: a meeting, a change of relations, a treaty, war.
    Diplomacy(diplomacy::DiplomacyEvent),
    Rejected(Rejection),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    Diplomacy(diplomacy::DiplomacyError),
    Site(feature::lair::SiteError),
    FoundCity(city::FoundCityError),
    Move(unit::movement::MoveError),
    /// A go-to order found no way, and why.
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
    /// The game has ended; nothing more can be done.
    GameOver,
    /// The command acts for a player the game does not have.
    NoSuchPlayer,
    /// The command acts for another player than its sender, or orders another player's units.
    NotYourCommand,
    /// The command sets a world up (`Command::is_setup`): no player may send it.
    SetupOnly,
    /// It is another player's turn, and the command answers nothing that happened to the
    /// sender.
    NotYourTurn,
}

impl Rejection {
    /// The key of the sentence that tells why the command was refused: the client, the
    /// log and the console read this one source.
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
        }
    }
}
