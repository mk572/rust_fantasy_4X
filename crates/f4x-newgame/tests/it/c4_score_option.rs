//! Class 4: what the score options of a mod do to a new game (`docs/game-settings.md` section 5.4).

use std::collections::BTreeSet;

use f4x_core::map::Plane;
use f4x_core::player::PlayerId;
use f4x_core::world::World;
use f4x_def::content::Content;
use f4x_def::settings::score_option::{ChosenOptions, OptionRules, ScoreOption, StartPlanes};
use f4x_def::settings::GameSettings;
use f4x_newgame::setup::{new_game, NewGame};

use crate::support::with_mod;

const SEEDS: std::ops::Range<u64> = 1..5;
pub const HUMAN: PlayerId = PlayerId(0);

/// Every shipped mod that offers score options.
fn mod_contents() -> Vec<(String, std::sync::Arc<Content>)> {
    let mods = std::fs::read_dir(f4x_def::testdir::mods_dir()).expect("the mods");
    let names = mods.filter_map(|d| d.ok()?.file_name().into_string().ok());
    let offering: Vec<_> = (names.filter(|n| f4x_def::testdir::mods_dir().join(n).is_dir()))
        .map(|n| (n.clone(), with_mod(&n)))
        .filter(|(_, c)| c.settings.offers_score_options())
        .collect();
    assert!(!offering.is_empty(), "no mod has score options");
    offering
}

fn game(content: &std::sync::Arc<Content>, level: u8, wizards: u8, seed: u64, num: u8) -> World {
    let mut spec = NewGame::with_wizards(wizards);
    spec.seed = seed;
    let mut settings = GameSettings::for_difficulty(&content.settings, level);
    settings.basic.opponents = wizards - 1;
    let chosen = ChosenOptions::default().with(num);
    spec.settings = content.settings.with_score_options(settings, chosen);
    new_game(content, &spec)
        .unwrap_or_else(|e| panic!("option {num}, level {level}, seed {seed}: {e}"))
        .0
}

/// Every option whose rules say something of a kind, played on an easy and on the hardest level.
pub fn games(
    wanted: impl Fn(&OptionRules) -> bool,
    wizards: &[u8],
    check: impl Fn(&mut World, &ScoreOption, &str),
) {
    let mut played = 0;
    for (name, content) in mod_contents() {
        for option in &content.settings.score_options {
            if !wanted(&option.rules) {
                continue;
            }
            played += 1;
            for level in [0, content.settings.last_level()] {
                for &n in wizards {
                    for seed in SEEDS {
                        let mut w = game(&content, level, n, seed, option.num);
                        let num = option.num;
                        let of = format!(
                            "{name}: option {num}, level {level}, seed {seed}, {n} wizards"
                        );
                        check(&mut w, option, &of);
                    }
                }
            }
        }
    }
    assert!(played > 0, "no option has the rule");
}

pub fn computers(w: &World) -> Vec<PlayerId> {
    w.wizards().into_iter().filter(|&p| p != HUMAN).collect()
}

fn home(w: &World, p: PlayerId) -> Plane {
    let fortress = w.wizard(p).and_then(|w| w.fortress());
    fortress.expect("a fortress").plane
}

#[test]
fn the_wizards_start_on_the_planes_the_option_says() {
    games(
        |r| r.start_planes.is_some(),
        &[2, 5, 8],
        |w, option, of| {
            let others = computers(w);
            let near = others.iter().filter(|&&p| home(w, p) == home(w, HUMAN));
            let (near, all) = (near.count(), others.len());
            match option.rules.start_planes.expect("asked for") {
                StartPlanes::HumanAlone => assert_eq!(near, 0, "{of}"),
                StartPlanes::Together => assert_eq!(near, all, "{of}"),
                StartPlanes::Even => assert!(near.abs_diff(all - near) <= 1, "{of}: {near}"),
                StartPlanes::Inverted => assert!(near * 2 <= all + 1, "{of}: {near} of {all}"),
            }
        },
    );
}

#[test]
fn no_computer_wizard_has_a_race_or_a_temper_that_is_ruled_out() {
    games(
        |r| !r.ai_races_banned.is_empty() || !r.ai_never.is_empty(),
        &[4],
        |w, option, of| {
            for p in computers(w) {
                let wizard = w.wizard(p).expect("a wizard");
                let race = wizard.capital_race().expect("a race");
                let race = w.content().rules.races.get(race).num;
                assert!(
                    !option.rules.ai_races_banned.contains(&race),
                    "{of}: {race}"
                );
                let temper = wizard.personality();
                let ruled_out = option.rules.ai_never.contains(&temper);
                assert!(!ruled_out, "{of}: {temper:?}");
            }
        },
    );
}

#[test]
fn with_every_race_of_a_plane_banned_the_wizards_there_take_one_of_the_other() {
    let content = with_mod("warlord");
    for plane_is_myrror in [false, true] {
        let races = content.rules.races.defs().iter();
        let there: BTreeSet<u16> = races
            .filter(|r| r.myrror == plane_is_myrror)
            .map(|r| r.num)
            .collect();
        let settings = GameSettings::for_difficulty(&content.settings, 0);
        let bans = content.settings.score_options.iter();
        let chosen = bans
            .filter(|o| o.rules.ai_races_banned.iter().any(|n| there.contains(n)))
            .fold(ChosenOptions::default(), |c, o| c.with(o.num));
        for seed in SEEDS {
            let mut spec = NewGame::with_wizards(5);
            spec.seed = seed;
            spec.settings = content.settings.with_score_options(settings, chosen);
            spec.settings.basic.opponents = 4;
            let w = new_game(&content, &spec).expect("a game").0;
            for p in computers(&w) {
                let race = w.wizard(p).and_then(|w| w.capital_race()).expect("a race");
                let race = w.content().rules.races.get(race).num;
                assert!(!there.contains(&race), "seed {seed}: {race}");
            }
        }
    }
}

#[test]
fn with_all_races_but_one_banned_every_computer_wizard_is_of_that_one() {
    let content = with_mod("warlord");
    let bans: Vec<&ScoreOption> = (content.settings.score_options.iter())
        .filter(|o| !o.rules.ai_races_banned.is_empty())
        .collect();
    for race in content.rules.races.defs() {
        let chosen = (bans.iter())
            .filter(|o| !o.rules.ai_races_banned.contains(&race.num))
            .fold(ChosenOptions::default(), |c, o| c.with(o.num));
        assert!(content.leaves_a_race(chosen));
        for level in [0, content.settings.last_level()] {
            let settings = GameSettings::for_difficulty(&content.settings, level);
            let mut spec = NewGame::with_wizards(5);
            spec.seed = u64::from(race.num) + 1;
            spec.settings = content.settings.with_score_options(settings, chosen);
            spec.settings.basic.opponents = 4;
            spec.settings.rules.limit_ai_races = true;
            let w = new_game(&content, &spec).expect("a game").0;
            for p in computers(&w) {
                let is = w.wizard(p).and_then(|w| w.capital_race()).expect("a race");
                assert_eq!(is.num(), race.num, "only {}, level {level}", race.id);
            }
        }
    }
}

#[test]
fn the_human_starts_on_the_largest_land_of_its_plane() {
    games(
        |r| r.human_on_largest_land,
        &[2, 5],
        |w, _, of| {
            let at = w
                .wizard(HUMAN)
                .and_then(|w| w.fortress())
                .expect("a fortress");
            let map = w.map().expect("a map");
            let largest = f4x_newgame::island::largest_land(map, w.content(), at.plane);
            assert!(largest.contains(&(at.x, at.y)), "{of}: {at:?}");
        },
    );
}

#[test]
fn the_spells_of_the_start_are_known_and_cast_and_the_banned_ones_out_of_reach() {
    games(
        |r| !r.spells_cast_at_start.is_empty() || !r.spells_banned.is_empty(),
        &[4],
        |w, option, of| {
            for p in w.wizards() {
                let wizard = w.wizard(p).expect("a wizard");
                for &spell in &option.rules.spells_cast_at_start {
                    assert!(
                        wizard.knows(spell) && w.has_global(p, spell),
                        "{of}: {spell:?}"
                    );
                }
                for &spell in &option.rules.spells_banned {
                    let reach = wizard.knows(spell) || wizard.can_research(spell);
                    assert!(!reach, "{of}: {spell:?}");
                }
            }
        },
    );
}

#[test]
fn the_wish_for_war_rises_against_the_human_and_nobody_else() {
    games(
        |r| r.ai_war_on_human != 0,
        &[3],
        |w, option, of| {
            for p in computers(w) {
                let view = f4x_core::player::view::PlayerView::new(w, p);
                for other in w.wizards().into_iter().filter(|&o| o != p) {
                    let wanted = if other == HUMAN {
                        option.rules.ai_war_on_human
                    } else {
                        0
                    };
                    assert_eq!(view.war_wish_against(other), wanted, "{of}");
                }
            }
        },
    );
}

/// The same game with the option and without.
pub fn beside_plain(
    wanted: impl Fn(&OptionRules) -> bool,
    check: impl Fn(&World, &World, &ScoreOption, &str),
) {
    for (name, content) in mod_contents() {
        for option in &content.settings.score_options {
            if wanted(&option.rules) {
                for seed in SEEDS {
                    let with = game(&content, 0, 4, seed, option.num);
                    let mut spec = NewGame::with_wizards(4);
                    spec.seed = seed;
                    spec.settings = GameSettings::for_difficulty(&content.settings, 0);
                    spec.settings.basic.opponents = 3;
                    let plain = new_game(&content, &spec).expect("a game").0;
                    let of = format!("{name}: option {}, seed {seed}", option.num);
                    check(&with, &plain, option, &of);
                }
            }
        }
    }
}

#[test]
fn an_undeveloped_start_has_less_of_everything() {
    beside_plain(
        |r| r.start_skill_percent.is_some(),
        |with, plain, option, of| {
            let rules = &option.rules;
            let people = |w: &World| {
                let (city, _) = w.economy().cities_of(HUMAN)[0];
                w.city_population(city).figures
            };
            assert_eq!(
                people(with),
                people(plain) - rules.capital_people_less,
                "{of}"
            );
            // The human of the test has no books, so no skill either.
            let skill = |w: &World| -> i32 {
                let points = |p| w.wizard(p).map_or(0, |w| w.skill_points());
                computers(w).into_iter().map(points).sum()
            };
            assert!(skill(with) < skill(plain), "{of}");
            let units = |w: &World| w.units().player_units(HUMAN).len();
            assert!(units(with) <= units(plain), "{of}");
            let power = |w: &World| {
                f4x_core::wizard::magic_income::fortress_power(w.content(), 10, false).floor()
            };
            let percent = i32::from(rules.fortress_power_percent.expect("with the skill"));
            assert_eq!(power(with), power(plain) * percent / 100, "{of}");
        },
    );
}

#[test]
fn a_spell_the_option_changes_costs_its_part_and_has_its_rarity() {
    beside_plain(
        |r| !r.spell_changes.is_empty(),
        |with, plain, option, of| {
            for change in &option.rules.spell_changes {
                let def = |w: &World| w.content().rules.spells.get(change.spell).clone();
                let (new, old) = (def(with), def(plain));
                assert_eq!(
                    new.cost,
                    (old.cost * change.cost_percent.unwrap_or(100)).div_ceil(100),
                    "{of}"
                );
                let research =
                    (old.research_cost * change.research_percent.unwrap_or(100)).div_ceil(100);
                assert_eq!(new.research_cost, research, "{of}");
                assert_eq!(new.rarity, change.rarity.unwrap_or(old.rarity), "{of}");
            }
        },
    );
}

#[test]
fn lairs_hold_more_or_less_as_the_option_says() {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    let sums: RefCell<BTreeMap<String, (i64, i64, u16)>> = RefCell::default();
    beside_plain(
        |r| r.picks_percent.is_some(),
        |with, plain, option, of| {
            let hoard = |w: &World| -> i64 {
                let lairs = w.economy().lairs();
                let picks = |l: &f4x_core::feature::entity::LairInfo| {
                    i64::from(l.spell)
                        + i64::from(l.special)
                        + l.items.iter().map(|&i| i64::from(i)).sum::<i64>()
                };
                lairs.iter().map(picks).sum()
            };
            let mut sums = sums.borrow_mut();
            let sum = sums
                .entry(of.split(", seed").next().unwrap_or(of).to_string())
                .or_default();
            sum.0 += hoard(with);
            sum.1 += hoard(plain);
            sum.2 = option.rules.picks_percent.expect("asked for");
        },
    );
    for (of, (with, plain, percent)) in sums.into_inner() {
        assert_eq!(with > plain, percent > 100, "{of}: {with} and {plain}");
        assert_ne!(with, plain, "{of}");
    }
}
