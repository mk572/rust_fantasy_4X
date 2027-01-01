//! The big spell book (`Spellbook.c`'s "BigBook"): the Apprentice's library of every spell the
//! wizard can learn, the dialog that offers the spells to research next, and the notice of a spell
//! just learned.

use crate::font::{rgb, Effect, Style};
use crate::gfx::{clear_background, draw_rectangle, get_time};
use crate::input::Input;
use crate::modal::{keep, kind, priority, Modal};
use crate::page::Page;
use crate::page_turn::{Book, BookTurn};
use crate::spell_art::Role;
use crate::text::Args;
use crate::ui;
use f4x_core::world::Command;
use f4x_def::rules::SpellId;
use macroquad::prelude::*;

use crate::frame::Layout;
use crate::spellbook::BookPage;
use crate::view::{App, Screen};

const BIG_PAGE: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum BigMode {
    #[default]
    Apprentice,
    Research,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct BigBookUi {
    pub mode: BigMode,
    pub pages: Vec<BookPage>,
    pub first_research: usize,
    pub left: usize,
    pub turn: Option<BookTurn>,
}

pub(crate) fn describe_spell(help: &f4x_def::help::Help, topic: Option<u16>) -> String {
    help.topic_of(topic)
        .map(|t| t.text.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}

impl App {
    fn spell_text(&self, spell: SpellId) -> String {
        describe_spell(&self.help, self.game.content().rules.spells.get(spell).help)
    }

    pub fn open_apprentice(&mut self) {
        if let Some(book) = self.library_book() {
            self.open_page(Screen::Apprentice, book);
        }
    }

    pub(crate) fn library_book(&mut self) -> Option<BigBookUi> {
        let m = self.game.wizard(self.me)?;
        let all: Vec<SpellId> = m
            .known()
            .iter()
            .chain(m.researchable().iter())
            .copied()
            .collect();
        let mut pages = self.book_pages(&all, BIG_PAGE);
        let first_research = pages.len();
        pages.extend(self.research_pages());
        Some(BigBookUi {
            mode: BigMode::Apprentice,
            pages,
            first_research,
            left: first_research,
            turn: None,
        })
    }

    fn research_pages(&self) -> Vec<BookPage> {
        let offer = self
            .game
            .wizard(self.me)
            .map(|m| m.candidates())
            .unwrap_or_default();
        let page = |i: usize, title: &str| BookPage {
            title: title.to_string(),
            spells: offer
                .iter()
                .copied()
                .skip(i * BIG_PAGE)
                .take(BIG_PAGE)
                .collect(),
        };
        vec![
            page(0, &self.text("bigbook.research")),
            page(1, &self.text("bigbook.spells")),
        ]
    }

    pub fn open_research_choice(&mut self) {
        let book = BigBookUi {
            mode: BigMode::Research,
            pages: self.research_pages(),
            ..Default::default()
        };
        self.open_page(Screen::Research, book);
    }

    pub(crate) fn maybe_ask_for_research(&mut self) {
        if !matches!(self.screen, Screen::Map) || self.game.in_battle() || self.game.round() <= 1 {
            return;
        }
        let idle = self
            .game
            .wizard(self.me)
            .is_some_and(|m| m.researching().is_none() && !m.candidates().is_empty());
        if let Some(spell) = self.queued_research.filter(|_| idle) {
            self.queued_research = None;
            if self
                .game
                .wizard(self.me)
                .is_some_and(|m| m.candidates().contains(&spell))
            {
                let events = self.game.apply(
                    self.me,
                    Command::SetResearch {
                        player: self.me,
                        spell,
                    },
                );
                self.note(events);
                return;
            }
        }
        let alive = self.game.has_player(self.me)
            && !self.game.player(self.me).is_some_and(|p| p.is_defeated());
        if idle && alive && self.game.game_over().is_none() {
            self.open_research_choice();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_big_entry(
        &mut self,
        _lay: &Layout,
        view: (f32, f32, f32),
        spell: SpellId,
        x: f32,
        y: f32,
        research_page: bool,
        ink_override: Option<Color>,
    ) {
        let def = self.game.content().rules.spells.get(spell).clone();
        let magic = self.game.wizard(self.me);
        let known = magic.is_some_and(|m| m.knows(spell));
        let current = magic.is_some_and(|m| m.researching() == Some(spell));
        let research_left = magic.map_or(0, |m| m.research_remaining());
        let ink = Color::new(0.2, 0.12, 0.05, 1.0);
        let faint = Color::new(0.5, 0.4, 0.3, 1.0);
        let hot = crate::cycle::BIG_BOOK.colour(get_time());
        let color = ink_override.unwrap_or(if current {
            hot
        } else if known || research_page {
            ink
        } else {
            faint
        });
        let shown = self.names.spell(def.num).to_string();
        self.draw_styled(view, &Style::nearest(4, color), &shown, x, y);
        let line = if research_page {
            let bonus = self.game.wizard(self.me).map_or(0, |m| {
                m.research_bonus(
                    &self.game.content().rules,
                    self.game.content().rules.spells.get(spell),
                )
            });
            let cost = if current {
                research_left
            } else {
                def.research_cost as i32 * 100 / (100 + bonus)
            };
            let income = self.cache.income(&self.game, self.me).research.max(0);
            let turns = if income == 0 {
                999
            } else {
                (cost + income - 1) / income
            };
            self.text_with(
                "bigbook.research_cost",
                &Args::new().count("cost", cost).count("turns", turns),
            )
        } else if def.reform {
            self.text("spell.reform")
        } else {
            let cost = self.game.casting_cost(self.me, spell, false);
            let limit = self
                .game
                .wizard(self.me)
                .map_or(0, |m| m.casting_skill(&self.game.content().rules))
                .min(
                    self.game
                        .player(self.me)
                        .map_or(0, |p| p.treasury().mana.floor())
                        + self.cache.income(&self.game, self.me).split.mana.floor(),
                );
            let turns = if limit <= 0 {
                999
            } else {
                (cost + limit - 1) / limit
            };
            self.text_with(
                "bigbook.casting_cost",
                &Args::new().count("cost", cost).count("turns", turns),
            )
        };
        self.draw_styled(view, &Style::nearest(0, color), &line, x, y + 11.0);
        let text = self.spell_text(spell);
        let line_h = self.art.text_height(0) + 1.0;
        for (n, l) in self
            .bm_wrap(0, &text, 128.0)
            .into_iter()
            .take(3)
            .enumerate()
        {
            self.draw_styled(
                view,
                &Style::nearest(0, color),
                &l,
                x,
                y + 17.0 + line_h * n as f32,
            );
        }
    }
}
impl BigBookUi {
    pub(crate) fn draw_big_book(
        &mut self,
        app: &mut App,
        lay: &Layout,
        view: (f32, f32, f32),
        hide: Option<(usize, usize)>,
    ) {
        let (pages, left) = (self.pages.len(), self.left);
        let browsing = self.mode == BigMode::Apprentice;
        let corners = (browsing && left >= 1, browsing && left + 2 < pages);
        self.draw_big_spread(app, lay, view, left, left + 1, corners, hide);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_big_spread(
        &mut self,
        app: &mut App,
        lay: &Layout,
        view: (f32, f32, f32),
        left_i: usize,
        right_i: usize,
        corners: (bool, bool),
        hide: Option<(usize, usize)>,
    ) {
        let full = lay.rect(crate::resolution::SCREEN);
        if app.draw_pic(lay, "scroll", 6, 0, 0.0, 0.0).is_none() {
            draw_rectangle(
                full.x,
                full.y,
                full.w,
                full.h,
                Color::new(0.55, 0.4, 0.2, 1.0),
            );
        }
        if corners.0 {
            app.draw_pic(lay, "scroll", 7, 0, 15.0, 9.0);
        }
        if corners.1 {
            app.draw_pic(lay, "scroll", 8, 0, 289.0, 9.0);
        }
        for (side, page_i) in [(0usize, left_i), (1, right_i)] {
            let x0 = if side == 0 { 25.0 } else { 173.0 };
            let title = (x0 + if side == 0 { 66.0 } else { 58.0 }, 10.0);
            self.draw_big_page(app, lay, view, page_i, side == 1, x0, title, 0.0, hide);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_big_page(
        &mut self,
        app: &mut App,
        lay: &Layout,
        view: (f32, f32, f32),
        page_i: usize,
        right: bool,
        x0: f32,
        title: (f32, f32),
        dy: f32,
        hide: Option<(usize, usize)>,
    ) {
        let Some(page) = self.pages.get(page_i).cloned() else {
            return;
        };
        let starts_realm = page_i == self.first_research
            || page_i == 0
            || self
                .pages
                .get(page_i - 1)
                .is_none_or(|p| p.title != page.title);
        if !right || starts_realm {
            app.draw_styled(
                view,
                &Style::nearest(5, Color::new(0.45, 0.2, 0.1, 1.0)).center(),
                &page.title,
                title.0,
                title.1,
            );
        }
        let research_page = page_i >= self.first_research && self.mode == BigMode::Apprentice
            || self.mode == BigMode::Research;
        for (i, &spell) in page.spells.iter().enumerate() {
            if hide == Some((page_i, i)) {
                continue;
            }
            app.draw_big_entry(
                lay,
                view,
                spell,
                x0,
                28.0 + 37.0 * i as f32 + dy,
                research_page,
                None,
            );
        }
    }
}

pub(crate) struct MasteryNotice {
    caster: f4x_core::player::PlayerId,
    started: Option<f64>,
}

impl MasteryNotice {
    pub(crate) fn new(caster: f4x_core::player::PlayerId) -> Self {
        Self {
            caster,
            started: None,
        }
    }
}

impl Modal for MasteryNotice {
    fn kind(&self) -> &'static str {
        kind::MASTERY
    }
    fn priority(&self) -> u8 {
        priority::MASTERY
    }
    fn music(&self) -> Option<crate::audio::Track> {
        Some(crate::audio::Track::piece(crate::audio::music::SOM_STARTED))
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.mastery_notice_frame(*self, input))
    }
}

const MASTERY_STAGE: f64 = 0.11;
const MASTERY_STAGES: usize = 200;
const MASTERY_STARTS: &[usize] = &[0, 17, 33, 49];

impl App {
    pub fn open_test_mastery(&mut self, by: u8, seconds: f64) {
        self.modals.enqueue(MasteryNotice {
            caster: f4x_core::player::PlayerId(by),
            started: Some(get_time() - seconds),
        });
    }

    pub(crate) fn mastery_notice_frame(
        &mut self,
        mut notice: MasteryNotice,
        input: &Input,
    ) -> Option<MasteryNotice> {
        let started = *notice.started.get_or_insert_with(get_time);
        let stage = ((get_time() - started) / MASTERY_STAGE) as usize;
        if stage >= MASTERY_STAGES || input.dismisses() {
            return None;
        }
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        clear_background(BLACK);
        let part = MASTERY_STARTS
            .iter()
            .rposition(|&from| stage >= from)
            .unwrap_or(0);
        let mastery = crate::spell_of::spell_of(
            &self.game.content().rules,
            f4x_core::spell::special::SPELL_OF_MASTERY,
            None,
        );
        if let Some((lbx, entry)) =
            mastery.and_then(|num| self.art.spell_picture(num, &Role::Mastery(part as u8)))
        {
            let frames = self.art.frames(&lbx, entry).max(1);
            let frame = (stage - MASTERY_STARTS[part]) % frames;
            self.draw_pic(&lay, &lbx, entry, frame, 0.0, 0.0);
        }
        let args = self.wizard_arg(Args::new(), "wizard", notice.caster);
        let started_line = self.text_with("bigbook.mastery_started", &args);
        self.draw_styled(
            view,
            &Style::set(5, 5)
                .effect(Effect::Outline)
                .edge(rgb(0, 0, 0))
                .center(),
            &started_line,
            160.0,
            160.0,
        );
        let name = self.text("bigbook.mastery_name");
        self.draw_styled(
            view,
            &Style::set(5, 5)
                .effect(Effect::Outline)
                .edge(rgb(0, 0, 0))
                .center(),
            &name,
            160.0,
            180.0,
        );
        Some(notice)
    }
}

impl Page for BigBookUi {
    fn start_test_turn(&mut self, app: &mut App, forward: bool, seconds: f64) {
        Book::start_test_turn(self, app, forward, seconds);
    }

    fn frame(&mut self, app: &mut App, input: &Input) {
        match self.mode {
            BigMode::Apprentice => self.browse(app, input),
            BigMode::Research => self.choose_research(app, input),
        }
    }
}

impl Book for BigBookUi {
    const BIG: bool = true;

    fn left(&self) -> usize {
        self.left
    }

    fn set_left(&mut self, left: usize) {
        self.left = left;
    }

    fn turn(&self) -> Option<BookTurn> {
        self.turn
    }

    fn set_turn(&mut self, turn: Option<BookTurn>) {
        self.turn = turn;
    }

    fn draw_turn_spread(
        &mut self,
        app: &mut App,
        lay: &Layout,
        view: (f32, f32, f32),
        left_i: usize,
        right_i: usize,
        _input: &Input,
    ) {
        let corners = (left_i != 0, right_i + 2 < self.pages.len());
        self.draw_big_spread(app, lay, view, left_i, right_i, corners, None);
    }

    fn draw_turn_leaf(
        &mut self,
        app: &mut App,
        lay: &Layout,
        view: (f32, f32, f32),
        page_i: usize,
    ) {
        let right = page_i % 2 == 1;
        let title = (if right { 58.0 } else { 66.0 }, 30.0);
        self.draw_big_page(app, lay, view, page_i, right, 0.0, title, 20.0, None);
    }
}

impl BigBookUi {
    fn browse(&mut self, app: &mut App, input: &Input) {
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        if self.turn.is_some() && !app.book_turn_frame(self, input) {
            return;
        }
        let pages = self.pages.len();
        let left = self.left;
        let click_in =
            |x: f32, y: f32, w: f32, h: f32| ui::hit(lay.rect((x, y, w, h)), true, input).clicked();
        let (_, wheel) = input.mouse_wheel();
        let forward =
            click_in(290.0, 7.0, 16.0, 16.0) || input.key_pressed(KeyCode::Right) || wheel < 0.0;
        let back =
            click_in(15.0, 7.0, 16.0, 16.0) || input.key_pressed(KeyCode::Left) || wheel > 0.0;
        if forward && left + 2 < pages {
            app.turn_book_page(self, true, input);
            return;
        } else if back && left >= 2 {
            app.turn_book_page(self, false, input);
            return;
        } else if input.key_pressed(KeyCode::Escape)
            || input.key_pressed(KeyCode::F3)
            || input.mouse_pressed(MouseButton::Right)
            || click_in(
                0.0,
                25.0,
                crate::resolution::DESIGN_W,
                crate::resolution::DESIGN_H - 25.0,
            )
        {
            app.screen = Screen::Map;
            return;
        }
        clear_background(Color::new(0.03, 0.03, 0.05, 1.0));
        self.draw_big_book(app, &lay, view, None);
    }

    fn choose_research(&mut self, app: &mut App, input: &Input) {
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let clicked = input.mouse_pressed(MouseButton::Left);
        if clicked {
            for slot in 0..8usize {
                let (x, y) = (
                    25.0 + 147.0 * (slot / 4) as f32,
                    25.0 + 37.0 * (slot % 4) as f32,
                );
                if ui::hit(lay.rect((x, y, 110.0, 33.0)), true, input).hovered() {
                    let Some(spell) = app
                        .game
                        .wizard(app.me)
                        .and_then(|m| m.candidates().get(slot).copied())
                    else {
                        continue;
                    };
                    let events = app.game.apply(
                        app.me,
                        Command::SetResearch {
                            player: app.me,
                            spell,
                        },
                    );
                    let ok = !events
                        .iter()
                        .any(|e| matches!(e, f4x_core::world::Event::Rejected(_)));
                    app.note(events);
                    if ok {
                        app.screen = Screen::Map;
                        return;
                    }
                }
            }
        }
        clear_background(Color::new(0.03, 0.03, 0.05, 1.0));
        self.draw_big_book(app, &lay, view, None);
        app.draw_styled(
            view,
            &Style::set(5, 9)
                .effect(Effect::OutlineHeavy)
                .edge(rgb(0x08, 0x04, 0x04)),
            &app.text("bigbook.choose_research"),
            43.0,
            183.0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::help::{Help, HelpTopic};

    #[test]
    fn a_spells_description_is_the_text_of_its_topic() {
        let help = Help {
            topics: vec![HelpTopic {
                index: 2000,
                title: "Gaia's Blessing".into(),
                text: "A city's food\ngrows.".into(),
                picture: None,
                include: None,
            }],
            screens: Vec::new(),
        };
        assert_eq!(describe_spell(&help, Some(2000)), "A city's food grows.");
        assert_eq!(describe_spell(&help, None), "");
    }
}
