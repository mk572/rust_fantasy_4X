//! The extra-mana slider (`Spellbook_Mana_Adder_Screen`): a spell that gets stronger with mana
//! (Disenchant Area and True, Disjunction, Disjunction True, Spell Binding; see
//! `World::spell_takes_extra_mana`) asks how much to put into it before it is cast.

use crate::font::Style;
use crate::frame::{Align, Disabled, Layout};
use crate::gfx::{draw_rectangle, draw_rectangle_lines, get_time};
use crate::input::Input;
use crate::modal::Modal;
use crate::ui::{self, GOLD};
use crate::view::App;
use f4x_def::rules::SpellId;
use macroquad::prelude::*;

const BAR_X: f32 = 12.0;
const BAR_W: f32 = 100.0;
const BAR_Y: f32 = 22.0;
const ARROW_SPEED: f64 = 24.0;
const ARROW_PERIOD: i32 = 48;

pub(crate) struct ExtraMana {
    spell: SpellId,
    extra: i32,
}

impl ExtraMana {
    pub(crate) fn new(spell: SpellId) -> Self {
        Self { spell, extra: 0 }
    }
}

pub(crate) fn most_extra(cost: i32, times: u32) -> i32 {
    cost.max(0) * times as i32
}

pub(crate) fn extra_at(along: f32, most: i32) -> i32 {
    let share = (along / BAR_W).clamp(0.0, 1.0);
    (share * most as f32).round() as i32
}

pub(crate) fn thumb_at(extra: i32, most: i32) -> f32 {
    if most <= 0 {
        0.0
    } else {
        BAR_W * extra.clamp(0, most) as f32 / most as f32
    }
}

impl App {
    pub(crate) fn open_test_extra_mana(&mut self) {
        let Some(spell) = self
            .game
            .content()
            .rules
            .spells
            .id_numbered(203 /* disenchant_area */)
        else {
            return;
        };
        let def = self.game.content().rules.spells.get(spell);
        let most = most_extra(def.cost as i32, def.extra_times.unwrap_or(1));
        self.modals.open(ExtraMana {
            spell,
            extra: most / 3,
        });
    }
}

impl Modal for ExtraMana {
    fn kind(&self) -> &'static str {
        "extra_mana"
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        let Self { spell, mut extra } = *self;
        let def = app.game.content().rules.spells.get(spell);
        let base = def.cost as i32;
        let most = most_extra(base, def.extra_times.unwrap_or(1));
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);

        let back = app.art_picture("spellscr", 5, 0);
        let (bw, bh) = back.as_ref().map_or((154.0, 48.0), |t| {
            let s = crate::resolution::logical_size(t);
            (s.x, s.y)
        });
        let (x, y) = (
            ((320.0 - bw) / 2.0).floor() + 4.0,
            ((200.0 - bh) / 2.0).floor() - 1.0,
        );
        if app
            .draw_pic(&lay, "spellscr", 5, 0, x - 4.0, y + 1.0)
            .is_none()
        {
            let r = lay.rect((x - 4.0, y + 1.0, bw, bh));
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.08, 0.06, 0.04, 0.95));
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, GOLD);
        }

        let bar = lay.rect((x + BAR_X, y + BAR_Y - 3.0, BAR_W, 9.0));
        if input.mouse_down(MouseButton::Left) && bar.contains(input.mouse_position().into()) {
            extra = extra_at((input.mouse_position().0 - bar.x) / lay.scale, most);
        }
        let step = if input.key_down(KeyCode::LeftShift) || input.key_down(KeyCode::RightShift) {
            5
        } else {
            1
        };
        for (key, by) in [
            (KeyCode::Left, -step),
            (KeyCode::Down, -step),
            (KeyCode::Right, step),
            (KeyCode::Up, step),
        ] {
            if input.key_pressed(key) {
                extra = (extra + by).clamp(0, most);
            }
        }

        let label = app.text("spell.additional_power");
        let amount = format!("+{extra}");
        let style = Style::nearest(4, WHITE);
        app.draw_styled(view, &style, &label, x + 4.0, y + 8.0);
        app.draw_styled(
            view,
            &style.align(Align::Right),
            &amount,
            x + 144.0,
            y + 8.0,
        );
        let at = thumb_at(extra, most);
        if app.art_picture("spellscr", 4, 0).is_some() {
            let shift = (get_time() * ARROW_SPEED) as i32 % ARROW_PERIOD;
            let (left, top) = (x + 8.0, y + BAR_Y + 1.0);
            app.clipped((left, 0.0, at, 200.0), |app| {
                for start in [left + shift as f32, left + (shift - ARROW_PERIOD) as f32] {
                    app.draw_pic(&lay, "spellscr", 4, 0, start, top);
                }
            });
        } else {
            let filled = lay.rect((x + BAR_X, y + BAR_Y, at, 3.0));
            draw_rectangle(filled.x, filled.y, filled.w, filled.h, GOLD);
            let rest = lay.rect((x + BAR_X + at, y + BAR_Y, BAR_W - at, 3.0));
            draw_rectangle(
                rest.x,
                rest.y,
                rest.w,
                rest.h,
                Color::new(0.2, 0.15, 0.1, 1.0),
            );
        }
        app.draw_pic(&lay, "spellscr", 3, 0, x + at + 5.0, y + 22.0);

        let ok_at = (x + 123.0, y + 18.0);
        let look = (true, Disabled::Frame(0));
        let ok_hit = app.pic_button(&lay, ("spellscr", 42), ok_at, look, input);
        let cancel_text = app.text("ui.cancel");
        let cancel_at = (x + 4.0, y + bh + 3.0);
        app.draw_styled(
            view,
            &Style::nearest(1, GOLD),
            &cancel_text,
            cancel_at.0,
            cancel_at.1,
        );
        let cancel_hit =
            ui::hit(lay.rect((cancel_at.0, cancel_at.1, 40.0, 9.0)), true, input).clicked();

        if ok_hit || input.key_pressed(KeyCode::Enter) {
            app.cast_extra = extra;
            app.continue_cast(spell);
            return None;
        }
        if cancel_hit || input.key_pressed(KeyCode::Escape) {
            let line = app.text("log.cast_cancelled");
            app.log.push(line);
            return None;
        }
        Some(Box::new(Self { spell, extra }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_along_the_bar_sets_the_share_of_the_most() {
        assert_eq!(extra_at(0.0, 50), 0);
        assert_eq!(extra_at(BAR_W / 2.0, 50), 25);
        assert_eq!(extra_at(BAR_W * 3.0, 50), 50);
        assert_eq!(extra_at(-4.0, 50), 0);
    }

    #[test]
    fn the_star_sits_where_the_amount_is() {
        assert_eq!(thumb_at(0, 50), 0.0);
        assert_eq!(thumb_at(25, 50), BAR_W / 2.0);
        assert_eq!(thumb_at(99, 50), BAR_W);
        assert_eq!(thumb_at(5, 0), 0.0);
    }

    #[test]
    fn a_spell_takes_as_much_again_as_it_costs() {
        assert_eq!(most_extra(50, 1), 50);
        assert_eq!(most_extra(-3, 2), 0);
    }

    #[test]
    fn the_slider_has_its_texts() {
        let texts = crate::test_app::shipped::texts();
        for key in ["spell.additional_power", "ui.cancel", "log.cast_cancelled"] {
            assert!(texts.has(key), "{key}");
        }
    }
}
