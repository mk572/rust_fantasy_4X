//! One list for choosing a city: the cities it may pick come in, the city picked (or none, on
//! cancel) goes out through a callback.

use crate::action_button_art::Slab;
use crate::font::Ink;
use crate::font_ramp;
use crate::frame::{Align, Layout};
use crate::gfx::draw_rectangle;
use crate::input::Input;
use crate::modal::{keep, Modal};
use crate::scroll::{self, Window};
use crate::ui;
use crate::view::{App, Screen};
use f4x_core::rules::exec::Target;
use f4x_def::rules::SpellId;
use macroquad::prelude::*;

use crate::spellbook::Targeting;
use crate::text::Args;

const ROWS: usize = 9;
const ROW: f32 = 11.0;
/// The stone box: where it stands and how wide its picture is.
const LEFT: f32 = 68.0;
const WIDTH: f32 = 186.0;
const PICKED: Color = Color::new(0.5, 0.38, 0.26, 1.0);
const POINTED: Color = Color::new(0.5, 0.38, 0.26, 0.5);
const POINTED_INK: Color = Color::new(1.0, 0.94, 0.75, 1.0);

pub(crate) type Answer = Box<dyn FnOnce(&mut App, Option<hecs::Entity>)>;

pub(crate) struct CityPick {
    prompt: String,
    cities: Vec<hecs::Entity>,
    row: usize,
    answer: Answer,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Stay,
    Cancel,
    Pick,
}

fn decide(row: usize, clicked: Option<usize>, cities: usize, input: &Input) -> (usize, Step) {
    let last = cities.saturating_sub(1);
    let mut pick = clicked.unwrap_or(row).min(last);
    if input.key_pressed(KeyCode::Up) {
        pick = pick.saturating_sub(1);
    }
    if input.key_pressed(KeyCode::Down) {
        pick = (pick + 1).min(last);
    }
    let step = if input.key_pressed(KeyCode::Escape) || cities == 0 {
        Step::Cancel
    } else if clicked.is_some() || input.key_pressed(KeyCode::Enter) {
        Step::Pick
    } else {
        Step::Stay
    };
    (pick, step)
}

fn window(pick: usize, len: usize) -> usize {
    pick.saturating_sub(ROWS - 1).min(len.saturating_sub(ROWS))
}

impl Modal for CityPick {
    fn kind(&self) -> &'static str {
        "city_pick"
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.city_pick_frame(*self, input))
    }
}

impl App {
    pub(crate) fn pick_city(
        &mut self,
        prompt: String,
        cities: Vec<hecs::Entity>,
        answer: impl FnOnce(&mut App, Option<hecs::Entity>) + 'static,
    ) {
        self.screen = Screen::Map;
        if cities.is_empty() {
            answer(self, None);
            return;
        }
        self.modals.open(CityPick {
            prompt,
            cities,
            row: 0,
            answer: Box::new(answer),
        });
    }

    pub fn open_test_question(&mut self, kind: &str) {
        if kind == "language" {
            return self.open_language_list();
        }
        let cities: Vec<hecs::Entity> = (self.game.economy().cities().into_iter())
            .map(|c| c.0)
            .collect();
        let rules = &self.game.content().rules;
        let ward = (rules.spells.iter())
            .find(|(_, d)| f4x_core::spell::city::CityEffect::SpellWard.is_in(d))
            .map(|(id, _)| id);
        match (kind, ward, cities.first()) {
            ("ward", Some(spell), Some(&city)) => self.modals.open(crate::view::Ward {
                spell,
                city,
                resolve: false,
                row: 0,
            }),
            _ => {
                let prompt = self.text("offer.choose_circle");
                self.pick_city(prompt, cities, |_, _| {});
            }
        }
    }

    pub(crate) fn city_choices(&self, spell: SpellId) -> Option<Vec<hecs::Entity>> {
        use f4x_core::spell::special;
        use f4x_def::rules::SpellTarget;
        let def = self.game.content().rules.spells.get(spell);
        let summons_to_a_circle = self.game.spell_summons(spell)
            && self.game.has_several_circles(self.me)
            && !f4x_core::spell::hero::HeroSummon::Resurrection.is_in(def);
        let by_target = matches!(def.target, SpellTarget::OwnCity | SpellTarget::EnemyCity);
        let by_hook =
            def.has_hook(special::MOVE_BUILDING) || def.has_hook(special::SPELL_OF_RETURN);
        if !(summons_to_a_circle || by_target || by_hook) {
            return None;
        }
        let ward = f4x_core::spell::city::CityEffect::SpellWard.is_in(def);
        Some(
            self.game
                .economy()
                .cities()
                .into_iter()
                .filter(|&(c, _, at)| {
                    let mine = self.game.economy().city_owner(c) == Some(self.me);
                    (mine || self.game.is_explored(self.me, at))
                        && !(ward && self.game.fully_warded(c))
                        && self
                            .game
                            .check_target(self.me, spell, Some(Target::City(c)))
                            .is_ok()
                })
                .map(|(c, ..)| c)
                .collect(),
        )
    }

    pub(crate) fn circle_cities(&self) -> Vec<hecs::Entity> {
        self.game
            .economy()
            .cities_of(self.me)
            .into_iter()
            .map(|c| c.0)
            .filter(|&c| self.game.circle_in(self.me, c).is_some())
            .collect()
    }

    pub(crate) fn circle_position(&self, city: hecs::Entity) -> Option<f4x_core::map::Position> {
        self.game.circle_in(self.me, city)
    }

    pub(crate) fn pick_city_for(&mut self, t: Targeting, cities: Vec<hecs::Entity>) {
        self.screen = Screen::Map;
        if cities.is_empty() {
            self.log.push(self.text("spell.no_valid_target"));
            return;
        }
        let term = self
            .names
            .spell_term(self.game.content().rules.spells.get(t.spell).num);
        let prompt = self.text_with("spell.choose_city", &Args::new().term("spell", term));
        let title = self.text("spell.casting_title");
        self.select_city(title, prompt, cities, move |app, city| match city {
            Some(city)
                if f4x_core::spell::city::CityEffect::SpellWard
                    .is_in(app.game.content().rules.spells.get(t.spell)) =>
            {
                app.modals.open(crate::view::Ward {
                    spell: t.spell,
                    city,
                    resolve: t.resolve,
                    row: 0,
                });
            }
            Some(city) => app.cast_on(t, Target::City(city)),
            None => app.log.push(app.text("log.cast_cancelled")),
        });
    }

    fn city_pick_frame(&mut self, pick: CityPick, input: &Input) -> Option<CityPick> {
        let CityPick {
            prompt,
            cities,
            row,
            answer,
        } = pick;
        let lines: Vec<String> = cities
            .iter()
            .map(|&c| self.game.city_name(c).unwrap_or_default())
            .collect();
        let (pick_row, step_taken) = self.pick_list(&prompt, &lines, row, input);
        match step_taken {
            Step::Stay => Some(CityPick {
                prompt,
                cities,
                row: pick_row,
                answer,
            }),
            Step::Cancel => {
                answer(self, None);
                None
            }
            Step::Pick => {
                answer(self, Some(cities[pick_row]));
                None
            }
        }
    }

    /// A list in the stone box of the game's questions: a click or Enter picks a line.
    pub(crate) fn pick_list(
        &mut self,
        prompt: &str,
        lines: &[String],
        row: usize,
        input: &Input,
    ) -> (usize, Step) {
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let wheel = scroll::step(input.mouse_wheel().1, false, false);
        let last = lines.len().saturating_sub(1);
        let row = (row.min(last) as i32 + wheel).clamp(0, last as i32) as usize;

        let line = self.art.text_height(4) + 2.0;
        let title: Vec<(f32, String)> = (self.bm_wrap(4, prompt, WIDTH - 20.0).into_iter())
            .map(|l| (0.0, l))
            .collect();
        let shown = lines.len().min(ROWS);
        let head = 9.0 + line * title.len() as f32 + 3.0;
        let foot = head + ROW * shown as f32 + 4.0;
        let height = foot + 21.0;
        let y = ((crate::resolution::DESIGN_H - height) / 2.0).floor();
        self.draw_stone_box(&lay, LEFT, y, height);
        self.draw_box_text(view, &title, LEFT + 9.0, y + 9.0, line);

        let list = (LEFT + 8.0, y + head, WIDTH - 20.0, ROW * shown as f32);
        let window = Window::new(window(row, lines.len()), ROWS, lines.len());
        let mut clicked = None;
        for (n, i) in window.rows().enumerate() {
            let top = list.1 + ROW * n as f32;
            let r = lay.rect((list.0, top, list.2, ROW));
            let state = ui::hit(r, true, input);
            let hovered = state.hovered();
            if i == row || hovered {
                let fill = if i == row { PICKED } else { POINTED };
                draw_rectangle(r.x, r.y, r.w, r.h, fill);
            }
            let ink = if hovered {
                Ink::Flat(POINTED_INK)
            } else if i == row {
                Ink::Set(font_ramp::NOTIFY_TEXT)
            } else {
                Ink::Set(font_ramp::DIALOG_TEXT)
            };
            let at = (list.0 + 4.0, top + 2.0);
            self.stone_text(view, 2, ink, &lines[i], at.0, at.1, Align::Left);
            if state.clicked() {
                clicked = Some(i);
            }
        }
        if window.scrolls() {
            scroll::draw_bar(&lay, list, &window);
        }
        let cancel = (LEFT + 59.0, y + foot);
        let cancelled = self.slab_button(&lay, (Slab::No, "ui.cancel"), cancel, input);
        if cancelled.clicked() {
            return (row, Step::Cancel);
        }
        let (pick_row, step_taken) = decide(row, clicked, lines.len(), input);
        (pick_row, step_taken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_and_down_move_the_pick_and_stop_at_the_ends() {
        assert_eq!(
            decide(1, None, 3, &Input::key(KeyCode::Up)),
            (0, Step::Stay)
        );
        assert_eq!(
            decide(0, None, 3, &Input::key(KeyCode::Up)),
            (0, Step::Stay)
        );
        assert_eq!(
            decide(1, None, 3, &Input::key(KeyCode::Down)),
            (2, Step::Stay)
        );
        assert_eq!(
            decide(2, None, 3, &Input::key(KeyCode::Down)),
            (2, Step::Stay)
        );
    }

    #[test]
    fn enter_and_a_click_pick_and_escape_or_no_city_gives_up() {
        assert_eq!(
            decide(1, None, 3, &Input::key(KeyCode::Enter)),
            (1, Step::Pick)
        );
        assert_eq!(decide(0, Some(2), 3, &Input::default()), (2, Step::Pick));
        assert_eq!(
            decide(1, None, 3, &Input::key(KeyCode::Escape)),
            (1, Step::Cancel)
        );
        assert_eq!(decide(0, None, 0, &Input::default()), (0, Step::Cancel));
        assert_eq!(decide(1, None, 3, &Input::default()), (1, Step::Stay));
    }

    #[test]
    fn the_window_keeps_the_highlight_in_view_and_stops_at_the_end() {
        assert_eq!(window(0, 5), 0);
        assert_eq!(window(4, 5), 0);
        for len in ROWS..ROWS + 12 {
            for pick in 0..len {
                let first = window(pick, len);
                assert!(first <= pick && pick < first + ROWS, "{pick} of {len}");
                assert!(first + ROWS <= len, "{pick} of {len} scrolls past the end");
            }
        }
    }
}
