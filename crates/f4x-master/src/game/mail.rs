//! What each human has yet to be told, in a game of several (`docs/turn-structure.md` 11). A human hears at once
//! what their own commands do, and the two of a battle both watch it; the rest waits here. It is not saved.

use std::collections::BTreeMap;

use f4x_core::player::PlayerId;
use f4x_core::world::Event;

use super::Game;

#[derive(Default)]
pub(super) struct Mail {
    boxes: BTreeMap<PlayerId, Vec<Event>>,
    /// Commands that a command gives in turn report to it, not to the boxes.
    pub(super) depth: u32,
}

impl Game {
    /// Keeps the news of each human from now on, where the game has several.
    pub fn keep_mail(&mut self) {
        let humans = self.world.humans();
        self.mail.boxes = if humans.len() > 1 {
            humans.into_iter().map(|h| (h, Vec::new())).collect()
        } else {
            BTreeMap::new()
        };
    }

    pub fn keeps_mail(&self) -> bool {
        !self.mail.boxes.is_empty()
    }

    /// The news of a human since the last time, which are theirs alone to see.
    pub fn take_mail(&mut self, human: PlayerId) -> Vec<Event> {
        let news = self.mail.boxes.get_mut(&human).map(std::mem::take);
        let view = f4x_core::player::view::PlayerView::new(&self.world, human);
        let mut news = news.unwrap_or_default();
        news.retain(|e| match e {
            Event::BattleStarted {
                attacker, defender, ..
            } => [*attacker, *defender].contains(&human),
            // Of the fights of others nothing is said, whoever they have met.
            Event::BattleEnded { winner, loser } => [*winner, *loser].contains(&human),
            _ => view.told(e),
        });
        news
    }

    /// The two players of the battle that is fought.
    pub(super) fn fighters(&self) -> Vec<PlayerId> {
        use f4x_battle::side::Side;
        self.battle().map_or_else(Vec::new, |b| {
            [Side::Attacker, Side::Defender]
                .map(|s| b.player_of(s))
                .to_vec()
        })
    }

    pub(super) fn post(&mut self, events: &[Event], witnesses: &[PlayerId]) {
        if events.iter().any(|e| matches!(e, Event::Rejected(_))) {
            return;
        }
        for (human, news) in &mut self.mail.boxes {
            if !witnesses.contains(human) {
                news.extend(events.iter().cloned());
            }
        }
    }
}
