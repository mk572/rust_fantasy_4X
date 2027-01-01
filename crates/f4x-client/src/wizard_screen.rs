//! The wizard sheet, the original's Mirror screen (`WIZVIEW.c`): one wizard's gem and name, for a
//! rival what you know of them (relations, treaties, personality, objective), then gold and mana, a
//! shelf of spell books, fame, the retorts as a running sentence, and the heroes.

use crate::font::Style;
use crate::gfx::{clear_background, draw_rectangle};
use crate::input::Input;
use crate::page::Page;
use crate::text::Args;
use f4x_core::diplomacy::relation_key;
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use macroquad::prelude::*;

use crate::frame::Layout;
use crate::view::{App, Screen, HUMAN};
use f4x_def::rules::{Realm, Resource};

const PANEL: (f32, f32, f32, f32) = (75.0, 2.0, 180.0, 196.0);
const BOOK_REALMS: &[Realm] = f4x_def::rules::BOOK_REALMS;
const FIRST_BOOK: usize = 33;
const BOOK_STEP: f32 = 8.0;
const RETORT_WIDTH: f32 = 155.0;
const RETORT_LINE: f32 = 7.0;

#[derive(Debug, Clone, Copy)]
pub(crate) struct WizardUi {
    pub who: PlayerId,
    pub back: Screen,
}

pub(crate) fn retort_pieces(
    names: &[String],
    separators: (&str, &str, &str),
    limit: f32,
    width: impl Fn(&str) -> f32,
) -> Vec<(String, f32, usize)> {
    let (comma, and, stop) = separators;
    let mut out = Vec::new();
    let (mut x, mut line) = (0.0, 0);
    for (i, name) in names.iter().enumerate() {
        let mut piece = name.clone();
        if i + 1 != names.len() {
            piece.push_str(if i + 2 == names.len() { and } else { comma });
        }
        let w = width(&piece);
        if x + w > limit {
            x = 0.0;
            line += 1;
        }
        out.push((piece, x, line));
        x += w + 1.0;
    }
    if !names.is_empty() {
        out.push((stop.to_string(), x, line));
    }
    out
}

pub(crate) fn book_entries(books: impl Fn(Realm) -> i32) -> Vec<usize> {
    BOOK_REALMS
        .iter()
        .enumerate()
        .flat_map(|(i, realm)| {
            (0..books(*realm).max(0) as usize).map(move |n| FIRST_BOOK + i * 3 + n % 3)
        })
        .collect()
}

impl App {
    pub fn open_wizard(&mut self, who: PlayerId) {
        let known = who == HUMAN
            || (self.game.have_met(HUMAN, who)
                && self.game.has_player(who)
                && self.game.is_wizard(who));
        if !known {
            return;
        }
        let back = self.screen;
        self.open_page(Screen::Wizard, WizardUi { who, back });
    }

    pub fn open_test_wizard(&mut self, who: u8) {
        let ui = WizardUi {
            who: PlayerId(who),
            back: Screen::Map,
        };
        self.open_page(Screen::Wizard, ui);
    }
}

impl Page for WizardUi {
    fn frame(&mut self, app: &mut App, input: &Input) {
        let ui = *self;
        if input.key_pressed(KeyCode::Escape)
            || input.key_pressed(KeyCode::Enter)
            || input.mouse_pressed(MouseButton::Left)
        {
            app.screen = ui.back;
            return;
        }
        clear_background(Color::new(0.03, 0.03, 0.05, 1.0));
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let (px, py, pw, ph) = PANEL;
        if app.draw_pic(&lay, "backgrnd", 4, 0, px, py).is_none() {
            let r = lay.rect(PANEL);
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.18, 0.2, 0.3, 1.0));
            let _ = (pw, ph);
        }
        let Some(sheet) = PlayerView::new(&app.game, HUMAN).mirror(ui.who) else {
            return;
        };
        let (wallet, owned_books, owned_retorts) =
            (sheet.treasury(), sheet.books(), sheet.retorts());
        let (name, portrait, banner) = (sheet.name(), sheet.portrait(), sheet.banner());
        let (treaty, personality, objective) =
            (sheet.treaty(), sheet.personality(), sheet.objective());
        let (fame, hero_kinds) = (sheet.fame(), sheet.heroes());
        app.draw_gem(&lay, portrait, banner, px + 11.0, py + 11.0);
        app.draw_styled(
            view,
            &Style::gold_shadowed(4).center(),
            &name,
            px + 114.0,
            py + 11.0,
        );

        if ui.who != HUMAN {
            let relation = app.text(relation_key(app.feeling(ui.who)));
            let treaty = app.text(treaty.key());
            let personality = app.text(personality.key());
            let objective = objective.map_or_else(String::new, |o| app.text(o.key()));
            for (i, (label, value)) in [
                (app.text("wizard.relations"), relation),
                (app.text("wizard.treaties"), treaty),
                (app.text("wizard.personality"), personality),
                (app.text("wizard.objective"), objective),
            ]
            .into_iter()
            .enumerate()
            {
                let y = py + 25.0 + 8.0 * i as f32;
                app.draw_styled(
                    view,
                    &Style::gold_shadowed(1),
                    &app.text_with(
                        "wizard.row",
                        &Args::new().text("label", label).text("value", value),
                    ),
                    px + 59.0,
                    y,
                );
            }
        }

        app.draw_styled(
            view,
            &Style::gold_shadowed(1).right(),
            &wallet.gold.to_string(),
            px + 31.0,
            py + 75.0,
        );
        app.draw_styled(
            view,
            &Style::gold_shadowed(1).right(),
            &wallet.mana.to_string(),
            px + 159.0,
            py + 75.0,
        );
        let gold_short = app.names.resource_short(Resource::Gold).to_string();
        let mana_short = app.names.resource_short(Resource::Mana).to_string();
        app.draw_styled(
            view,
            &Style::gold_shadowed(0),
            &gold_short,
            px + 34.0,
            py + 75.0,
        );
        app.draw_styled(
            view,
            &Style::gold_shadowed(0),
            &mana_short,
            px + 162.0,
            py + 75.0,
        );
        let books = book_entries(|r| owned_books.get(&r).map_or(0, |&n| i32::from(n)));
        let left = px + 90.0 - books.len() as f32 * BOOK_STEP / 2.0;
        for (i, &entry) in books.iter().enumerate() {
            app.draw_pic(
                &lay,
                "magic",
                entry,
                0,
                left + i as f32 * BOOK_STEP,
                py + 66.0,
            );
        }
        if fame > 0 {
            app.draw_styled(
                view,
                &Style::gold_shadowed(2).right(),
                &fame.to_string(),
                px + 79.0,
                py + 96.0,
            );
            let fame_word = app.text("wizard.fame");
            app.draw_styled(
                view,
                &Style::gold_shadowed(2),
                &fame_word,
                px + 85.0,
                py + 96.0,
            );
        }

        let retorts: Vec<String> = owned_retorts.iter().map(|&r| app.retort_name(r)).collect();
        let start_y = py + 111.0 - if retorts.len() > 5 { 2.0 } else { 0.0 };
        let (comma, and, stop) = (
            app.text("list.sep"),
            app.text("list.sep_last"),
            app.text("ui.full_stop"),
        );
        let separators = (comma.as_str(), and.as_str(), stop.as_str());
        let pieces = {
            let art = &app.art;
            retort_pieces(&retorts, separators, RETORT_WIDTH, |t| art.text_width(1, t))
        };
        for (text, x, line) in pieces {
            let y = start_y + RETORT_LINE * line as f32;
            app.draw_styled(view, &Style::gold_shadowed(1), &text, px + 13.0 + x, y);
        }
        let heroes = app.text("wizard.heroes");
        app.draw_styled(
            view,
            &Style::gold_shadowed(2),
            &heroes,
            px + 74.0,
            py + 131.0,
        );
        for (i, hero) in hero_kinds.iter().enumerate() {
            let hero = app.names.unit(hero.num()).to_string();
            app.draw_styled(
                view,
                &Style::gold_shadowed(1),
                &hero,
                px + 13.0,
                py + 142.0 + 8.0 * i as f32,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEP: (&str, &str, &str) = (", ", " and ", ".");

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn width(t: &str) -> f32 {
        t.chars().count() as f32 * 5.0
    }

    #[test]
    fn the_retorts_read_as_a_sentence() {
        let p = retort_pieces(
            &names(&["Alchemy", "Warlord", "Famous"]),
            SEP,
            1000.0,
            width,
        );
        let words: Vec<_> = p.iter().map(|(t, _, _)| t.as_str()).collect();
        assert_eq!(words, ["Alchemy, ", "Warlord and ", "Famous", "."]);
        assert!(p.iter().all(|&(_, _, line)| line == 0));
        assert_eq!(p[1].1, width("Alchemy, ") + 1.0);
    }

    #[test]
    fn one_retort_is_a_word_and_a_stop() {
        let p = retort_pieces(&names(&["Archmage"]), SEP, 1000.0, width);
        assert_eq!(p[0].0, "Archmage");
        assert_eq!(p[1].0, ".");
        assert!(retort_pieces(&[], SEP, 1000.0, width).is_empty());
    }

    #[test]
    fn a_long_sentence_wraps() {
        let p = retort_pieces(&names(&["Alchemy", "Warlord", "Famous"]), SEP, 60.0, width);
        assert_eq!((p[0].2, p[1].2), (0, 1));
        assert_eq!(p[1].1, 0.0);
    }

    #[test]
    fn books_are_listed_realm_by_realm() {
        let books = |r: Realm| match r {
            Realm::Sorcery => 4,
            Realm::Death => 1,
            _ => 0,
        };
        assert_eq!(book_entries(books), [36, 37, 38, 36, 45]);
    }
}
