//! Operations beside the main campaign (`docs/ai-design.md` 4): with many idle soldiers a wizard at war
//! marches and lands at several places at once.

use crate::lever::Levered;
use crate::roles::{MusterKind, Role};
use crate::Ai;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::world::Event;
use f4x_master::Seat;

/// What the campaign keeps in `Ai`, for one more operation. While it is worked on it changes places with
/// the campaign, so the targets of all operations stay the same set (`Ai::operations`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Front {
    pub target: Option<Position>,
    pub naval: Option<crate::naval::Plan>,
    pub crossing: Option<Position>,
    pub march_started: u32,
    pub march_target: Option<Position>,
    pub since: u32,
}

impl Ai {
    pub(crate) fn operations(&self) -> Vec<Position> {
        self.campaign
            .into_iter()
            .chain(self.fronts.iter().filter_map(|f| f.target))
            .collect()
    }

    pub(crate) fn landings(&self) -> Vec<crate::naval::Plan> {
        self.naval
            .into_iter()
            .chain(self.fronts.iter().filter_map(|f| f.naval))
            .collect()
    }

    fn trade_places(&mut self, at: usize) {
        let Some(front) = self.fronts.get_mut(at) else {
            return;
        };
        std::mem::swap(&mut self.campaign, &mut front.target);
        std::mem::swap(&mut self.naval, &mut front.naval);
        std::mem::swap(&mut self.crossing, &mut front.crossing);
        std::mem::swap(&mut self.march_started, &mut front.march_started);
        std::mem::swap(&mut self.march_target, &mut front.march_target);
    }
}

/// The soldiers of an operation: the free ones and those that gather for it.
pub(crate) fn pool(view: &PlayerView, target: Option<Position>) -> Vec<hecs::Entity> {
    crate::dispatch::soldiers(view, |roles, s| {
        roles.is_free(s)
            || roles.muster_of(s).is_some_and(|(_, m)| {
                m.kind == MusterKind::Campaign && (target.is_none() || m.objective == target)
            })
    })
}

/// Ends the musters and marches of the campaign kind that belong to no operation.
pub(crate) fn end_strays(ai: &Ai, game: &mut Seat) {
    let live = ai.operations();
    let stray = |to: Option<Position>| to.is_none_or(|t| !live.contains(&t));
    let (musters, marching) = {
        let tasks = ai.tasks(game);
        let musters: Vec<u32> = tasks
            .roles
            .musters()
            .into_iter()
            .filter(|(_, m, _)| m.kind == MusterKind::Campaign && stray(m.objective))
            .map(|(id, ..)| id)
            .collect();
        let marching: Vec<crate::Serial> = tasks
            .roles
            .members(Role::March)
            .into_iter()
            .filter(|&s| stray(tasks.roles.objective_of(s, Role::March)))
            .collect();
        (musters, marching)
    };
    for id in musters {
        ai.write(game).end_muster(id);
    }
    if !marching.is_empty() {
        ai.write(game).release_many(&marching, Role::March);
    }
}

fn stands(view: &PlayerView, target: Position) -> bool {
    let at_war = view.foes_at_war();
    view.city_at(target)
        .and_then(|c| view.city_owner(c))
        .is_some_and(|o| at_war.contains(&o) && crate::attack::may_target(view, o))
}

/// Drops the fronts that are won, at peace again or too old; a stale target is set aside like a campaign's.
fn tidy(ai: &mut Ai, game: &mut Seat) {
    let round = game.round();
    let limit = game.levers().planning.plan_timeout_turns;
    let mut kept = Vec::new();
    for front in std::mem::take(&mut ai.fronts) {
        let Some(target) = front.target else {
            continue;
        };
        if ai.campaign == Some(target) || !stands(&game.view(), target) {
            continue;
        }
        if round.saturating_sub(front.since) >= limit {
            if front.naval.is_some() {
                ai.naval_bad.push(target);
            } else {
                ai.unreachable.push(target);
                ai.unreachable_since = round;
            }
            continue;
        }
        if front.naval.is_some_and(|p| {
            let view = game.view();
            view.city_at(p.port).and_then(|c| view.city_owner(c)) != Some(ai.player)
        }) {
            continue;
        }
        kept.push(front);
    }
    ai.fronts = kept;
}

fn next_front(ai: &Ai, view: &PlayerView, round: u32, capital: Position) -> Option<Front> {
    let mut skip = ai.unreachable.clone();
    skip.extend(ai.operations());
    let mut towns = crate::war_plan::towns(view, &ai.city_memory, round, capital, &skip, None);
    towns.retain(|t| t.war);
    let by_land = crate::war_plan::revise(
        &mut crate::war_plan::WarPlan::default(),
        view,
        &towns,
        capital,
    );
    let front = |target, naval| Front {
        target: Some(target),
        naval,
        since: round,
        ..Front::default()
    };
    by_land.map(|t| front(t, None)).or_else(|| {
        let plan = crate::naval::next_landing(ai, view, round)?;
        Some(front(plan.target, Some(plan)))
    })
}

pub(crate) fn run(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>, capital: Position) {
    tidy(ai, game);
    end_strays(ai, game);
    let levers = game.levers().attack;
    if ai.campaign.is_some() && ai.fronts.len() + 1 < levers.most_fronts {
        let front = {
            let view = game.view();
            let idle = crate::dispatch::soldiers(&view, |roles, s| roles.is_free(s)).len();
            (idle >= levers.front_soldiers)
                .then(|| next_front(ai, &view, game.round(), capital))
                .flatten()
        };
        ai.fronts.extend(front);
    }
    for at in 0..ai.fronts.len() {
        ai.trade_places(at);
        if let Some(target) = ai.campaign {
            let free = pool(&game.view(), Some(target));
            crate::war::march_on(ai, game, events, &free, capital, target);
        }
        ai.trade_places(at);
    }
    ai.fronts.retain(|f| f.target.is_some());
    end_strays(ai, game);
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn, COAST_CITY, P0, P1};
    use f4x_core::world::Command;
    use f4x_def::half_int::HalfInt;
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn at_war_with_two_towns() -> Result<Game, Box<dyn std::error::Error>> {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.make_contact(P0, P1);
        for (town, name) in [(at(4, 4), "North"), (at(8, 10), "South")] {
            let events = w.command(Command::FoundCity {
                owner: P1,
                pos: town,
                name: name.into(),
                race: w.content().rules.races.id_numbered(8 /* high_men */),
                population: 8,
            });
            assert!(
                !events.iter().any(|e| matches!(e, Event::Rejected(_))),
                "{events:?}"
            );
            w.explore(P0, town, HalfInt::from_raw(3));
        }
        w.declare_war(P0, P1);
        w.reveal_map(P0);
        Ok(w)
    }

    fn operations(soldiers: usize) -> Result<(Game, Ai), Box<dyn std::error::Error>> {
        let mut w = at_war_with_two_towns()?;
        for square in [at(5, 9), at(6, 9), at(7, 9), at(6, 8), at(5, 8), at(7, 8)]
            .into_iter()
            .cycle()
            .take(soldiers)
        {
            spawn(&mut w, P0, square, 113 /* high_men_paladins */, 1);
        }
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        crate::war::run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        Ok((w, ai))
    }

    #[test]
    fn many_idle_soldiers_open_a_second_front_and_few_do_not() -> TestResult {
        let levers = crate::testworld::levers().attack;
        let (_, few) = operations(levers.min_march)?;
        assert_eq!(few.operations().len(), 1);
        let (_, many) = operations(levers.front_soldiers + 9)?;
        let targets = many.operations();
        assert!(targets.len() > 1, "{targets:?}");
        assert!(targets.len() <= levers.most_fronts);
        for (i, t) in targets.iter().enumerate() {
            assert!(!targets[..i].contains(t), "each has a target of its own");
        }
        Ok(())
    }

    #[test]
    fn a_front_that_ends_frees_its_own_soldiers_and_no_others() -> TestResult {
        let levers = crate::testworld::levers().attack;
        let (mut w, mut ai) = operations(levers.front_soldiers + 9)?;
        let gone = ai.fronts.first().and_then(|f| f.target).ok_or("a front")?;
        let main = ai.campaign.ok_or("a campaign")?;
        let sent = |ai: &Ai, w: &Game, to: Position| {
            pool(&PlayerView::new(w, P0), Some(to)).len()
                - crate::dispatch::soldiers(&PlayerView::new(w, P0), |r, s| r.is_free(s)).len()
                + ai.tasks(w)
                    .roles
                    .members(Role::March)
                    .into_iter()
                    .filter(|&s| ai.tasks(w).roles.objective_of(s, Role::March) == Some(to))
                    .count()
        };
        let before = sent(&ai, &w, main);
        assert!(before > 0 && sent(&ai, &w, gone) > 0);
        ai.fronts.clear();
        end_strays(&ai, &mut Seat::new(&mut w, P0));
        assert_eq!(sent(&ai, &w, gone), 0);
        assert_eq!(sent(&ai, &w, main), before);
        Ok(())
    }
}
