//! Random events (`docs/game-flow.md` 13).

mod arrival;
pub(crate) mod world;

use crate::player::PlayerId;
use crate::rules::Realm;
use crate::world::serial::Serial;
use crate::world::setting::EventFrequency;
pub use f4x_def::rules::event::EventKind;
use f4x_def::rules::{EventRules, EventSky};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lasting {
    pub kind: EventKind,
    pub turns: u32,
    pub victim: Option<hecs::Entity>,
    pub city: Option<Serial>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Events {
    ongoing: Vec<Lasting>,
    last_event: u32,
    quiet: u32,
}

pub(crate) static NONE: Events = Events {
    ongoing: Vec::new(),
    last_event: 0,
    quiet: 0,
};

impl Events {
    pub fn is_ongoing(&self, kind: EventKind) -> bool {
        self.ongoing.iter().any(|e| e.kind == kind)
    }

    pub fn get(&self, kind: EventKind) -> Option<&Lasting> {
        self.ongoing.iter().find(|e| e.kind == kind)
    }

    pub fn ongoing(&self) -> impl Iterator<Item = &Lasting> {
        self.ongoing.iter()
    }

    pub fn on_city(&self, kind: EventKind, city: Serial) -> bool {
        self.ongoing
            .iter()
            .any(|e| e.kind == kind && e.city == Some(city))
    }

    pub fn last_event(&self) -> u32 {
        self.last_event
    }

    pub fn world_event(&self) -> Option<EventKind> {
        self.ongoing.iter().map(|e| e.kind).find(|k| k.is_world())
    }

    pub(crate) fn start(
        &mut self,
        kind: EventKind,
        victim: Option<hecs::Entity>,
        city: Option<Serial>,
    ) {
        if !self.is_ongoing(kind) {
            self.ongoing.push(Lasting {
                kind,
                turns: 0,
                victim,
                city,
            });
            self.ongoing.sort_by_key(|e| e.kind);
        }
    }

    pub(crate) fn end(&mut self, kind: EventKind) {
        self.ongoing.retain(|e| e.kind != kind);
    }

    pub(crate) fn age(&mut self, kind: EventKind) {
        for e in self.ongoing.iter_mut().filter(|e| e.kind == kind) {
            e.turns += 1;
        }
    }

    pub(crate) fn drawn(&mut self, turn: u32) {
        self.last_event = turn;
        self.quiet = 0;
    }

    /// The original waits five turns (`start_turn` 6).
    pub(crate) fn pressure(
        &mut self,
        turn: u32,
        percent: u16,
        frequency: EventFrequency,
        start_turn: u8,
    ) -> u32 {
        let waited = turn.saturating_sub(self.last_event);
        if self.quiet < u32::from(start_turn.saturating_sub(1)) {
            self.quiet += 1;
            return 0;
        }
        scaled_pressure(waited, percent, frequency)
    }

    pub fn to_save(&self, id_of: impl Fn(hecs::Entity) -> Option<PlayerId>) -> EventsSave {
        EventsSave {
            last_event: self.last_event,
            quiet: self.quiet,
            ongoing: self
                .ongoing
                .iter()
                .map(|e| LastingSave {
                    kind: e.kind.id().to_string(),
                    turns: e.turns,
                    victim: e.victim.and_then(&id_of).map(|p| p.0),
                    city: e.city.map(|s| s.0),
                })
                .collect(),
        }
    }

    pub fn from_save(
        saved: &EventsSave,
        entity_of: impl Fn(PlayerId) -> Option<hecs::Entity>,
    ) -> Option<Events> {
        let ongoing = saved
            .ongoing
            .iter()
            .map(|e| {
                Some(Lasting {
                    kind: EventKind::from_id(&e.kind)?,
                    turns: e.turns,
                    victim: e.victim.and_then(|p| entity_of(PlayerId(p))),
                    city: e.city.map(Serial),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Events {
            ongoing,
            last_event: saved.last_event,
            quiet: saved.quiet,
        })
    }

    pub fn moon_mana(&self, rules: &EventRules, religious: i32, life: bool, death: bool) -> i32 {
        let good = self.is_ongoing(EventKind::GoodMoon);
        let bad = self.is_ongoing(EventKind::BadMoon);
        let mut change = 0;
        if (good && death) || (bad && life) {
            change -= religious * rules.moon_loss_percent / 100;
        }
        if (good && life) || (bad && death) {
            change += religious * rules.moon_gain_percent / 100;
        }
        change
    }

    /// The rules of the events that last just now.
    pub fn running<'a>(
        &'a self,
        rules: &'a EventRules,
    ) -> impl Iterator<Item = &'a f4x_def::rules::RunningEvent> {
        rules.running.iter().filter(|r| self.is_ongoing(r.event))
    }

    /// What the running events give a unit: a creature, or anyone else.
    pub fn unit_gifts(&self, rules: &EventRules, creature: bool) -> Vec<(crate::rules::Stat, i32)> {
        self.running(rules)
            .filter_map(|r| r.units.as_ref())
            .filter(|u| u.creatures == creature)
            .flat_map(|u| u.gives.iter().copied())
            .collect()
    }

    pub fn dispel_resist_percent(&self, rules: &EventRules) -> u32 {
        self.running(rules).map(|r| r.dispel_resist_percent).sum()
    }

    pub fn node_power(&self, rules: &EventRules, realm: Realm, power: i32) -> i32 {
        if !rules.conjunction_changes_nodes {
            return power;
        }
        let mut power = power;
        for (kind, colour) in [
            (EventKind::ConjunctionChaos, Realm::Chaos),
            (EventKind::ConjunctionSorcery, Realm::Sorcery),
            (EventKind::ConjunctionNature, Realm::Nature),
        ] {
            if self.is_ongoing(kind) {
                power = if realm == colour {
                    power * 2
                } else {
                    power / 2
                };
            }
        }
        power
    }

    pub fn cost_cuts(&self, rules: &EventRules, cost: i32, enchantment: bool) -> i32 {
        let mut cost = cost;
        if self.is_ongoing(EventKind::AetherFlux) {
            cost -= cost * rules.flux_cost_cut / 100;
        }
        if enchantment && self.is_ongoing(EventKind::GoodMoon) {
            cost -= cost * rules.good_moon_enchantment_cut / 100;
        }
        cost
    }

    pub fn sky(&self, rules: &EventRules) -> EventSky {
        let when = |kind, value| if self.is_ongoing(kind) { value } else { 0 };
        EventSky {
            resistance_loss: when(EventKind::BadMoon, rules.bad_moon_resistance),
            creature_bonus: when(EventKind::ConjunctionNature, rules.nature_creature_bonus),
            damage_percent: when(EventKind::ConjunctionChaos, rules.chaos_damage_percent),
            cost_cut: when(EventKind::AetherFlux, rules.flux_cost_cut),
        }
    }

    pub fn skill_times(&self, rules: &EventRules) -> i32 {
        if self.is_ongoing(EventKind::ConjunctionSorcery) {
            rules.sorcery_skill_times.max(1)
        } else {
            1
        }
    }

    pub fn mana_is_short(&self) -> bool {
        self.is_ongoing(EventKind::ManaShort)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EventsSave {
    pub last_event: u32,
    pub quiet: u32,
    pub ongoing: Vec<LastingSave>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LastingSave {
    pub kind: String,
    pub turns: u32,
    pub victim: Option<u8>,
    pub city: Option<u64>,
}

pub fn scaled_pressure(waited: u32, percent: u16, frequency: EventFrequency) -> u32 {
    let percent = u32::from(percent);
    let (num, den) = match frequency {
        EventFrequency::Half => (percent, 200),
        EventFrequency::Normal => (percent, 100),
        EventFrequency::Double => (percent * 2, 100),
    };
    waited * num / den
}

pub fn fires(pressure: u32, roll: u32) -> bool {
    roll <= pressure
}

pub fn victim_weights(rules: &EventRules, powers: &[i32], good: bool) -> Vec<i32> {
    let mut weights: Vec<i32> = powers
        .iter()
        .map(|&p| {
            if good {
                (rules.good_weight_from - p).max(0)
            } else {
                p
            }
        })
        .collect();
    while weights.iter().sum::<i32>() > rules.weight_most && weights.iter().any(|&w| w > 0) {
        for w in &mut weights {
            *w /= 2;
        }
    }
    weights
}

pub fn pick_victim(weights: &[i32], roll: i32) -> Option<usize> {
    let mut left = roll - 1;
    for (i, &w) in weights.iter().enumerate() {
        if left < w {
            return Some(i);
        }
        left -= w;
    }
    None
}

/// The die an event's end is rolled on.
pub fn end_die(rules: &EventRules) -> u32 {
    if rules.end_chance.is_some() {
        100
    } else {
        rules.end_die
    }
}

fn chance_to_end((after, percent): (u32, u32), roll: u32, turns: u32) -> bool {
    roll <= turns.saturating_sub(after) * percent
}

pub fn flat_end(rules: &EventRules, roll: u32, turns: u32) -> bool {
    if let Some(chance) = rules.end_chance {
        return chance_to_end(chance, roll, turns);
    }
    roll == 1 && turns > rules.end_after
}

pub fn world_end(rules: &EventRules, roll: u32, turns: u32) -> bool {
    if let Some(chance) = rules.end_chance {
        return chance_to_end(chance, roll, turns);
    }
    turns > rules.end_after && i64::from(roll) <= i64::from(turns) - i64::from(rules.world_end_less)
}

pub fn pirates_take(rules: &EventRules, gold: i32, roll: u32) -> i32 {
    let loss = gold * (rules.pirates_base + roll as i32) / 100;
    loss - loss % 10
}

pub fn donation(rules: &EventRules, roll: u32, turn: u32) -> i32 {
    let times = if rules.donation_per_turn { turn } else { 1 };
    rules.donation_base + (roll * times) as i32 * rules.donation_step
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Voice {
    Started = 0,
    Ended = 1,
    Happened = 3,
    Elsewhere = 4,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventNotice {
    /// The one person it is worded for. `None` where all read the same.
    pub reader: Option<PlayerId>,
    pub kind: EventKind,
    pub voice: Voice,
    pub player: Option<PlayerId>,
    pub player_name: String,
    pub city: Option<hecs::Entity>,
    pub city_name: String,
    pub city_size: u32,
    pub number: i32,
    pub item: Option<crate::item::Item>,
    pub ore: Option<u16>,
    /// The number of the creature that came.
    pub unit: Option<u16>,
    pub lost_units: u32,
    pub lost_population: u32,
    pub lost_buildings: u32,
}

impl EventNotice {
    pub fn new(kind: EventKind, voice: Voice) -> EventNotice {
        EventNotice {
            reader: None,
            kind,
            voice,
            player: None,
            player_name: String::new(),
            city: None,
            city_name: String::new(),
            city_size: 0,
            number: 0,
            item: None,
            ore: None,
            unit: None,
            lost_units: 0,
            lost_population: 0,
            lost_buildings: 0,
        }
    }
}
