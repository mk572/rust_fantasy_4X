//! Help pop-ups: a right-click on a button, icon or figure opens the help for it, as in the
//! original.

use crate::font::{Ink, Style};
use crate::font_ramp;
use crate::gfx::{
    clear_background, draw_line, draw_rectangle, draw_rectangle_lines, draw_texture_ex,
    draw_triangle, get_screen_data, get_time, screen_height, screen_width, Texture2D,
};
use crate::input::Input;
use f4x_lang::symbol::stat;
use macroquad::prelude::*;

use crate::frame::Layout;
use crate::modal::{keep, kind, Modal};
use crate::preferences::Pref;
use crate::spell_help::{SpellHit, SpellPicture, FIGURE};
use crate::view::{App, Screen};
use f4x_core::world_event::EventKind;

const SCROLL_LEFT: f32 = 50.0;
const TEXT_WIDTH: f32 = 180.0;
const TEXT_LEFT: f32 = 20.0;
const TITLE_LEFT: f32 = 18.0;
const ROLL: f32 = 24.0;
const TITLE_HEIGHT: f32 = 11.0;
const ENTRY_GAP: f32 = 6.0;
const SPACE_ABOVE: f32 = 2.0;
const SPACE_BELOW: f32 = 5.0;
const PAPER_WIDTH: f32 = 217.0;
const MAX_TEXT: f32 = 200.0 - 2.0 * ROLL - SPACE_ABOVE - TITLE_HEIGHT - ENTRY_GAP - SPACE_BELOW;
const FIGURE_GAP: f32 = 4.0;

const GROW_SECONDS: f64 = 0.25;

#[derive(Debug, Clone)]
pub(crate) struct HelpRequest {
    pub topic: u16,
    pub extra: Option<u16>,
    pub from: (f32, f32, f32, f32),
}

pub(crate) struct HelpPopup {
    title: String,
    lines: Vec<String>,
    scroll: usize,
    from: (f32, f32, f32, f32),
    opened: f64,
    frozen: Texture2D,
    figure: Option<SpellPicture>,
}

impl Modal for HelpPopup {
    fn kind(&self) -> &'static str {
        kind::HELP
    }
    fn covers_screen(&self) -> bool {
        true
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.help_popup_frame(*self, input))
    }
}

#[derive(Default)]
pub(crate) struct HelpUi {
    pub request: Option<HelpRequest>,
    pub spell: Option<SpellHit>,
    pub probe: Option<(i32, i32)>,
    pub building: Option<u16>,
    pub probe_building: Option<String>,
}

const MELEE_TOPIC: u16 = 383;

fn weapon_topic(icon: char) -> Option<u16> {
    match icon {
        stat::MELEE => Some(384),
        stat::MELEE_MAGIC => Some(385),
        stat::MELEE_MITHRIL => Some(386),
        stat::MELEE_ADAMANTIUM => Some(762),
        _ => None,
    }
}

impl App {
    fn help_screen_id(&self) -> Option<u16> {
        Some(match self.screen {
            Screen::Spellbook => 0,
            Screen::Map => 1,
            Screen::ArmyList => 2,
            Screen::Items => 3,
            Screen::CityList => 4,
            Screen::Magic => 5,
            Screen::City(_) => 6,
            Screen::Wizard => 7,
            Screen::Cartographer => 8,
            Screen::History => 9,
            Screen::DiplomacyList => 10,
            Screen::EnemyCity => 14,
            Screen::Outpost => 17,
            Screen::UnitSheet => 13,
            Screen::MainMenu => 25,
            Screen::Slots => 26,
            Screen::Options => 29,
            Screen::Settings => 34,
            _ => return None,
        })
    }

    pub(crate) fn ask_spell_help(&mut self, hit: SpellHit) {
        self.help_ui.spell = Some(hit);
    }

    fn event_help_at(&self, x: f32, y: f32) -> Option<(u16, (f32, f32, f32, f32))> {
        let events = self.game.events();
        match self.screen {
            Screen::Map => {
                let kind = events.world_event()?;
                let from = (240.0, 152.0, 80.0, 12.0);
                let inside =
                    x >= from.0 && x < from.0 + from.2 && y >= from.1 && y < from.1 + from.3;
                inside.then(|| (event_topic(kind), from))
            }
            Screen::City(city) => {
                let serial = self.game.units().serial_of(city);
                let from = (0.0, 19.0, 211.0, 8.0);
                let inside =
                    x >= from.0 && x < from.0 + from.2 && y >= from.1 && y < from.1 + from.3;
                if !inside {
                    return None;
                }
                [EventKind::Plague, EventKind::PopulationBoom]
                    .into_iter()
                    .find(|k| events.on_city(*k, serial))
                    .map(|k| (event_topic(k), from))
            }
            _ => None,
        }
    }

    pub(crate) fn watch_for_help(&mut self, input: &Input) {
        let probe = self.help_ui.probe;
        if matches!(self.screen, Screen::City(_)) {
            if let Some(name) = self.help_ui.probe_building.take() {
                let content = self.game.content();
                if let Some(topic) = crate::alias::id_of(&content.rules.buildings, &name)
                    .and_then(|b| content.rules.buildings.get(b).help)
                {
                    self.help_ui.request = Some(HelpRequest {
                        topic,
                        extra: None,
                        from: (158.0, 98.0, 4.0, 4.0),
                    });
                }
                return;
            }
        }
        if input.mouse_pressed(MouseButton::Right) && matches!(self.screen, Screen::City(_)) {
            if let Some(topic) = self.help_ui.building.take() {
                let lay = Layout::new();
                let (mx, my) = input.mouse_position();
                let (x, y) = (
                    (mx - lay.origin.x) / lay.scale,
                    (my - lay.origin.y) / lay.scale,
                );
                self.help_ui.request = Some(HelpRequest {
                    topic,
                    extra: None,
                    from: (x - 2.0, y - 2.0, 4.0, 4.0),
                });
                return;
            }
        }
        if input.mouse_pressed(MouseButton::Right) {
            let lay = Layout::new();
            let (mx, my) = input.mouse_position();
            let at = (
                (mx - lay.origin.x) / lay.scale,
                (my - lay.origin.y) / lay.scale,
            );
            let settings = (matches!(self.screen, Screen::Settings))
                .then(|| crate::settings_screen::row_at(at.0, at.1))
                .flatten()
                .map(|(pref, from)| (crate::settings_screen::help_topic(pref), from));
            if let Some((topic, from)) = settings.or_else(|| self.event_help_at(at.0, at.1)) {
                self.help_ui.request = Some(HelpRequest {
                    topic,
                    extra: None,
                    from,
                });
                return;
            }
        }
        if !(input.mouse_pressed(MouseButton::Right) || probe.is_some()) {
            return;
        }
        let lay = Layout::new();
        let (mx, my) = input.mouse_position();
        let (x, y) = probe.unwrap_or((
            ((mx - lay.origin.x) / lay.scale).floor() as i32,
            ((my - lay.origin.y) / lay.scale).floor() as i32,
        ));
        let spell = self
            .pages
            .get(&self.screen)
            .and_then(|page| page.spell_at(self, x as f32, y as f32));
        if let Some(hit) = spell {
            self.ask_spell_help(hit);
            return;
        }
        if self.help.topics.is_empty() {
            return;
        }
        let Some(id) = self.help_screen_id() else {
            return;
        };
        if matches!(self.screen, Screen::UnitSheet) {
            let hit = self
                .pages
                .get(&self.screen)
                .and_then(|page| page.help_at(self, x, y));
            if let Some((topic, from)) = hit {
                self.help_ui.request = Some(HelpRequest {
                    topic,
                    extra: None,
                    from,
                });
                return;
            }
        }
        let next_turn_shown = matches!(self.screen, Screen::Map) && self.all_units_moved();
        let selected = !self.selection.is_empty();
        let allowed = |topic: i32| {
            if !matches!(self.screen, Screen::Map) {
                true
            } else if selected && (233..=235).contains(&topic) || !selected && topic == 236 {
                false
            } else if next_turn_shown {
                !(223..=228).contains(&topic)
            } else {
                topic != 229
            }
        };
        if let Some((topic, rect)) = self.help.at_where(id, x, y, allowed) {
            let extra = (topic.index == MELEE_TOPIC && matches!(self.screen, Screen::UnitSheet))
                .then(|| self.pages.get(&self.screen)?.melee_icon())
                .flatten()
                .and_then(weapon_topic);
            self.help_ui.request = Some(HelpRequest {
                topic: topic.index,
                extra,
                from: (
                    rect.0 as f32,
                    rect.1 as f32,
                    (rect.2 - rect.0 + 1) as f32,
                    (rect.3 - rect.1 + 1) as f32,
                ),
            });
        }
    }

    pub(crate) fn open_help_after_frame(&mut self) {
        if let Some(hit) = self.help_ui.spell.take() {
            self.open_spell_popup(hit);
            return;
        }
        let Some(request) = self.help_ui.request.take() else {
            return;
        };
        let mut parts = Vec::new();
        let Some(topic) = self.help.topic(request.topic) else {
            return;
        };
        let mut topic = topic.clone();
        let rules = &self.game.content().rules;
        let shown = |b: &f4x_def::rules::BuildingDef| b.help == Some(topic.index);
        if let Some((b, _)) = rules.buildings.iter().find(|(_, b)| shown(b)) {
            topic.text = self.building_text(b, &topic.text, true);
            if let Screen::City(city) = self.screen {
                topic.text += &self.units_line(self.game.city_race(city), b);
            }
        }
        let include = topic.include;
        parts.push(topic);
        if let Some(more) = include.and_then(|i| self.help.topic(i)) {
            parts.push(more.clone());
        }
        if let Some(weapon) = request.extra.and_then(|i| self.help.topic(i)) {
            parts.push(weapon.clone());
        }
        let lines = self.help_lines(&parts);
        self.open_popup(parts[0].title.clone(), lines, request.from, None);
    }

    fn open_spell_popup(&mut self, hit: SpellHit) {
        let def = self.game.content().rules.spells.get(hit.spell);
        let (title, help) = (self.names.spell(def.num).to_string(), def.help);
        let figure = self.spell_figure(hit.spell);
        let line = self.art.text_height(1) + 1.0;
        let beside = (FIGURE.1 / line).ceil() as usize;
        let mut lines = Vec::new();
        for fact in self.spell_fact_lines(hit.spell, hit.cost_here) {
            let width = if lines.len() < beside {
                TEXT_WIDTH - FIGURE.0 - FIGURE_GAP
            } else {
                TEXT_WIDTH
            };
            lines.extend(self.bm_wrap(1, &fact, width));
        }
        let mut parts = Vec::new();
        if let Some(topic) = self.help.topic_of(help) {
            parts.push(topic.clone());
            if let Some(more) = topic.include.and_then(|i| self.help.topic(i)) {
                parts.push(more.clone());
            }
        }
        lines.resize((lines.len() + 1).max(beside), String::new());
        lines.extend(self.help_lines(&parts));
        self.open_popup(title, lines, hit.area, figure);
    }

    fn help_lines(&self, parts: &[f4x_def::help::HelpTopic]) -> Vec<String> {
        let mut lines = Vec::new();
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                lines.push(String::new());
                lines.push(format!("\u{1}{}", part.title));
            }
            let text = crate::hotkeys::fill_keys(&part.text, &self.hotkeys);
            for paragraph in text.lines() {
                if paragraph.trim().is_empty() {
                    lines.push(String::new());
                } else {
                    lines.extend(self.bm_wrap(1, paragraph, TEXT_WIDTH));
                }
            }
        }
        lines
    }

    fn open_popup(
        &mut self,
        title: String,
        lines: Vec<String>,
        from: (f32, f32, f32, f32),
        figure: Option<SpellPicture>,
    ) {
        let frozen = Texture2D::from_image(&get_screen_data());
        frozen.set_filter(FilterMode::Nearest);
        self.modals.open(HelpPopup {
            title,
            lines,
            scroll: 0,
            from,
            opened: get_time(),
            frozen,
            figure,
        });
    }

    pub(crate) fn help_popup_frame(
        &mut self,
        mut popup: HelpPopup,
        input: &Input,
    ) -> Option<HelpPopup> {
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        clear_background(BLACK);
        draw_texture_ex(
            &popup.frozen,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(screen_width(), screen_height())),
                flip_y: true,
                ..Default::default()
            },
        );
        let line = self.art.text_height(1) + 1.0;
        let rows = row_heights(&popup.lines, line);
        let top_line = popup.scroll.min(popup.lines.len().saturating_sub(1));
        let shown = lines_that_fit(&rows, top_line, MAX_TEXT);
        let shown = shown.max(1);
        let room = ((MAX_TEXT / line).floor() as usize).max(1);
        let body_height: f32 = rows[top_line..(top_line + shown).min(rows.len())]
            .iter()
            .sum();
        let text_height = SPACE_ABOVE + TITLE_HEIGHT + ENTRY_GAP + body_height + SPACE_BELOW;
        let scroll_top = (100.0 - (text_height + 2.0 * ROLL) / 2.0).floor().max(0.0);
        let (left, width) = (SCROLL_LEFT, PAPER_WIDTH);
        let (top, height) = (scroll_top, text_height + 2.0 * ROLL);
        let (fx, fy, fw, fh) = popup.from;

        let grown = if self.prefs.get(Pref::ExpandingHelp) && self.help_ui.probe.is_none() {
            (((get_time() - popup.opened) / GROW_SECONDS) as f32).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let ease = 1.0 - (1.0 - grown) * (1.0 - grown);
        let mix = |a: f32, b: f32| a + (b - a) * ease;
        let (x, y, w, h) = (mix(fx, left), mix(fy, top), mix(fw, width), mix(fh, height));
        let paper_height = ROLL + text_height;
        let mut drawn = false;
        let clip_h = (top + paper_height - y).min(h).max(0.0);
        self.clipped((x, y, w, clip_h), |app| {
            drawn = app.draw_pic(&lay, "help", 0, 0, left, top).is_some();
        });
        if drawn {
            if grown >= 1.0 {
                self.draw_pic(&lay, "help", 1, 0, left, top + paper_height);
            }
        } else {
            let r = lay.rect((x, y, w, h));
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.86, 0.76, 0.55, 1.0));
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, Color::new(0.35, 0.22, 0.1, 1.0));
        }
        if grown < 1.0 {
            let from = lay.rect((fx, fy, fw, fh));
            let r = lay.rect((x, y, w, h));
            let rim = Color::new(0.95, 0.85, 0.45, 1.0);
            for (a, b) in [
                (vec2(from.x, from.y), vec2(r.x, r.y)),
                (vec2(from.right(), from.y), vec2(r.right(), r.y)),
                (vec2(from.x, from.bottom()), vec2(r.x, r.bottom())),
                (
                    vec2(from.right(), from.bottom()),
                    vec2(r.right(), r.bottom()),
                ),
            ] {
                draw_line(a.x, a.y, b.x, b.y, 1.0, rim);
            }
        }
        if grown >= 1.0 {
            let heading = popup.title.clone();
            let body: Vec<String> = popup.lines[top_line..top_line + shown].to_vec();
            let more = top_line + shown < popup.lines.len();
            let mark = Color::new(0.4, 0.05, 0.02, 1.0);
            let (cx, s) = (left + width - 30.0, 3.0);
            if more {
                let by = top + paper_height - 6.0;
                let (a, b, c) = (
                    lay.point(cx - s, by),
                    lay.point(cx + s, by),
                    lay.point(cx, by + 4.0),
                );
                draw_triangle(a, b, c, mark);
            }
            if top_line > 0 {
                let by = top + ROLL + 4.0;
                let (a, b, c) = (
                    lay.point(cx - s, by + 4.0),
                    lay.point(cx + s, by + 4.0),
                    lay.point(cx, by),
                );
                draw_triangle(a, b, c, mark);
            }
            let mut y = top + ROLL + SPACE_ABOVE;
            self.draw_styled(
                view,
                &Style::inked(4, Ink::Set(font_ramp::flat(47))),
                &heading,
                left + TITLE_LEFT,
                y,
            );
            y += TITLE_HEIGHT;
            if let Some(figure) = popup.figure.as_ref().filter(|_| top_line == 0) {
                let at = (left + TEXT_LEFT + TEXT_WIDTH - FIGURE.0, y);
                self.draw_spell_figure(&lay, figure, at, get_time() - popup.opened);
            }
            for (i, text) in body.iter().enumerate() {
                if let Some(heading) = text.strip_prefix('\u{1}') {
                    self.draw_styled(
                        view,
                        &Style::inked(4, Ink::Set(font_ramp::flat(47))),
                        heading,
                        left + TITLE_LEFT,
                        y,
                    );
                } else {
                    self.draw_styled(
                        view,
                        &Style::inked(1, Ink::Set(font_ramp::flat(55))),
                        text,
                        left + TEXT_LEFT,
                        y,
                    );
                }
                y += rows[top_line + i];
            }
        }
        let wheel = input.mouse_wheel().1;
        // The marks for more text are small, so a click near one counts.
        let marks = left + width - 30.0;
        let on_mark = |shown: bool, y: f32| {
            let place = lay.rect((marks - 8.0, y - 6.0, 16.0, 16.0));
            shown && input.mouse_pressed(MouseButton::Left) && place.contains(input.mouse.into())
        };
        let below = top_line + shown < popup.lines.len();
        let down = on_mark(below, top + paper_height - 6.0);
        let up = on_mark(top_line > 0, top + ROLL + 4.0);
        let scrolled = down
            || input.key_pressed(KeyCode::Down)
            || input.key_pressed(KeyCode::PageDown)
            || wheel < 0.0;
        let back = up
            || input.key_pressed(KeyCode::Up)
            || input.key_pressed(KeyCode::PageUp)
            || wheel > 0.0;
        let paged = input.key_pressed(KeyCode::PageDown) || input.key_pressed(KeyCode::PageUp);
        let leave = (input.any_key_pressed() && !(scrolled || back))
            || input.mouse_pressed(MouseButton::Left) && !(down || up)
            || input.mouse_pressed(MouseButton::Right);
        let step = if paged { room } else { 3 };
        if scrolled {
            popup.scroll = (popup.scroll + step).min(popup.lines.len().saturating_sub(shown));
        } else if back {
            popup.scroll = popup.scroll.saturating_sub(step);
        }
        (!leave).then_some(popup)
    }
}

fn row_heights(lines: &[String], line: f32) -> Vec<f32> {
    lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            if l.starts_with('\u{1}') {
                TITLE_HEIGHT
            } else if l.is_empty() && lines.get(i + 1).is_some_and(|n| n.starts_with('\u{1}')) {
                ENTRY_GAP
            } else {
                line
            }
        })
        .collect()
}

fn lines_that_fit(rows: &[f32], first: usize, room: f32) -> usize {
    let mut used = 0.0;
    let mut n = 0;
    while first + n < rows.len() && used + rows[first + n] <= room {
        used += rows[first + n];
        n += 1;
    }
    n.max(1)
}

fn event_topic(kind: EventKind) -> u16 {
    match kind {
        EventKind::Plague => 768,
        EventKind::PopulationBoom => 769,
        EventKind::ConjunctionSorcery => 770,
        EventKind::ConjunctionChaos => 771,
        EventKind::ConjunctionNature => 772,
        EventKind::BadMoon => 773,
        EventKind::GoodMoon => 774,
        EventKind::AetherFlux => 3060,
        _ => 775,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_scroll_holds_what_fits_between_its_rolls() {
        use super::*;
        let lines: Vec<String> = ["a", "b", "", "\u{1}Head", "c"]
            .into_iter()
            .map(String::from)
            .collect();
        let rows = row_heights(&lines, 8.0);
        assert_eq!(rows, [8.0, 8.0, ENTRY_GAP, TITLE_HEIGHT, 8.0]);
        assert_eq!(lines_that_fit(&rows, 0, 17.0), 2);
        assert_eq!(lines_that_fit(&rows, 0, 1000.0), 5);
        assert_eq!(lines_that_fit(&rows, 3, 5.0), 1, "one line at least");
        assert_eq!(lines_that_fit(&rows, 4, 8.0), 1);
    }

    #[test]
    fn every_event_has_a_topic_from_768_to_775() {
        use super::*;
        let all = [
            EventKind::Plague,
            EventKind::PopulationBoom,
            EventKind::ConjunctionSorcery,
            EventKind::ConjunctionChaos,
            EventKind::ConjunctionNature,
            EventKind::BadMoon,
            EventKind::GoodMoon,
            EventKind::ManaShort,
        ];
        let topics: Vec<u16> = all.into_iter().map(event_topic).collect();
        assert_eq!(topics, (768..=775).collect::<Vec<_>>());
    }

    use super::*;
    use crate::unit_sheet::melee_icon;

    #[test]
    fn each_weapon_quality_opens_its_own_topic() {
        let topics: Vec<_> = (0..4).map(|q| weapon_topic(melee_icon(q))).collect();
        assert_eq!(topics, [Some(384), Some(385), Some(386), Some(762)]);
    }
}
