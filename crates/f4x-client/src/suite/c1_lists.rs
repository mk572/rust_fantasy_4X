//! Class 1 (`docs/f4x-client-test-design.md`), the two list screens that were found weak by a
//! mutation pass (`docs/testing.md`): the language box and the hall of fame.

use super::support::{app, frame};
use crate::gfx::Draw;
use crate::hall_of_fame::{self, Entry};
use crate::input::Input;
use crate::view::Screen;
use f4x_def::testdir::TestDir;
use macroquad::prelude::{KeyCode, MouseButton};

type Line = (String, (f32, f32), (f32, f32));

fn lines(draws: &[Draw]) -> Vec<Line> {
    draws
        .iter()
        .filter_map(|d| match d {
            Draw::Text { text, at, span } => Some((text.clone(), *at, *span)),
            _ => None,
        })
        .collect()
}

fn find<'a>(lines: &'a [Line], text: &str) -> &'a Line {
    lines.iter().find(|l| l.0 == text).unwrap_or_else(|| {
        panic!(
            "{text:?} was not drawn; drawn: {:?}",
            lines.iter().map(|l| &l.0).collect::<Vec<_>>()
        )
    })
}

fn click_on(line: &Line) -> Input {
    let (x, y) = (line.2 .0 + 3.0, line.1 .1 - 4.0);
    let mut click = Input::click(MouseButton::Left, x, y);
    click.mouse = (x, y);
    click
}

fn app_with_languages() -> crate::view::App {
    let mut app = app();
    app.lang_dirs =
        vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../f4x-lang/content")];
    app
}

fn language_names(app: &crate::view::App) -> Vec<(String, String)> {
    let layers = app.lang_layers();
    let refs: Vec<&std::path::Path> = layers.iter().map(|p| p.as_path()).collect();
    crate::language::installed(&refs)
        .into_iter()
        .map(|l| (l.code, l.name))
        .collect()
}

#[test]
fn a_click_on_a_language_switches_to_it_and_closes_the_box() {
    let mut app = app_with_languages();
    let all = language_names(&app);
    assert!(
        all.len() >= 2,
        "the shipped game has two languages at least"
    );
    for (code, name) in all.iter().chain(all.iter().rev()) {
        app.open_language_list();
        let drawn = lines(&frame(&mut app, &Input::default()));
        let row = find(&drawn, name).clone();
        frame(&mut app, &click_on(&row));
        assert_eq!(
            app.texts.language(),
            code,
            "a click on {name:?} chose another language"
        );
        assert!(
            !app.modals.has("language"),
            "the box stays open after a choice"
        );
    }
}

#[test]
fn the_rows_of_the_language_box_are_in_order_one_line_apart_and_inside_the_window() {
    let mut app = app_with_languages();
    app.open_language_list();
    let drawn = lines(&frame(&mut app, &Input::default()));
    let rows: Vec<&Line> = language_names(&app)
        .iter()
        .map(|(_, name)| find(&drawn, name))
        .collect();
    let step = rows[1].1 .1 - rows[0].1 .1;
    assert!(step > 0.0);
    for pair in rows.windows(2) {
        assert!(
            (pair[1].1 .1 - pair[0].1 .1 - step).abs() < 0.01,
            "uneven rows"
        );
        assert!(
            (pair[1].1 .0 - pair[0].1 .0).abs() < 0.01,
            "rows not in a column"
        );
    }
    let (w, h) = crate::frame::window_size();
    assert!(rows
        .iter()
        .all(|r| r.2 .0 >= 0.0 && r.2 .1 <= w && r.1 .1 <= h));
}

#[test]
fn escape_and_the_cancel_button_close_the_language_box_and_change_nothing() {
    let mut app = app_with_languages();
    let before = app.texts.language().to_string();
    for how in ["escape", "cancel"] {
        app.open_language_list();
        let drawn = lines(&frame(&mut app, &Input::default()));
        let input = if how == "escape" {
            Input::key(KeyCode::Escape)
        } else {
            click_on(find(&drawn, &app.text("ui.cancel")))
        };
        frame(&mut app, &input);
        assert!(!app.modals.has("language"), "{how} left the box open");
        assert_eq!(app.texts.language(), before, "{how} changed the language");
    }
    app.open_language_list();
    frame(&mut app, &Input::default());
    assert!(app.modals.has("language"), "a quiet frame closed the box");
}

fn hall_app(scores: &[i32]) -> (crate::view::App, Vec<Entry>, TestDir) {
    let dir = TestDir::new("client-hall-screen");
    let mut app = app();
    app.player_dir = dir.to_path_buf();
    let table: Vec<Entry> = scores
        .iter()
        .enumerate()
        .map(|(i, &score)| Entry {
            name: format!("Zyx{i}"),
            race: "Elves".into(),
            score,
        })
        .collect();
    std::fs::create_dir_all(dir.join("saves")).expect("saves folder");
    hall_of_fame::save(&dir.join(hall_of_fame::FILE), &table).expect("saved");
    app.open_hall_of_fame();
    (app, table, dir)
}

#[test]
fn the_hall_of_fame_shows_rank_name_score_and_share_in_that_order_a_row_apart() {
    let (mut app, table, _dir) = hall_app(&[7000, 5000, 3000, 1000]);
    assert_eq!(app.screen, Screen::HallOfFame);
    let drawn = lines(&frame(&mut app, &Input::default()));
    let master = app.text("hall.master");
    let mut ys = Vec::new();
    for (i, e) in table.iter().enumerate() {
        let who = drawn
            .iter()
            .find(|l| l.0.contains(&e.name))
            .unwrap_or_else(|| panic!("{} is not shown", e.name));
        let score = find(&drawn, &e.score.to_string());
        let share = find(
            &drawn,
            &format!(
                "({}%)",
                hall_of_fame::percent(e.score, &app.game.content().rules.config.score)
            ),
        );
        let rank = drawn
            .iter()
            .find(|l| (l.1 .1 - who.1 .1).abs() < 0.01 && l.1 .0 < who.1 .0)
            .expect("a rank on the row");
        assert_eq!(
            rank.0 == master,
            i == 0,
            "only the first row is the master: {}",
            rank.0
        );
        if i > 0 {
            let want = app.text_with("hall.rank", &crate::text::Args::new().count("n", i + 1));
            assert_eq!(rank.0, want, "row {i} has the wrong rank");
        }
        let (width, _) = crate::frame::window_size();
        assert!(share.2 .1 <= width, "the share is off the right edge");
        assert!(rank.2 .1 <= who.1 .0, "the rank runs into the name");
        assert!(who.2 .1 < score.2 .0, "the name runs into the score");
        assert!(
            score.2 .1 < share.2 .1,
            "the share is not right of the score"
        );
        assert!((score.1 .1 - who.1 .1).abs() < 0.01 && (share.1 .1 - who.1 .1).abs() < 0.01);
        ys.push(who.1 .1);
    }
    let step = ys[1] - ys[0];
    assert!(step > 0.0, "rows go up the page");
    assert!(
        ys.windows(2).all(|p| (p[1] - p[0] - step).abs() < 0.01),
        "uneven rows: {ys:?}"
    );
}

#[test]
fn each_of_escape_enter_and_a_click_leaves_the_hall_of_fame_and_a_quiet_frame_does_not() {
    for how in 0..4 {
        let (mut app, _, _dir) = hall_app(&[100]);
        let input = match how {
            0 => Input::key(KeyCode::Escape),
            1 => Input::key(KeyCode::Enter),
            2 => Input::click(MouseButton::Left, 10.0, 10.0),
            _ => Input::default(),
        };
        frame(&mut app, &input);
        let left = app.screen != Screen::HallOfFame;
        assert_eq!(left, how < 3, "input {how}: screen is now {:?}", app.screen);
    }
}

#[test]
fn the_test_table_of_the_hall_of_fame_fills_every_row() {
    let mut app = app();
    app.open_test_hall_of_fame();
    assert_eq!(app.screen, Screen::HallOfFame);
    let drawn = lines(&frame(&mut app, &Input::default()));
    let first = format!(
        "({}%)",
        hall_of_fame::percent(7400, &app.game.content().rules.config.score)
    );
    assert!(
        drawn.iter().any(|l| l.0 == first && !l.0.is_empty()),
        "the best score is not shown"
    );
    assert!(
        drawn
            .iter()
            .filter(|l| l.0.starts_with('(') && l.0.ends_with("%)"))
            .count()
            >= hall_of_fame::SCORES
    );
}

#[test]
fn the_notes_of_the_start_menu_stand_above_its_entries() {
    let mut app = app();
    app.open_main_menu();
    for (can_continue, message) in [(false, ""), (true, ""), (false, "word "), (true, "word ")] {
        app.menu.can_continue = can_continue;
        app.menu.sandbox = true;
        app.menu.message = message.repeat(60);
        let note = if message.is_empty() {
            app.text("menu.sandbox")
        } else {
            app.menu.message.clone()
        };
        let drawn = lines(&frame(&mut app, &Input::default()));
        let first = if can_continue {
            "menu.continue"
        } else {
            "menu.new_game"
        };
        let entry = find(&drawn, &app.text(first)).1 .1;
        let heights: Vec<f32> = (drawn.iter())
            .filter(|l| l.0.contains(' ') && note.contains(l.0.trim()))
            .map(|l| l.1 .1)
            .collect();
        assert!(heights.len() > 1, "the note was not drawn: {drawn:?}");
        assert!(
            heights.iter().all(|y| *y > 0.0 && *y < entry),
            "the note runs into the entries: {heights:?}, {entry}"
        );
    }
}
