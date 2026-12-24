//! A wizard's own memory of dealings, saved with its plans; no other AI reads it.

use f4x_def::rules::ai_strategy::DiplomacyBLevers;

use crate::lever::Levered;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use f4x_core::diplomacy::DiplomacyEvent;
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::world::Event;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Did {
    Warn,
    Demand,
    Gift,
    Trade,
    Call,
    Maps,
    Pacts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Dealing {
    pub with: PlayerId,
    pub battles_won: u32,
    pub battles_lost: u32,
    pub cities_taken: u32,
    pub cities_lost: u32,
    pub last_clash: u32,
    #[serde(default)]
    pub weary: i32,
    #[serde(default)]
    pub war_since: u32,
    #[serde(default)]
    pub offered: u32,
    #[serde(default)]
    pub courted: u32,
    #[serde(default)]
    pub warned: u32,
    #[serde(default)]
    pub demanded: u32,
    #[serde(default)]
    pub gifted: u32,
    #[serde(default)]
    pub traded: u32,
    #[serde(default)]
    pub called: u32,
    #[serde(default)]
    pub mapped: u32,
    #[serde(default)]
    pub pacted: u32,
}

impl Dealing {
    fn new(with: PlayerId) -> Self {
        Self {
            with,
            battles_won: 0,
            battles_lost: 0,
            cities_taken: 0,
            cities_lost: 0,
            last_clash: 0,
            weary: 0,
            war_since: 0,
            offered: 0,
            courted: 0,
            warned: 0,
            demanded: 0,
            gifted: 0,
            traded: 0,
            called: 0,
            mapped: 0,
            pacted: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Acts {
    pub who: PlayerId,
    pub razed: u32,
    pub wars: u32,
    pub broken: u32,
    pub points: i32,
    pub stamp: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Memory {
    pub dealings: Vec<Dealing>,
    #[serde(default)]
    pub acts: Vec<Acts>,
    #[serde(default)]
    pub enemy: Option<(PlayerId, u32)>,
    #[serde(default)]
    pub reviewed: u32,
    #[serde(default)]
    pub opinions: Vec<crate::opinion::Opinion>,
    #[serde(default)]
    pub looked: Option<u32>,
}

impl Memory {
    pub(crate) fn with(&self, with: PlayerId) -> Option<&Dealing> {
        self.dealings.iter().find(|d| d.with == with)
    }

    fn dealing(&mut self, with: PlayerId) -> &mut Dealing {
        let i = match self.dealings.iter().position(|d| d.with == with) {
            Some(i) => i,
            None => {
                self.dealings.push(Dealing::new(with));
                self.dealings.len() - 1
            }
        };
        &mut self.dealings[i]
    }

    pub(crate) fn ruthlessness(&self, who: PlayerId, now: u32, half: u32) -> i32 {
        self.acts.iter().find(|a| a.who == who).map_or(0, |a| {
            let halvings = (now.saturating_sub(a.stamp) / half.max(1)).min(30);
            a.points >> halvings
        })
    }

    fn acts_of(&mut self, who: PlayerId) -> &mut Acts {
        let i = match self.acts.iter().position(|a| a.who == who) {
            Some(i) => i,
            None => {
                self.acts.push(Acts {
                    who,
                    razed: 0,
                    wars: 0,
                    broken: 0,
                    points: 0,
                    stamp: 0,
                });
                self.acts.len() - 1
            }
        };
        &mut self.acts[i]
    }

    fn ruthless(&mut self, k: &DiplomacyBLevers, who: PlayerId, now: u32, kind: Ruth) {
        let a = self.acts_of(who);
        a.points = (a.points >> (now.saturating_sub(a.stamp) / k.ruth_half.max(1)).min(30)).max(0);
        a.stamp = now;
        match kind {
            Ruth::Razed => {
                a.razed += 1;
                a.points += k.ruth_raze;
            }
            Ruth::War => {
                a.wars += 1;
                a.points += k.ruth_war;
            }
            Ruth::Broken => {
                a.broken += 1;
                a.points += k.ruth_broken;
            }
            Ruth::Fortress => a.points += k.ruth_fortress,
            Ruth::Destroyed => a.points += k.ruth_destroyed,
        }
    }

    pub(crate) fn courted(&mut self, with: PlayerId, turn: u32) {
        self.dealing(with).courted = turn;
    }

    pub(crate) fn did(&mut self, with: PlayerId, what: Did, turn: u32) {
        let d = self.dealing(with);
        match what {
            Did::Warn => d.warned = turn,
            Did::Demand => d.demanded = turn,
            Did::Gift => d.gifted = turn,
            Did::Trade => d.traded = turn,
            Did::Call => d.called = turn,
            Did::Maps => d.mapped = turn,
            Did::Pacts => d.pacted = turn,
        }
    }

    pub(crate) fn due(&self, with: PlayerId, what: Did, turn: u32, cool: u32) -> bool {
        let last = self.with(with).map_or(0, |d| match what {
            Did::Warn => d.warned,
            Did::Demand => d.demanded,
            Did::Gift => d.gifted,
            Did::Trade => d.traded,
            Did::Call => d.called,
            Did::Maps => d.mapped,
            Did::Pacts => d.pacted,
        });
        last == 0 || turn >= last + cool
    }

    pub(crate) fn offered_peace(&mut self, with: PlayerId, turn: u32) {
        self.dealing(with).offered = turn;
    }

    pub(crate) fn notice(&mut self, me: PlayerId, view: &PlayerView, round: u32, events: &[Event]) {
        let known =
            |p: PlayerId| p != me && (view.is_wizard(p) || view.race_of_player(p).is_some());
        let k = view.levers().diplomacy_b;
        for event in events {
            self.feel(view, me, event, round);
            let act = match *event {
                Event::CityRazed { player, .. } => Some((player, Ruth::Razed)),
                Event::Diplomacy(DiplomacyEvent::WarDeclared { attacker, .. }) => {
                    Some((attacker, Ruth::War))
                }
                Event::Diplomacy(DiplomacyEvent::TreatyBroken { breaker, .. }) => {
                    Some((breaker, Ruth::Broken))
                }
                Event::Diplomacy(DiplomacyEvent::FortressTaken { winner, loser })
                    if loser != me =>
                {
                    Some((winner, Ruth::Fortress))
                }
                Event::Diplomacy(DiplomacyEvent::WizardDestroyed { winner, loser })
                    if loser != me =>
                {
                    Some((winner, Ruth::Destroyed))
                }
                _ => None,
            };
            if let Some((who, kind)) = act {
                if known(who) && view.knows(who) {
                    self.ruthless(&k, who, round, kind);
                }
                continue;
            }
            let (with, battle, won, city) = match *event {
                Event::BattleEnded { winner, loser } if winner == me => (loser, true, true, false),
                Event::BattleEnded { winner, loser } if loser == me => (winner, true, false, false),
                Event::CityCaptured { from, to, .. } if to == me => (from, false, true, true),
                Event::CityCaptured { from, to, .. } if from == me => (to, false, false, true),
                _ => continue,
            };
            if !known(with) {
                continue;
            }
            let since = view
                .war_age(me, with)
                .map_or(0, |age| round.saturating_sub(age));
            let d = self.dealing(with);
            if d.war_since != since {
                d.war_since = since;
                d.weary = 0;
            }
            d.last_clash = round;
            let (up, down) = if city {
                (k.city_lost, k.city_taken)
            } else {
                (k.battle_lost, k.battle_won)
            };
            match (battle, won) {
                (true, true) => d.battles_won += 1,
                (true, false) => d.battles_lost += 1,
                (false, true) => d.cities_taken += 1,
                (false, false) => d.cities_lost += 1,
            }
            d.weary = (d.weary + if won { -down } else { up }).max(0);
        }
    }
}

enum Ruth {
    Razed,
    War,
    Broken,
    Fortress,
    Destroyed,
}

#[derive(Debug, Default)]
pub(crate) struct Shared(Rc<RefCell<Memory>>);

impl Clone for Shared {
    fn clone(&self) -> Self {
        Self(Rc::new(RefCell::new(self.0.borrow().clone())))
    }
}

impl Shared {
    pub(crate) fn get(&self) -> std::cell::Ref<'_, Memory> {
        self.0.borrow()
    }

    pub(crate) fn put(&self) -> std::cell::RefMut<'_, Memory> {
        self.0.borrow_mut()
    }
}

pub(crate) mod shared {
    use super::*;

    pub(crate) fn serialize<S: Serializer>(m: &Shared, s: S) -> Result<S::Ok, S::Error> {
        m.get().serialize(s)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Shared, D::Error> {
        Ok(Shared(Rc::new(RefCell::new(Memory::deserialize(d)?))))
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Diplomats {
    owner: PlayerId,
    table: Rc<RefCell<BTreeMap<PlayerId, Rc<RefCell<Memory>>>>>,
}

impl Diplomats {
    pub(crate) fn new(owner: PlayerId) -> Self {
        Self {
            owner,
            table: Rc::default(),
        }
    }

    pub(crate) fn add(&self, player: PlayerId, memory: &Shared) {
        self.table.borrow_mut().insert(player, Rc::clone(&memory.0));
    }

    pub(crate) fn opinion(
        &self,
        view: &f4x_core::player::view::PlayerView,
        me: PlayerId,
        other: PlayerId,
    ) -> crate::opinion::Opinion {
        debug_assert_eq!(view.me(), self.owner, "the owner's view");
        match self.table.borrow().get(&me) {
            Some(m) => m.borrow().opinion(view, me, other),
            None => Memory::default().opinion(view, me, other),
        }
    }

    pub(crate) fn friendship(
        &self,
        view: &f4x_core::player::view::PlayerView,
        me: PlayerId,
        other: PlayerId,
    ) -> i32 {
        self.opinion(view, me, other).friendship
    }

    pub(crate) fn feeling(&self, view: &PlayerView, me: PlayerId, other: PlayerId) -> i32 {
        self.friendship(view, me, other)
    }

    pub(crate) fn set_feeling(&self, view: &PlayerView, me: PlayerId, other: PlayerId, to: i32) {
        let memory = Rc::clone(
            self.table
                .borrow_mut()
                .entry(me)
                .or_insert_with(|| Rc::new(RefCell::new(Memory::default()))),
        );
        memory.borrow_mut().set_friendship(view, me, other, to);
    }

    pub(crate) fn refuses_audience(
        &self,
        view: &PlayerView,
        me: PlayerId,
        other: PlayerId,
    ) -> bool {
        self.friendship(view, me, other) <= view.levers().diplomacy.audience_refused_below
            && crate::known::treaty(view, me, other) != f4x_core::diplomacy::Treaty::War
    }

    pub(crate) fn of(&self, player: PlayerId) -> Memory {
        self.table
            .borrow()
            .get(&player)
            .map(|m| m.borrow().clone())
            .unwrap_or_default()
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use f4x_master::Game;

    use crate::testworld::{game, COAST_CITY, P0, P1};
    use f4x_core::player::MONSTERS;

    const ME: PlayerId = P0;
    const FOE: PlayerId = P1;
    const THIRD: PlayerId = MONSTERS;

    fn at_turn(turn: u32) -> Game {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.set_round(turn);
        w
    }

    #[test]
    fn a_wizard_notes_the_battles_it_fought_and_the_cities_it_won_and_lost() {
        let mut m = Memory::default();
        let city = hecs::Entity::DANGLING;
        m.notice(
            ME,
            &PlayerView::new(&at_turn(10), ME),
            10,
            &[
                Event::BattleEnded {
                    winner: ME,
                    loser: FOE,
                },
                Event::BattleEnded {
                    winner: FOE,
                    loser: ME,
                },
                Event::BattleEnded {
                    winner: FOE,
                    loser: ME,
                },
                Event::CityCaptured {
                    city,
                    from: FOE,
                    to: ME,
                },
                Event::CityCaptured {
                    city,
                    from: ME,
                    to: FOE,
                },
                Event::CityCaptured {
                    city,
                    from: ME,
                    to: FOE,
                },
            ],
        );
        let d = m.with(FOE).copied().expect("dealings with the foe");
        assert_eq!(
            (
                d.battles_won,
                d.battles_lost,
                d.cities_taken,
                d.cities_lost,
                d.last_clash
            ),
            (1, 2, 1, 2, 10)
        );
    }

    #[test]
    fn what_happens_between_others_and_with_monsters_is_not_noted() {
        let mut m = Memory::default();
        m.notice(
            ME,
            &PlayerView::new(&at_turn(3), ME),
            3,
            &[Event::BattleEnded {
                winner: FOE,
                loser: THIRD,
            }],
        );
        assert!(m.dealings.is_empty());
    }

    #[test]
    fn the_table_gives_the_memory_of_the_wizard_and_an_empty_one_for_a_stranger() {
        let table = Diplomats::new(ME);
        let mine = Shared::default();
        table.add(ME, &mine);
        mine.put().notice(
            ME,
            &PlayerView::new(&at_turn(5), ME),
            5,
            &[Event::BattleEnded {
                winner: ME,
                loser: FOE,
            }],
        );
        assert_eq!(table.of(ME).with(FOE).map(|d| d.battles_won), Some(1));
        assert!(table.of(THIRD).dealings.is_empty());
    }

    #[test]
    fn the_memory_is_written_and_read_back() -> Result<(), Box<dyn std::error::Error>> {
        #[derive(Serialize, Deserialize)]
        struct Holder(#[serde(with = "shared")] Shared);
        let mut m = Memory::default();
        m.notice(
            ME,
            &PlayerView::new(&at_turn(7), ME),
            7,
            &[Event::BattleEnded {
                winner: FOE,
                loser: ME,
            }],
        );
        let text = ron::ser::to_string(&Holder(Shared(Rc::new(RefCell::new(m.clone())))))?;
        let back: Holder = ron::de::from_str(&text)?;
        assert_eq!(*back.0.get(), m);
        Ok(())
    }
}
