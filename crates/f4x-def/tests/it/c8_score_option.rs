//! The score options of the mods that have them (`docs/game-settings.md` section 5.4).

use f4x_def::settings::row::{changed, rows, Kind};
use f4x_def::settings::score_option::{ChosenOptions, OptionChange};
use f4x_def::settings::{GameSettings, SettingsDef};

fn with_options() -> Vec<SettingsDef> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(f4x_def::testdir::mods_dir()).expect("the mods") {
        let content = entry.expect("an entry").path().join("content");
        let base = f4x_def::testdir::shipped_dir();
        let layers = [content.as_path(), base.as_path()];
        if let Ok(loaded) = f4x_def::load::load_content_layers(&layers) {
            if loaded.settings.offers_score_options() {
                out.push(loaded.settings);
            }
        }
    }
    assert!(!out.is_empty(), "no mod has score options");
    out
}

fn one(num: u8) -> ChosenOptions {
    ChosenOptions::default().with(num)
}

#[test]
fn an_option_changes_the_rows_it_names_as_it_says_and_the_score() {
    for def in with_options() {
        for level in 0..=def.last_level() {
            let plain = GameSettings::for_difficulty(&def, level);
            for option in def.score_options.iter().filter(|o| o.is_built()) {
                let made = def.with_score_options(plain, one(option.num));
                for id in changed(&made, &plain) {
                    assert!(
                        option.changes.contains_key(id),
                        "{} changes {id}",
                        option.num
                    );
                }
                for row in rows() {
                    let Some(change) = option.changes.get(row.id) else {
                        continue;
                    };
                    let (old, new) = ((row.get)(&plain), (row.get)(&made));
                    let Kind::Num { min, max, .. } = row.kind else {
                        continue;
                    };
                    let percent = |p: u32| f64::from(old) * f64::from(p) / 100.0;
                    let wanted = match change {
                        OptionChange::Set(_) => continue,
                        OptionChange::Percent(p) => percent(*p),
                        OptionChange::PercentAtLeast(p, least) => percent(*p).max((*least).into()),
                    };
                    let wanted = wanted.clamp(min.into(), max.into());
                    assert!((f64::from(new) - wanted).abs() <= 0.5, "{}: {new}", row.id);
                }
                let of = option.score_percent.expect("a built option has a score");
                let plain_score = f64::from(plain.scoring.score_percent);
                let wanted = plain_score * f64::from(of) / 100.0;
                assert!((f64::from(def.score_percent(&made)) - wanted).abs() <= 0.5);
            }
        }
    }
}

#[test]
fn choosing_an_option_drops_those_it_excludes_and_a_second_click_drops_it() {
    for def in with_options() {
        for option in def.score_options.iter().filter(|o| o.is_built()) {
            let num = option.num;
            let all = def.score_options.iter().map(|o| o.num);
            let every = all.fold(ChosenOptions::default(), ChosenOptions::with);
            let chosen = def.choose_option(every.without(num), num);
            assert!(chosen.has(num));
            for other in &def.score_options {
                let excluded = def.excluded_by(num).contains(&other.num);
                assert_eq!(chosen.has(other.num), !excluded, "{num} with {}", other.num);
                assert_eq!(excluded, def.excluded_by(other.num).contains(&num));
            }
            assert!(!def.choose_option(chosen, num).has(num));
        }
    }
}

#[test]
fn an_option_that_is_not_built_or_not_offered_does_nothing() {
    for def in with_options() {
        let plain = GameSettings::for_difficulty(&def, 0);
        for num in 0..=u8::MAX {
            if def.score_option(num).is_some_and(|o| o.is_built()) {
                continue;
            }
            assert!(def.choose_option(ChosenOptions::default(), num).is_empty());
            assert_eq!(def.with_score_options(plain, one(num)), plain, "{num}");
        }
    }
}

#[test]
fn the_chosen_options_are_kept_with_the_settings() {
    for def in with_options() {
        let built = def.score_options.iter().filter(|o| o.is_built());
        let chosen = built.fold(ChosenOptions::default(), |c, o| def.choose_option(c, o.num));
        let plain = GameSettings::for_difficulty(&def, 0);
        let made = def.with_score_options(plain, chosen);
        let text = ron::to_string(&made).expect("writes");
        assert_eq!(ron::from_str::<GameSettings>(&text).expect("reads"), made);
    }
}
