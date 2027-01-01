//! The combat information window (`Combat_Information_Window_Draw` in ReMoM `Combat.c`): the
//! effects in force on the field and each wizard's own spells, over the battle.

use crate::font::{Effect, Ink, Style};
use crate::font_ramp;
use crate::gfx::{
    draw_rectangle, draw_rectangle_lines, draw_texture_ex, screen_height, screen_width,
};
use crate::input::Input;
use crate::text::Args;
use f4x_core::battle::info::InfoItem;
use f4x_core::player::PlayerId;
use macroquad::prelude::*;

use crate::icon_art::{InfoOf, InfoWhere};
use crate::preferences::{Pref, BATTLE_PREFS};
use crate::view::App;

const LEFT: f32 = 50.0;
const COLUMN: f32 = 112.0;
const WIDTH: f32 = 234.0;
const TEXT_STYLE: usize = 2;
/// The picture of the window's middle, and how far down it only its plain part is left.
const MIDDLE: usize = 57;
const BELOW_HEADING: f32 = 30.0;
/// How far down the picture of the window's top its edge ends; below it nothing divides it.
const BELOW_EDGE: f32 = 9.0;

fn text_style() -> Style {
    Style::inked(TEXT_STYLE, Ink::Set(font_ramp::flat(177)))
        .effect(Effect::Shadow)
        .edge(Color::new(0.0, 0.0, 0.0, 1.0))
}

/// The most rows of cells the window has room for between the top and the bottom of the screen.
const MOST_ROWS: usize = 6;
/// A switch of the window, and the room under the last one.
const SWITCH_ROW: f32 = 11.0;
const SWITCHES_END: f32 = 3.0;

/// A line of the window: its name and the picture before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Line {
    name: String,
    picture: Option<String>,
}

/// What the window shows at once; a click goes on to the next page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct InfoPage {
    common: Vec<Line>,
    opponent: Vec<Line>,
    opponent_name: Option<String>,
    viewer: Vec<Line>,
    viewer_name: Option<String>,
}

impl InfoPage {
    fn side_rows(&self) -> usize {
        self.opponent.len().max(self.viewer.len())
    }

    /// The lines spread over as many pages as they need: the common ones first.
    fn split(mut self) -> Vec<InfoPage> {
        let first = |lines: &mut Vec<Line>, n: usize| {
            let rest = lines.split_off(n.min(lines.len()));
            std::mem::replace(lines, rest)
        };
        let mut pages = Vec::new();
        while !self.common.is_empty() || self.side_rows() > 0 {
            let common = first(&mut self.common, MOST_ROWS * 2);
            // The heading of the sides takes a row.
            let taken = common.len().div_ceil(2) + usize::from(!common.is_empty());
            let left = MOST_ROWS.saturating_sub(taken);
            pages.push(InfoPage {
                common,
                opponent: first(&mut self.opponent, left),
                viewer: first(&mut self.viewer, left),
                opponent_name: self.opponent_name.clone(),
                viewer_name: self.viewer_name.clone(),
            });
        }
        if pages.is_empty() {
            pages.push(self);
        }
        pages
    }
}

fn switches_height() -> f32 {
    BATTLE_PREFS.len() as f32 * SWITCH_ROW + SWITCHES_END
}

/// The switch a click of this mouse button is on.
fn clicked_switch(
    lay: &Layout,
    view: (f32, f32, f32),
    button: MouseButton,
    input: &Input,
) -> Option<Pref> {
    let (x, y) = input.mouse_position();
    let at = ((x - view.0) / view.2, (y - view.1) / view.2);
    lay.switch_at(at).filter(|_| input.mouse_pressed(button))
}

struct Layout {
    items: usize,
    rows: usize,
    top: f32,
}

impl Layout {
    fn new(info: &InfoPage) -> Self {
        let common = info.common.len();
        let items = common + common % 2;
        let rows = info.side_rows();
        let base = if items > 0 {
            (items / 2) as f32 * 19.0 + 9.0
        } else {
            4.0
        };
        let height = 10.0
            + rows as f32 * 20.0
            + base
            + if rows > 0 { 21.0 } else { 0.0 }
            + switches_height();
        Layout {
            items,
            rows,
            top: crate::resolution::DESIGN_H / 2.0 - (height / 2.0).floor(),
        }
    }

    fn top_end(&self) -> f32 {
        self.top
            + if self.items > 0 {
                9.0 + (self.items / 2) as f32 * 19.0
            } else {
                4.0
            }
    }

    fn mid_end(&self) -> f32 {
        self.top_end()
            + if self.rows > 0 {
                self.rows as f32 * 20.0 + 21.0
            } else {
                0.0
            }
    }

    fn end(&self) -> f32 {
        self.mid_end() + switches_height()
    }

    fn switch_top(&self, i: usize) -> f32 {
        self.mid_end() + 1.0 + i as f32 * SWITCH_ROW
    }

    fn switch_at(&self, (x, y): (f32, f32)) -> Option<Pref> {
        let across = (LEFT..LEFT + WIDTH).contains(&x);
        let on = |&(i, _): &(usize, &Pref)| {
            let top = self.switch_top(i);
            across && y >= top && y < top + SWITCH_ROW
        };
        BATTLE_PREFS.iter().enumerate().find(on).map(|(_, &p)| p)
    }

    fn cell(&self, idx: usize) -> (f32, f32) {
        let offset = if idx >= self.items && self.items > 0 {
            31.0
        } else if self.items > 0 {
            10.0
        } else {
            26.0
        };
        (
            LEFT + (idx % 2) as f32 * COLUMN + 11.0,
            self.top + offset + (idx / 2) as f32 * 19.0,
        )
    }
}

impl App {
    fn info_item(&self, item: &InfoItem) -> Line {
        Line {
            name: self.text(item.key),
            picture: self.art.battle_info_file(item.key),
        }
    }

    pub(crate) fn battle_info_pages(&self) -> Vec<InfoPage> {
        let (Some(info), Some(battle)) = (self.game.battle_info(self.me), self.game.battle())
        else {
            return Vec::new();
        };
        let items = |list: &[InfoItem]| list.iter().map(|i| self.info_item(i)).collect::<Vec<_>>();
        let mut page = InfoPage {
            common: items(&info.common),
            opponent: items(&info.opponent),
            viewer: items(&info.viewer),
            opponent_name: info.opponent_name,
            viewer_name: info.viewer_name,
        };
        let economy = self.game.economy();
        let city = battle.site.and_then(|s| economy.city_at(s));
        let opponent = if battle.attacker == self.me {
            battle.defender
        } else {
            battle.attacker
        };
        for line in &self.art.icons().battle_lines {
            let shown = |name: String| Line {
                name,
                picture: line.picture.clone(),
            };
            match line.at {
                InfoWhere::Both => {
                    let holders = (self.game.wizards().into_iter())
                        .filter(|&w| self.has_info_of(w, line.of))
                        .count();
                    if holders > 0 {
                        let mut name = self.info_name(None, line.of);
                        if holders > 1 {
                            let args = Args::new().text("name", name).count("n", holders);
                            name = self.text_with("battle_info.times", &args);
                        }
                        page.common.push(shown(name));
                    }
                }
                InfoWhere::City => {
                    let there = city.is_some_and(|c| match line.of {
                        InfoOf::Spell(n) => {
                            (self.game.spells().city_enchantments(c).iter()).any(|s| s.0.num() == n)
                        }
                        InfoOf::Building(n) => {
                            (self.game.city_buildings(c).iter()).any(|b| b.num() == n)
                        }
                        InfoOf::Retort(_) | InfoOf::RetortOfRealm(_) => false,
                    });
                    if there {
                        page.common.push(shown(self.info_name(None, line.of)));
                    }
                }
                InfoWhere::Side
                | InfoWhere::Defender
                | InfoWhere::CityDefender
                | InfoWhere::Liberator => {
                    for (player, side) in
                        [(opponent, &mut page.opponent), (self.me, &mut page.viewer)]
                    {
                        let fits = match line.at {
                            InfoWhere::Defender => battle.defender == player,
                            InfoWhere::CityDefender => battle.defender == player && city.is_some(),
                            InfoWhere::Liberator => {
                                battle.attacker == player
                                    && city.is_some_and(|c| self.liberates(player, c))
                            }
                            _ => true,
                        };
                        if fits && self.has_info_of(player, line.of) {
                            side.push(shown(self.info_name(Some(player), line.of)));
                        }
                    }
                }
            }
        }
        page.split()
    }

    fn has_info_of(&self, player: PlayerId, of: InfoOf) -> bool {
        let rules = &self.game.content().rules;
        let Some(wizard) = self.game.wizard(player) else {
            return false;
        };
        match of {
            InfoOf::Spell(n) => rules.spells.id_numbered(n).is_some_and(|s| {
                wizard.has_global(s) || (rules.spells.get(s).reform && wizard.knows(s))
            }),
            InfoOf::Retort(n) | InfoOf::RetortOfRealm(n) => {
                (rules.retorts.id_numbered(n)).is_some_and(|r| wizard.has(r))
            }
            InfoOf::Building(_) => false,
        }
    }

    fn info_name(&self, player: Option<PlayerId>, of: InfoOf) -> String {
        match of {
            InfoOf::Spell(n) => self.names.spell(n).to_string(),
            InfoOf::Retort(n) => self.names.retort(n).to_string(),
            InfoOf::Building(n) => self.names.building(n).to_string(),
            InfoOf::RetortOfRealm(n) => {
                let books = player.and_then(|p| Some(self.game.wizard(p)?.books()));
                let most = books.and_then(|b| b.into_iter().rev().max_by_key(|&(_, n)| n));
                let retort = self.names.retort_term(n);
                match most {
                    Some((realm, _)) => self.text_with(
                        "battle_info.retort_of_realm",
                        &Args::new()
                            .term("realm", self.names.realm_term(realm))
                            .term("retort", retort),
                    ),
                    None => retort.text,
                }
            }
        }
    }

    /// The city is of the wizard's home race, or of a race the wizard has a city of.
    fn liberates(&self, player: PlayerId, city: hecs::Entity) -> bool {
        let race = self.game.city_race(city);
        let economy = self.game.economy();
        race.is_some()
            && (self.game.race_of_player(player) == race
                || (economy.cities().into_iter()).any(|(c, _, _)| {
                    economy.city_owner(c) == Some(player) && self.game.city_race(c) == race
                }))
    }

    pub(crate) fn draw_battle_info(&mut self, info: &InfoPage, input: &Input) -> bool {
        let (w, h) = (screen_width(), screen_height());
        let s = (w / crate::resolution::DESIGN_W).min(h / crate::resolution::DESIGN_H);
        let view = (
            (w - crate::resolution::DESIGN_W * s) / 2.0,
            (h - crate::resolution::DESIGN_H * s) / 2.0,
            s,
        );
        let (ox, oy, _) = view;
        let at = |x: f32, y: f32| (ox + x * s, oy + y * s);
        let lay = Layout::new(info);

        let strip = |app: &mut App, entry: usize, y: f32, height: f32, start: f32| {
            let Some(tex) = app.art.picture("compix", entry, 0).cloned() else {
                return;
            };
            let whole = crate::resolution::logical_h(&tex);
            // Where the picture is too short, its part below the heading's line goes on.
            let (mut done, mut from) = (0.0, start);
            while done < height && from < whole {
                let part = (height - done).min(whole - from);
                let (px, py) = at(LEFT, y + done);
                draw_texture_ex(
                    &tex,
                    px,
                    py,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(WIDTH * s, part * s)),
                        source: Some(crate::resolution::pixel_rect(Rect::new(
                            0.0, from, WIDTH, part,
                        ))),
                        ..Default::default()
                    },
                );
                done += part;
                if entry != MIDDLE {
                    break;
                }
                from = BELOW_HEADING;
            }
        };
        if app_has_art(self) {
            let top_end = lay.top_end();
            strip(self, 58, lay.top, top_end - lay.top, 0.0);
            let top_h = self
                .art
                .picture("compix", 58, 0)
                .map_or(0.0, crate::resolution::logical_h);
            if top_end - lay.top > top_h {
                let height = top_end - lay.top - top_h;
                strip(self, MIDDLE, lay.top + top_h, height, 0.0);
            }
            strip(self, MIDDLE, top_end, lay.mid_end() - top_end, 0.0);
            strip(self, 58, lay.mid_end(), switches_height(), BELOW_EDGE);
            strip(self, 56, lay.end() - 2.0, 8.0, 0.0);
        } else {
            let (px, py) = at(LEFT, lay.top);
            draw_rectangle(
                px,
                py,
                WIDTH * s,
                (lay.end() + 6.0 - lay.top) * s,
                Color::new(0.12, 0.09, 0.07, 0.95),
            );
            draw_rectangle_lines(
                px,
                py,
                WIDTH * s,
                (lay.end() + 6.0 - lay.top) * s,
                2.0,
                GRAY,
            );
        }

        if lay.rows > 0 {
            let heading = if lay.items > 0 {
                15.0 + (lay.items / 2) as f32 * 19.0
            } else {
                11.0
            };
            if let Some(name) = &info.opponent_name {
                self.draw_styled(
                    view,
                    &text_style().center(),
                    &self.text_with("battle.spells_of", &Args::new().text("wizard", name)),
                    LEFT + 54.0,
                    lay.top + heading,
                );
            }
            if let Some(name) = &info.viewer_name {
                self.draw_styled(
                    view,
                    &text_style().center(),
                    &self.text_with("battle.spells_of", &Args::new().text("wizard", name)),
                    LEFT + 170.0,
                    lay.top + heading,
                );
            }
        }

        let mut cells: Vec<Option<&Line>> = info.common.iter().map(Some).collect();
        cells.resize(lay.items, None);
        for row in 0..lay.rows {
            cells.push(info.opponent.get(row));
            cells.push(info.viewer.get(row));
        }
        for (idx, cell) in cells.into_iter().enumerate() {
            let (x, y) = lay.cell(idx);
            if let Some(tex) = self.art.picture("compix", 59, 0).cloned() {
                let (px, py) = at(x - 1.0, y - 1.0);
                draw_texture_ex(
                    &tex,
                    px,
                    py,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(crate::resolution::logical_size(&tex) * s),
                        ..Default::default()
                    },
                );
            }
            let Some(item) = cell else {
                continue;
            };
            if let Some(tex) = item
                .picture
                .as_ref()
                .and_then(|file| self.art.file_picture(file, 0).cloned())
            {
                let (px, py) = at(x, y);
                draw_texture_ex(
                    &tex,
                    px,
                    py,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(crate::resolution::logical_size(&tex) * s),
                        ..Default::default()
                    },
                );
            }
            self.draw_styled(view, &text_style(), &item.name, x + 20.0, y + 5.0);
        }

        for (i, &pref) in BATTLE_PREFS.iter().enumerate() {
            let (x, y) = (LEFT + 11.0, lay.switch_top(i));
            let entry = if self.prefs.get(pref) { 13 } else { 16 } + i % 3;
            if let Some(tex) = self.art.picture("load", entry, 0).cloned() {
                let (px, py) = at(x, y);
                let size = crate::resolution::logical_size(&tex) * s;
                let params = DrawTextureParams {
                    dest_size: Some(size),
                    ..Default::default()
                };
                draw_texture_ex(&tex, px, py, WHITE, params);
            }
            let label = self.text(pref.label());
            self.draw_styled(view, &text_style(), &label, x + 16.0, y + 2.0);
        }
        if let Some(pref) = clicked_switch(&lay, view, MouseButton::Right, input) {
            let (x, y) = input.mouse_position();
            self.help_ui.request = Some(crate::help_popup::HelpRequest {
                topic: crate::settings_screen::help_topic(pref),
                extra: None,
                from: ((x - ox) / s - 2.0, (y - oy) / s - 2.0, 4.0, 4.0),
            });
            return false;
        }
        if let Some(pref) = clicked_switch(&lay, view, MouseButton::Left, input) {
            self.prefs.toggle(pref);
            self.save_preferences();
            return false;
        }
        input.key_pressed(KeyCode::Escape)
            || input.key_pressed(KeyCode::Enter)
            || input.key_pressed(KeyCode::Space)
            || input.mouse_pressed(MouseButton::Left)
            || input.mouse_pressed(MouseButton::Right)
    }
}

fn app_has_art(app: &mut App) -> bool {
    app.art.picture("compix", 58, 0).is_some() && app.art.picture("compix", 57, 0).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::TestResult;

    fn lines(n: usize) -> Vec<Line> {
        (0..n)
            .map(|i| Line {
                name: i.to_string(),
                picture: None,
            })
            .collect()
    }

    #[test]
    fn the_window_is_centred_on_the_screens_middle_line() {
        let lay = Layout::new(&InfoPage {
            common: lines(2),
            ..Default::default()
        });
        assert_eq!(lay.items, 2);
        assert_eq!(lay.top, 100.0 - ((38.0 + switches_height()) / 2.0).floor());
        assert!(lay.end() < crate::resolution::DESIGN_H);
        assert_eq!(lay.cell(0), (61.0, lay.top + 10.0));
        assert_eq!(lay.cell(1), (173.0, lay.top + 10.0));
    }

    #[test]
    fn each_sides_cells_follow_the_common_ones() {
        let lay = Layout::new(&InfoPage {
            common: lines(1),
            opponent: lines(1),
            viewer: lines(1),
            ..Default::default()
        });
        assert_eq!((lay.items, lay.rows), (2, 1));
        assert_eq!(lay.cell(2), (61.0, lay.top + 31.0 + 19.0));
    }

    #[test]
    fn many_lines_are_spread_over_pages_that_fit_the_screen_and_none_is_lost() {
        for (common, opponent, viewer) in [(0, 0, 0), (0, 1, 0), (5, 3, 20), (40, 0, 9), (16, 2, 2)]
        {
            let pages = InfoPage {
                common: lines(common),
                opponent: lines(opponent),
                viewer: lines(viewer),
                ..Default::default()
            }
            .split();
            let sum = |of: fn(&InfoPage) -> usize| pages.iter().map(of).sum::<usize>();
            assert_eq!(sum(|p| p.common.len()), common);
            assert_eq!(sum(|p| p.opponent.len()), opponent);
            assert_eq!(sum(|p| p.viewer.len()), viewer);
            assert!(pages.iter().all(|p| {
                let lay = Layout::new(p);
                lay.top >= 0.0 && lay.end() <= crate::resolution::DESIGN_H
            }));
        }
    }

    #[test]
    fn with_nothing_to_list_the_window_still_has_its_switches_and_a_click_finds_each() {
        let pages = InfoPage::default().split();
        assert_eq!(pages.len(), 1);
        let lay = Layout::new(&pages[0]);
        let view = (7.0, 3.0, 2.0);
        for (i, &pref) in BATTLE_PREFS.iter().enumerate() {
            let y = lay.switch_top(i) + SWITCH_ROW / 2.0;
            let at = (7.0 + (LEFT + 20.0) * 2.0, 3.0 + y * 2.0);
            let click = Input::click(MouseButton::Left, at.0, at.1);
            assert_eq!(
                clicked_switch(&lay, view, MouseButton::Left, &click),
                Some(pref)
            );
        }
        let above = Input::click(MouseButton::Left, 7.0 + LEFT * 2.0, 3.0 + lay.top * 2.0);
        assert_eq!(clicked_switch(&lay, view, MouseButton::Left, &above), None);
    }

    #[test]
    fn a_retort_and_an_enchantment_are_told_of_where_the_table_lists_them() -> TestResult {
        let mut app = App::for_test();
        let rules = &app.game.content().rules;
        let (retort, _) = rules.retorts.iter().next().ok_or("no retort")?;
        let of = InfoOf::Retort(retort.num());
        app.game.world_mut().cheat_set_retort(app.me, retort, false);
        assert!(!app.has_info_of(app.me, of));
        app.game.world_mut().cheat_set_retort(app.me, retort, true);
        assert!(app.has_info_of(app.me, of));
        assert_eq!(
            app.info_name(Some(app.me), of),
            app.names.retort(retort.num())
        );
        Ok(())
    }
}
