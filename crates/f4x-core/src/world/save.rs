//! Saving and loading: a snapshot of the whole game that can be written as text and
//! restored later, even into a build with different or extra content.
//!
//! A snapshot never stores definitions. Everything that refers to content is saved by the
//! definition's number (the original's number, or the alphabetical one; `num` in the content
//! files) and looked up again on load, so reordering or adding to the content files does not
//! break a save, and a save that needs content that no longer exists is refused with a clear
//! error rather than loaded wrongly. Terrains and map features too.
//!
//! Entities are saved in creation order with their creation numbers (`Serial`), not their
//! `hecs` ids, so a loaded game orders everything exactly as the original did and continues
//! identically: the same commands from a loaded game and from the game that was saved give
//! the same snapshots. The random numbers are no part of the world: the game saves its
//! generator beside the snapshot (`docs/turn-structure.md` 10.10).
//!
//! The files themselves (crash-safe write, checksum check on read) are in `file`. A saved game
//! is a world together with the game's own state: `f4x-master` writes and reads it.
//!
//! Tests: in tests/it/c4_persist.rs.

use f4x_def::half_int::HalfInt;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::city::economy::{Buildings, CityRace, Farmers, Population};
use crate::city::production::{Production, ProductionItem};
use crate::city::City;
use crate::map::fog::Fog;
use crate::map::{FeatureId, Grid, Map, Position, TerrainId};
use crate::player::{Defeat, History, Offers, Owner, PlayerId, Tax, Treasury};
use crate::spell::instance::{Extra, Owed, SpellTarget};
use crate::wizard::entity::{Banner, CapitalRace, Portrait};
use crate::wizard::fortress::{Banishment, Fortress, SummonAt};
use crate::world::serial::Serial;
use f4x_def::content::Content;

use crate::rules::{Realm, SpellId};
use crate::unit::{Experience, Hurt, MovesLeft, Order, Unit};

use crate::wizard::entity::Wizard;
use crate::wizard::magic::Retort;
use crate::wizard::sheet::{
    Books, Candidates, KnownSpells, Origin, PowerSplit, Research, Retorts, Skill, WizardMut,
};
use crate::world::World;

/// Bumped when the snapshot layout changes in a way old files cannot be read. Version 2 saves each
/// kind of entity as its own list (`docs/ecs-structure.md` section 3.9). Version 4 writes everything
/// that has a number in the content (spells, items, powers, abilities, prefab items) by that number.
/// Version 5 keeps the round, the end of the game and the plans out of the world
/// (`docs/turn-structure.md` 10.8). Version 6 writes realms by name (`Nature`), not by number.
pub const SAVE_VERSION: u32 = 7;

/// The last save version that wrote moves as half-moves.
pub const MOVES_IN_HALVES_UP_TO: u32 = 6;

/// Whether a save of this layout version is read.
fn is_read(version: u32) -> bool {
    (REALMS_BY_NUMBER_UP_TO..=SAVE_VERSION).contains(&version)
}

/// The last save version that wrote realms by number: such a file is read with
/// [`read_save_body`], which reads them so.
pub const REALMS_BY_NUMBER_UP_TO: u32 = 5;

/// Run `read` (the parse of a save or replay body of layout `version`) so that it reads realms
/// as that version wrote them.
pub fn read_save_body<T>(version: u32, read: impl FnOnce() -> T) -> T {
    if version <= REALMS_BY_NUMBER_UP_TO {
        crate::rules::read_realms_by_number(|| f4x_def::half_int::read_moves_in_halves(read))
    } else if version <= MOVES_IN_HALVES_UP_TO {
        f4x_def::half_int::read_moves_in_halves(read)
    } else {
        read()
    }
}

/// The version of the game itself (the workspace version in `Cargo.toml`), written into every save.
pub const GAME_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The oldest game version whose saves and replays this build still reads. Raise it when a change
/// makes older files unreadable; leave it when they still load. `f4x-master` converts older saves
/// of a game.
pub const OLDEST_COMPATIBLE_VERSION: &str = "0.0.8";

/// What a load checks the save's content fingerprint against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentCheck {
    /// The content files must be the ones the game was made with (a save that did not record them
    /// passes).
    Strict,
    /// Load into whatever content is given: the player has chosen to (the settings are still checked).
    Ignore,
}

/// The first characters of a fingerprint, for a message.
fn short(fingerprint: &str) -> &str {
    fingerprint.get(..12).unwrap_or(fingerprint)
}

/// The issue for one difference between the mods of a save and the active ones. Its place is
/// `mod <id>`, which the client's load dialog knows (`issue_screen.rs`).
fn mod_issue(d: &f4x_def::modding::ModDifference) -> f4x_def::load::ContentIssue {
    use f4x_def::load::{ContentIssue, IssueKind};
    use f4x_def::modding::ModDifference as D;
    let (at, what) = match d {
        D::Missing(id) => (
            format!("mod {id}"),
            "the game was made with this mod, which is not active".to_string(),
        ),
        D::Extra(id) => (
            format!("mod {id}"),
            "this mod is active, and the game was made without it".to_string(),
        ),
        D::Version(id, saved, now) => (
            format!("mod {id}"),
            format!("the game was made with version {saved} of this mod, version {now} is active"),
        ),
        D::Changed(id) => (
            format!("mod {id}"),
            "the files of this mod are not the ones the game was made with".to_string(),
        ),
        D::Order => (
            "mods".to_string(),
            "the mods are active in another order than the game was made with".to_string(),
        ),
    };
    ContentIssue::new("save", at, IssueKind::Conflict).with([what])
}

/// `"0.0.4"` as numbers, to compare versions (`"0.0.10"` is newer than `"0.0.9"`).
fn version_parts(version: &str) -> Option<Vec<u32>> {
    version.split('.').map(|p| p.parse().ok()).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u32,
    /// The game version that wrote the save.
    pub game_version: String,
    pub next_serial: u64,
    /// The settings the game is played with.
    pub settings: crate::world::setting::GameSettings,
    /// The fingerprint of the content files the game was made with (`Content::fingerprint`). A save
    /// without it (from before this was written, or content not loaded from files) is not checked.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub content: String,
    /// The mods the game was made with, in load order (`ModList::records`). A save without it was
    /// made with no mods.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mods: Vec<f4x_def::modding::ModRecord>,
    /// The rows the game was played without because they were bad (`Rules::degraded`): `(file, row
    /// number)`. A later load says so.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub degraded: Vec<(String, u16)>,
    /// Who has completed the Spell of Mastery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mastery: Option<u8>,
    pub human: Option<u8>,
    /// Contact, relations, treaties and pending proposals between wizards.
    pub diplomacy: crate::diplomacy::DiplomacySave,
    /// The world events going on, with the turns each has run.
    pub events: crate::world_event::EventsSave,
    /// The clocks of the raiders and the roaming monsters.
    #[serde(default)]
    pub threat: crate::threat::Threat,
    /// The map locations the players saved (`World::locations`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locations: Vec<(crate::player::PlayerId, u8, crate::map::Position)>,
    /// The round's tally (`world/tally.rs`). A save without it has it worked out at the load
    /// (with round 0: the world does not know the round).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tally: Option<crate::world::tally::RoundTally>,
    #[serde(default)]
    pub extras: crate::world::extras::Extras,
    /// Override (cheat) commands used in this game.
    pub override_log: Vec<String>,
    /// The prefab items already given out (`Make_Item` gives each once a game).
    pub prefab_taken: Vec<crate::rules::ItemId>,
    pub map: Option<MapSave>,
    pub fog: FogSave,
    /// The player entities, in the order of their ids.
    pub players: Vec<PlayerSave>,
    /// The wizard entities, one for each player that is no neutral player.
    pub wizards: Vec<WizardSave>,
    /// The game's heroes, one of each type.
    pub heroes: Vec<HeroSave>,
    /// The units, oldest first. A unit with the creation number of a hero is that hero's body.
    pub units: Vec<UnitSave>,
    pub cities: Vec<CitySave>,
    /// The towers, nodes, encounter sites and volcanoes, oldest first.
    pub features: Vec<FeatureSave>,
    /// The magic items, oldest first, with who holds each.
    pub items: Vec<MagicItemSave>,
    /// The spells that last or are being paid for, oldest first.
    pub spells: Vec<SpellSave>,
    /// The battle being fought, if the game was saved in one. The world above is the world the
    /// battle is fought in; the game that holds the battle takes it ([`Snapshot::restore_with_battle`]).
    #[serde(default)]
    pub battle: Option<crate::battle::save::ActiveBattleSave>,
}

/// An item entity: its creation number, what it is and who holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MagicItemSave {
    pub serial: u64,
    pub item: crate::item::Item,
    pub held: HeldSave,
}

/// Who holds an item, with players by id and a hero by the creation number of its entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeldSave {
    Hero(u64, u8),
    Vault(u8, u16),
    /// Read only: the award list of older saves, whose items load into the first free vault
    /// slots after every other item.
    Award(u8),
    Crafting(u8),
    Offered(u8),
}

/// A magic node as saved: [`crate::feature::node::Node`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeSave {
    pub realm: Realm,
    pub power: u8,
    pub aura: Vec<(u32, u32)>,
    #[serde(default)]
    pub guardian: bool,
    #[serde(default)]
    pub warped: bool,
    #[serde(default)]
    pub warper: Option<crate::player::PlayerId>,
}

/// A guarded site as saved: [`crate::feature::lair::Lair`] with its guards by unit number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LairSave {
    pub intact: bool,
    /// Unit number and count: only saves of before task 829 have them (the guards are units now).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guards: Vec<(u16, u32)>,
    pub gold: u32,
    pub mana: u32,
    pub items: Vec<u32>,
    pub prisoner: bool,
    pub special: u8,
    #[serde(default)]
    pub fought_by: Vec<PlayerId>,
    /// Of before task 829: the hit points each guard had lost.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hurt: Vec<u32>,
    #[serde(default)]
    pub apparent: Option<u32>,
}

/// A terrain feature entity: its creation number, what it is, where it stands and what it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeatureSave {
    pub serial: u64,
    /// The number of the feature in the content; `None` for a volcano.
    pub feature: Option<u16>,
    pub at: Position,
    pub node: Option<NodeSave>,
    pub lair: Option<LairSave>,
    /// The player who owns it (a node, a tower or a volcano).
    pub owner: Option<u8>,
}

/// The map with terrain and features saved as indexes into name lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapSave {
    pub width: u32,
    pub height: u32,
    /// The numbers of the terrains the map uses.
    pub terrains: Vec<u16>,
    /// The numbers of the map features it uses.
    pub features: Vec<u16>,
    /// Arcanus, then Myrror.
    pub planes: Vec<PlaneSave>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaneSave {
    /// Index into `MapSave::terrains` for every tile, row by row.
    pub tiles: Vec<u16>,
    /// `(tile index, index into MapSave::features)` for tiles that have a mineral.
    pub features: Vec<(u32, u16)>,
    /// Tile indexes that have a road.
    pub roads: Vec<u32>,
    /// Tile indexes that have a river.
    pub rivers: Vec<u32>,
    /// Tile indexes whose road is enchanted.
    pub enchanted_roads: Vec<u32>,
    /// Tile indexes that are lakes.
    pub lakes: Vec<u32>,
    /// Tile indexes that are corrupted.
    pub corrupted: Vec<u32>,
}

/// Explored flags, bit-packed (least significant bit first), per player and plane.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FogSave {
    pub width: u32,
    pub height: u32,
    pub players: Vec<(u8, Bits, Bits)>,
}

/// Bytes written as text: hex digits for plain bytes (`00ff10`) and `hh*n` for a byte that repeats
/// three times or more (`00*300`), the parts apart by a space: `"00ff10 00*300 ff*12"`. The text
/// of the first version of this layout (hex only) and a list of numbers, as older saves wrote
/// them, still read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bits(pub Vec<u8>);

impl Serialize for Bits {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut parts: Vec<String> = Vec::new();
        let mut plain = String::new();
        let mut i = 0;
        while i < self.0.len() {
            let b = self.0[i];
            let run = self.0[i..].iter().take_while(|&&x| x == b).count();
            if run >= 3 {
                if !plain.is_empty() {
                    parts.push(std::mem::take(&mut plain));
                }
                parts.push(format!("{b:02x}*{run}"));
                i += run;
            } else {
                plain.push_str(&format!("{b:02x}"));
                i += 1;
            }
        }
        if !plain.is_empty() {
            parts.push(plain);
        }
        s.serialize_str(&parts.join(" "))
    }
}

fn hex_bytes(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

impl<'de> Deserialize<'de> for Bits {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Bits;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a text of hex bytes and runs, or a list of bytes")
            }
            fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<Bits, E> {
                let mut bytes = Vec::new();
                for part in text.split_whitespace() {
                    if let Some((hex, count)) = part.split_once('*') {
                        let byte = hex_bytes(hex).filter(|b| b.len() == 1);
                        let count = count.parse::<usize>().ok().filter(|&n| n <= 1 << 24);
                        let (Some(byte), Some(count)) = (byte, count) else {
                            return Err(E::custom(format!("a run like 00*300, not {part:?}")));
                        };
                        bytes.resize(bytes.len() + count, byte[0]);
                    } else {
                        let Some(more) = hex_bytes(part) else {
                            return Err(E::custom(format!("whole bytes in hex, not {part:?}")));
                        };
                        bytes.extend(more);
                    }
                }
                Ok(Bits(bytes))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Bits, A::Error> {
                let mut bytes = Vec::new();
                while let Some(b) = seq.next_element::<u8>()? {
                    bytes.push(b);
                }
                Ok(Bits(bytes))
            }
        }
        d.deserialize_any(V)
    }
}

/// A player entity: what it owns and does. Its wizard, if it has one, is a [`WizardSave`] with
/// the same id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerSave {
    pub id: u8,
    pub gold: HalfInt,
    pub mana: HalfInt,
    pub tax_rate: u8,
    /// The Grand Vizier chooses what the cities build.
    pub grand_vizier: bool,
    /// What kind of player it is (task 908). `None` in a save written before it, which says only
    /// [`PlayerSave::neutral`]: [`PlayerSave::kind`] reads that.
    #[serde(
        default,
        rename = "kind",
        skip_serializing_if = "Option::is_none",
        serialize_with = "write_kind",
        deserialize_with = "read_kind"
    )]
    pub saved_kind: Option<KindSave>,
    /// A race's player, in a save written before [`PlayerSave::saved_kind`]: read, never written.
    #[serde(default, skip_serializing)]
    pub neutral: bool,
    /// The wizard's power over the turns.
    pub history: Vec<u8>,
    /// The offers waiting for an answer.
    pub offers: Vec<crate::player::offer::Offer>,
    pub defeated: bool,
    pub defeated_by: Option<u8>,
    /// The units that left the player's army, in the order they did (`unit::ledger`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub departed: Vec<DepartedSave>,
    /// What the player has set its units to do (`unit::task`).
    #[serde(default, skip_serializing_if = "is_default_tasks")]
    pub tasks: crate::unit::task::Tasks,
}

/// The kind of a saved player. The monsters' player is not saved: every world has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KindSave {
    Wizard,
    /// The player of the race with this number.
    Race(u16),
}

/// `kind: Race(3)`, not `kind: Some(Race(3))`: the field is left out when there is none.
fn write_kind<S: serde::Serializer>(kind: &Option<KindSave>, s: S) -> Result<S::Ok, S::Error> {
    match kind {
        Some(kind) => kind.serialize(s),
        None => s.serialize_none(),
    }
}

fn read_kind<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<KindSave>, D::Error> {
    KindSave::deserialize(d).map(Some)
}

impl PlayerSave {
    /// The kind of the player. A save from before the kind was written (task 908) says only whether
    /// the player is neutral; its race is then read from its number, as the game numbered them
    /// ([`crate::player::race_player::FIRST_RACE_PLAYER`] plus the race). This is the one place
    /// that reads a kind from a number.
    pub fn kind(&self) -> Option<KindSave> {
        use crate::player::race_player::FIRST_RACE_PLAYER;
        match self.saved_kind {
            Some(kind) => Some(kind),
            None if !self.neutral => Some(KindSave::Wizard),
            None if self.id >= FIRST_RACE_PLAYER && self.id != crate::player::MONSTERS.0 => {
                Some(KindSave::Race(u16::from(self.id - FIRST_RACE_PLAYER)))
            }
            None => None,
        }
    }
}

fn is_default_tasks(tasks: &crate::unit::task::Tasks) -> bool {
    *tasks == Default::default()
}

/// One record of a unit that left an army.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepartedSave {
    pub serial: u64,
    /// The unit's type; none for a hero, which is the one of the hero list with this serial.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<u16>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub xp: u32,
    pub how: crate::unit::ledger::Departure,
    pub at: Position,
}

/// A wizard entity: what the creation screen makes and what follows from it. Spells are saved by
/// id; the wizard's lasting spells and the cast in progress are [`SpellSave`]s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WizardSave {
    /// The id of the player the wizard plays as.
    pub player: u8,
    pub name: String,
    #[serde(default)]
    pub gender: f4x_def::text::Gender,
    pub portrait: u8,
    pub banner: u8,
    pub capital_race: Option<u16>,
    pub fame: i32,
    /// Realm and books.
    pub books: Vec<(Realm, u8)>,
    /// The retorts by number (`retorts.ron`), not by name.
    pub retorts: Vec<Retort>,
    pub skill_points: i32,
    pub skill_left: i32,
    pub mana_pct: u8,
    pub research_pct: u8,
    pub skill_pct: u8,
    pub known: Vec<u16>,
    pub researchable: Vec<u16>,
    /// The spells the wizard started with (they do not lower the Spell of Mastery's cost).
    #[serde(default)]
    pub starting_spells: Vec<u16>,
    /// The realm of the most books at the start.
    #[serde(default)]
    pub starting_primary: Option<crate::rules::Realm>,
    /// Levels gained by hero types waiting to be hired, by type.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hero_gain: Vec<(usize, u32)>,
    /// The spells on offer for research.
    pub candidates: Vec<u16>,
    pub researching: Option<u16>,
    pub research_remaining: i32,
    pub fortress: Option<Position>,
    pub summon_at: Option<Position>,
    /// The summoning circles after the first (the setting `multiple_summoning_circles`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more_circles: Vec<Position>,
    pub banished: bool,
    pub banished_by: Option<u8>,
}

/// A spell instance: a spell that lasts, or the cast a wizard is paying for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellSave {
    pub serial: u64,
    pub spell: u16,
    /// The player of the wizard who cast it.
    pub caster: u8,
    pub target: SpellTargetSave,
    /// The mana still to pay, on a cast in progress (which is aimed at its own caster).
    pub owed: Option<i32>,
    /// The extra mana put into that cast, when any (saves from before it have none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<i32>,
    /// Made permanent (`Sealed`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sealed: bool,
}

/// What a spell is on: a player id for a wizard, a creation number for the other entities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpellTargetSave {
    Global,
    Wizard(u8),
    City(u64),
    Unit(u64),
    Feature(u64),
}

impl WizardSave {
    /// What the wizard's components hold.
    fn of(id: PlayerId, w: Wizard<'_>) -> Self {
        let name = |s: &SpellId| s.num();
        let split = w.power_split();
        Self {
            player: id.0,
            name: w.name(),
            gender: w.gender(),
            portrait: w.portrait(),
            banner: w.banner(),
            capital_race: w.capital_race().map(|r| r.num()),
            fame: w.fame(),
            books: w.books().into_iter().collect(),
            retorts: w.retorts().into_iter().collect(),
            skill_points: w.skill_points(),
            skill_left: w.skill_left(),
            mana_pct: split.mana,
            research_pct: split.research,
            skill_pct: split.skill,
            known: w.known().iter().map(name).collect(),
            researchable: w.researchable().iter().map(name).collect(),
            starting_spells: w.starting_spells().iter().map(name).collect(),
            starting_primary: w.starting_primary_realm(),
            hero_gain: w.hero_gains(),
            candidates: w.candidates().iter().map(name).collect(),
            researching: w.researching().as_ref().map(name),
            research_remaining: w.research_remaining(),
            fortress: w.fortress(),
            summon_at: w.summon_at(),
            more_circles: w.summon_circles().into_iter().skip(1).collect(),
            banished: w.is_banished(),
            banished_by: w.banished_by().map(|d| d.0),
        }
    }

    /// Put the saved sheet on the wizard's components.
    fn put(self, mut wizard: WizardMut<'_>, rules: &crate::rules::Rules) -> Result<(), LoadError> {
        let id = |n: &u16| {
            rules
                .spells
                .id_numbered(*n)
                .ok_or_else(|| LoadError::UnknownId("spell", n.to_string()))
        };
        let ids = |v: &[u16]| v.iter().map(id).collect::<Result<Vec<_>, _>>();
        if u32::from(self.mana_pct) + u32::from(self.research_pct) + u32::from(self.skill_pct)
            != 100
        {
            return Err(LoadError::Inconsistent(
                "power split does not add up to 100".into(),
            ));
        }
        let known: std::collections::BTreeSet<SpellId> = ids(&self.known)?.into_iter().collect();
        let researchable: std::collections::BTreeSet<SpellId> =
            ids(&self.researchable)?.into_iter().collect();
        if known.intersection(&researchable).next().is_some() {
            return Err(LoadError::Inconsistent(
                "a spell is both known and researchable".into(),
            ));
        }
        wizard.put(self.fortress.map(Fortress));
        wizard.put(self.summon_at.map(|first| {
            SummonAt(
                std::iter::once(first)
                    .chain(self.more_circles.iter().copied())
                    .collect(),
            )
        }));
        wizard.put(self.banished.then(|| Banishment {
            by: self.banished_by.map(PlayerId),
        }));
        *wizard.get_mut::<Books>() = Books(self.books.into_iter().collect());
        for r in &self.retorts {
            if rules.retorts.id_numbered(r.num()).is_none() {
                return Err(LoadError::UnknownId("retort", r.num().to_string()));
            }
        }
        *wizard.get_mut::<Retorts>() = Retorts(self.retorts.into_iter().collect());
        *wizard.get_mut::<Skill>() = Skill {
            points: self.skill_points,
            left: self.skill_left,
        };
        *wizard.get_mut::<PowerSplit>() = PowerSplit {
            mana: self.mana_pct,
            research: self.research_pct,
            skill: self.skill_pct,
        };
        *wizard.get_mut::<KnownSpells>() = KnownSpells {
            known,
            researchable,
            starting: ids(&self.starting_spells)?.into_iter().collect(),
        };
        *wizard.get_mut::<Origin>() = Origin {
            primary: self.starting_primary,
            hero_gain: self.hero_gain.into_iter().collect(),
        };
        *wizard.get_mut::<Candidates>() = Candidates(ids(&self.candidates)?);
        *wizard.get_mut::<Research>() = Research {
            spell: self.researching.as_ref().map(id).transpose()?,
            remaining: self.research_remaining,
        };
        Ok(())
    }
}

/// One of the game's heroes. A hero that serves also has a `UnitSave` with the same serial, which
/// says whose it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeroSave {
    pub serial: u64,
    pub state: crate::hero::HeroState,
    pub hero: crate::hero::Hero,
    /// Experience kept while the hero is free or dead.
    pub xp: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitSave {
    pub serial: u64,
    pub unit: u16,
    pub owner: u8,
    pub pos: Position,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hurt: u32,
    pub xp: u32,
    /// Weapon quality (`unit::WeaponQuality`).
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub weapon: u8,
    /// The moves left, in squares.
    #[serde(with = "f4x_def::half_int::saved_moves")]
    pub moves: HalfInt,
    #[serde(
        default,
        deserialize_with = "saved_order",
        skip_serializing_if = "Option::is_none"
    )]
    pub order: Option<Order>,
    /// The enemies the unit knew of when it got its order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order_seen: Vec<u64>,
    /// Road work in progress, as saves from before it was an order have it. Read only: a save
    /// written now has it in `order`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub road_work: Option<crate::map::road::RoadWork>,
    /// Creation number of the ship the unit is aboard.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aboard: Option<u64>,
    /// The unit was made undead (`unit/undead.rs`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub undead: bool,
    /// Done or Patrol (the main screen's buttons).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standby: Option<crate::unit::Standby>,
    /// The units a patrol knew of when it was set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patrol_seen: Vec<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stasis: Option<crate::unit::stasis::Stasis>,
    /// Temporary modifiers and abilities.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<crate::spell::temp_effect::TempEffect>,
    /// A ship let go with passengers aboard, sailing for the shore (`transport::Marooned`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub marooned: bool,
    /// The owner pays no upkeep for the unit (`unit::Unpaid`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unpaid: bool,
    /// The unit hides in its lair (`unit::Hiding`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hiding: bool,
    /// A ship parked at sea as a bridge (`transport::Bridge`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bridge: bool,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_zero_u8(n: &u8) -> bool {
    *n == 0
}

fn effects_load(
    ecs: &mut hecs::World,
    e: hecs::Entity,
    list: Vec<crate::spell::temp_effect::TempEffect>,
) {
    if !list.is_empty() {
        crate::world::put_in(ecs, e, crate::spell::temp_effect::TempEffects(list));
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemSave {
    Building(u16),
    Unit(u16),
    TradeGoods,
    Housing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CitySave {
    pub serial: u64,
    pub name: String,
    pub owner: u8,
    pub pos: Position,
    pub figures: u32,
    pub tens: u32,
    pub farmers: u32,
    pub race: Option<u16>,
    pub buildings: Vec<u16>,
    /// The realms a Spell Ward guards the city against.
    pub wards: Vec<Realm>,
    pub item: Option<ItemSave>,
    pub progress: HalfInt,
    /// What the city builds after `item`, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queue: Vec<ItemSave>,
    /// Temporary modifiers.
    pub effects: Vec<crate::spell::temp_effect::TempEffect>,
    /// Taken this turn by this player, who may still raze it.
    pub conquered: Option<u8>,
    /// The building sold this turn.
    pub sold_building: Option<u16>,
    /// The city's auto-builder plan and what it has spent so far.
    pub autobuild: Option<crate::city::autobuild::AutoBuild>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    /// The text is not a valid snapshot.
    Parse(String),
    /// The file was written with a different save layout.
    Version { found: u32, supported: u32 },
    /// The file was written by a game version this one cannot read: older than
    /// `OLDEST_COMPATIBLE_VERSION`, newer than this game, or unknown.
    GameVersion {
        found: String,
        supported: &'static str,
        oldest: &'static str,
    },
    /// The save refers to content that is not loaded: `(kind, id)`.
    UnknownId(&'static str, String),
    /// The save contradicts itself.
    Inconsistent(String),
    /// The save does not fit the content or the settings range it is loaded into; each issue names
    /// what and why (`docs/content-policy.md`, R3).
    Content(f4x_def::load::ContentError),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Parse(m) => write!(f, "not a readable save: {m}"),
            LoadError::Version { found, supported } => {
                write!(
                    f,
                    "save version {found} is not supported (this game reads version {supported})"
                )
            }
            LoadError::GameVersion {
                found,
                supported,
                oldest,
            } => {
                write!(
                    f,
                    "saved by {found}, this is {supported} (it reads saves from {oldest} to {supported})"
                )
            }
            LoadError::UnknownId(kind, id) => write!(
                f,
                "the save needs {kind} {id:?}, which is not in the loaded content"
            ),
            LoadError::Inconsistent(m) => write!(f, "the save is inconsistent: {m}"),
            LoadError::Content(e) => write!(f, "the save does not fit the game's content: {e}"),
        }
    }
}

impl std::error::Error for LoadError {}

fn pack(bits: &[bool]) -> Vec<u8> {
    let mut out = vec![0u8; bits.len().div_ceil(8)];
    for (i, &b) in bits.iter().enumerate() {
        if b {
            out[i / 8] |= 1 << (i % 8);
        }
    }
    out
}

fn unpack(bytes: &[u8], len: usize) -> Option<Vec<bool>> {
    (bytes.len() == len.div_ceil(8)).then(|| {
        (0..len)
            .map(|i| bytes[i / 8] & (1 << (i % 8)) != 0)
            .collect()
    })
}

/// Index of `name` in `list`, adding it if new.
fn intern(list: &mut Vec<u16>, num: u16) -> u16 {
    match list.iter().position(|&n| n == num) {
        Some(i) => i as u16,
        None => {
            list.push(num);
            (list.len() - 1) as u16
        }
    }
}

impl World {
    /// A player's records of units that left, as they are saved.
    fn departed_saves(&self, player: PlayerId) -> Vec<DepartedSave> {
        use crate::unit::ledger::Who;
        self.units()
            .departed_units(player)
            .into_iter()
            .map(|d| {
                let (unit, xp) = match d.who {
                    Who::Troop { kind, xp } => (Some(kind.num()), xp),
                    Who::Hero(_) => (None, 0),
                };
                DepartedSave {
                    serial: d.serial.0,
                    unit,
                    xp,
                    how: d.how,
                    at: d.at,
                }
            })
            .collect()
    }

    /// Put a saved record of a unit that left back into `player`'s ledger; the heroes are made
    /// by now.
    fn restore_departed(&mut self, player: PlayerId, d: DepartedSave) -> Result<(), LoadError> {
        use crate::unit::ledger::{DepartedUnit, Who};
        let serial = Serial(d.serial);
        let who = match d.unit {
            Some(n) => Who::Troop {
                kind: self
                    .content
                    .rules
                    .units
                    .id_numbered(n)
                    .ok_or_else(|| LoadError::UnknownId("unit", n.to_string()))?,
                xp: d.xp,
            },
            None => Who::Hero(
                self.units()
                    .all_heroes()
                    .into_iter()
                    .find(|&h| self.units().serial_of(h) == serial)
                    .ok_or_else(|| {
                        LoadError::Inconsistent(format!(
                            "the record of a hero that is not there, number {}",
                            d.serial
                        ))
                    })?,
            ),
        };
        let owner = self.player_entity(player).ok_or_else(|| {
            LoadError::Inconsistent(format!("a record for the missing player {}", player.0))
        })?;
        crate::unit::ledger::keep(
            &self.ecs,
            owner,
            DepartedUnit {
                serial,
                who,
                how: d.how,
                at: d.at,
            },
        );
        Ok(())
    }

    /// The item entities, oldest first.
    fn item_saves(&self) -> Vec<MagicItemSave> {
        use crate::item::entity::HeldBy;
        let mut items: Vec<MagicItemSave> = self
            .ecs
            .query::<(hecs::Entity, (&crate::item::Item, &HeldBy, &Serial))>()
            .iter()
            .map(|(_, (item, by, serial))| MagicItemSave {
                serial: serial.0,
                item: item.clone(),
                held: match *by {
                    HeldBy::Hero(unit, slot) => {
                        HeldSave::Hero(self.units().serial_of(unit).0, slot)
                    }
                    HeldBy::Vault(p, slot) => HeldSave::Vault(p.0, slot),
                    HeldBy::Crafting(p) => HeldSave::Crafting(p.0),
                    HeldBy::Offered(p) => HeldSave::Offered(p.0),
                },
            })
            .collect();
        items.sort_by_key(|i| i.serial);
        items
    }

    /// The spell instances, oldest first.
    fn spell_saves(&self) -> Vec<SpellSave> {
        let spells = self.spells();
        spells
            .all()
            .into_iter()
            .filter_map(|i| {
                let target = match spells.target(i)? {
                    SpellTarget::Global => SpellTargetSave::Global,
                    SpellTarget::Wizard(w) => SpellTargetSave::Wizard(
                        crate::wizard::entity::player_id_of(&self.ecs, w)?.0,
                    ),
                    SpellTarget::City(e) => SpellTargetSave::City(self.units().serial_of(e).0),
                    SpellTarget::Unit(e) => SpellTargetSave::Unit(self.units().serial_of(e).0),
                    SpellTarget::Feature(e) => {
                        SpellTargetSave::Feature(self.units().serial_of(e).0)
                    }
                    SpellTarget::Battlefield => return None,
                };
                Some(SpellSave {
                    serial: self.units().serial_of(i).0,
                    spell: spells.def(i)?.num(),
                    caster: spells.caster_player(i)?.0,
                    target,
                    owed: self.ecs.get::<&Owed>(i).ok().map(|o| o.0),
                    extra: self.ecs.get::<&Extra>(i).ok().map(|e| e.0),
                    sealed: spells.is_sealed(i),
                })
            })
            .collect()
    }

    /// The feature entities, oldest first.
    fn feature_saves(&self) -> Vec<FeatureSave> {
        let mut found: Vec<(Serial, hecs::Entity)> = self
            .ecs
            .query::<(hecs::Entity, &Serial)>()
            .iter()
            .filter(|(e, _)| {
                self.ecs
                    .satisfies::<&crate::feature::entity::TerrainFeature>(*e)
                    || self.ecs.satisfies::<&crate::feature::entity::Volcano>(*e)
            })
            .map(|(e, s)| (*s, e))
            .collect();
        found.sort_by_key(|&(s, e)| (s, e.id()));
        found
            .into_iter()
            .filter_map(|(serial, e)| {
                let at = *self.ecs.get::<&Position>(e).ok()?;
                let feature = match self.ecs.get::<&crate::feature::entity::TerrainFeature>(e) {
                    Ok(f) => Some(f.0.num()),
                    Err(_) => None,
                };
                let owner = self
                    .ecs
                    .get::<&crate::player::Owner>(e)
                    .ok()
                    .and_then(|o| crate::player::id_of(&self.ecs, o.0))
                    .map(|p| p.0);
                let node = self
                    .ecs
                    .get::<&crate::feature::node::Node>(e)
                    .ok()
                    .map(|n| NodeSave {
                        realm: n.realm,
                        power: n.power,
                        aura: n.aura.clone(),
                        guardian: n.guardian,
                        warped: n.warped,
                        warper: n.warper,
                    });
                let lair = self
                    .ecs
                    .get::<&crate::feature::lair::Lair>(e)
                    .ok()
                    .map(|l| LairSave {
                        intact: l.intact,
                        guards: Vec::new(),
                        gold: l.gold,
                        mana: l.mana,
                        items: l.items.clone(),
                        prisoner: l.prisoner,
                        special: l.special,
                        fought_by: l.fought_by.clone(),
                        hurt: Vec::new(),
                        apparent: l.apparent,
                    });
                Some(FeatureSave {
                    serial: serial.0,
                    feature,
                    at,
                    node,
                    lair,
                    owner,
                })
            })
            .collect()
    }

    /// Capture everything needed to continue this game later, outside a battle.
    pub fn snapshot(&self) -> Snapshot {
        self.snapshot_in(None)
    }

    /// Capture everything needed to continue this game later, with the battle being fought, which
    /// the game holds.
    pub fn snapshot_in(&self, battle: Option<&crate::battle::world::ActiveBattle>) -> Snapshot {
        // Every field of the game is named here, so a new one breaks the build until it is put on a
        // side: kept in the snapshot, or left out for the reason given. A field forgotten here is lost
        // by every save, and shows only when a loaded game plays differently.
        let World {
            // Kept (the world is read in parts: players, units, cities, wizards).
            ecs: _,
            map: _,
            fog: _,
            next_serial: _,
            settings: _,
            battle_between: _,
            mastery: _,
            diplomacy: _,
            events: _,
            threat: _,
            tally: _,
            extras: _,
            locations: _,
            override_log: _,
            prefab_taken: _,
            // The content is named by its fingerprint and given again at the load.
            content: _,
            // Given by the caller after a load (the name bundle of the language).
            names: _,
            // Found again from the world.
            monsters: _,
            player_index: _,
            // Caches, rebuilt on use.
            vision: _,
            net_gold_memo: _,
            round: _,
            tile_watch: _,
            occupancy: _,
            city_index: _,
            budget_parts: _,
            // What belongs to the session, not the game: the orders of the last auto-resolved
            // battle, the confirmation of one command, and the items of the last command that the
            // client has yet to tell about.
            confirmed: _,
            item_awards: _,
        } = self;
        let map = self.map.as_ref().map(|map| {
            let (mut terrains, mut features) = (Vec::new(), Vec::new());
            let planes = crate::map::Plane::all()
                .map(|plane| {
                    let grid = map.plane(plane);
                    let tiles = grid
                        .tiles()
                        .iter()
                        .map(|t| intern(&mut terrains, t.0))
                        .collect();
                    let features = grid
                        .minerals()
                        .iter()
                        .enumerate()
                        .filter_map(|(i, f)| {
                            let def = self.content.features.try_get((*f)?)?;
                            Some((i as u32, intern(&mut features, def.num)))
                        })
                        .collect();
                    let roads = grid
                        .roads()
                        .iter()
                        .enumerate()
                        .filter(|(_, &r)| r)
                        .map(|(i, _)| i as u32)
                        .collect();
                    let rivers = grid
                        .rivers()
                        .iter()
                        .enumerate()
                        .filter(|(_, &r)| r)
                        .map(|(i, _)| i as u32)
                        .collect();
                    let enchanted_roads = grid
                        .enchanted_roads()
                        .iter()
                        .enumerate()
                        .filter(|(_, &r)| r)
                        .map(|(i, _)| i as u32)
                        .collect();
                    PlaneSave {
                        tiles,
                        features,
                        roads,
                        rivers,
                        enchanted_roads,
                        corrupted: grid
                            .corrupted()
                            .iter()
                            .enumerate()
                            .filter(|(_, &c)| c)
                            .map(|(i, _)| i as u32)
                            .collect(),
                        lakes: grid
                            .lakes()
                            .iter()
                            .enumerate()
                            .filter(|(_, &l)| l)
                            .map(|(i, _)| i as u32)
                            .collect(),
                    }
                })
                .collect();
            MapSave {
                width: map.width(),
                height: map.height(),
                terrains,
                features,
                planes,
            }
        });
        let (width, height, fog_players) = self.fog.to_parts();
        let fog = FogSave {
            width,
            height,
            players: fog_players
                .into_iter()
                .map(|(p, layers)| (p.0, Bits(pack(&layers[0])), Bits(pack(&layers[1]))))
                .collect(),
        };
        let players = self
            .player_ids()
            .iter()
            .map(|id| PlayerSave {
                id: id.0,
                gold: self
                    .player(*id)
                    .map_or(HalfInt::ZERO, |p| p.treasury().gold),
                mana: self
                    .player(*id)
                    .map_or(HalfInt::ZERO, |p| p.treasury().mana),
                tax_rate: self.player_component::<Tax>(*id).map_or(0, |t| t.0),
                grand_vizier: self.player(*id).is_some_and(|p| p.has_grand_vizier()),
                saved_kind: match self.player_kind(*id) {
                    Some(crate::player::PlayerKind::Race(race)) => Some(KindSave::Race(race.num())),
                    _ => Some(KindSave::Wizard),
                },
                neutral: false,
                history: self
                    .player_component::<History>(*id)
                    .map_or_else(Vec::new, |h| h.0.clone()),
                offers: self.offers(*id),
                defeated: self.player(*id).is_some_and(|p| p.is_defeated()),
                defeated_by: self.player(*id).and_then(|p| p.defeated_by()).map(|d| d.0),
                departed: self.departed_saves(*id),
                tasks: self.player_tasks(*id).clone(),
            })
            .collect();
        let wizards = self
            .player_ids()
            .iter()
            .filter_map(|id| Some(WizardSave::of(*id, self.wizard(*id)?)))
            .collect();
        let units = self
            .units()
            .all_units()
            .into_iter()
            .filter_map(|u| {
                Some(UnitSave {
                    serial: self.units().serial_of(u).0,
                    unit: self.units().unit_def(u)?.num,
                    owner: self.units().unit_owner(u)?.0,
                    pos: self.units().unit_position(u)?,
                    hurt: self.ecs.get::<&Hurt>(u).map_or(0, |h| h.0),
                    xp: self.ecs.get::<&Experience>(u).map_or(0, |x| x.0),
                    weapon: self.units().unit_weapon_quality(u),
                    moves: self.units().unit_moves_left(u),
                    order: crate::unit::ledger::order_of(&self.ecs, u),
                    aboard: self
                        .ecs
                        .get::<&crate::unit::transport::Aboard>(u)
                        .ok()
                        .map(|a| a.0 .0),
                    order_seen: crate::unit::ledger::seen_of(&self.ecs, u)
                        .into_iter()
                        .map(|s| s.0)
                        .collect(),
                    road_work: None,
                    effects: self.units().temp_effects(u),
                    undead: self.units().unit_is_undead(u),
                    standby: self.units().unit_standby(u),
                    patrol_seen: self
                        .ecs
                        .get::<&crate::unit::PatrolSeen>(u)
                        .ok()
                        .filter(|_| {
                            self.units().unit_standby(u) == Some(crate::unit::Standby::Patrol)
                        })
                        .map_or_else(Vec::new, |seen| seen.0.iter().map(|s| s.0).collect()),
                    marooned: self.ecs.get::<&crate::unit::transport::Marooned>(u).is_ok(),
                    unpaid: self.units().unit_is_unpaid(u),
                    hiding: self.units().unit_is_hiding(u),
                    bridge: self.ecs.get::<&crate::unit::transport::Bridge>(u).is_ok(),
                    stasis: self
                        .ecs
                        .get::<&crate::unit::stasis::Stasis>(u)
                        .ok()
                        .map(|s| *s),
                })
            })
            .collect();
        let item_save = |item: ProductionItem| match item {
            ProductionItem::Building(b) => ItemSave::Building(b.num()),
            ProductionItem::Unit(u) => ItemSave::Unit(u.num()),
            ProductionItem::TradeGoods => ItemSave::TradeGoods,
            ProductionItem::Housing => ItemSave::Housing,
        };
        let mut city_entities: Vec<hecs::Entity> = self
            .economy()
            .cities()
            .into_iter()
            .map(|(e, ..)| e)
            .collect();
        self.units().sort_by_serial(&mut city_entities);
        let cities = city_entities
            .into_iter()
            .filter_map(|e| {
                let city = self.ecs.get::<&City>(e).ok()?;
                let pos = *self.ecs.get::<&Position>(e).ok()?;
                let pop = self
                    .ecs
                    .get::<&Population>(e)
                    .map(|p| *p)
                    .unwrap_or_default();
                let production = self.economy().city_production(e);
                Some(CitySave {
                    serial: self.units().serial_of(e).0,
                    name: city.name.clone(),
                    owner: self.economy().city_owner(e)?.0,
                    pos,
                    figures: pop.figures,
                    tens: pop.tens,
                    farmers: self.ecs.get::<&Farmers>(e).map_or(0, |f| f.0),
                    race: self.ecs.get::<&CityRace>(e).ok().map(|r| r.0.num()),
                    buildings: self
                        .ecs
                        .get::<&Buildings>(e)
                        .map(|b| b.0.iter().map(|b| b.num()).collect())
                        .unwrap_or_default(),
                    wards: self.economy().city_wards(e),
                    item: production.item.map(item_save),
                    progress: production.progress,
                    queue: self
                        .economy()
                        .city_queue(e)
                        .into_iter()
                        .map(item_save)
                        .collect(),
                    effects: self.units().temp_effects(e),
                    conquered: self
                        .ecs
                        .get::<&crate::city::conquest::Conquered>(e)
                        .ok()
                        .and_then(|c| crate::player::id_of(&self.ecs, c.0))
                        .map(|p| p.0),
                    sold_building: self.economy().sold_building(e).map(|b| b.num()),
                    autobuild: self
                        .ecs
                        .get::<&crate::city::autobuild::AutoBuild>(e)
                        .ok()
                        .map(|a| *a),
                })
            })
            .collect();
        Snapshot {
            version: SAVE_VERSION,
            game_version: GAME_VERSION.to_string(),
            next_serial: self.next_serial,
            settings: self.settings,
            content: self.content.fingerprint.clone(),
            mods: self.content.mods.clone(),
            degraded: self
                .content
                .rules
                .degraded
                .iter()
                .filter_map(|i| Some((i.file.clone(), i.row?)))
                .collect(),
            mastery: self.mastery.map(|p| p.0),
            human: self.human().map(|h| h.0),
            diplomacy: self.diplomacy_to_save(),
            events: self.events.to_save(|e| crate::player::id_of(&self.ecs, e)),
            threat: self.threat,
            tally: Some(self.tally.clone()),
            extras: self.extras.clone(),
            locations: self.locations.clone(),
            override_log: self.override_log.clone(),
            prefab_taken: self.prefab_taken.clone(),
            map,
            fog,
            players,
            wizards,
            items: self.item_saves(),
            features: self.feature_saves(),
            spells: self.spell_saves(),
            heroes: self
                .units()
                .all_heroes()
                .into_iter()
                .filter_map(|h| {
                    Some(HeroSave {
                        serial: self.units().serial_of(h).0,
                        state: self.units().hero_state(h)?,
                        hero: (*self.ecs.get::<&crate::hero::Hero>(h).ok()?).clone(),
                        xp: self.units().hero_xp(h),
                    })
                })
                .collect(),
            units,
            cities,
            battle: battle.map(|a| self.battle_save(a)),
        }
    }
}

/// Just the version fields of a save, read before the rest so that a file of another layout is
/// refused for its version and not for whatever it fails to parse as. The structs carry the names
/// of the ones they stand for, which RON checks.
mod header {
    use serde::Deserialize;

    #[derive(Deserialize)]
    pub struct Snapshot {
        pub version: u32,
        #[serde(default)]
        pub game_version: String,
    }
}

/// Whether a save is as the game wrote it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Integrity {
    Intact,
    /// The text differs from what the checksum in its first line was made from: someone edited it.
    Edited,
    /// The first line carries no checksum.
    Unsigned,
}

/// A 64-bit FNV-1a hash of the text. It catches an edit, not a forger: the game does not stop
/// anyone from editing a save, it only says so.
fn checksum(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A save file's text: the first line, which names the versions and carries the checksum of the
/// rest, and the `body`.
pub fn signed(body: &str) -> String {
    let body = format!("{body}\n");
    format!(
        "// f4x save, version {SAVE_VERSION}, game {GAME_VERSION}, checksum {:016x}\n{body}",
        checksum(&body)
    )
}

/// Run `read` with a value for the settings a save may not name: the player's default when the
/// caller has set one (`f4x_def::settings::with_fallback`), else the shipped one.
pub fn with_setting_fallback<T>(
    read: impl FnOnce() -> Result<T, LoadError>,
) -> Result<T, LoadError> {
    if f4x_def::settings::has_fallback() {
        read()
    } else {
        f4x_def::settings::with_fallback(f4x_def::settings::GameSettings::default(), read)
    }
}

/// Refuse a save or replay of another save layout, or of a game version outside
/// `OLDEST_COMPATIBLE_VERSION..=GAME_VERSION`.
pub fn check_versions(version: u32, game_version: &str) -> Result<(), LoadError> {
    // Versions 5 and 6 differ only in how realms and moves are written, which `read_save_body`
    // reads.
    if !is_read(version) {
        return Err(LoadError::Version {
            found: version,
            supported: SAVE_VERSION,
        });
    }
    let refused = |found: &str| LoadError::GameVersion {
        found: if found.is_empty() {
            "an unknown version".into()
        } else {
            found.to_string()
        },
        supported: GAME_VERSION,
        oldest: OLDEST_COMPATIBLE_VERSION,
    };
    let (Some(found), Some(oldest), Some(newest)) = (
        version_parts(game_version),
        version_parts(OLDEST_COMPATIBLE_VERSION),
        version_parts(GAME_VERSION),
    ) else {
        return Err(refused(game_version));
    };
    if found < oldest || found > newest {
        return Err(refused(game_version));
    }
    Ok(())
}

/// The layout version of a snapshot's text, once it is one this game reads.
pub(crate) fn check_snapshot_text(text: &str) -> Result<u32, LoadError> {
    let h: header::Snapshot = ron::from_str(text).map_err(|e| LoadError::Parse(e.to_string()))?;
    check_versions(h.version, &h.game_version)?;
    Ok(h.version)
}

impl Snapshot {
    /// The snapshot as readable text. The first line names the versions and carries the checksum
    /// of the rest.
    pub fn to_text(&self) -> Result<String, LoadError> {
        let body = ron::ser::to_string_pretty(
            self,
            ron::ser::PrettyConfig::default()
                .depth_limit(2)
                .compact_arrays(true),
        )
        .map_err(|e| LoadError::Parse(e.to_string()))?;
        Ok(signed(&body))
    }

    /// Whether `text` is as `to_text` wrote it. A save that was edited still loads; the caller
    /// says so.
    pub fn integrity(text: &str) -> Integrity {
        let Some((first, body)) = text.split_once('\n') else {
            return Integrity::Unsigned;
        };
        match first.rsplit_once("checksum ") {
            Some((_, sum)) if sum.trim() == format!("{:016x}", checksum(body)) => Integrity::Intact,
            Some(_) => Integrity::Edited,
            None => Integrity::Unsigned,
        }
    }

    pub fn from_text(text: &str) -> Result<Self, LoadError> {
        let version = check_snapshot_text(text)?;
        // A save from before a setting existed has no value for it; one that lacks anything else
        // fails to parse.
        with_setting_fallback(|| {
            read_save_body(version, || {
                ron::from_str::<Self>(text).map_err(|e| LoadError::Parse(e.to_string()))
            })
        })
    }

    /// Rebuild the game, resolving every id against `content`. Refuses a save whose settings are
    /// out of range or that was made with other content files; see [`Snapshot::restore_with`].
    pub fn restore(self, content: impl Into<std::sync::Arc<Content>>) -> Result<World, LoadError> {
        self.restore_with(content, ContentCheck::Strict)
            .map(|(world, _)| world)
    }

    /// The checks of a save against the content, then [`Snapshot::restore`]'s rebuild, and what the
    /// player should be told about the load (a game played without rows, rows that are back).
    pub fn restore_with(
        self,
        content: impl Into<std::sync::Arc<Content>>,
        check: ContentCheck,
    ) -> Result<(World, Vec<f4x_def::load::ContentIssue>), LoadError> {
        let (world, battle, notes) = self.restore_with_battle(content, check)?;
        if battle.is_some() {
            return Err(LoadError::Inconsistent(
                "the save holds a battle, which only the game that holds it can take".into(),
            ));
        }
        Ok((world, notes))
    }

    /// [`Snapshot::restore_with`], and the battle the save was taken in, if it was.
    #[allow(clippy::type_complexity)]
    pub fn restore_with_battle(
        self,
        content: impl Into<std::sync::Arc<Content>>,
        check: ContentCheck,
    ) -> Result<
        (
            World,
            Option<crate::battle::world::ActiveBattle>,
            Vec<f4x_def::load::ContentIssue>,
        ),
        LoadError,
    > {
        let content = content.into();
        self.check_against(&content, check)?;
        let notes = self.notes_for(&content);
        let (world, battle) = self.rebuild(content)?;
        Ok((world, battle, notes))
    }

    /// Every value out of range in the save's settings and, when asked, a content that is not the
    /// one the game was made with: all reported together.
    fn check_against(&self, content: &Content, check: ContentCheck) -> Result<(), LoadError> {
        use f4x_def::load::{ContentIssue, IssueKind};
        let mut issues = Vec::new();
        for mut issue in self.settings.validate() {
            issue.file = "save".to_string();
            issue.at = format!("settings: {}", issue.at);
            issues.push(issue);
        }
        issues.extend(f4x_def::settings::difficulty_problem(
            self.settings.basic.difficulty,
            &content.settings,
            "save",
            "settings: basic",
        ));
        issues.extend(f4x_def::settings::arcane_cap_problem(
            self.settings.rules.arcane_candidate_cap,
            &content.rules,
            "save",
            "settings: rules",
        ));
        // The mods first: what differs is told by mod. The fingerprint of the files is the last check
        // and says nothing more when the mods already did.
        let mods_differ = check == ContentCheck::Strict && self.mods != content.mods;
        if mods_differ {
            for d in f4x_def::modding::differences(&self.mods, &content.mods) {
                issues.push(mod_issue(&d));
            }
        }
        if check == ContentCheck::Strict
            && !mods_differ
            && !self.content.is_empty()
            && !content.fingerprint.is_empty()
            && self.content != content.fingerprint
        {
            issues.push(
                ContentIssue::new("save", "content", IssueKind::Conflict).with([format!(
                    "the game was made with other content files (fingerprint {}, loaded {})",
                    short(&self.content),
                    short(&content.fingerprint)
                )]),
            );
        }
        if issues.is_empty() {
            Ok(())
        } else {
            Err(LoadError::Content(f4x_def::load::ContentError::new(issues)))
        }
    }

    /// What the player is told after a good load: the rows the content leaves out now, and the rows
    /// the game was played without that the content has again.
    fn notes_for(&self, content: &Content) -> Vec<f4x_def::load::ContentIssue> {
        use f4x_def::load::{ContentIssue, IssueKind};
        let mut notes = content.rules.degraded.clone();
        let now: Vec<(&str, u16)> = content
            .rules
            .degraded
            .iter()
            .filter_map(|i| Some((i.file.as_str(), i.row?)))
            .collect();
        for (file, row) in &self.degraded {
            if !now.contains(&(file.as_str(), *row)) {
                notes.push(
                    ContentIssue::new(file.clone(), format!("row {row}"), IssueKind::Conflict)
                        .with([
                            "the game was played without this row; the content has it now"
                                .to_string(),
                        ])
                        .about_row(*row),
                );
            }
        }
        notes
    }

    fn rebuild(
        self,
        content: std::sync::Arc<Content>,
    ) -> Result<(World, Option<crate::battle::world::ActiveBattle>), LoadError> {
        if !is_read(self.version) {
            return Err(LoadError::Version {
                found: self.version,
                supported: SAVE_VERSION,
            });
        }
        let mut world = World::new();
        world.set_content(content);
        world.settings = self.settings.normalised();
        world.apply_content_settings();
        world.mastery = self.mastery.map(PlayerId);
        world.override_log = self.override_log;
        world.prefab_taken = self.prefab_taken;
        world.threat = self.threat;
        world.locations = self.locations;
        world.next_serial = self.next_serial;

        world.map = self
            .map
            .map(|m| restore_map(m, &world.content))
            .transpose()?;
        world.fog = restore_fog(self.fog, world.map.as_ref())?;
        let mut wizards: std::collections::BTreeMap<u8, WizardSave> = BTreeMap::new();
        for w in self.wizards {
            let id = w.player;
            if wizards.insert(id, w).is_some() {
                return Err(LoadError::Inconsistent(format!(
                    "player {id} has two wizards"
                )));
            }
        }
        let mut departed: Vec<(PlayerId, Vec<DepartedSave>)> = Vec::new();
        // The tasks go into the ledgers once the units are in them.
        let mut tasks = Vec::new();
        for p in self.players {
            let id = PlayerId(p.id);
            let kind = p.kind();
            departed.push((id, p.departed));
            if world.player_entity(id).is_some() {
                return Err(LoadError::Inconsistent(format!(
                    "player {} appears twice",
                    p.id
                )));
            }
            let wizard = wizards.remove(&p.id);
            let entity = match (&wizard, kind) {
                (Some(w), Some(KindSave::Wizard)) => world.add_player(id, w.name.clone()),
                (None, Some(KindSave::Race(num))) => {
                    let race = world
                        .content
                        .rules
                        .races
                        .id_numbered(num)
                        .ok_or_else(|| LoadError::UnknownId("race", num.to_string()))?;
                    if crate::player::race_player::race_player_id(race) != id {
                        return Err(LoadError::Inconsistent(format!(
                            "player {} is the player of race {num}, which has another number",
                            p.id
                        )));
                    }
                    world.add_race_player(race)
                }
                (Some(_), _) => {
                    return Err(LoadError::Inconsistent(format!(
                        "player {} has a wizard and is no wizard",
                        p.id
                    )))
                }
                (None, _) => {
                    return Err(LoadError::Inconsistent(format!(
                        "player {} has no wizard",
                        p.id
                    )))
                }
            };
            world.put_bundle(
                entity,
                (
                    Treasury {
                        gold: p.gold,
                        mana: p.mana,
                    },
                    Tax(p.tax_rate),
                    History(p.history),
                    Offers({
                        use crate::player::offer::Offer;
                        let mut offers = p.offers;
                        for offer in &mut offers {
                            if let Offer::Item { item, .. } | Offer::Resale { item, .. } = offer {
                                refreshed(item, &world.content.rules)?;
                            }
                        }
                        offers
                    }),
                ),
            );
            tasks.push((entity, p.tasks));
            if let Some(w) = wizard {
                let capital_race = w
                    .capital_race
                    .as_ref()
                    .map(|r| {
                        world
                            .content
                            .rules
                            .races
                            .id_numbered(*r)
                            .ok_or_else(|| LoadError::UnknownId("race", r.to_string()))
                    })
                    .transpose()?;
                let (fame, banner, portrait, gender) = (
                    w.fame,
                    w.banner.min(crate::player::NEUTRAL_BANNER),
                    // A picture no wizard of the content has becomes the last one's.
                    {
                        let wizards = world.content.rules.wizards.defs();
                        let shown = |n| crate::wizard::entity::portrait_of(n);
                        match wizards.iter().any(|d| shown(d.num) == w.portrait) {
                            true => w.portrait,
                            false => wizards.last().map_or(0, |d| shown(d.num)),
                        }
                    },
                    w.gender,
                );
                world.set_fame(id, fame);
                let rules = &world.content.rules;
                let entity = crate::wizard::entity::of_player(&world.ecs, entity)
                    .ok_or_else(|| LoadError::Inconsistent("a wizard without its entity".into()))?;
                w.put(WizardMut::new(&mut world.ecs, entity), rules)?;
                world.wizard_set(id, Banner(banner));
                world.wizard_set(id, Portrait(portrait));
                world.wizard_set(id, gender);
                world.wizard_set(id, CapitalRace(capital_race));
            }
            world.set_grand_vizier(id, p.grand_vizier);
            if p.defeated {
                world.put(
                    entity,
                    Defeat {
                        by: p.defeated_by.map(PlayerId),
                    },
                );
            }
        }
        if let Some(id) = wizards.keys().next() {
            return Err(LoadError::Inconsistent(format!(
                "a wizard plays as the missing player {id}"
            )));
        }
        world.set_human(self.human.map(PlayerId));

        let mut serials = std::collections::BTreeSet::new();
        let next_serial = world.next_serial;
        let mut take = |serial: u64, what: &str| -> Result<Serial, LoadError> {
            if serial == 0 || serial >= next_serial || !serials.insert(serial) {
                return Err(LoadError::Inconsistent(format!(
                    "{what} has a bad or repeated creation number {serial}"
                )));
            }
            Ok(Serial(serial))
        };
        // The guards of a save of before task 829: square, kinds with counts, wounds.
        type Legacy = (Position, Vec<(crate::rules::UnitId, u32)>, Vec<u32>);
        let mut legacy: Vec<Legacy> = Vec::new();
        for f in self.features {
            let serial = take(f.serial, "a feature")?;
            if world
                .map
                .as_ref()
                .is_none_or(|m| f.at.x >= m.width() || f.at.y >= m.height())
            {
                return Err(LoadError::Inconsistent("a feature is off the map".into()));
            }
            if let Some(n) = &f.node {
                let m = world.map.as_ref().expect("checked above");
                if n.aura
                    .iter()
                    .any(|&(x, y)| x >= m.width() || y >= m.height())
                {
                    return Err(LoadError::Inconsistent("a node is off the map".into()));
                }
            }
            let rules = &world.content.rules;
            let node = f
                .node
                .map(|n| {
                    Ok(crate::feature::node::Node {
                        realm: n.realm,
                        power: n.power,
                        aura: n.aura,
                        guardian: n.guardian,
                        warped: n.warped,
                        warper: n.warper,
                    })
                })
                .transpose()?;
            let lair = f
                .lair
                .map(|l| {
                    let guards = l
                        .guards
                        .iter()
                        .map(|&(num, n)| {
                            let unit = rules
                                .units
                                .id_numbered(num)
                                .filter(|_| rules.units.is_on(num))
                                .ok_or_else(|| LoadError::UnknownId("unit", num.to_string()))?;
                            Ok((unit, n))
                        })
                        .collect::<Result<Vec<_>, LoadError>>()?;
                    let mut lair = crate::feature::lair::Lair {
                        intact: l.intact,
                        gold: l.gold,
                        mana: l.mana,
                        items: l.items,
                        prisoner: l.prisoner,
                        special: l.special,
                        fought_by: l.fought_by,
                        apparent: l.apparent,
                    };
                    // A save from before the number was kept gets it from its guards.
                    if lair.apparent.is_none() {
                        lair.look(&world.content, f.at, &guards);
                    }
                    // A save of before task 829 keeps guards as counts: they become units.
                    legacy.push((f.at, guards, l.hurt));
                    Ok(lair)
                })
                .transpose()?;
            let entity = match &f.feature {
                Some(num) => {
                    let feature = world
                        .content
                        .features
                        .id_numbered(*num)
                        .ok_or(LoadError::UnknownId("feature", num.to_string()))?;
                    world.spawn_feature_with(
                        serial,
                        crate::feature::entity::Placement {
                            at: f.at,
                            feature,
                            node,
                            lair,
                            guards: Vec::new(),
                        },
                    )
                }
                None => {
                    let owner = f
                        .owner
                        .map(PlayerId)
                        .ok_or_else(|| LoadError::Inconsistent("a volcano has no owner".into()))?;
                    world
                        .spawn_volcano_with(serial, owner, f.at)
                        .ok_or_else(|| {
                            LoadError::Inconsistent("a volcano belongs to a missing player".into())
                        })?
                }
            };
            if let (Some(owner), true) = (f.owner, f.feature.is_some()) {
                if world.player_entity(PlayerId(owner)).is_none() {
                    return Err(LoadError::Inconsistent("a feature has a bad owner".into()));
                }
                world.set_feature_owner(entity, PlayerId(owner));
            }
        }
        for (at, guards, hurt) in legacy {
            let mut index = 0;
            for (kind, count) in guards {
                for _ in 0..count {
                    let guard = world.spawn_guard(at, kind);
                    if let Some(&lost) = hurt.get(index).filter(|&&h| h > 0) {
                        world.put(guard, Hurt(lost));
                    }
                    index += 1;
                }
            }
        }
        for h in self.heroes {
            let serial = take(h.serial, "a hero")?;
            if h.hero.kind >= world.content.rules.hero_templates.len()
                || world.units().hero_entity(h.hero.kind).is_some()
            {
                return Err(LoadError::Inconsistent(format!(
                    "a hero of type {} is missing or twice",
                    h.hero.kind
                )));
            }
            world.make_hero_with(serial, h.hero, h.state, h.xp);
        }
        let in_map = |world: &World, pos: Position| -> bool {
            world
                .map
                .as_ref()
                .is_none_or(|m| pos.x < m.width() && pos.y < m.height())
        };
        let mut units = self.units;
        units.sort_by_key(|u| u.serial);
        for u in units {
            // A hero's body is its own entity already, made with its serial.
            let hero_entity = world
                .units()
                .all_heroes()
                .into_iter()
                .find(|&h| world.units().serial_of(h).0 == u.serial);
            let serial = match hero_entity {
                Some(_) => Serial(u.serial),
                None => take(u.serial, "a unit")?,
            };
            // A unit of a kind this content has switched off is no unit of this game.
            let id = world
                .content
                .rules
                .units
                .id_numbered(u.unit)
                .filter(|_| world.content.rules.units.is_on(u.unit))
                .ok_or(LoadError::UnknownId("unit", u.unit.to_string()))?;
            if !in_map(&world, u.pos) {
                return Err(LoadError::Inconsistent(format!(
                    "unit {} is off the map",
                    u.unit
                )));
            }
            let owner = world.player_entity(PlayerId(u.owner)).ok_or_else(|| {
                LoadError::Inconsistent(format!("a unit belongs to the missing player {}", u.owner))
            })?;
            let entity = match hero_entity {
                Some(hero) => {
                    world.put_bundle(
                        hero,
                        (
                            Owner(owner),
                            Unit(id),
                            u.pos,
                            Hurt(u.hurt),
                            Experience(u.xp),
                            MovesLeft(u.moves),
                            crate::item::entity::ItemSlots::default(),
                        ),
                    );
                    hero
                }
                None => world.ecs.spawn((
                    Unit(id),
                    Owner(owner),
                    u.pos,
                    Hurt(u.hurt),
                    Experience(u.xp),
                    MovesLeft(u.moves),
                    serial,
                )),
            };
            crate::unit::ledger::enlist(&world.ecs, entity);
            if u.weapon > 0 {
                world.put(entity, crate::unit::WeaponQuality(u.weapon));
            }
            if let Some(ship) = u.aboard {
                world.put(entity, crate::unit::transport::Aboard(Serial(ship)));
            }
            effects_load(&mut world.ecs, entity, u.effects);
            if let Some(standby) = u.standby {
                world.put(entity, standby);
            }
            if !u.patrol_seen.is_empty() {
                let seen = u
                    .patrol_seen
                    .iter()
                    .map(|&s| crate::world::serial::Serial(s))
                    .collect();
                world.put(entity, crate::unit::PatrolSeen(seen));
            }
            if u.undead {
                world.put(entity, crate::unit::undead::Undead);
            }
            if u.unpaid {
                world.put(entity, crate::unit::Unpaid);
            }
            if u.hiding {
                world.put(entity, crate::unit::Hiding);
            }
            if u.marooned {
                world.put(entity, crate::unit::transport::Marooned);
            }
            if u.bridge {
                world.put(entity, crate::unit::transport::Bridge);
            }
            if let Some(stasis) = u.stasis {
                world.put(entity, stasis);
            }
            // An older save may have both; the walk is the later of the two.
            if let Some(work) = u.road_work {
                crate::unit::ledger::give_order(&world.ecs, entity, Order::Road(work), &[]);
            }
            if let Some(order) = u.order {
                let seen: Vec<_> = u
                    .order_seen
                    .iter()
                    .map(|&s| crate::world::serial::Serial(s))
                    .collect();
                crate::unit::ledger::give_order(&world.ecs, entity, order, &seen);
            }
        }
        // Every unit is on its square now: the index of who stands where is made from them.
        world.occupancy = crate::unit::occupancy::Occupancy::build(&world.ecs);
        for (player, tasks) in tasks {
            // What the save says of units that are not there is left out. No turn is recorded.
            let change = crate::unit::task::Change::Import(Box::new(tasks));
            crate::unit::ledger::change_tasks(&world.ecs, player, change, 0);
        }
        for (player, records) in departed {
            for record in records {
                world.restore_departed(player, record)?;
            }
        }
        // A hero serves exactly when it has its body.
        for hero in world.units().all_heroes() {
            let serving = world.units().hero_state(hero) == Some(crate::hero::HeroState::Serving);
            if serving != world.ecs.get::<&Unit>(hero).is_ok() {
                return Err(LoadError::Inconsistent(
                    "a hero's state and its unit do not agree".into(),
                ));
            }
        }
        let mut items = self.items;
        items.sort_by_key(|i| (matches!(i.held, HeldSave::Award(_)), i.serial));
        for i in items {
            use crate::item::entity::HeldBy;
            let serial = take(i.serial, "an item")?;
            let player = |p: u8| -> Result<PlayerId, LoadError> {
                world
                    .player_entity(PlayerId(p))
                    .map(|_| PlayerId(p))
                    .ok_or_else(|| {
                        LoadError::Inconsistent(format!(
                            "an item belongs to the missing player {p}"
                        ))
                    })
            };
            let held = match i.held {
                HeldSave::Hero(unit, slot) => {
                    let found = world
                        .ecs
                        .query::<(hecs::Entity, &Serial)>()
                        .iter()
                        .find(|(_, s)| s.0 == unit)
                        .map(|(e, _)| e);
                    let hero = found
                        .filter(|&e| world.ecs.get::<&Unit>(e).is_ok())
                        .filter(|_| slot < 3)
                        .ok_or_else(|| {
                            LoadError::Inconsistent(
                                "an item is held by something that is no unit".into(),
                            )
                        })?;
                    HeldBy::Hero(hero, slot)
                }
                HeldSave::Vault(p, slot) => HeldBy::Vault(player(p)?, slot),
                HeldSave::Award(p) => {
                    let p = player(p)?;
                    HeldBy::Vault(p, world.free_vault_slot(p) as u16)
                }
                HeldSave::Crafting(p) => HeldBy::Crafting(player(p)?),
                HeldSave::Offered(p) => HeldBy::Offered(player(p)?),
            };
            let mut item = i.item;
            refreshed(&mut item, &world.content.rules)?;
            world.spawn_item_with(serial, item, held);
        }
        let mut cities = self.cities;
        cities.sort_by_key(|c| c.serial);
        for mut c in cities {
            let serial = take(c.serial, "a city")?;
            if !in_map(&world, c.pos) {
                return Err(LoadError::Inconsistent(format!(
                    "city {} is off the map",
                    c.name
                )));
            }
            if world.economy().terrain_class_at(c.pos)
                == Some(crate::map::terrain::TerrainClass::Ocean)
            {
                return Err(LoadError::Inconsistent(format!(
                    "city {} stands in the sea",
                    c.name
                )));
            }
            if c.tens >= 100 {
                return Err(LoadError::Inconsistent(format!(
                    "city {} has impossible population figures",
                    c.name
                )));
            }
            // Older saves can hold more farmers than citizens (task 841): every citizen farms.
            c.farmers = c.farmers.min(c.figures);
            let rules = &world.content.rules;
            let buildings = c
                .buildings
                .iter()
                .map(|b| {
                    rules
                        .buildings
                        .id_numbered(*b)
                        .ok_or(LoadError::UnknownId("building", b.to_string()))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let load_item = |i: &ItemSave| match *i {
                ItemSave::Building(b) => rules
                    .buildings
                    .id_numbered(b)
                    .map(ProductionItem::Building)
                    .ok_or(LoadError::UnknownId("building", b.to_string())),
                ItemSave::Unit(u) => rules
                    .units
                    .id_numbered(u)
                    .map(ProductionItem::Unit)
                    .ok_or(LoadError::UnknownId("unit", u.to_string())),
                ItemSave::TradeGoods => Ok(ProductionItem::TradeGoods),
                ItemSave::Housing => Ok(ProductionItem::Housing),
            };
            let item = c.item.as_ref().map(load_item).transpose()?;
            let queue = c
                .queue
                .iter()
                .map(load_item)
                .collect::<Result<Vec<_>, _>>()?;
            let race = c
                .race
                .map(|r| {
                    rules
                        .races
                        .id_numbered(r)
                        .ok_or(LoadError::UnknownId("race", r.to_string()))
                })
                .transpose()?;
            let owner = world.player_entity(PlayerId(c.owner)).ok_or_else(|| {
                LoadError::Inconsistent(format!("a city belongs to the missing player {}", c.owner))
            })?;
            let entity = world.ecs.spawn((
                serial,
                City { name: c.name },
                Owner(owner),
                c.pos,
                Population {
                    figures: c.figures,
                    tens: c.tens,
                },
                Farmers(c.farmers),
                Buildings(buildings),
                Production {
                    item,
                    progress: c.progress,
                },
            ));
            world.city_index.founded(&world.ecs, entity, c.pos, owner);
            if let Some(r) = race {
                crate::world::put_in(&mut world.ecs, entity, CityRace(r));
            }
            effects_load(&mut world.ecs, entity, c.effects);
            if !c.wards.is_empty() {
                let wards = c.wards;
                crate::world::put_in(
                    &mut world.ecs,
                    entity,
                    crate::spell::city::SpellWards(wards),
                );
            }
            if let Some(b) = c.sold_building {
                let b = rules
                    .buildings
                    .id_numbered(b)
                    .ok_or(LoadError::UnknownId("building", b.to_string()))?;
                world.put(entity, crate::city::production::SoldBuilding(b));
            }
            if let Some(a) = c.autobuild {
                world.put(entity, a);
            }
            if !queue.is_empty() {
                world.put(entity, crate::city::production::BuildQueue(queue));
            }
            if let Some(by) = c.conquered.and_then(|p| world.player_entity(PlayerId(p))) {
                world.put(entity, crate::city::conquest::Conquered(by));
            }
        }
        let by_serial: std::collections::HashMap<u64, hecs::Entity> = world
            .ecs
            .query::<(hecs::Entity, &Serial)>()
            .iter()
            .map(|(e, s)| (s.0, e))
            .collect();
        let mut owing = std::collections::BTreeSet::new();
        let mut spells = self.spells;
        spells.sort_by_key(|i| i.serial);
        for i in spells {
            let serial = take(i.serial, "a spell")?;
            let def = world
                .content
                .rules
                .spells
                .id_numbered(i.spell)
                .ok_or_else(|| LoadError::UnknownId("spell", i.spell.to_string()))?;
            let caster = world
                .wizard(PlayerId(i.caster))
                .map(|w| w.entity())
                .ok_or_else(|| {
                    LoadError::Inconsistent(format!(
                        "a spell cast by the missing player {}",
                        i.caster
                    ))
                })?;
            let on = |serial: u64, what: &str, has: &dyn Fn(hecs::Entity) -> bool| {
                by_serial
                    .get(&serial)
                    .copied()
                    .filter(|&e| has(e))
                    .ok_or_else(|| {
                        LoadError::Inconsistent(format!("a spell is on {what} that is not there"))
                    })
            };
            let has =
                |e: hecs::Entity, c: &dyn Fn(&hecs::World, hecs::Entity) -> bool| c(&world.ecs, e);
            let target = match i.target {
                SpellTargetSave::Global => SpellTarget::Global,
                SpellTargetSave::Wizard(p) => {
                    SpellTarget::Wizard(world.wizard(PlayerId(p)).map(|w| w.entity()).ok_or_else(
                        || {
                            LoadError::Inconsistent(
                                "a spell is on a wizard who is not there".into(),
                            )
                        },
                    )?)
                }
                SpellTargetSave::City(n) => SpellTarget::City(on(n, "a city", &|e| {
                    has(e, &|w, e| w.satisfies::<&City>(e))
                })?),
                SpellTargetSave::Unit(n) => SpellTarget::Unit(on(n, "a unit", &|e| {
                    has(e, &|w, e| w.satisfies::<&Unit>(e))
                })?),
                SpellTargetSave::Feature(n) => SpellTarget::Feature(on(n, "a feature", &|e| {
                    has(e, &|w, e| {
                        w.satisfies::<&Position>(e)
                            && (w.satisfies::<&crate::feature::entity::TerrainFeature>(e)
                                || w.satisfies::<&crate::feature::entity::Volcano>(e))
                    })
                })?),
            };
            let instance =
                crate::spell::instance::spawn_instance(&mut world.ecs, def, caster, target, serial);
            if i.sealed {
                world.put(instance, crate::spell::instance::Sealed);
            }
            if let Some(owed) = i.owed {
                if target != SpellTarget::Wizard(caster) || !owing.insert(caster) {
                    return Err(LoadError::Inconsistent(
                        "a cast in progress is not the one of its own wizard".into(),
                    ));
                }
                world.put(instance, Owed(owed));
                if let Some(extra) = i.extra.filter(|&e| e > 0) {
                    world.put(instance, Extra(extra));
                }
            }
        }
        for id in world.player_ids() {
            let Some(w) = world.wizard(id) else {
                continue;
            };
            for pos in w.fortress().into_iter().chain(w.summon_circles()) {
                let ok = world
                    .economy()
                    .city_at(pos)
                    .is_some_and(|c| world.economy().city_owner(c) == Some(id));
                if !ok {
                    return Err(LoadError::Inconsistent(format!(
                        "player {} has a fortress or summoning circle where they have no city",
                        id.0
                    )));
                }
            }
            if w.is_banished() && w.fortress().is_some() {
                return Err(LoadError::Inconsistent(
                    "a banished wizard has a fortress".into(),
                ));
            }
        }
        world.events =
            crate::world_event::Events::from_save(&self.events, |p| world.player_entity(p))
                .ok_or_else(|| LoadError::Inconsistent("an unknown event".into()))?;
        world.diplomacy_from_save(self.diplomacy);
        world.apply_wizard_settings();
        let saved_battle = self.battle;
        // A save that holds a crowded square (edited by hand) has it dealt with by the next command.
        world.tile_watch = world.crowded_anywhere();
        world.extras = self.extras;
        match self.tally {
            Some(tally) => world.tally = tally,
            None => world.reckon_tally(0),
        }
        let battle = saved_battle
            .map(|battle| world.restore_battle(battle))
            .transpose()?;
        Ok((world, battle))
    }
}

/// Fill in a saved reference to a prefab item.
fn refreshed(item: &mut crate::item::Item, rules: &crate::rules::Rules) -> Result<(), LoadError> {
    if item.refresh(rules) {
        return Ok(());
    }
    let num = item.prefab.map_or(0, |id| id.num());
    Err(LoadError::UnknownId("item", num.to_string()))
}

fn restore_map(m: MapSave, content: &Content) -> Result<Map, LoadError> {
    if m.planes.len() != 2 {
        return Err(LoadError::Inconsistent(
            "a map needs exactly two planes".into(),
        ));
    }
    let terrains = m
        .terrains
        .iter()
        .map(|&t| {
            content
                .terrains
                .id_numbered(t)
                .ok_or(LoadError::UnknownId("terrain", t.to_string()))
        })
        .collect::<Result<Vec<TerrainId>, _>>()?;
    let features = m
        .features
        .iter()
        .map(|&f| {
            content
                .features
                .id_numbered(f)
                .ok_or(LoadError::UnknownId("feature", f.to_string()))
        })
        .collect::<Result<Vec<FeatureId>, _>>()?;
    let len = (m.width as usize) * (m.height as usize);
    let mut grids = Vec::new();
    for plane in m.planes {
        let tiles = plane
            .tiles
            .iter()
            .map(|&i| terrains.get(i as usize).copied())
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| {
                LoadError::Inconsistent("a tile names a terrain that is not in the palette".into())
            })?;
        let mut feature_layer = vec![None; len];
        for (i, f) in plane.features {
            let slot = feature_layer
                .get_mut(i as usize)
                .ok_or_else(|| LoadError::Inconsistent("a feature is off the map".into()))?;
            *slot = Some(*features.get(f as usize).ok_or_else(|| {
                LoadError::Inconsistent("a feature is not in the palette".into())
            })?);
        }
        let mut roads = vec![false; len];
        for i in plane.roads {
            *roads
                .get_mut(i as usize)
                .ok_or_else(|| LoadError::Inconsistent("a road is off the map".into()))? = true;
        }
        let mut rivers = vec![false; len];
        for i in plane.rivers {
            *rivers
                .get_mut(i as usize)
                .ok_or_else(|| LoadError::Inconsistent("a river is off the map".into()))? = true;
        }
        let mut corrupted = vec![false; len];
        for i in plane.corrupted {
            *corrupted
                .get_mut(i as usize)
                .ok_or_else(|| LoadError::Inconsistent("corruption is off the map".into()))? = true;
        }
        let mut lakes = vec![false; len];
        for i in plane.lakes {
            *lakes
                .get_mut(i as usize)
                .ok_or_else(|| LoadError::Inconsistent("a lake is off the map".into()))? = true;
        }
        let mut enchanted = vec![false; len];
        for i in plane.enchanted_roads {
            *enchanted.get_mut(i as usize).ok_or_else(|| {
                LoadError::Inconsistent("an enchanted road is off the map".into())
            })? = true;
        }
        grids.push(
            Grid::from_parts(m.width, m.height, tiles, feature_layer, roads)
                .ok_or_else(|| {
                    LoadError::Inconsistent("a plane does not match the map size".into())
                })?
                .with_rivers(rivers)
                .with_enchanted_roads(enchanted)
                .with_lakes(lakes)
                .with_corruption(corrupted),
        );
    }
    let myrror = grids.pop().expect("two planes");
    let arcanus = grids.pop().expect("two planes");
    Ok(Map::new(arcanus, myrror))
}

fn restore_fog(f: FogSave, map: Option<&Map>) -> Result<Fog, LoadError> {
    if f.width == 0 && f.players.is_empty() {
        return Ok(Fog::default());
    }
    if let Some(m) = map {
        if (m.width(), m.height()) != (f.width, f.height) {
            return Err(LoadError::Inconsistent(
                "the explored area does not match the map size".into(),
            ));
        }
    }
    let len = f.width as usize * f.height as usize;
    let mut players = Vec::new();
    for (id, a, m) in f.players {
        let (Some(a), Some(m)) = (unpack(&a.0, len), unpack(&m.0, len)) else {
            return Err(LoadError::Inconsistent(
                "an explored layer has the wrong length".into(),
            ));
        };
        players.push((PlayerId(id), [a, m]));
    }
    Fog::from_parts(f.width, f.height, players)
        .ok_or_else(|| LoadError::Inconsistent("the explored area is malformed".into()))
}

pub mod file;

pub use file::{load_game, save_game, SaveError};

/// A unit's order as saves have it. The orders to explore, meld, settle, reinforce and escort,
/// which saves of 27 to 29 November 2026 may hold, are dropped: those are unit tasks now.
fn saved_order<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<Order>, D::Error> {
    use serde::de::IgnoredAny;
    #[derive(serde::Deserialize)]
    #[serde(rename = "Order")]
    #[allow(dead_code)]
    enum Saved {
        GoTo(Vec<Position>),
        Road(crate::map::road::RoadWork),
        Scout(IgnoredAny),
        Meld(IgnoredAny),
        Settle { trip: IgnoredAny, name: IgnoredAny },
        Reinforce(IgnoredAny),
        Escort(IgnoredAny),
    }
    let saved: Option<Saved> = serde::Deserialize::deserialize(from)?;
    Ok(saved.and_then(|order| match order {
        Saved::GoTo(path) => Some(Order::GoTo(path)),
        Saved::Road(work) => Some(Order::Road(work)),
        _ => None,
    }))
}
