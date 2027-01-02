//! Class 9: what a level of difficulty gives to a wizard or takes from it, on every level the version has.

use f4x_core::city::economy::CityEconomy;
use f4x_core::map::{Plane, Position};
use f4x_core::player::PlayerId;
use f4x_core::world::setting::GameSettings;
use f4x_core::world::testutil::Table;
use f4x_def::half_int::HalfInt;

use crate::support::{around, mod_worlds, with_mod};

/// The versions with games of their own.
fn versions() -> std::collections::BTreeSet<&'static str> {
    let games = f4x_core::world::testutil::MOD_FRESH_WORLDS;
    games.iter().map(|g| g.0).collect()
}

/// Every world of every mod on every level: (name, world, the wizard looked at, its first city).
fn games(human: bool, each: impl Fn(&str, &mut Table, PlayerId, hecs::Entity)) {
    let mut seen = 0;
    for m in versions() {
        for (name, mut w) in mod_worlds(m) {
            let (p, other) = (w.wizards()[0], w.wizards()[1]);
            w.set_human(Some(if human { p } else { other }));
            let city = w.economy().cities_of(p)[0].0;
            for level in 0..=w.content().settings.last_level() {
                play_at(&mut w, level);
                each(&format!("{m} {name}, level {level}"), &mut w, p, city);
                seen += 1;
            }
        }
    }
    assert!(seen > 0);
}

fn play_at(w: &mut Table, level: u8) {
    let of = GameSettings::for_difficulty(&w.content().settings, level);
    change(w, |s| {
        s.basic.difficulty = level;
        (s.human, s.ai, s.world) = (of.human, of.ai, of.world);
    });
}

fn change(w: &mut Table, f: impl FnOnce(&mut GameSettings)) {
    w.scenario_change_settings(f);
    w.apply_wizard_settings();
}

/// The city with these settings, and with the same but for one change.
fn pair(
    w: &mut Table,
    city: hecs::Entity,
    f: impl FnOnce(&mut GameSettings),
) -> (CityEconomy, CityEconomy) {
    let with = w.economy().city_economy(city).expect("a city");
    let kept = *w.settings();
    change(w, f);
    let without = w.economy().city_economy(city).expect("a city");
    change(w, |s| *s = kept);
    (with, without)
}

fn cut(amount: HalfInt, percent: u16) -> HalfInt {
    HalfInt::from_int(amount.floor().max(0) * i32::from(percent) / 100)
}

#[test]
fn a_level_takes_its_share_of_what_the_humans_cities_make() {
    games(true, |name, w, _, city| {
        let human = w.settings().human;
        // Trade goods would make gold of the production.
        w.scenario_clear_production(city);
        let (is, plain) = pair(w, city, |s| {
            s.human.production_cut_percent = 0;
            s.human.gold_cut_percent = 0;
            s.human.research_cut_percent = 0;
        });
        let production = plain.production - cut(plain.production, human.production_cut_percent);
        assert_eq!(is.production, production, "{name}: production");
        let research =
            plain.research - plain.research * i32::from(human.research_cut_percent) / 100;
        assert_eq!(is.research, research, "{name}: research");
        let gold = plain.gold - cut(plain.gold, human.gold_cut_percent);
        assert_eq!(is.gold, gold, "{name}: gold");
    });
}

#[test]
fn the_farmers_a_city_needs_make_up_for_the_food_a_level_takes() {
    games(true, |name, w, _, city| {
        let percent = i32::from(w.settings().human.food_cut_percent);
        let (is, plain) = pair(w, city, |s| s.human.food_cut_percent = 0);
        // At the capital, where the distance takes nothing.
        assert_eq!(is.food, plain.food - plain.food.percent(percent), "{name}");
        let least = w.economy().city_min_farmers(city);
        let fed = |f| {
            let e = w.economy().city_economy_with(city, f).expect("a city");
            e.food >= HalfInt::from_int(e.figures as i32)
        };
        assert!(fed(least) || least == is.figures, "{name}: {least} farmers");
        assert!(
            least == 0 || !fed(least - 1),
            "{name}: {least} is the least"
        );
    });
}

#[test]
fn a_level_gives_the_humans_cities_production_and_the_fortress_power() {
    games(true, |name, w, p, city| {
        let human = w.settings().human;
        let (is, plain) = pair(w, city, |s| s.human.city_production = 0);
        let more = i32::from(human.city_production);
        if human.production_cut_percent == 0 {
            assert_eq!(
                is.production,
                plain.production + HalfInt::from_int(more),
                "{name}"
            );
        } else {
            assert_eq!(more, 0, "{name}: a level gives or takes");
        }
        let power = w.income(p).power_base;
        change(w, |s| s.human.fortress_power = 0);
        let without = w.income(p).power_base;
        assert_eq!(
            power,
            without + HalfInt::from_int(human.fortress_power.into()),
            "{name}"
        );
    });
}

#[test]
fn a_level_makes_the_humans_citizens_unhappy_and_no_one_elses() {
    games(true, |name, w, p, city| {
        let rival = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let theirs = w.economy().cities_of(rival)[0].0;
        w.scenario_set_citizens(city, 20);
        let more = i32::from(w.settings().human.unrest_percent);
        let (is, plain) = pair(w, city, |s| s.human.unrest_percent = 0);
        let most = (is.figures as i32 * more + 99) / 100;
        let grown = is.rebels as i32 - plain.rebels as i32;
        assert!(
            (0..=most).contains(&grown),
            "{name}: {grown} more, {most} at most"
        );
        let (a, b) = pair(w, city, |s| s.human.unrest_percent = 100);
        assert!(
            b.rebels > a.rebels || a.rebels == a.figures,
            "{name}: it counts"
        );
        let (a, b) = pair(w, theirs, |s| s.human.unrest_percent = 100);
        assert_eq!(a.rebels, b.rebels, "{name}: not a rival's");
    });
}

#[test]
fn a_computer_wizards_city_has_the_food_and_its_wizard_the_skill_of_the_level() {
    games(false, |name, w, p, city| {
        let ai = w.settings().ai;
        let (is, plain) = pair(w, city, |s| s.ai.city_food = 0);
        let more = HalfInt::from_int(ai.city_food.into()).percent(ai.food_percent.into());
        assert_eq!(is.food, plain.food + more, "{name}");
        let own = w
            .wizard(p)
            .expect("a wizard")
            .casting_skill(&w.content().rules)
            - w.overland_skill_lost(p);
        let more = own * i32::from(ai.skill_more_percent) / 100;
        assert_eq!(w.difficulty_skill(p), more, "{name}");
        let human = w.human().expect("a human");
        assert_eq!(w.difficulty_skill(human), 0, "{name}: the human has none");
    });
}

/// On every level, and with the food of a computer wizard's cities doubled too: not every version has a level
/// that gives any.
#[test]
fn a_computer_wizards_city_with_the_farmers_it_needs_does_not_starve() {
    let judged = std::cell::Cell::new(0);
    games(false, |name, w, _, city| {
        w.scenario_clear_production(city);
        let largest = w.economy().city_economy(city).expect("a city").max_size;
        for times in [1, 2] {
            change(w, |s| s.ai.food_percent *= times);
            for figures in 1..=largest {
                w.scenario_set_citizens(city, figures);
                let eco = w.economy();
                let with = |farmers| eco.city_economy_with(city, farmers).expect("a city");
                let (least, most) = (with(eco.city_min_farmers(city)), with(figures));
                if least.food < HalfInt::from_int(figures as i32) || most.growth_tens < 0 {
                    continue;
                }
                judged.set(judged.get() + 1);
                assert!(
                    least.growth_tens >= 0,
                    "{name}, food {times} times: {figures} citizens with food {:?} change by {} tens",
                    least.food,
                    least.growth_tens
                );
            }
        }
    });
    assert!(judged.get() > 0);
}

#[test]
fn a_rival_of_the_other_plane_grows_faster_in_the_cities_of_its_own_races() {
    let compared = std::cell::Cell::new(0);
    games(false, |name, w, p, city| {
        change(w, |s| s.ai.growth_percent = 100);
        let ai = w.settings().ai;
        let human = w.human().expect("a human");
        let myrran = w.content().rules.config.targets.myrran_retort;
        let home = w.city_position(city).expect("a place");
        let mut of_plane = |plane: Plane| {
            let content = w.shared_content();
            let mut races = content.rules.races.iter();
            let found = races.find(|(_, r)| r.myrror == (plane == Plane::Myrror));
            let race = found.expect("a race of the plane").0;
            let mine = w.economy().cities_of(p);
            let mut known = mine.iter().map(|c| c.0).filter(|&c| c != city);
            let known = known.find(|&c| w.city_race(c) == Some(race));
            if let Some(known) = known {
                return known;
            }
            let taken = |at: &Position| w.economy().city_at(*at).is_some();
            let at = around(w, home).into_iter().find(|at| !taken(at));
            w.scenario_found_city(p, at.expect("a free square"), "Rival", Some(race), 2)
        };
        let cities = [Plane::Arcanus, Plane::Myrror].map(|plane| (plane, of_plane(plane)));
        for (rival, me) in [(true, false), (false, true), (true, true), (false, false)] {
            for (who, has) in [(p, rival), (human, me)] {
                w.cheat_set_retort(who, myrran, has);
            }
            for (plane, city) in cities {
                let want = match (rival, me, plane) {
                    (true, false, Plane::Myrror) => i32::from(ai.myrran_growth),
                    (false, true, Plane::Arcanus) => i32::from(ai.arcanian_growth),
                    _ => 0,
                };
                let (is, plain) = pair(w, city, |s| {
                    (s.ai.myrran_growth, s.ai.arcanian_growth) = (0, 0);
                });
                if plain.growth_tens > 0 {
                    compared.set(compared.get() + 1);
                    let grown = is.growth_tens - plain.growth_tens;
                    // The rate is in tens of people, and administrative skill adds a percent to it.
                    let most = want * 3 / 2 + 10;
                    assert!(
                        (want - 9..=most).contains(&(grown * 10)),
                        "{name}: {grown} for {want}"
                    );
                }
            }
        }
    });
    assert!(compared.get() > 0, "no city grew");
}

#[test]
fn the_cap_of_a_monster_grows_with_the_turn_the_rank_and_the_level() {
    let mut seen = 0;
    for m in versions() {
        let content = with_mod(m);
        let Some(cap) = content.rules.config.threat.clocks.monster_cap else {
            continue;
        };
        for level in 0..=content.settings.last_level() {
            let rank = u32::from(content.settings.rank(level));
            let more = GameSettings::for_difficulty(&content.settings, level)
                .world
                .monster_cap_more_percent;
            for turn in [40, 100, 400] {
                let is = cap.at(turn, rank, more);
                assert!(is <= cap.at(turn + 100, rank, more), "{m}: later is dearer");
                assert!(is <= cap.at(turn, rank + 1, more), "{m}: harder is dearer");
                assert_eq!(
                    cap.at(turn, 0, 0),
                    cap.flat,
                    "{m}: the easiest rank has the flat cap"
                );
                let plain = f64::from(cap.at(turn, rank, 0));
                let want = plain * (100.0 + f64::from(more)) / 100.0;
                assert!((f64::from(is) - want).abs() <= 2.0, "{m}: {is} for {want}");
                seen += 1;
            }
        }
    }
    assert!(seen > 0, "no version caps its monsters");
}
