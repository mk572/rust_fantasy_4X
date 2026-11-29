//! The Settings screen: the original's `Settings_Screen`, a page of check boxes in
//! four groups (Sound and Music, Messages, Combat, Display) reached from the save slots.
//! Pictures: `load` entries 11 (background), 4 (OK) and 13 to 20 (check boxes). A click on a
//! row flips its switch; OK, O or Escape leave, and the preferences are written either way.
//!
//! Tests: below. Which switch a click flips is `clicked_switch`, what a press on a slider sets is
//! `volume_at`, what leaves the screen is `leaves`; the drawing is left to the screenshots.

use crate::font::{Ink, Style};
use crate::font_ramp;
use crate::input::Input;
use crate::page::Page;
use crate::text::Args;
use macroquad::prelude::*;

use crate::frame::Layout;
use crate::preferences::{Pref, FILE};
use crate::ui::{self, GOLD};
use crate::view::{App, Screen};

/// Where a switch sits. Left column x=31, right column x=192; the label starts 16 pixels right of
/// the box and 2 below its top.
const ROWS: &[(Pref, f32, f32)] = &[
    (Pref::SoundEffects, 31.0, 52.0),
    (Pref::BackgroundMusic, 31.0, 63.0),
    (Pref::EventMusic, 31.0, 74.0),
    (Pref::CitySpellEvents, 31.0, 101.0),
    (Pref::OverlandSpellEvents, 31.0, 112.0),
    (Pref::SummoningEvents, 31.0, 123.0),
    (Pref::EndOfTurnSummary, 31.0, 134.0),
    (Pref::RazeCity, 31.0, 145.0),
    (Pref::PlayIntro, 31.0, 154.0),
    (Pref::RandomEvents, 31.0, 163.0),
    (Pref::EndOfTurnWait, 31.0, 174.0),
    (Pref::StrategicCombatOnly, 192.0, 52.0),
    (Pref::AutoUnitInformation, 192.0, 63.0),
    (Pref::EnemyMoves, 192.0, 88.0),
    (Pref::EnemySpells, 192.0, 97.0),
    (Pref::SpellAnimations, 192.0, 106.0),
    (Pref::ExpandingHelp, 192.0, 115.0),
    (Pref::LeftClickMoves, 192.0, 124.0),
    (Pref::DimBehindBoxes, 192.0, 133.0),
    (Pref::EdgeScrolling, 192.0, 142.0),
    (Pref::OpenFinishedCities, 192.0, 151.0),
    (Pref::CityBorders, 192.0, 160.0),
];

pub(crate) fn help_topic(pref: Pref) -> u16 {
    match pref {
        Pref::SoundEffects => 675,
        Pref::BackgroundMusic => 676,
        Pref::EventMusic => 677,
        Pref::CitySpellEvents => 678,
        Pref::OverlandSpellEvents => 679,
        Pref::SummoningEvents => 680,
        Pref::EndOfTurnSummary => 681,
        Pref::RazeCity => 806,
        Pref::PlayIntro => 807,
        Pref::RandomEvents => 683,
        Pref::EndOfTurnWait => 684,
        Pref::StrategicCombatOnly => 685,
        Pref::AutoUnitInformation => 686,
        Pref::EnemyMoves => 687,
        Pref::EnemySpells => 688,
        Pref::SpellAnimations => 690,
        Pref::ExpandingHelp => 692,
        Pref::LeftClickMoves => 808,
        Pref::DimBehindBoxes => 809,
        Pref::EdgeScrolling => 810,
        Pref::OpenFinishedCities => 811,
        Pref::CityBorders => 812,
    }
}

/// The switch whose row holds the point (320x200 coordinates), and the row's rectangle.
pub(crate) fn row_at(x: f32, y: f32) -> Option<(Pref, (f32, f32, f32, f32))> {
    ROWS.iter()
        .find(|&&(pref, left, top)| {
            x >= left && x < left + row_width(pref) && y >= top && y < top + ROW_HEIGHT
        })
        .map(|&(pref, left, top)| (pref, (left, top, row_width(pref), ROW_HEIGHT)))
}

/// The group headings: text and place.
const HEADINGS: &[(&str, f32, f32)] = &[
    ("settings.sound", 31.0, 42.0),
    ("settings.messages", 31.0, 92.0),
    ("settings.combat", 192.0, 42.0),
    ("settings.display", 192.0, 79.0),
];

/// The volume sliders, each beside the switch it belongs to: that switch, in the order music,
/// effects.
const SLIDERS: [Pref; 2] = [Pref::BackgroundMusic, Pref::SoundEffects];
/// Where the bar of a slider starts and how wide it is.
const SLIDER_X: f32 = 130.0;
const SLIDER_W: f32 = 50.0;
/// How far a press may miss the end of a bar and still set the volume.
const SLIDER_SLACK: f32 = 2.0;

/// The area of the slider beside `pref` that takes presses (320x200 coordinates), if it has one.
fn slider_area(pref: Pref) -> Option<(f32, f32, f32, f32)> {
    let &(_, _, y) = ROWS
        .iter()
        .find(|r| r.0 == pref && SLIDERS.contains(&pref))?;
    Some((
        SLIDER_X - SLIDER_SLACK,
        y,
        SLIDER_W + 2.0 * SLIDER_SLACK,
        ROW_HEIGHT,
    ))
}

/// OK's click area: left, top, right, bottom.
const OK_AREA: (f32, f32, f32, f32) = (265.0, 175.0, 306.0, 189.0);
/// The Default Game Settings button: left, top and width.
const DEFAULT_GAME_AT: (f32, f32, f32) = (97.0, 186.0, 114.0);
/// The row's click width, from the box's left edge.
const ROW_WIDTH: f32 = 144.0;
const ROW_HEIGHT: f32 = 9.0;

/// The width of a switch's click area: up to its slider, when it has one.
fn row_width(pref: Pref) -> f32 {
    ROWS.iter()
        .find(|r| r.0 == pref)
        .zip(slider_area(pref))
        .map_or(ROW_WIDTH, |(row, slider)| slider.0 - row.1)
}

/// The switch whose row the left button went down on this frame.
fn clicked_switch(lay: &Layout, input: &Input) -> Option<Pref> {
    ROWS.iter()
        .find(|&&(pref, x, y)| {
            let area = (x, y, row_width(pref), ROW_HEIGHT);
            ui::hit(lay.rect(area), true, input).clicked()
        })
        .map(|&(pref, _, _)| pref)
}

/// The volume (0 to 100) a press at `mouse_x` sets on a bar that starts at `bar_x` and is
/// `bar_w` wide, all in window pixels.
fn volume_at(mouse_x: f32, bar_x: f32, bar_w: f32) -> u8 {
    (((mouse_x - bar_x) / bar_w) * 100.0)
        .round()
        .clamp(0.0, 100.0) as u8
}

/// OK (clicked), O, Enter or Escape leave the screen.
fn leaves(ok_clicked: bool, input: &Input) -> bool {
    ok_clicked
        || input.key_pressed(KeyCode::O)
        || input.key_pressed(KeyCode::Enter)
        || input.key_pressed(KeyCode::Escape)
}

/// The preferences screen keeps nothing between frames: the preferences are the `App`'s.
struct SettingsPage;

impl Page for SettingsPage {
    fn frame(&mut self, app: &mut App, input: &Input) {
        clear_background(BLACK);
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        if app.draw_pic(&lay, "load", 11, 0, 0.0, 0.0).is_none() {
            let r = lay.rect(crate::resolution::SCREEN);
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.08, 0.07, 0.06, 1.0));
            let title = app.text("options.settings");
            app.draw_styled(
                view,
                &Style::sh_nearest(5, GOLD).center(),
                &title,
                160.0,
                20.0,
            );
        }
        let mouse: Vec2 = input.mouse_position().into();

        for (i, &(pref, x, y)) in ROWS.iter().enumerate() {
            let on = app.prefs.get(pref);
            // The three box pictures take turns down the page.
            let n = i % 3;
            let entry = if on { 13 + n } else { 16 + n };
            if app.draw_pic(&lay, "load", entry, 0, x, y).is_none() {
                let r = lay.rect((x, y, 9.0, 9.0));
                draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, GOLD);
                if on {
                    draw_rectangle(
                        r.x + r.w * 0.25,
                        r.y + r.h * 0.25,
                        r.w * 0.5,
                        r.h * 0.5,
                        GOLD,
                    );
                }
            }
            let label = app.text(pref.label());
            app.draw_styled(view, &Style::sh_set(2, 2), &label, x + 16.0, y + 2.0);
        }
        if let Some(pref) = clicked_switch(&lay, input) {
            app.prefs.toggle(pref);
        }
        for &(key, x, y) in HEADINGS {
            let text = app.text(key);
            app.draw_styled(
                view,
                &Style::inked(3, Ink::Set(font_ramp::flat(98))).shadow(),
                &text,
                x,
                y,
            );
        }

        let (l, t, r, b) = OK_AREA;
        let ok = lay.rect((l, t, r - l, b - t));
        let ok_hit = ui::hit(ok, true, input);
        app.draw_plank(
            &lay,
            40,
            "ui.button_ok_mixed",
            (266.0, 176.0),
            ok_hit.held(),
            1.0,
        );
        app.volume_sliders(&lay, mouse, input);
        let defaults_label = app.text("settings.default_game");
        let (x, y, w) = DEFAULT_GAME_AT;
        if app.red_button_sized(&lay, &defaults_label, x, y, w, input) {
            app.save_preferences();
            app.open_default_game();
            return;
        }
        // From the start menu the next game's options are the Default Game Settings button's.
        let game_label = app.text("settings.game");
        if !app.menu.settings_from_menu
            && app.red_button_sized(&lay, &game_label, 31.0, 186.0, 60.0, input)
        {
            app.save_preferences();
            app.open_page(
                Screen::GameSettings,
                crate::options_screen::GameSettingsPage::default(),
            );
            return;
        }
        if leaves(ok_hit.clicked(), input) {
            app.leave_settings();
        }
    }
}

impl App {
    pub(crate) fn open_settings(&mut self) {
        self.open_page(Screen::Settings, SettingsPage);
    }

    /// The game settings box (the `--game-settings` screenshot): the choices for the next game
    /// when `from_menu`, else what the running game is played with.
    pub(crate) fn open_game_settings(&mut self, from_menu: bool) {
        self.menu.from_menu = from_menu;
        self.open_page(
            Screen::GameSettings,
            crate::options_screen::GameSettingsPage::default(),
        );
    }

    /// The two volume sliders beside their switches: a press or a drag on a bar sets that volume.
    fn volume_sliders(&mut self, lay: &Layout, mouse: Vec2, input: &Input) {
        for pref in SLIDERS {
            let Some(area) = slider_area(pref) else {
                continue;
            };
            let bar = lay.rect((SLIDER_X, area.1 + 2.0, SLIDER_W, 5.0));
            let volume = match pref {
                Pref::BackgroundMusic => &mut self.prefs.music_volume,
                _ => &mut self.prefs.effects_volume,
            };
            if ui::hit(lay.rect(area), true, input).held() {
                *volume = volume_at(mouse.x, bar.x, bar.w);
            }
            let fraction = f32::from(*volume) / 100.0;
            draw_rectangle(bar.x, bar.y, bar.w, bar.h, Color::new(0.0, 0.0, 0.0, 0.7));
            draw_rectangle(bar.x, bar.y, bar.w * fraction, bar.h, GOLD);
            draw_rectangle_lines(
                bar.x,
                bar.y,
                bar.w,
                bar.h,
                1.0,
                Color::new(0.8, 0.65, 0.3, 1.0),
            );
        }
    }

    fn leave_settings(&mut self) {
        self.save_preferences();
        if self.menu.settings_from_menu {
            self.open_main_menu();
            return;
        }
        self.show_page(Screen::Slots, |app| {
            app.open_page(Screen::Slots, crate::menu_screen::SlotsPage)
        });
    }

    fn save_preferences(&mut self) {
        if let Err(e) = self.prefs.save(std::path::Path::new(FILE)) {
            let args = Args::new().text("why", e.to_string());
            self.log.push(self.text_with("settings.save_failed", &args));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_switch_has_a_help_topic_with_text_and_a_right_click_finds_its_row() {
        let help = f4x_def::load::load_help(
            &[
                std::path::Path::new(crate::test_app::LANG_CONTENT),
                std::path::Path::new(crate::test_app::CLIENT_CONTENT),
            ],
            "en",
        )
        .expect("the shipped help loads");
        for &(pref, x, y) in ROWS {
            assert!(help.topic(help_topic(pref)).is_some(), "{pref:?}");
            assert_eq!(row_at(x + 5.0, y + 4.0).map(|r| r.0), Some(pref));
        }
        assert_eq!(row_at(180.0, 100.0), None);
    }

    #[test]
    fn a_click_on_each_row_picks_that_switch_and_no_other() {
        let lay = Layout::new();
        for &(pref, x, y) in ROWS {
            let at = lay.rect((x + 5.0, y + ROW_HEIGHT / 2.0, 0.0, 0.0));
            let input = Input::click(MouseButton::Left, at.x, at.y);
            assert_eq!(clicked_switch(&lay, &input), Some(pref), "{pref:?}");
        }
    }

    #[test]
    fn a_click_beside_the_rows_or_a_right_click_flips_nothing() {
        let lay = Layout::new();
        let off = lay.rect((180.0, 100.0, 0.0, 0.0));
        assert_eq!(
            clicked_switch(&lay, &Input::click(MouseButton::Left, off.x, off.y)),
            None
        );
        let on_row = lay.rect((ROWS[0].1 + 5.0, ROWS[0].2 + 4.0, 0.0, 0.0));
        assert_eq!(
            clicked_switch(&lay, &Input::click(MouseButton::Right, on_row.x, on_row.y)),
            None
        );
    }

    #[test]
    fn the_rows_do_not_overlap() {
        for (i, a) in ROWS.iter().enumerate() {
            for b in &ROWS[i + 1..] {
                let apart = a.1 + row_width(a.0) <= b.1
                    || b.1 + row_width(b.0) <= a.1
                    || a.2 + ROW_HEIGHT <= b.2
                    || b.2 + ROW_HEIGHT <= a.2;
                assert!(apart, "{:?} and {:?}", a.0, b.0);
            }
        }
    }

    /// The button is in the bottom row, under every switch and left of OK.
    #[test]
    fn the_default_game_button_covers_no_row_and_not_ok() {
        let (left, top, width) = DEFAULT_GAME_AT;
        for &(pref, _, y) in ROWS {
            assert!(y + ROW_HEIGHT <= top, "{pref:?}");
        }
        assert!(left + width <= OK_AREA.0);
    }

    #[test]
    fn each_slider_sits_beside_its_switch_clear_of_every_click_area() {
        for pref in SLIDERS {
            let (left, top, width, height) = slider_area(pref).expect("a slider");
            let row = ROWS.iter().find(|r| r.0 == pref).expect("a row");
            assert_eq!((top, height), (row.2, ROW_HEIGHT), "{pref:?}");
            assert!(row.1 < left, "{pref:?}");
            for &(other, x, y) in ROWS {
                let apart = x + row_width(other) <= left
                    || left + width <= x
                    || y + ROW_HEIGHT <= top
                    || top + height <= y;
                assert!(apart, "{pref:?} and {other:?}");
            }
        }
    }

    #[test]
    fn a_press_on_a_bar_sets_the_volume_by_how_far_along_it_is() {
        assert_eq!(volume_at(100.0, 100.0, 40.0), 0);
        assert_eq!(volume_at(120.0, 100.0, 40.0), 50);
        assert_eq!(volume_at(140.0, 100.0, 40.0), 100);
        assert_eq!(volume_at(60.0, 100.0, 40.0), 0, "left of the bar");
        assert_eq!(volume_at(500.0, 100.0, 40.0), 100, "right of the bar");
    }

    #[test]
    fn ok_o_enter_and_escape_leave_and_other_keys_do_not() {
        assert!(leaves(true, &Input::default()));
        for key in [KeyCode::O, KeyCode::Enter, KeyCode::Escape] {
            assert!(leaves(false, &Input::key(key)), "{key:?}");
        }
        assert!(!leaves(false, &Input::key(KeyCode::A)));
        assert!(!leaves(false, &Input::default()));
    }
}
