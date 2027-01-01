//! The spell book a wizard may take from one it banishes or defeats (`OptionRules::book_prize`).

use f4x_def::settings::score_option::BookPrize;

use crate::player::PlayerId;
use crate::rules::{Realm, SpellId, BOOK_REALMS};
use crate::wizard::sheet::{Books, KnownSpells, Retorts};
use crate::world::rng::GameRng;
use crate::world::{Event, World};

enum Prize {
    Book(Realm),
    Retort(crate::wizard::magic::Retort),
}

impl World {
    pub(crate) fn take_book(
        &mut self,
        winner: PlayerId,
        loser: PlayerId,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let Some(rule) = self.content.rules.config.renown.book_prize.clone() else {
            return Vec::new();
        };
        if winner == loser {
            return Vec::new();
        }
        let (realm, retort) = match self.draw_prize(&rule, winner, loser, rng) {
            None => return Vec::new(),
            Some(Prize::Book(realm)) => {
                self.move_book(&rule, winner, loser, realm, rng);
                (Some(realm), None)
            }
            Some(Prize::Retort(retort)) => {
                if let Some(mut w) = self.wizard_mut(winner) {
                    w.get_mut::<Retorts>().0.insert(retort);
                }
                self.grant_retort_spells(winner, retort);
                (None, Some(retort))
            }
        };
        self.refill_research(winner, rng);
        vec![Event::ConquestBook {
            winner,
            loser,
            realm,
            retort,
        }]
    }

    fn draw_prize(
        &self,
        rule: &BookPrize,
        winner: PlayerId,
        loser: PlayerId,
        rng: &mut GameRng,
    ) -> Option<Prize> {
        let (taker, giver) = (self.wizard(winner)?, self.wizard(loser)?);
        if let Some(numbers) = rule.one_in {
            let drawn = rng.roll(numbers) as usize - 1;
            let realm = *BOOK_REALMS.get(drawn)?;
            return (giver.books_in(realm) > 0).then_some(Prize::Book(realm));
        }
        if giver.total_books() == 0 || taker.total_books() >= rule.total_below {
            return None;
        }
        let prize = |realm: Realm| {
            let have = taker.books_in(realm);
            match rule.retort {
                _ if have < rule.realm_below => Some(Prize::Book(realm)),
                Some(retort) if !taker.has(retort) => Some(Prize::Retort(retort)),
                Some(_) => (have < rule.realm_below_with_retort).then_some(Prize::Book(realm)),
                None => None,
            }
        };
        let held: Vec<Realm> = (BOOK_REALMS.iter().copied())
            .filter(|&r| giver.books_in(r) > 0)
            .collect();
        if self.economy().city_count(loser) == 0 {
            return held.into_iter().find_map(prize);
        }
        let more = i64::from(rng.roll(rule.die)) - i64::from(rng.roll(rule.die));
        for _ in 0..(2 * more).max(0) {
            let drawn = prize(held[rng.roll(held.len() as u32) as usize - 1]);
            if matches!(drawn, Some(Prize::Retort(_))) {
                return drawn;
            }
            if drawn.is_some() && rng.roll(100) <= rule.percent {
                return drawn;
            }
        }
        None
    }

    fn move_book(
        &mut self,
        rule: &BookPrize,
        winner: PlayerId,
        loser: PlayerId,
        realm: Realm,
        rng: &mut GameRng,
    ) {
        if let Some(mut w) = self.wizard_mut(loser) {
            if let Some(n) = w.get_mut::<Books>().0.get_mut(&realm) {
                *n = n.saturating_sub(1);
            }
            w.get_mut::<Books>().0.retain(|_, n| *n > 0);
        }
        if let Some(mut w) = self.wizard_mut(winner) {
            *w.get_mut::<Books>().0.entry(realm).or_insert(0) += 1;
        }
        let books = self.wizard(winner).map_or(0, |w| w.books_in(realm)).max(1) as usize;
        let Some(row) = rule.spells.get(books - 1).or(rule.spells.last()) else {
            return;
        };
        let content = self.shared_content();
        let library = &content.settings.spell_library;
        for (rarity, &count) in crate::rules::Rarity::ALL.into_iter().zip(row) {
            let mut open: Vec<SpellId> = (content.rules.spells.iter())
                .filter(|(_, d)| d.realm == realm && d.rarity == rarity)
                .filter(|(_, d)| d.retorts.is_empty() && library.is_open(d))
                .map(|(id, _)| id)
                .filter(|&s| {
                    let w = self.wizard(winner);
                    w.is_some_and(|w| !w.knows(s) && !w.can_research(s))
                })
                .collect();
            for _ in 0..count {
                // What the loser was still to research goes over first.
                let theirs: Vec<SpellId> = (open.iter().copied())
                    .filter(|_| rule.one_in.is_none())
                    .filter(|&s| self.wizard(loser).is_some_and(|w| w.can_research(s)))
                    .collect();
                let pool = if theirs.is_empty() { &open } else { &theirs };
                if pool.is_empty() {
                    break;
                }
                let spell = pool[rng.roll(pool.len() as u32) as usize - 1];
                open.retain(|&s| s != spell);
                if let Some(mut w) = self.wizard_mut(loser).filter(|_| rule.one_in.is_none()) {
                    if w.view().researching() != Some(spell) {
                        w.get_mut::<KnownSpells>().researchable.remove(&spell);
                    }
                }
                if let Some(mut w) = self.wizard_mut(winner) {
                    w.open_spell(spell);
                }
            }
        }
    }
}
