//! What the AI's diplomacy stands on, for the wizards and the neutral races alike: what it sees of
//! the other players (`Scene`, the leader), the goodwill and the refusal to arm an enemy that the
//! trades weigh, and the proposals, gifts and remarks it sends. Who to fight and to befriend is in
//! `diplo_b_stance.rs`, what it says and answers in `diplo_b_talk.rs` (`docs/ai-diplomacy-b.md`).
//! The numbers are the `diplomacy` levers (`AIS_DIPLO_<NAME>`).
//!
//! Tests: in `statecraft/tests.rs`.

use f4x_def::rules::ai_strategy::DiplomacyLevers;

use crate::lever::Levered;
use f4x_core::diplomacy::{army_strength, DiplomacyCommand, ProposalKind, Remark, Treaty};
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::rules::{RaceId, Realm, Stat};
use f4x_core::world::{Command, Event, World};

use crate::memory::Diplomats;
use crate::Ai;
use f4x_master::Game;

/// Army and cities of one player, as the observer sees them: the army in whole spearmen
/// (`army_strength`), the cities by count and by worth, in whole spearmen
/// (`city_value::seen_worth`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Power {
    pub army: i32,
    pub cities: i32,
    pub city_worth: i32,
}

impl Power {
    /// The army and what the cities are worth, in spearmen (task 873).
    pub(crate) fn score(self) -> i32 {
        self.army + self.city_worth
    }
}

/// What the observer sees of the players: its own cities and the cities of the others it has
/// seen, and every army (the Astrologer shows the scores).
pub(crate) struct Scene {
    pub(crate) me: PlayerId,
    known: Vec<(PlayerId, f4x_core::map::Position)>,
    pub(crate) mine: Vec<f4x_core::map::Position>,
    /// The worth of each city the observer knows, its own included, by owner.
    worth: Vec<(PlayerId, f32)>,
    /// The living diplomats the observer has met.
    pub(crate) others: Vec<PlayerId>,
}

impl Scene {
    pub(crate) fn new(world: &World, me: PlayerId) -> Self {
        let view = PlayerView::new(world, me);
        let others = world
            .player_ids()
            .into_iter()
            .filter(|&p| p != me && view.is_diplomat(p))
            .filter(|&p| world.have_met(me, p))
            .filter(|&p| world.player(p).is_some_and(|q| !q.is_defeated()))
            .collect();
        let per_citizen = crate::city_value::made_per_citizen(&view);
        let seen = |citizens: u32| crate::city_value::seen_worth(&view, citizens, per_citizen);
        let worth = view
            .my_cities()
            .into_iter()
            .map(|(c, _)| (me, seen(view.city_economy(c).map_or(0, |e| e.figures))))
            .chain(
                view.known_cities()
                    .into_iter()
                    .filter_map(|(c, _, _)| view.city_report(c))
                    .map(|r| (r.owner, seen(r.figures))),
            )
            .collect();
        Self {
            me,
            worth,
            known: view
                .known_cities()
                .into_iter()
                .map(|(_, owner, pos)| (owner, pos))
                .collect(),
            mine: view.my_cities().into_iter().map(|(_, pos)| pos).collect(),
            others,
        }
    }

    pub(crate) fn power(&self, world: &World, who: PlayerId) -> Power {
        let cities = if who == self.me {
            self.mine.len()
        } else {
            self.known.iter().filter(|(o, _)| *o == who).count()
        };
        let city_worth: f32 = self
            .worth
            .iter()
            .filter(|(o, _)| *o == who)
            .map(|&(_, w)| w)
            .sum();
        Power {
            army: army_strength(world, who).round() as i32,
            cities: cities as i32,
            city_worth: city_worth.round() as i32,
        }
    }

    pub(crate) fn cities_of(&self, who: PlayerId) -> Vec<f4x_core::map::Position> {
        self.known
            .iter()
            .filter(|(o, _)| *o == who)
            .map(|&(_, p)| p)
            .collect()
    }
}

/// The wizard that leads the game as `observer` sees it: casting the Spell of Mastery, or far
/// ahead of the next best in army and cities. `None` when the observer leads or nobody does.
pub(crate) fn leader_of(world: &World, observer: PlayerId) -> Option<PlayerId> {
    let k = world.levers().diplomacy;
    let view = PlayerView::new(world, observer);
    if let Some((caster, _)) = view
        .rival_mastery_casters()
        .into_iter()
        .find(|&(p, _)| world.have_met(observer, p))
    {
        return Some(caster);
    }
    let scene = Scene::new(world, observer);
    let mut scores: Vec<(i32, PlayerId)> = scene
        .others
        .iter()
        .copied()
        .chain(std::iter::once(observer))
        .map(|p| (scene.power(world, p).score(), p))
        .collect();
    scores.sort_by_key(|&(s, p)| (std::cmp::Reverse(s), p.0));
    let (best, leader) = *scores.first()?;
    let second = scores.get(1).map_or(0, |&(s, _)| s);
    (leader != observer && best * 100 >= k.leader_margin * second.max(1)).then_some(leader)
}

/// The race of a player: a neutral player's own, a wizard's the race of its first city.
fn race_of(world: &World, who: PlayerId) -> Option<RaceId> {
    world.race_of_player(who).or_else(|| {
        world
            .economy()
            .cities()
            .into_iter()
            .find(|(_, c, _)| c.owner == who)
            .and_then(|(e, _, _)| world.city_race(e))
    })
}

/// The modest bonus `me` gives `other`'s standing, to its willingness for a pact, an alliance, a
/// trade or a peace: the other's fame, a Charismatic retort, the same race, books in the same
/// realms, less a treaty the other broke with it. None of these decides alone.
pub(crate) fn affinity(world: &World, minds: &Diplomats, me: PlayerId, other: PlayerId) -> i32 {
    let k = world.levers().diplomacy;
    let mut a = 0;
    if let Some(w) = world.wizard(other) {
        a += (w.fame() / k.fame_per_point).clamp(0, k.fame_cap);
        // A Charismatic wizard: its retorts make what others like count for more.
        let rules = &world.content().rules;
        if w.stat(rules, Stat::DiplomacyGainPercent, 100) > 100 {
            a += k.charismatic;
        }
    }
    if let (Some(x), Some(y)) = (race_of(world, me), race_of(world, other)) {
        if x == y {
            a += k.same_race;
        }
    }
    if let (Some(x), Some(y)) = (world.wizard(me), world.wizard(other)) {
        let books = |w: &f4x_core::wizard::entity::Wizard<'_>| w.books();
        let (mine, theirs) = (books(&x), books(&y));
        let shared = mine
            .iter()
            .filter(|(r, n)| {
                **n >= k.shared_books && theirs.get(r).is_some_and(|m| *m >= k.shared_books)
            })
            .count() as i32;
        a += (shared * k.shared_realm).min(k.shared_cap);
        // Life and Death do not get on.
        let opposed = |a: Realm, b: Realm| {
            let has = |m: &std::collections::BTreeMap<Realm, u8>, r: Realm| {
                m.get(&r).is_some_and(|n| *n >= k.shared_books)
            };
            (has(&mine, a) && has(&theirs, b)) || (has(&mine, b) && has(&theirs, a))
        };
        if opposed(Realm::Life, Realm::Death) {
            a -= k.opposed_realm;
        }
    }
    // The memory of a broken treaty.
    if minds.opinion(world, me, other).broken {
        a -= k.broken_memory;
    }
    a
}

/// What stands against a friendly answer to `asker` for `judge`: the asker is a neighbour the
/// judge is far ahead of and means to attack, or leads the game.
pub(crate) fn self_interest(world: &World, judge: PlayerId, asker: PlayerId) -> i32 {
    let k = world.levers().diplomacy;
    let mut against = 0;
    if dominates(world, judge, asker, &k) {
        against += k.interest_target;
    }
    if leader_of(world, judge) == Some(asker) {
        against += k.interest_leader;
    }
    against
}

/// The sum of the factors and the self-interest, in the willingness of `judge` toward `asker`.
pub(crate) fn goodwill(
    world: &World,
    minds: &Diplomats,
    judge: PlayerId,
    asker: PlayerId,
    kind: ProposalKind,
) -> i32 {
    let k = world.levers().diplomacy;
    if !k.on_factors {
        return 0;
    }
    let mut g = affinity(world, minds, judge, asker) - self_interest(world, judge, asker);
    if matches!(kind, ProposalKind::Pact | ProposalKind::Alliance) {
        // Two wizards that fear the same leader get on better.
        if let Some(leader) = leader_of(world, judge) {
            if leader != asker && leader_of(world, asker) == Some(leader) {
                g += k.coalition_bonus;
            }
        }
    }
    g
}

/// Whether `me` is far ahead of `other` in army and cities.
fn dominates(world: &World, me: PlayerId, other: PlayerId, k: &DiplomacyLevers) -> bool {
    let scene = Scene::new(world, me);
    let (mine, theirs) = (scene.power(world, me), scene.power(world, other));
    theirs.cities > 0
        && mine.cities as usize >= k.dominant_min_cities
        && mine.army * 100 >= k.dominant_army * theirs.army.max(1)
        && mine.cities * 100 >= k.dominant_cities * theirs.cities
}

/// Whether a trade with `asker` would arm an enemy of `judge`: the asker is at war with it or
/// with one of its allies, or leads the game.
pub(crate) fn arms_enemy(world: &World, judge: PlayerId, asker: PlayerId) -> bool {
    world.levers().diplomacy.on_arms
        && (world.treaty(judge, asker) == Treaty::War
            || world.player_ids().into_iter().any(|p| {
                p != judge
                    && p != asker
                    && world.treaty(judge, p) == Treaty::Alliance
                    && world.treaty(asker, p) == Treaty::War
            })
            || leader_of(world, judge) == Some(asker))
}

/// A proposal `me` makes to `to`, which `to` answers at once when it is an AI. Whether it was made.
pub(crate) fn propose(
    ai: &Ai,
    game: &mut Game,
    events: &mut Vec<Event>,
    to: PlayerId,
    kind: ProposalKind,
) -> bool {
    let me = ai.player;
    if game
        .diplomacy
        .proposals()
        .iter()
        .any(|p| p.from == me && p.to == to)
    {
        return false;
    }
    let made = ai
        .send(
            game,
            Command::Diplomacy(DiplomacyCommand::Propose { from: me, to, kind }),
            events,
        )
        .is_ok();
    if made && game.human() != Some(to) {
        events.extend(crate::settle(game, me, to, &ai.minds()));
    }
    made
}

pub(crate) fn remark(ai: &Ai, game: &mut Game, events: &mut Vec<Event>, to: PlayerId, why: Remark) {
    ai.order(
        game,
        Command::Diplomacy(DiplomacyCommand::Remark {
            from: ai.player,
            to,
            why,
        }),
        events,
    );
}

/// Once a turn, after the answers to what the others have proposed.
pub(crate) fn run(ai: &mut Ai, game: &mut Game, events: &mut Vec<Event>) {
    let me = ai.player;
    {
        let view = PlayerView::new(game, me);
        if view.is_defeated() || view.wizard().is_some_and(|w| w.is_banished()) {
            return;
        }
    }
    let scene = Scene::new(game, me);
    // The enemy comes from the three values (`diplo_b_stance.rs`); what is said to the others comes at
    // the end of the turn (`diplo_b_talk::approach`).
    crate::diplo_b_stance::run(ai, game, events, &scene);
}

/// A gift of gold to `to`, once in `gift_cool` turns, from a treasury that has the gold to spare.
pub(crate) fn gift_gold(
    ai: &Ai,
    game: &mut Game,
    events: &mut Vec<Event>,
    to: PlayerId,
    why: Remark,
) -> bool {
    let me = ai.player;
    let k = game.levers().diplomacy_b;
    let gold = game.player(me).map_or(0, |p| p.treasury().gold.floor());
    if !ai
        .memory
        .get()
        .due(to, crate::memory::Did::Gift, game.round(), k.gift_cool)
        || gold < game.levers().diplomacy.gift_least_gold
    {
        return false;
    }
    let given = ai
        .send(
            game,
            Command::Diplomacy(DiplomacyCommand::GiveGold {
                from: me,
                to,
                amount: game.levers().diplomacy.gift_gold,
            }),
            events,
        )
        .is_ok();
    if given {
        ai.memory
            .put()
            .did(to, crate::memory::Did::Gift, game.round());
        remark(ai, game, events, to, why);
    }
    given
}

/// Whether `me` could get an army to a city of `target`: one a fighter can walk to, or one on another
/// land mass that a ship could land beside, from a port of its own.
pub(crate) fn can_attack(world: &World, me: PlayerId, scene: &Scene, target: PlayerId) -> bool {
    // A city to march on that a unit can reach.
    let reachable = {
        let view = PlayerView::new(world, me);
        let fighter = view
            .my_units()
            .into_iter()
            .find(|&u| crate::view::is_fighter(&view, u));
        fighter.is_some_and(|u| {
            scene
                .cities_of(target)
                .into_iter()
                .any(|c| view.can_reach(&[u], c))
        })
    };
    // Or a city on another land mass that a ship could land beside, from a port of its own.
    let by_sea = !reachable && {
        let view = PlayerView::new(world, me);
        let port = view
            .my_cities()
            .into_iter()
            .any(|(_, p)| crate::view::is_coastal(&view, p));
        port && scene
            .cities_of(target)
            .into_iter()
            .any(|c| crate::naval::landing(&view, c).is_some())
    };
    reachable || by_sea
}

#[cfg(test)]
mod tests;
