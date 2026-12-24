//! Converts saves from before game version 0.0.8 (save version 4, `docs/turn-structure.md` 10.8).
//! `SaveFile::from_text` is the one caller, so the module can be retired.

mod flow;
mod race_player;

use f4x_core::diplomacy::{DiplomacySave, Pair, ProposalSave, Stance, Treaty};
use f4x_core::wizard::objective::{Objective, Personality};
use f4x_core::world::endgame::EndKind;
use f4x_core::world::rng::GameRng;
use f4x_core::world::save::{
    CitySave, FeatureSave, FogSave, HeroSave, LoadError, MagicItemSave, MapSave, PlayerSave,
    Snapshot, SpellSave, UnitSave, WizardSave, GAME_VERSION, SAVE_VERSION,
};
use serde::Deserialize;

use crate::game::end::GameOver;
use crate::game::save::{GameState, Plans, SaveFile};

const OLD_SAVE_VERSION: u32 = 4;
const OLDEST: &str = "0.0.2";
const CURRENT_SINCE: &str = "0.0.8";

pub(crate) fn is_old(version: u32) -> bool {
    version == OLD_SAVE_VERSION
}

fn version_parts(version: &str) -> Option<Vec<u32>> {
    version.split('.').map(|p| p.parse().ok()).collect()
}

#[derive(Deserialize)]
#[serde(rename = "Snapshot")]
struct OldSnapshot {
    seed: u64,
    draws: u64,
    turn: u32,
    next_serial: u64,
    settings: f4x_core::world::setting::GameSettings,
    #[serde(default)]
    content: String,
    #[serde(default)]
    degraded: Vec<(String, u16)>,
    game_over: Option<GameOver>,
    human: Option<u8>,
    diplomacy: OldDiplomacy,
    events: f4x_core::world_event::EventsSave,
    #[serde(default)]
    threat: f4x_core::threat::Threat,
    #[serde(default)]
    flow: Option<String>,
    #[serde(default)]
    plans: Plans,
    #[serde(default)]
    locations: Vec<(f4x_core::player::PlayerId, u8, f4x_core::map::Position)>,
    override_log: Vec<String>,
    prefab_taken: Vec<f4x_core::rules::ItemId>,
    map: Option<MapSave>,
    fog: FogSave,
    players: Vec<PlayerSave>,
    wizards: Vec<WizardSave>,
    heroes: Vec<HeroSave>,
    units: Vec<UnitSave>,
    cities: Vec<CitySave>,
    features: Vec<FeatureSave>,
    items: Vec<MagicItemSave>,
    spells: Vec<SpellSave>,
    #[serde(default)]
    battle: Option<f4x_core::battle::save::ActiveBattleSave>,
}

#[derive(Deserialize)]
#[serde(rename = "DiplomacySave")]
struct OldDiplomacy {
    pairs: Vec<(u8, u8, OldPair)>,
    stances: Vec<(u8, u8, Stance)>,
    personalities: Vec<(u8, Personality)>,
    #[serde(default)]
    objectives: Vec<(u8, Objective)>,
    proposals: Vec<ProposalSave>,
}

#[derive(Deserialize)]
#[serde(rename = "Pair")]
struct OldPair {
    contacted: bool,
    status: Treaty,
    #[serde(default)]
    war_since: Option<u32>,
    #[serde(default)]
    war_cities: [u16; 2],
}

pub(crate) fn from_old(text: &str, game_version: &str) -> Result<SaveFile, LoadError> {
    let found = version_parts(game_version);
    if found < version_parts(OLDEST) || found >= version_parts(CURRENT_SINCE) {
        return Err(LoadError::GameVersion {
            found: game_version.to_string(),
            supported: GAME_VERSION,
            oldest: OLDEST,
        });
    }
    // Version 4 wrote realms by number.
    let old: OldSnapshot = f4x_core::rules::read_realms_by_number(|| ron::from_str(text))
        .map_err(|e: ron::error::SpannedError| LoadError::Parse(e.to_string()))?;
    let round = old.turn;
    let flow = old.flow;
    let diplomacy = DiplomacySave {
        pairs: old
            .diplomacy
            .pairs
            .into_iter()
            .map(|(a, b, p)| {
                let pair = Pair {
                    contacted: p.contacted,
                    status: p.status,
                    war_age: p.war_since.map(|since| round.saturating_sub(since)),
                    war_cities: p.war_cities,
                    trade_pact: false,
                    research_pact: false,
                };
                (a, b, pair)
            })
            .collect(),
        stances: old.diplomacy.stances,
        personalities: old.diplomacy.personalities,
        objectives: old.diplomacy.objectives,
        proposals: old.diplomacy.proposals,
        picks: Vec::new(),
    };
    let mut world = Snapshot {
        version: SAVE_VERSION,
        game_version: GAME_VERSION.to_string(),
        next_serial: old.next_serial,
        settings: old.settings,
        content: old.content,
        mods: Vec::new(),
        degraded: old.degraded,
        mastery: old
            .game_over
            .filter(|over| over.kind == EndKind::SpellOfMastery)
            .map(|over| over.winner.0),
        human: old.human,
        diplomacy,
        events: old.events,
        threat: old.threat,
        tally: None,
        extras: Default::default(),
        locations: old.locations,
        override_log: old.override_log,
        prefab_taken: old.prefab_taken,
        map: old.map,
        fog: old.fog,
        players: old.players,
        wizards: old.wizards,
        heroes: old.heroes,
        units: old.units,
        cities: old.cities,
        features: old.features,
        items: old.items,
        spells: old.spells,
        battle: old.battle,
    };
    let mut plans = old.plans;
    if found < version_parts(race_player::SINCE) {
        race_player::upgrade(&mut world, &mut plans);
    }
    let game = GameState {
        rng: GameRng::resume(old.seed, old.draws),
        round,
        phase: flow
            .as_deref()
            .and_then(|flow| flow::phase(flow, &world.players)),
        game_over: old.game_over,
        players: Vec::new(),
        reactions: Vec::new(),
        attacks: Vec::new(),
    };
    for p in &mut world.players {
        p.saved_kind = p.kind();
        p.neutral = false;
    }
    Ok(SaveFile {
        version: SAVE_VERSION,
        game_version: GAME_VERSION.to_string(),
        game,
        world,
        plans,
    })
}
