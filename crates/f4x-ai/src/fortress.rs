//! Move Fortress and Summoning Circle (`docs/archive/ai-design.md` 18).

use f4x_core::map::{Plane, Position};
use f4x_core::player::view::PlayerView;
use f4x_core::rules::exec::Target;
use f4x_def::rules::{RaceId, SpellId, Stat};

use crate::lever::Levered;
use crate::view::{distance, garrison_wanted, is_fighter};

fn quiet_cities(view: &PlayerView) -> Vec<(hecs::Entity, Position)> {
    let radius = view.levers().shared.near_city_radius;
    view.my_cities()
        .into_iter()
        .filter(|&(c, p)| {
            view.city_economy(c).is_some_and(|e| e.figures > 0)
                && view.foes_near(p, radius).is_empty()
        })
        .collect()
}

fn summons_soldiers(view: &PlayerView) -> bool {
    let rules = &view.content().rules;
    view.wizard().is_some_and(|w| {
        w.known().into_iter().any(|s| {
            let def = view.spell(s);
            crate::wizardry::kind(rules, def) == crate::wizardry::Kind::Summon
                && !crate::wizardry::summons_melder(view, def)
        })
    })
}

pub(crate) fn circle_target(
    view: &PlayerView,
    campaign: Option<Position>,
    spell: SpellId,
) -> Option<Target> {
    let circles = view.wizard()?.summon_circles();
    let city = match campaign {
        Some(goal) => {
            if !summons_soldiers(view) {
                return None;
            }
            let held = circles
                .iter()
                .filter_map(|&c| distance(view, c, goal))
                .min();
            let (near, _, city) = quiet_cities(view)
                .into_iter()
                .filter(|(_, p)| !circles.contains(p))
                .filter_map(|(c, p)| Some((distance(view, p, goal)?, view.serial_of(c), c)))
                .min_by_key(|&(d, serial, _)| (d, serial))?;
            held.is_none_or(|held| held >= near + view.levers().magic.circle_gain)
                .then_some(city)?
        }
        None => {
            let home = view.fortress()?;
            if !view.foes_at_war().is_empty() || circles.contains(&home) {
                return None;
            }
            view.city_at(home)?
        }
    };
    Some(Target::City(city)).filter(|&t| view.can_aim(spell, Some(t)))
}

fn racial_unrest(view: &PlayerView, capital: Option<RaceId>) -> i32 {
    let config = &view.content().rules.config;
    view.my_cities()
        .into_iter()
        .filter_map(|(c, _)| {
            let people = view.city_economy(c)?.figures as i32;
            let feeling = config.unrest_between(capital?.num(), view.city_race(c)?.num())?;
            Some(people * i32::from(feeling))
        })
        .sum()
}

fn range_cost(view: &PlayerView, from: Position, goal: Position) -> i32 {
    let rules = &view.content().rules;
    f4x_battle::battlemagic::caster::range_percent(
        &rules.config.casting_range,
        distance(view, from, goal),
        |d| {
            view.wizard()
                .map_or(d, |w| w.stat(rules, Stat::CastingDistance, d))
        },
    )
}

pub(crate) fn move_target(
    view: &PlayerView,
    campaign: Option<Position>,
    spell: SpellId,
) -> Option<Target> {
    let magic = view.levers().magic;
    let here = view.fortress()?;
    let capital = view.wizard()?.capital_race();
    let unrest = racial_unrest(view, capital);
    let cost = |from| campaign.map_or(0, |goal| range_cost(view, from, goal));
    let held_cost = cost(here);
    let war = view.foes_at_war();
    let front: Vec<Position> = view
        .known_cities()
        .into_iter()
        .filter(|(_, owner, _)| war.contains(owner))
        .map(|(_, _, p)| p)
        .collect();
    quiet_cities(view)
        .into_iter()
        .filter(|&(c, p)| {
            let guards = view
                .garrison(p)
                .into_iter()
                .filter(|&u| is_fighter(view, u))
                .count();
            p != here
                && view
                    .city_economy(c)
                    .is_some_and(|e| e.figures >= magic.fortress_size)
                && guards >= garrison_wanted(view, p).max(view.levers().garrison.garrison_fortress)
                && front
                    .iter()
                    .all(|&f| distance(view, p, f).is_none_or(|d| d > magic.fortress_front))
        })
        .filter_map(|(c, p)| {
            let race = view.city_race(c).or(capital);
            let calm = (unrest - racial_unrest(view, race)) / 10;
            let cheaper = held_cost - cost(p);
            let leaves_myrror = here.plane == Plane::Myrror && p.plane != here.plane;
            let for_calm = calm >= magic.fortress_calm && cheaper >= 0 && !leaves_myrror;
            let for_range = cheaper >= magic.fortress_range_gain && calm >= 0;
            (for_calm || for_range).then_some((calm, cheaper, c))
        })
        .max_by_key(|&(calm, cheaper, c)| (calm, cheaper, std::cmp::Reverse(view.serial_of(c))))
        .map(|(.., c)| Target::City(c))
        .filter(|&t| view.can_aim(spell, Some(t)))
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, shipped, spawn, COAST_CITY, P0, P1};
    use f4x_core::diplomacy::DiplomacyCommand;
    use f4x_core::wizard::entity::CapitalRace;
    use f4x_core::wizard::fortress::{Fortress, SummonAt};
    use f4x_core::world::Command;
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    const FAR: (u32, u32) = (35, 10);
    const NEAR: (u32, u32) = (3, 3);

    fn spell(id: u16) -> Result<SpellId, String> {
        shipped()
            .rules
            .spells
            .id_numbered(id)
            .ok_or_else(|| format!("no spell {id}"))
    }

    fn two_cities(
        race: RaceId,
        square: (u32, u32),
        seat: (u32, u32),
        number: u16,
    ) -> Result<(Game, SpellId), Box<dyn std::error::Error>> {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let events = w.command(Command::FoundCity {
            owner: P0,
            pos: at(square.0, square.1),
            name: "Second".into(),
            race: Some(race),
            population: 8,
        });
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, f4x_core::world::Event::Rejected(_))),
            "{events:?}"
        );
        let id = spell(number)?;
        w.cheat_learn_spell(P0, id);
        w.reveal_map(P0);
        let mut wizard = w.wizard_mut(P0).ok_or("player 0 is a wizard")?;
        wizard.put(Some(Fortress(at(seat.0, seat.1))));
        wizard.put(Some(SummonAt(vec![at(seat.0, seat.1)])));
        Ok((w, id))
    }

    fn guard(w: &mut Game, square: (u32, u32)) {
        let n = f4x_ai::setting::of(shipped())
            .strategy
            .garrison
            .garrison_fortress
            .max(
                f4x_ai::setting::of(shipped())
                    .strategy
                    .garrison
                    .garrison_city,
            );
        spawn(
            w,
            P0,
            at(square.0, square.1),
            104, /* high_men_spearmen */
            n + 2,
        );
    }

    fn city(w: &Game, square: (u32, u32)) -> Result<Target, &'static str> {
        w.economy()
            .city_at(at(square.0, square.1))
            .map(Target::City)
            .ok_or("a city")
    }

    #[test]
    fn the_fortress_moves_to_a_race_the_empire_likes_better() -> TestResult {
        let rules = &shipped().rules;
        let high_men = rules
            .races
            .id_numbered(8 /* high_men */)
            .ok_or("high men")?;
        let feeling = |x: RaceId| {
            (rules.config.unrest_between(x.num(), high_men.num())).expect("the table has the pair")
        };
        let capital = rules
            .races
            .iter()
            .map(|(id, _)| id)
            .find(|&a| feeling(a) >= feeling(high_men) + 2)
            .ok_or("a race high men dislike")?;
        let (mut w, fortress) =
            two_cities(high_men, NEAR, COAST_CITY, 27 /* move_fortress */)?;
        let capital_is = |w: &mut Game, race| -> TestResult {
            w.wizard_mut(P0)
                .ok_or("player 0 is a wizard")?
                .put(Some(CapitalRace(Some(race))));
            Ok(())
        };
        capital_is(&mut w, capital)?;
        let aim = |w: &Game| move_target(&PlayerView::new(w, P0), None, fortress);
        assert_eq!(aim(&w), None, "no garrison to hold the seat");
        guard(&mut w, NEAR);
        assert_eq!(aim(&w), Some(city(&w, NEAR)?));
        capital_is(&mut w, high_men)?;
        assert_eq!(aim(&w), None, "nothing to gain");
        Ok(())
    }

    #[test]
    fn the_fortress_moves_nearer_the_war_unless_distance_costs_the_wizard_nothing() -> TestResult {
        let high_men = shipped()
            .rules
            .races
            .id_numbered(8 /* high_men */)
            .ok_or("high men")?;
        let (mut w, fortress) = two_cities(high_men, FAR, FAR, 27 /* move_fortress */)?;
        guard(&mut w, COAST_CITY);
        let front = Some(at(COAST_CITY.0, COAST_CITY.1 + 1));
        let aim = |w: &Game, goal| move_target(&PlayerView::new(w, P0), goal, fortress);
        assert_eq!(aim(&w, None), None, "no campaign");
        assert_eq!(aim(&w, front), Some(city(&w, COAST_CITY)?));
        let channeler = shipped()
            .rules
            .retorts
            .id_numbered(8 /* channeler */)
            .ok_or("channeler")?;
        w.cheat_set_retort(P0, channeler, true);
        assert_eq!(aim(&w, front), None, "a channeler casts anywhere alike");
        Ok(())
    }

    #[test]
    fn the_circle_goes_toward_the_campaign_and_home_again_in_peace() -> TestResult {
        let high_men = shipped()
            .rules
            .races
            .id_numbered(8 /* high_men */)
            .ok_or("high men")?;
        let (mut w, circle) = two_cities(high_men, FAR, FAR, 202 /* summoning_circle */)?;
        let goal = Some(at(COAST_CITY.0, COAST_CITY.1 + 1));
        let aim = |w: &Game, goal| circle_target(&PlayerView::new(w, P0), goal, circle);
        assert_eq!(aim(&w, goal), None, "nothing to summon");
        w.cheat_learn_spell(P0, spell(5 /* war_bears */)?);
        assert_eq!(aim(&w, goal), Some(city(&w, COAST_CITY)?));
        assert_eq!(aim(&w, None), None, "it is at the fortress");
        w.wizard_mut(P0)
            .ok_or("player 0 is a wizard")?
            .put(Some(SummonAt(vec![at(COAST_CITY.0, COAST_CITY.1)])));
        assert_eq!(aim(&w, goal), None, "it is near enough");
        assert_eq!(aim(&w, None), Some(city(&w, FAR)?), "peace: back home");
        w.make_contact(P0, P1);
        w.command(Command::Diplomacy(DiplomacyCommand::DeclareWar {
            player: P0,
            on: P1,
        }));
        assert_eq!(aim(&w, None), None, "at war it stays");
        Ok(())
    }
}
