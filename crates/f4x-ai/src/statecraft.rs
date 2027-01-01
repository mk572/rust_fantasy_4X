//! What AI diplomacy stands on.

use crate::setting::strategy::DiplomacyLevers;

use crate::known;
use crate::lever::Levered;
use f4x_core::diplomacy::{DiplomacyCommand, ProposalKind, Remark, Treaty};
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::rules::{Realm, Stat};
use f4x_core::world::{Command, Event};

use crate::memory::Diplomats;
use crate::Ai;
use f4x_master::Seat;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Power {
    pub military: i32,
    pub army: i32,
    pub cities: i32,
    pub mastery_turns: Option<u32>,
}

impl Power {
    pub(crate) fn score(self) -> i32 {
        self.military
    }
}

pub(crate) struct Scene {
    known: Vec<(PlayerId, f4x_core::map::Position)>,
    pub(crate) mine: Vec<f4x_core::map::Position>,
    pub(crate) others: Vec<PlayerId>,
    strengths: Vec<(PlayerId, f4x_core::world::tally::Strength)>,
}

impl Scene {
    pub(crate) fn new(view: &PlayerView) -> Self {
        let me = view.me();
        let others: Vec<PlayerId> = view.partners();
        let strengths = others
            .iter()
            .copied()
            .chain(std::iter::once(me))
            .filter_map(|p| Some((p, view.strength_of(p)?)))
            .collect();
        Self {
            known: view
                .known_cities()
                .into_iter()
                .map(|(_, owner, pos)| (owner, pos))
                .collect(),
            mine: view.my_cities().into_iter().map(|(_, pos)| pos).collect(),
            others,
            strengths,
        }
    }

    pub(crate) fn of(view: &PlayerView, who: PlayerId) -> Self {
        let mut scene = Self::new(view);
        let me = view.me();
        if who == me {
            return scene;
        }
        let mine = scene.cities_of(who);
        scene.known.retain(|(owner, _)| *owner != who);
        scene.known.extend(scene.mine.iter().map(|&pos| (me, pos)));
        scene.mine = mine;
        scene.others.retain(|&p| p != who);
        scene.others.push(me);
        scene
    }

    pub(crate) fn power(&self, who: PlayerId) -> Power {
        let s = self
            .strengths
            .iter()
            .find(|(p, _)| *p == who)
            .map_or_else(Default::default, |&(_, s)| s);
        Power {
            military: s.military().round() as i32,
            army: s.army().round() as i32,
            cities: s.cities as i32,
            mastery_turns: s.mastery_turns,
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

pub(crate) fn leader_of(view: &PlayerView, observer: PlayerId) -> Option<PlayerId> {
    let k = view.levers().diplomacy;
    if let Some((caster, _)) = view
        .rival_mastery_casters()
        .into_iter()
        .find(|&(p, _)| p != observer && view.knows(p))
    {
        return Some(caster);
    }
    let scene = Scene::new(view);
    let mut players: Vec<PlayerId> = scene.others.clone();
    for p in [view.me(), observer] {
        if !players.contains(&p) {
            players.push(p);
        }
    }
    let powers: Vec<(Power, PlayerId)> = players.into_iter().map(|p| (scene.power(p), p)).collect();
    let leader = mastery_leader(&powers, &k).or_else(|| military_leader(&powers, &k))?;
    (leader != observer).then_some(leader)
}

fn mastery_leader(powers: &[(Power, PlayerId)], k: &DiplomacyLevers) -> Option<PlayerId> {
    let mut turns: Vec<(u32, PlayerId)> = powers
        .iter()
        .filter_map(|&(p, who)| p.mastery_turns.map(|t| (t, who)))
        .collect();
    turns.sort_by_key(|&(t, p)| (t, p.0));
    let &(best, leader) = turns.first()?;
    let far = turns.get(1).is_none_or(|&(second, _)| {
        i64::from(second) * 100 >= i64::from(k.mastery_margin) * i64::from(best.max(1))
    });
    (best <= k.mastery_near && far).then_some(leader)
}

fn military_leader(powers: &[(Power, PlayerId)], k: &DiplomacyLevers) -> Option<PlayerId> {
    let mut scores: Vec<(i32, PlayerId)> =
        powers.iter().map(|&(p, who)| (p.score(), who)).collect();
    scores.sort_by_key(|&(s, p)| (std::cmp::Reverse(s), p.0));
    let &(best, leader) = scores.first()?;
    let second = scores.get(1).map_or(0, |&(s, _)| s);
    (best * 100 >= k.leader_margin * second.max(1)).then_some(leader)
}

pub(crate) fn affinity(view: &PlayerView, minds: &Diplomats, me: PlayerId, other: PlayerId) -> i32 {
    let k = view.levers().diplomacy;
    let mut a = 0;
    if let Some(w) = view.mirror(other) {
        a += (w.fame() / k.fame_per_point).clamp(0, k.fame_cap);
        if w.retort_stat(Stat::DiplomacyGainPercent, 100) > 100 {
            a += k.charismatic;
        }
    }
    if let (Some(x), Some(y)) = (known::race(view, me), known::race(view, other)) {
        if x == y {
            a += k.same_race;
        }
    }
    if let (Some(x), Some(y)) = (view.mirror(me), view.mirror(other)) {
        let (mine, theirs) = (x.books(), y.books());
        let shared = mine
            .iter()
            .filter(|(r, n)| {
                **n >= k.shared_books && theirs.get(r).is_some_and(|m| *m >= k.shared_books)
            })
            .count() as i32;
        a += (shared * k.shared_realm).min(k.shared_cap);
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
    if minds.opinion(view, me, other).broken {
        a -= k.broken_memory;
    }
    a
}

pub(crate) fn self_interest(view: &PlayerView, judge: PlayerId, asker: PlayerId) -> i32 {
    let k = view.levers().diplomacy;
    let mut against = 0;
    if dominates(view, judge, asker, &k) {
        against += k.interest_target;
    }
    if leader_of(view, judge) == Some(asker) {
        against += k.interest_leader;
    }
    against
}

pub(crate) fn goodwill(
    view: &PlayerView,
    minds: &Diplomats,
    judge: PlayerId,
    asker: PlayerId,
    kind: ProposalKind,
) -> i32 {
    let k = view.levers().diplomacy;
    if !k.on_factors {
        return 0;
    }
    let mut g = affinity(view, minds, judge, asker) - self_interest(view, judge, asker);
    if matches!(kind, ProposalKind::Pact | ProposalKind::Alliance) {
        if let Some(leader) = leader_of(view, judge) {
            if leader != asker && leader_of(view, asker) == Some(leader) {
                g += k.coalition_bonus;
            }
        }
    }
    g
}

fn dominates(view: &PlayerView, me: PlayerId, other: PlayerId, k: &DiplomacyLevers) -> bool {
    let scene = Scene::new(view);
    let (mine, theirs) = (scene.power(me), scene.power(other));
    theirs.cities > 0
        && mine.cities as usize >= k.dominant_min_cities
        && mine.military * 100 >= k.dominant_military * theirs.military.max(1)
}

pub(crate) fn arms_enemy(view: &PlayerView, judge: PlayerId, asker: PlayerId) -> bool {
    view.levers().diplomacy.on_arms
        && (known::treaty(view, judge, asker) == Treaty::War
            || known::players(view).into_iter().any(|p| {
                p != judge
                    && p != asker
                    && known::treaty(view, judge, p) == Treaty::Alliance
                    && known::treaty(view, asker, p) == Treaty::War
            })
            || leader_of(view, judge) == Some(asker))
}

pub(crate) fn propose(
    ai: &Ai,
    game: &mut Seat,
    events: &mut Vec<Event>,
    to: PlayerId,
    kind: ProposalKind,
) -> bool {
    let me = ai.player;
    if game.view().my_proposals().iter().any(|p| p.to == to) {
        return false;
    }
    let made = ai
        .send(
            game,
            Command::Diplomacy(DiplomacyCommand::Propose { from: me, to, kind }),
            events,
        )
        .is_ok();
    if made {
        crate::trade::pick_for(ai, game, events, to, kind, true);
    }
    made
}

pub(crate) fn remark(ai: &Ai, game: &mut Seat, events: &mut Vec<Event>, to: PlayerId, why: Remark) {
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

pub(crate) fn run(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    {
        let view = game.view();
        if view.is_defeated() || view.wizard().is_some_and(|w| w.is_banished()) {
            return;
        }
    }
    let scene = Scene::new(&game.view());
    crate::diplo_b_stance::run(ai, game, events, &scene);
}

pub(crate) fn gift_gold(
    ai: &Ai,
    game: &mut Seat,
    events: &mut Vec<Event>,
    to: PlayerId,
    why: Remark,
) -> bool {
    let me = ai.player;
    let k = game.levers().diplomacy_b;
    let gold = game.view().treasury().gold.floor();
    if !ai.memory.get().due(
        to,
        crate::memory::Did::Gift,
        game.view().round(),
        k.gift_cool,
    ) || gold < game.levers().diplomacy.gift_least_gold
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
            .did(to, crate::memory::Did::Gift, game.view().round());
        remark(ai, game, events, to, why);
    }
    given
}

pub(crate) fn can_attack(view: &PlayerView, me: PlayerId, scene: &Scene, target: PlayerId) -> bool {
    debug_assert_eq!(me, view.me(), "its own army");
    let reachable = {
        let fighter = view
            .my_units()
            .into_iter()
            .find(|&u| crate::view::is_fighter(view, u));
        fighter.is_some_and(|u| {
            scene
                .cities_of(target)
                .into_iter()
                .any(|c| view.can_reach(&[u], c))
        })
    };
    let by_sea = !reachable && {
        let port = view
            .my_cities()
            .into_iter()
            .any(|(_, p)| crate::view::is_coastal(view, p));
        port && scene
            .cities_of(target)
            .into_iter()
            .any(|c| crate::naval::landing(view, c).is_some())
    };
    reachable || by_sea
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests;
