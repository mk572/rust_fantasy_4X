//! The one test of the values of the settings: they are inside `limits.ron`. What the game does with a value is
//! tested where it does it. The AI and the client have limits and a test of their own.

use std::collections::HashSet;

use f4x_def::content::Content;
use f4x_def::load::limit::{each_number, each_setting, Limits};
use f4x_def::load::load_content_layers;
use f4x_def::settings::{GameSettings, TILE_SANITY_LIMIT};
use f4x_def::testdir::{content_layers_of, mods_dir, shipped, shipped_base};

/// The game with each mod that comes with it; loading one refuses what is outside its limits.
fn with_each_mod() -> Vec<Content> {
    let mods = std::fs::read_dir(mods_dir()).expect("the mods");
    mods.map(|m| m.expect("a mod").path())
        .filter(|m| m.join("content").is_dir())
        .map(|m| {
            let layers = content_layers_of(&m);
            let layers: Vec<_> = layers.iter().map(|d| d.as_path()).collect();
            load_content_layers(&layers).unwrap_or_else(|e| panic!("{}: {e}", m.display()))
        })
        .collect()
}

#[test]
fn every_setting_is_inside_its_limits_and_every_limit_is_about_a_setting() {
    let limits = Limits::shipped();
    let mut ways: HashSet<(&str, String)> = HashSet::new();
    let mods = with_each_mod();
    for c in mods.iter().chain([&**shipped(), &**shipped_base()]) {
        assert_eq!(limits.problems(c), [], "{:?}", c.mods);
        each_setting(c, &mut |file, _, way, _| {
            ways.insert((file, way.to_string()));
        })
        .expect("a content can be walked");
    }
    // The options a game may leave open, which no level of the files sets.
    let mut open = GameSettings::default();
    (open.basic.towers, open.basic.neutral_cities) = (Some(1), Some(1));
    (open.world.nodes_arcanus, open.world.nodes_myrror) = (Some(1), Some(1));
    (open.world.strong_sites, open.world.weak_sites) = (Some(1), Some(1));
    each_number(&open, &mut |way, _| {
        let way = match way.strip_prefix("basic.") {
            Some(choice) => format!("new_game.{choice}"),
            None => format!("levels.{way}"),
        };
        ways.insert(("rules_settings.ron", way));
    })
    .expect("the settings can be walked");

    assert_eq!(limits.idle(&ways), [] as [String; 0]);
    let most_on_a_tile = *GameSettings::range_of::<usize>("rules.max_tile").end();
    assert!(
        2 * most_on_a_tile <= TILE_SANITY_LIMIT,
        "a tower holds twice a square"
    );
}

/// How the limits work, on the settings as they are: whatever the number, a value past either end is found.
#[test]
fn a_number_past_an_end_of_its_limits_is_found_and_named() {
    let c = shipped();
    let mut seen = HashSet::new();
    each_setting(c, &mut |file, at, way, v| {
        if !seen.insert(file) {
            return;
        }
        for (min, max) in [(v + 1.0, v + 2.0), (v - 2.0, v - 1.0)] {
            let row =
                format!("[(files: [{file:?}], fields: [{way:?}], min: {min:?}, max: {max:?})]");
            let found = Limits::parse(&row).expect("a row").problems(c);
            let named = found.iter().any(|i| {
                i.kind == f4x_def::issue::IssueKind::OutOfRange
                    && i.file == file
                    && i.at == at
                    && i.detail[0] == way
            });
            assert!(named, "{file} {at} {way} {v}");
        }
    })
    .expect("a content can be walked");
    assert!(
        !Limits::default().problems(c).is_empty(),
        "a number without limits is told of"
    );
}
