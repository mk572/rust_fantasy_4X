//! Class 5, "it fits", of `docs/f4x-client-test-design.md`: a report with a bound.

use std::path::PathBuf;

use crate::gfx::Draw;
use crate::input::Input;

use super::support::{app, frame, OPENERS};

fn overhangs(code: &str) -> Vec<(f32, String)> {
    let mut app = app();
    app.lang_dirs = vec![PathBuf::from(crate::test_app::LANG_CONTENT)];
    if code != "en" {
        app.choose_language(code);
    }
    assert_eq!(app.texts.language(), code, "the language did not switch");
    let (width, _) = crate::frame::window_size();
    let on_the_map: Vec<String> = app
        .game
        .economy()
        .cities()
        .into_iter()
        .map(|(city, ..)| app.city_name(city))
        .collect();
    let mut found = Vec::new();
    for o in OPENERS {
        (o.open)(&mut app);
        for _ in 0..2 {
            for d in frame(&mut app, &Input::default()) {
                if let Draw::Text { text, at, span } = d {
                    if at.0 < 0.0 || at.0 > width || on_the_map.contains(&text) {
                        continue;
                    }
                    let over = (-span.0).max(span.1 - width).max(0.0);
                    if over > 0.0 {
                        found.push((
                            over,
                            format!("{code} {}: {text:?} passes the edge by {over:.0}", o.name),
                        ));
                    }
                }
            }
        }
        app.screen = crate::view::Screen::Map;
        app.modals = Default::default();
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.dedup_by(|a, b| a.1 == b.1);
    found
}

const KNOWN: [(&str, usize); 2] = [("en", 0), ("de", 1)];

#[test]
fn no_line_of_any_language_passes_the_edge_of_the_window_beyond_the_known_ones() {
    let mut report = Vec::new();
    for (code, known) in KNOWN {
        let found = overhangs(code);
        if found.len() > known {
            report.push(format!(
                "{code}: {} lines pass an edge, {known} are known:\n  {}",
                found.len(),
                found
                    .iter()
                    .map(|f| f.1.clone())
                    .collect::<Vec<_>>()
                    .join("\n  ")
            ));
        } else if found.len() < known {
            report.push(format!(
                "{code}: only {} lines pass an edge, lower KNOWN to {}",
                found.len(),
                found.len()
            ));
        }
    }
    assert!(report.is_empty(), "{}", report.join("\n"));
}
