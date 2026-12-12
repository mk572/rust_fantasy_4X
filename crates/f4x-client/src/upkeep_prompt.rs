//! The question before the turn ends when the reserves cannot pay the upkeep: which lasting
//! spells and summoned creatures, which troops, ships and heroes to give up.
//! Without an answer the turn change lets go of the items with the highest upkeep. A second page appears when released
//! heroes bring more items home than the armory holds: which to disband for mana.

use crate::font::{rgb, Ink, Style};
use crate::font_ramp;
use crate::gfx::{draw_rectangle, draw_texture_ex, Texture2D};
use crate::input::Input;
use crate::text::{Args, Texts};
use f4x_core::player::shortfall::{ItemOverflow, TreasuryShortfall};
use f4x_core::player::upkeep::Shortfall;
use f4x_core::spell::cast::UpkeepKind;
use f4x_core::world::Command;
use macroquad::prelude::*;

use crate::frame::{Align, Layout};
use crate::modal::{keep, kind, Modal};
use crate::ui;
use crate::view::{App, HUMAN};

const ROW: f32 = 10.0;
const SHOWN: usize = 11;

/// A line of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Header(&'static str),
    Mana(usize),
    Troop(usize),
    Item(usize),
}

/// What is on the screen.
pub(crate) struct UpkeepPrompt {
    mana: Option<Shortfall>,
    mana_marked: Vec<bool>,
    troops: Option<TreasuryShortfall>,
    troop_marked: Vec<bool>,
    /// The second page: the items that do not fit, and which of them go.
    items: Option<ItemOverflow>,
    item_marked: Vec<bool>,
    cursor: usize,
}

impl Modal for UpkeepPrompt {
    fn kind(&self) -> &'static str {
        kind::UPKEEP
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.upkeep_prompt_frame(*self, input))
    }
}

const FOOD_WARNING: &str = "food_warning";

/// `Confirmation_Box` of the Next Turn button when the food does not last: "Some units do not
/// have enough food and will die unless you allocate more farmers in a city. Do you wish to
/// allow them to die?" Yes goes on to the turn (and the question of which to give up), No goes
/// back to the map.
pub(crate) struct FoodWarning;

impl Modal for FoodWarning {
    fn kind(&self) -> &'static str {
        FOOD_WARNING
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        let lay = Layout::new();
        let text = app.text("upkeep.food_warning");
        let answer = app.confirmation_box(&lay, &text, input);
        self.answered(app, answer)
    }
}

impl FoodWarning {
    /// What the answer does: Yes goes on to the turn, No closes the box, no answer keeps it.
    fn answered(self: Box<Self>, app: &mut App, answer: Option<bool>) -> Option<Box<dyn Modal>> {
        match answer {
            Some(true) => {
                app.ask_for_upkeep();
                None
            }
            Some(false) => None,
            None => Some(self),
        }
    }
}

impl App {
    /// A stone box of `height` with the frame's bottom edge: the stone of `resource.lbx` 0 and the
    /// last rows of 1, whose button wells a box with red buttons does not use.
    pub(crate) fn draw_stone_box(&mut self, lay: &Layout, x: f32, y: f32, height: f32) {
        let width = self
            .art_picture("resource", 0, 0)
            .map_or(0.0, |t| crate::resolution::logical_w(&t));
        self.draw_wide_stone_box(lay, x, y, width, height);
    }

    /// A stone box of any width: a box wider than the picture repeats a plain band of it.
    pub(crate) fn draw_wide_stone_box(
        &mut self,
        lay: &Layout,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    ) {
        const FOOT_ROWS: f32 = 6.0;
        self.draw_stone_across(lay, x, y, width, height - 4.0);
        if let Some(tex) = self.art_picture("resource", 1, 0) {
            let from = crate::resolution::logical_h(&tex) - FOOT_ROWS;
            stone_slice(
                lay,
                &tex,
                (from, FOOT_ROWS),
                (x, y + height - FOOT_ROWS),
                width,
            );
        }
    }

    /// One line of text on a stone box, in the colours of the original's confirmation boxes: the
    /// ink over the shadow colour `COL_ConfirmShadows`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn stone_text(
        &mut self,
        view: (f32, f32, f32),
        font: usize,
        ink: Ink,
        text: &str,
        x: f32,
        y: f32,
        align: Align,
    ) {
        let edge = rgb(0x41, 0x2C, 0x24);
        self.draw_styled(
            view,
            &Style::inked(font, ink).shadow().edge(edge).align(align),
            text,
            x,
            y,
        );
    }

    /// The stone of `resource.lbx` 0 down to `height`: the picture is only as tall as the
    /// original's short boxes, so a taller one repeats a plain band from its middle.
    pub(crate) fn draw_stone(&mut self, lay: &Layout, x: f32, y: f32, height: f32) {
        let width = self
            .art_picture("resource", 0, 0)
            .map_or(0.0, |t| crate::resolution::logical_w(&t));
        self.draw_stone_across(lay, x, y, width, height);
    }

    fn draw_stone_across(&mut self, lay: &Layout, x: f32, y: f32, width: f32, height: f32) {
        const BAND: (f32, f32) = (30.0, 20.0);
        let Some(tex) = self.art_picture("resource", 0, 0) else {
            return;
        };
        let h = crate::resolution::logical_h(&tex);
        let slice = |from: f32, rows: f32, at: f32| {
            stone_slice(lay, &tex, (from, rows), (x, y + at), width);
        };
        if height <= h {
            slice(0.0, height, 0.0);
            return;
        }
        // The top, then bands, then the picture's last rows.
        let tail = 12.0;
        slice(0.0, BAND.0, 0.0);
        let mut at = BAND.0;
        while at < height - tail {
            let rows = BAND.1.min(height - tail - at);
            slice(BAND.0, rows, at);
            at += rows;
        }
        slice(h - tail, tail, at);
    }
}

/// The columns of a picture `picture` wide that fill `width`, each as (from, how many, where):
/// the whole picture's left part for a width up to its own, else its left edge, its middle as
/// often as it fits and its right edge.
fn stone_columns(picture: f32, width: f32) -> Vec<(f32, f32, f32)> {
    const EDGE: f32 = 16.0;
    if width <= picture || picture <= 2.0 * EDGE {
        return vec![(0.0, width.min(picture), 0.0)];
    }
    let mut out = vec![(0.0, EDGE, 0.0)];
    let mut at = EDGE;
    while at < width - EDGE {
        let columns = (picture - 2.0 * EDGE).min(width - EDGE - at);
        out.push((EDGE, columns, at));
        at += columns;
    }
    out.push((picture - EDGE, EDGE, width - EDGE));
    out
}

/// The `rows` of a stone picture from row `from`, drawn `width` wide with its top left at `at`.
fn stone_slice(
    lay: &Layout,
    tex: &Texture2D,
    (from, rows): (f32, f32),
    (x, y): (f32, f32),
    width: f32,
) {
    for (left, columns, across) in stone_columns(crate::resolution::logical_w(tex), width) {
        let p = lay.point(x + across, y);
        draw_texture_ex(
            tex,
            p.x,
            p.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(columns * lay.scale, rows * lay.scale)),
                source: Some(crate::resolution::pixel_rect(Rect::new(
                    left, from, columns, rows,
                ))),
                ..Default::default()
            },
        );
    }
}

impl App {
    /// What an upkeep line of the mana shortfall says: "Haste on Spearmen", "Skeleton".
    fn upkeep_label(&self, line: &f4x_core::player::upkeep::UpkeepLine) -> String {
        let spell = |s: f4x_def::rules::SpellId| self.names.spell(s.num()).to_string();
        let spell_term = |s: f4x_def::rules::SpellId| self.names.spell_term(s.num());
        let unit = |u: hecs::Entity| {
            self.game
                .units()
                .unit_def(u)
                .map_or_else(String::new, |d| self.names.unit(d.num).to_string())
        };
        let unit_term = |u: hecs::Entity| {
            self.game
                .units()
                .unit_def(u)
                .map_or_else(Default::default, |d| self.names.unit_term(d.num))
        };
        let on = |s, target: f4x_lang::text::Term| {
            self.text_with(
                "upkeep.spell_on",
                &Args::new()
                    .term("spell", spell_term(s))
                    .term("target", target),
            )
        };
        match line.kind {
            UpkeepKind::Global(s) => spell(s),
            UpkeepKind::City(c, s) => on(s, f4x_lang::text::Term::plain(self.city_name(c))),
            UpkeepKind::UnitSpell(u, s) => on(s, unit_term(u)),
            UpkeepKind::Unit(u) => unit(u),
        }
    }

    /// What a troop line of the gold and food shortfall says: its unit's name.
    fn troop_label(&self, line: &f4x_core::player::shortfall::TroopLine) -> String {
        self.game
            .units()
            .unit_def(line.unit)
            .map_or_else(String::new, |d| self.names.unit(d.num).to_string())
    }
}

impl UpkeepPrompt {
    /// Marks what the turn change would give up by itself, so Enter keeps the default.
    pub(crate) fn new(mana: Option<Shortfall>, troops: Option<TreasuryShortfall>) -> Self {
        let mana_marked = mana.as_ref().map_or_else(Vec::new, |m| {
            let default = m.default_release();
            m.lines.iter().map(|l| default.contains(&l.kind)).collect()
        });
        let troop_marked = troops.as_ref().map_or_else(Vec::new, |t| {
            t.troops
                .iter()
                .map(|l| t.default_release.contains(&l.unit))
                .collect()
        });
        let mut prompt = Self {
            mana,
            mana_marked,
            troops,
            troop_marked,
            items: None,
            item_marked: Vec::new(),
            cursor: 0,
        };
        prompt.cursor = prompt.first_selectable();
        prompt
    }

    fn lines(&self) -> Vec<Line> {
        let mut out = Vec::new();
        if let Some(items) = &self.items {
            out.push(Line::Header("upkeep.too_many_items"));
            out.extend((0..items.lines.len()).map(Line::Item));
            return out;
        }
        if let Some(m) = &self.mana {
            out.push(Line::Header("upkeep.mana"));
            out.extend((0..m.lines.len()).map(Line::Mana));
        }
        if let Some(t) = &self.troops {
            out.push(Line::Header("upkeep.gold_and_food"));
            out.extend((0..t.troops.len()).map(Line::Troop));
        }
        out
    }

    fn first_selectable(&self) -> usize {
        self.lines()
            .iter()
            .position(|l| !matches!(l, Line::Header(_)))
            .unwrap_or(0)
    }

    fn released_units(&self) -> Vec<hecs::Entity> {
        self.troops.as_ref().map_or_else(Vec::new, |t| {
            t.troops
                .iter()
                .zip(&self.troop_marked)
                .filter(|(_, &m)| m)
                .map(|(l, _)| l.unit)
                .collect()
        })
    }

    fn released_upkeep(&self) -> Vec<UpkeepKind> {
        self.mana.as_ref().map_or_else(Vec::new, |m| {
            m.lines
                .iter()
                .zip(&self.mana_marked)
                .filter(|(_, &x)| x)
                .map(|(l, _)| l.kind)
                .collect()
        })
    }

    fn scrapped(&self) -> Vec<f4x_core::item::armory::ItemSpot> {
        self.items.as_ref().map_or_else(Vec::new, |o| {
            o.lines
                .iter()
                .zip(&self.item_marked)
                .filter(|(_, &m)| m)
                .map(|(l, _)| l.spot)
                .collect()
        })
    }

    fn toggle(&mut self, line: Line) {
        let flip = |v: &mut Vec<bool>, i: usize| v[i] = !v[i];
        match line {
            Line::Mana(i) => flip(&mut self.mana_marked, i),
            Line::Troop(i) => flip(&mut self.troop_marked, i),
            Line::Item(i) => flip(&mut self.item_marked, i),
            Line::Header(_) => {}
        }
    }

    fn marked(&self, line: Line) -> bool {
        match line {
            Line::Mana(i) => self.mana_marked[i],
            Line::Troop(i) => self.troop_marked[i],
            Line::Item(i) => self.item_marked[i],
            Line::Header(_) => false,
        }
    }

    /// What the line says, and its price on the right.
    fn text(&self, app: &App, line: Line) -> (String, String) {
        let texts = &app.texts;
        let count = |key: &str, n: i32| texts.get(key, &Args::new().count("n", n));
        match line {
            Line::Mana(i) => {
                let Some(l) = self.mana.as_ref().and_then(|o| o.lines.get(i)) else {
                    return (String::new(), String::new());
                };
                (
                    app.upkeep_label(l),
                    texts.get(
                        "upkeep.price_mana",
                        &Args::new().text("n", texts.half_amount(l.mana)),
                    ),
                )
            }
            Line::Troop(i) => {
                let Some(l) = self.troops.as_ref().and_then(|o| o.troops.get(i)) else {
                    return (String::new(), String::new());
                };
                let mut label = app.troop_label(l);
                if l.hero {
                    label.push_str(&texts.get("upkeep.hero_note", &Args::new()));
                } else if l.ship && l.aboard > 0 {
                    label.push_str(&count("upkeep.ship_note", l.aboard as i32));
                }
                let price = Args::new()
                    .text("gold", texts.half_amount(l.gold))
                    .text("food", texts.half_amount(l.food));
                (label, texts.get("upkeep.price_gold_food", &price))
            }
            Line::Item(i) => {
                let Some(l) = self.items.as_ref().and_then(|o| o.lines.get(i)) else {
                    return (String::new(), String::new());
                };
                (
                    app.names.item_name(&l.item, &app.texts),
                    count("upkeep.price_item", l.mana),
                )
            }
            Line::Header(key) => (texts.get(key, &Args::new()), String::new()),
        }
    }

    /// The line under the list: what is still missing after the marked ones go.
    fn status(&self, texts: &Texts) -> (String, bool) {
        let none = Args::new();
        if let Some(o) = &self.items {
            let n = self.item_marked.iter().filter(|&&m| m).count();
            return if n >= o.excess {
                (texts.get("upkeep.enough_items", &none), true)
            } else {
                let more = Args::new().count("n", o.excess - n);
                (texts.get("upkeep.mark_more", &more), false)
            };
        }
        let mut missing = Vec::new();
        if let Some(m) = &self.mana {
            let freed: f4x_def::half_int::HalfInt = m
                .lines
                .iter()
                .zip(&self.mana_marked)
                .filter(|(_, &x)| x)
                .map(|(l, _)| l.mana)
                .sum();
            let short = (m.owed - freed - m.reserve).max(f4x_def::half_int::HalfInt::ZERO);
            if short > f4x_def::half_int::HalfInt::ZERO {
                missing.push(texts.get(
                    "upkeep.short_mana",
                    &Args::new().text("n", texts.half_amount(short)),
                ));
            }
        }
        if let Some(t) = &self.troops {
            let (food, gold) = t.missing(&self.released_units());
            if food > f4x_def::half_int::HalfInt::ZERO {
                missing.push(texts.get(
                    "upkeep.short_food",
                    &Args::new().text("n", texts.half_amount(food)),
                ));
            }
            if gold > f4x_def::half_int::HalfInt::ZERO {
                missing.push(texts.get(
                    "upkeep.short_gold",
                    &Args::new().text("n", texts.half_amount(gold)),
                ));
            }
        }
        if missing.is_empty() {
            (texts.get("upkeep.enough", &none), true)
        } else {
            let args = Args::new().list("missing", missing);
            (texts.get("upkeep.short_by", &args), false)
        }
    }
}

impl App {
    /// Ends the turn, first asking what to give up if a reserve cannot pay the upkeep.
    pub(crate) fn request_end_turn(&mut self) {
        let starving = self
            .game
            .treasury_shortfall(HUMAN)
            .is_some_and(|t| t.missing(&[]).0 > f4x_def::half_int::HalfInt::ZERO);
        if starving && !self.modals.has(FOOD_WARNING) {
            self.modals.open(FoodWarning);
        } else {
            self.ask_for_upkeep();
        }
    }

    /// The question of what to give up, or the end of the turn if nothing is short.
    fn ask_for_upkeep(&mut self) {
        let mana = self.game.upkeep_shortfall(HUMAN);
        let troops = self.game.treasury_shortfall(HUMAN);
        if (mana.is_some() || troops.is_some()) && !self.modals.has(kind::UPKEEP) {
            self.modals.open(UpkeepPrompt::new(mana, troops));
        } else {
            self.finish_turn();
        }
    }

    /// For screenshots: run the human out of gold and mana, with a hero and some troops to lose,
    /// and open the prompt.
    pub(crate) fn open_test_upkeep(&mut self) {
        let Some(at) = self.game.economy().cities().first().map(|c| c.2) else {
            return;
        };
        let rules = &self.game.content().rules;
        let troops: Vec<_> = [
            104, /* high_men_spearmen */
            105, /* high_men_swordsmen */
            106, /* high_men_bowmen */
        ]
        .iter()
        .filter_map(|&id| rules.units.id_numbered(id))
        .collect();
        let spells: Vec<_> = rules
            .spells
            .defs()
            .iter()
            .filter(|s| s.upkeep > 0 && s.target == f4x_def::rules::SpellTarget::None)
            .take(2)
            .filter_map(|s| rules.spells.id_numbered(s.num))
            .collect();
        for u in troops.iter().cycle().take(6) {
            self.game.world_mut().spawn_unit(HUMAN, at, *u);
        }
        self.spawn_test_hero(at);
        if let Some(t) = self.game.world_mut().treasury_mut(HUMAN) {
            t.gold = f4x_def::half_int::HalfInt::ZERO;
            t.mana = f4x_def::half_int::HalfInt::ZERO;
        }
        for spell in spells {
            self.game.world_mut().attach_enchantment(
                f4x_core::rules::exec::Target::Player(HUMAN),
                spell,
                HUMAN,
            );
        }
        self.game.apply(
            HUMAN,
            Command::SetTaxRate {
                player: HUMAN,
                rate: 0,
            },
        );
        self.request_end_turn();
    }

    pub(crate) fn finish_turn(&mut self) {
        // The hourglass is drawn for a frame before the computer plays.
        self.turn_pending = 2;
    }

    /// Play the turn change once the hourglass has been shown.
    pub(crate) fn run_pending_turn(&mut self) {
        if self.turn_pending == 2 {
            self.turn_pending = 1;
            return;
        }
        self.turn_pending = 0;
        self.end_turn();
    }

    /// Send what the player chose, then end the turn.
    fn answer_upkeep(&mut self, prompt: &UpkeepPrompt) {
        let items = prompt.released_upkeep();
        if !items.is_empty() {
            let events = self.game.apply(
                HUMAN,
                Command::ReleaseUpkeep {
                    player: HUMAN,
                    items,
                },
            );
            self.note(events);
        }
        let units = prompt.released_units();
        let scrap = prompt.scrapped();
        if !units.is_empty() {
            let events = self.game.apply(
                HUMAN,
                Command::ReleaseTroops {
                    player: HUMAN,
                    units,
                    scrap,
                },
            );
            self.note(events);
        }
        self.finish_turn();
    }

    /// One frame of the prompt; returns whether it took the frame.
    pub(crate) fn upkeep_prompt_frame(
        &mut self,
        mut prompt: UpkeepPrompt,
        input: &Input,
    ) -> Option<UpkeepPrompt> {
        // The game may have changed under it (a building sold, a spell turned off): the prompt
        // goes if nothing is short any more.
        if self.game.upkeep_shortfall(HUMAN).is_none()
            && self.game.treasury_shortfall(HUMAN).is_none()
        {
            return None;
        }
        let lines = prompt.lines();
        let n = lines.len();
        let rows = n.min(SHOWN);
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let (bx, bw) = (68.0, 185.0);
        let bh = 62.0 + rows as f32 * ROW;
        let by = ((crate::resolution::DESIGN_H - bh) / 2.0).floor();
        let first = prompt
            .cursor
            .saturating_sub(SHOWN - 1)
            .min(n.saturating_sub(rows));
        let row_rect = |i: usize| {
            lay.rect((
                bx + 4.0,
                by + 24.0 + (i - first) as f32 * ROW,
                bw - 8.0,
                ROW,
            ))
        };
        // The buttons of `Confirmation_Box`: Yes at 101, No at 18, 15 below the text.
        let yes_at = (bx + 101.0, by + bh - 19.0);
        let no_at = (bx + 18.0, by + bh - 19.0);
        let yes = ui::hit(lay.rect((yes_at.0, yes_at.1, 33.0, 17.0)), true, input);
        let no = ui::hit(lay.rect((no_at.0, no_at.1, 33.0, 17.0)), true, input);

        let mut confirm = input.key_pressed(KeyCode::Enter) || input.key_pressed(KeyCode::Y);
        let mut cancelled = input.key_pressed(KeyCode::Escape) || input.key_pressed(KeyCode::N);
        let selectable = |i: usize| !matches!(lines[i], Line::Header(_));
        if input.key_pressed(KeyCode::Down) {
            if let Some(i) = (prompt.cursor + 1..n).find(|&i| selectable(i)) {
                prompt.cursor = i;
            }
        }
        if input.key_pressed(KeyCode::Up) {
            if let Some(i) = (0..prompt.cursor).rev().find(|&i| selectable(i)) {
                prompt.cursor = i;
            }
        }
        if input.key_pressed(KeyCode::Space) {
            prompt.toggle(lines[prompt.cursor]);
        }
        if input.mouse_pressed(MouseButton::Left) {
            if yes.clicked() {
                confirm = true;
            } else if no.clicked() {
                cancelled = true;
            } else if let Some(i) = (first..first + rows)
                .find(|&i| selectable(i) && ui::hit(row_rect(i), true, input).clicked())
            {
                prompt.cursor = i;
                prompt.toggle(lines[i]);
            }
        }
        if cancelled {
            if prompt.items.is_some() {
                // Back to the first page.
                prompt.items = None;
                prompt.item_marked.clear();
                prompt.cursor = prompt.first_selectable();
                return Some(prompt);
            }
            return None;
        }
        if confirm {
            if prompt.items.is_none() {
                let released = prompt.released_units();
                if let Some(over) = self.game.item_overflow(HUMAN, &released) {
                    prompt.item_marked = over
                        .lines
                        .iter()
                        .map(|l| over.default_scrap.contains(&l.spot))
                        .collect();
                    prompt.items = Some(over);
                    prompt.cursor = prompt.first_selectable();
                    return Some(prompt);
                }
            }
            self.answer_upkeep(&prompt);
            return None;
        }

        // The box of `Confirmation_Box_Draw`: the stone of `resource.lbx` 0 and 1, the text in the
        // grey ramp `COL_Dialog_Text` over the shadow colour `COL_ConfirmShadows` (17).
        self.draw_stone(&lay, bx, by, bh - 22.0);
        self.draw_pic(&lay, "resource", 1, 0, bx, by + bh - 24.0);
        let edge = rgb(0x41, 0x2C, 0x24);
        let dialog = Ink::Set(font_ramp::DIALOG_TEXT);
        let light = dialog;
        let gold = Ink::Set(font_ramp::NOTIFY_TEXT);
        // What is marked to go: the gold of the notification boxes, besides the red box.
        let red = Ink::Set(font_ramp::NOTIFY_TEXT);
        let say = |app: &mut App, ink: Ink, text: &str, x: f32, y: f32, align: Align| {
            app.draw_styled(
                view,
                &Style::inked(1, ink).shadow().edge(edge).align(align),
                text,
                x,
                y,
            );
        };
        let middle = bx + bw / 2.0;
        say(
            self,
            light,
            &self.text("upkeep.reserves_short"),
            middle,
            by + 4.0,
            Align::Center,
        );
        say(
            self,
            gold,
            &self.text("upkeep.click_to_mark"),
            middle,
            by + 14.0,
            Align::Center,
        );
        for (i, &line) in lines.iter().enumerate().skip(first).take(rows) {
            let y = by + 24.0 + (i - first) as f32 * ROW;
            let (label, price) = prompt.text(self, line);
            if let Line::Header(_) = line {
                say(self, gold, &label, bx + 8.0, y + 1.0, Align::Left);
                continue;
            }
            if i == prompt.cursor {
                let r = row_rect(i);
                draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.5, 0.38, 0.26, 1.0));
            }
            // A long name gives way to the figures that follow it.
            let room = bw - 19.0 - 8.0 - self.art.text_width(1, &price) - 6.0;
            let mut label = label;
            while label.chars().count() > 1 && self.art.text_width(1, &label) > room {
                label.pop();
            }
            let marked = prompt.marked(line);
            let b = lay.rect((bx + 8.0, y + 1.0, 7.0, 7.0));
            draw_rectangle(b.x, b.y, b.w, b.h, Color::new(0.12, 0.08, 0.05, 1.0));
            if marked {
                draw_rectangle(
                    b.x + lay.scale,
                    b.y + lay.scale,
                    b.w - 2.0 * lay.scale,
                    b.h - 2.0 * lay.scale,
                    rgb(0x75, 0x24, 0x24),
                );
            }
            say(
                self,
                if marked { red } else { light },
                &label,
                bx + 19.0,
                y + 1.0,
                Align::Left,
            );
            say(
                self,
                if marked { red } else { light },
                &price,
                bx + bw - 8.0,
                y + 1.0,
                Align::Right,
            );
        }
        let (status, fine) = prompt.status(&self.texts);
        let ok_colour = if fine { light } else { red };
        say(
            self,
            ok_colour,
            &status,
            bx + 8.0,
            by + bh - 33.0,
            Align::Left,
        );
        if first + rows < n {
            say(
                self,
                gold,
                &self.text("upkeep.more_below"),
                bx + bw - 8.0,
                by + bh - 33.0,
                Align::Right,
            );
        }
        self.draw_pic(
            &lay,
            "resource",
            3,
            usize::from(yes.held()),
            yes_at.0,
            yes_at.1,
        );
        self.draw_pic(
            &lay,
            "resource",
            4,
            usize::from(no.held()),
            no_at.0,
            no_at.1,
        );
        Some(prompt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_app::shipped;
    use f4x_core::player::upkeep::UpkeepLine;
    use f4x_def::testdir::TestResult;

    /// Three lasting global spells of 10, 20 and 30 mana a turn, oldest first, and a reserve of
    /// `reserve` against the 60 owed.
    fn short_of_mana(reserve: i32) -> Result<Shortfall, Box<dyn std::error::Error>> {
        let spells = &shipped::content().rules.spells;
        let line = |id: u16, mana| -> Result<UpkeepLine, String> {
            let spell = spells.id_numbered(id).ok_or(format!("no spell {id}"))?;
            Ok(UpkeepLine {
                kind: UpkeepKind::Global(spell),
                mana,
                cost: 0,
            })
        };
        Ok(Shortfall {
            reserve: f4x_def::half_int::HalfInt::from_int(reserve),
            owed: f4x_def::half_int::HalfInt::from_int(60),
            lines: vec![
                line(
                    158, /* crusade */
                    f4x_def::half_int::HalfInt::from_int(10),
                )?,
                line(
                    116, /* chaos_surge */
                    f4x_def::half_int::HalfInt::from_int(20),
                )?,
                line(
                    120, /* armageddon */
                    f4x_def::half_int::HalfInt::from_int(30),
                )?,
            ],
        })
    }

    #[test]
    fn yes_to_the_food_warning_goes_on_to_the_turn_and_no_stays_on_the_map() {
        let answer = |answer| {
            let mut app = App::for_test();
            let kept = Box::new(FoodWarning).answered(&mut app, answer).is_some();
            (kept, app.turn_pending)
        };
        assert_eq!(answer(None), (true, 0), "no answer keeps the box");
        assert_eq!(answer(Some(false)), (false, 0), "No closes it, no turn");
        assert_eq!(answer(Some(true)), (false, 2), "Yes starts the turn change");
    }

    #[test]
    fn the_food_warning_has_the_originals_words() {
        let text = shipped::texts().get("upkeep.food_warning", &Args::new());
        assert!(text.starts_with("Some units do not have enough food"));
        assert!(text.ends_with("Do you wish to allow them to die?"));
    }

    #[test]
    fn what_the_turn_change_would_give_up_starts_marked_and_the_cursor_skips_the_header(
    ) -> TestResult {
        let prompt = UpkeepPrompt::new(Some(short_of_mana(25)?), None);
        assert_eq!(prompt.mana_marked, [false, true, true]);
        assert_eq!(prompt.released_upkeep().len(), 2);
        assert_eq!(prompt.lines()[prompt.cursor], Line::Mana(0));
        assert!(prompt.marked(Line::Mana(2)) && !prompt.marked(Line::Mana(0)));
        Ok(())
    }

    #[test]
    fn a_troop_that_eats_a_half_food_shows_the_half_glyph() {
        use f4x_def::half_int::HalfInt;
        let texts = shipped::texts();
        assert_eq!(texts.half_amount(HalfInt::from_int(2)), "2");
        assert_eq!(texts.half_amount(HalfInt::from_raw(1)), "\u{bd}");
        assert_eq!(texts.half_amount(HalfInt::from_raw(5)), "2\u{bd}");
    }

    #[test]
    fn marking_a_line_changes_what_is_released_and_what_is_still_missing() -> TestResult {
        let texts = shipped::texts();
        let mut prompt = UpkeepPrompt::new(Some(short_of_mana(25)?), None);
        assert_eq!(
            prompt.status(texts),
            ("Enough: the rest is paid.".to_string(), true)
        );
        prompt.toggle(Line::Mana(2));
        let (text, enough) = prompt.status(texts);
        assert!(!enough);
        assert_eq!(
            text, "Short by 15 mana: the costliest upkeep goes.",
            "20 freed, 25 in the reserve, 60 owed"
        );
        prompt.toggle(Line::Mana(0));
        assert_eq!(
            prompt.status(texts).0,
            "Short by 5 mana: the costliest upkeep goes."
        );
        prompt.toggle(Line::Mana(2));
        assert!(prompt.status(texts).1);
        prompt.toggle(Line::Header("upkeep.mana"));
        assert_eq!(prompt.released_upkeep().len(), 3);
        Ok(())
    }

    #[test]
    fn a_line_reads_as_its_label_and_its_price() -> TestResult {
        let prompt = UpkeepPrompt::new(Some(short_of_mana(25)?), None);
        let app = App::for_test();
        assert_eq!(
            prompt.text(&app, Line::Mana(1)),
            ("Chaos Surge".to_string(), "20 mana".to_string())
        );
        assert_eq!(
            prompt.text(&app, Line::Mana(9)),
            (String::new(), String::new())
        );
        Ok(())
    }
}
