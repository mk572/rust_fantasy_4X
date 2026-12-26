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
const HUMAN: PlayerId = PlayerId(0);

fn mod_content() -> std::sync::Arc<Content> {
    let content = with_mod("warlord");
    assert!(content.settings.offers_score_options());
    content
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
fn games(
    wanted: impl Fn(&OptionRules) -> bool,
    wizards: &[u8],
    check: impl Fn(&World, &ScoreOption, &str),
) {
    let content = mod_content();
    let options: Vec<_> = (content.settings.score_options.iter())
        .filter(|o| wanted(&o.rules))
        .collect();
    assert!(!options.is_empty(), "no option has the rule");
    for option in options {
        for level in [0, content.settings.last_level()] {
            for &n in wizards {
                for seed in SEEDS {
                    let w = game(&content, level, n, seed, option.num);
                    let of = format!(
                        "option {}, level {level}, seed {seed}, {n} wizards",
                        option.num
                    );
                    check(&w, option, &of);
                }
            }
        }
    }
}

fn computers(w: &World) -> Vec<PlayerId> {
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
    let content = mod_content();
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
