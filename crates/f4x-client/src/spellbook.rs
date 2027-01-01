//! The spell book: the small book the wizard casts from (`Spellbook_Screen`, `SBookScr.c`), drawn
//! on the original's two-page picture.

use crate::font::{Ink, Style};
use crate::font_ramp;
use crate::gfx::{
    clear_background, draw_rectangle, draw_rectangle_lines, get_time, screen_height, screen_width,
};
use crate::input::Input;
use crate::page::Page;
use crate::page_turn::{Book, BookTurn};
use crate::spell_help::SpellHit;
use crate::text::Args;
use crate::ui;
use f4x_core::rules::effects::SpellTag;
use f4x_core::rules::exec::Target;
use f4x_core::spell::hero::HeroSummon;
use f4x_core::world::Command;
use f4x_def::rules::{CastContext, Realm, SpellId, SpellTarget};
use macroquad::prelude::*;

use crate::frame::Layout;
use crate::view::{App, Screen};

#[derive(Clone, Copy)]
pub(crate) struct Targeting {
    pub spell: SpellId,
    pub resolve: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct BookPage {
    pub title: String,
    pub spells: Vec<SpellId>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum BookFilter {
    All,
    Known,
    #[default]
    KnownOverland,
    KnownBattle,
}

impl BookFilter {
    fn next(self) -> Self {
        match self {
            BookFilter::All => BookFilter::Known,
            BookFilter::Known => BookFilter::KnownOverland,
            BookFilter::KnownOverland => BookFilter::KnownBattle,
            BookFilter::KnownBattle => BookFilter::All,
        }
    }

    fn text_key(self) -> &'static str {
        match self {
            BookFilter::All => "spell.show_all",
            BookFilter::Known => "spell.show_known",
            BookFilter::KnownOverland => "spell.show_overland",
            BookFilter::KnownBattle => "spell.show_battle",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum BookSort {
    #[default]
    Name,
    ManaCost,
}

impl BookSort {
    fn next(self) -> Self {
        match self {
            BookSort::Name => BookSort::ManaCost,
            BookSort::ManaCost => BookSort::Name,
        }
    }

    fn text_key(self) -> &'static str {
        match self {
            BookSort::Name => "spell.sort_name",
            BookSort::ManaCost => "spell.sort_cost",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BookAsk {
    Learn(SpellId),
    Say(&'static str),
}

#[derive(Debug, Clone, Default)]
pub(crate) struct BookUi {
    pub sort: BookSort,
    pub ask: Option<BookAsk>,
    pub filter: BookFilter,
    pub pages: Vec<BookPage>,
    pub left: usize,
    pub last_left: usize,
    pub replace: Option<(SpellId, bool)>,
    pub combat: Option<std::collections::HashMap<SpellId, CombatEntry>>,
    pub turn: Option<BookTurn>,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct BookPrefs {
    pub sort: BookSort,
    pub filter: BookFilter,
    pub last_left: usize,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct CombatEntry {
    pub cost: i32,
    pub extra: bool,
    pub icons: usize,
    pub charges: Option<(u32, u32, Option<u32>)>,
}

fn realm_symbol(realm: Option<Realm>) -> String {
    realm.unwrap_or(Realm::Arcane).symbol().to_string()
}

const BOOK_REALMS: &[Realm] = &[
    Realm::Arcane,
    Realm::Chaos,
    Realm::Death,
    Realm::Life,
    Realm::Nature,
    Realm::Sorcery,
];

pub(crate) const SMALL_PAGE: usize = 6;

impl App {
    pub(crate) fn book_pages(&self, spells: &[SpellId], per_page: usize) -> Vec<BookPage> {
        self.book_pages_sorted(spells, per_page, None)
    }

    pub(crate) fn book_pages_sorted(
        &self,
        spells: &[SpellId],
        per_page: usize,
        sort: Option<BookSort>,
    ) -> Vec<BookPage> {
        let rules = &self.game.content().rules;
        let mut pages: Vec<BookPage> = Vec::new();
        for &realm in BOOK_REALMS {
            let mut of: Vec<SpellId> = spells
                .iter()
                .copied()
                .filter(|&s| rules.spells.get(s).realm == realm)
                .collect();
            match sort {
                None => of.sort(),
                Some(BookSort::Name) => {
                    of.sort_by_key(|&s| self.names.spell(rules.spells.get(s).num).to_string())
                }
                Some(BookSort::ManaCost) => of.sort_by_key(|&s| {
                    (
                        self.game.casting_cost(self.me, s, false),
                        self.names.spell(rules.spells.get(s).num).to_string(),
                    )
                }),
            }
            let title = self.names.realm(realm);
            for chunk in of.chunks(per_page) {
                pages.push(BookPage {
                    title: title.to_string(),
                    spells: chunk.to_vec(),
                });
            }
        }
        if pages.len() % 2 == 1 {
            pages.push(BookPage::default());
        }
        pages
    }

    fn book_spell_usable(&self, spell: SpellId) -> bool {
        self.game.wizard(self.me).is_some_and(|m| m.knows(spell))
            && self
                .game
                .content()
                .rules
                .spells
                .get(spell)
                .contexts
                .contains(&CastContext::Overland)
    }

    fn why_not_learnable(&self, spell: SpellId) -> BookAsk {
        let Some(m) = self.game.wizard(self.me) else {
            return BookAsk::Say("spell.cannot_learn_yet");
        };
        let realm = Some(self.game.content().rules.spells.get(spell).realm);
        if realm.is_some_and(|r| r != Realm::Arcane)
            && realm.is_some_and(|r| m.books().get(&r).copied().unwrap_or(0) == 0)
        {
            return BookAsk::Say("spell.lack_books");
        }
        if m.candidates().contains(&spell) {
            BookAsk::Learn(spell)
        } else {
            BookAsk::Say("spell.cannot_learn_yet")
        }
    }

    fn info_box(&mut self, text: &str, input: &Input) -> bool {
        let (w, h) = (screen_width(), screen_height());
        let (bw, bh) = (w.min(560.0), 130.0);
        let (x, y) = ((w - bw) / 2.0, (h - bh) / 2.0);
        draw_rectangle(x, y, bw, bh, Color::new(0.08, 0.06, 0.04, 0.96));
        draw_rectangle_lines(x, y, bw, bh, 3.0, crate::ui::GOLD);
        crate::frame::text_centered(text, w / 2.0, y + 45.0, 22.0, WHITE);
        let ok = crate::ui::button(
            Rect::new(x + bw / 2.0 - 50.0, y + 70.0, 100.0, 36.0),
            &self.text("ui.ok"),
            true,
            input,
        );
        ok || input.key_pressed(KeyCode::Enter)
            || input.key_pressed(KeyCode::Escape)
            || input.key_pressed(KeyCode::Space)
    }

    pub(crate) fn aim_paid_spell(&mut self, spell: SpellId) {
        self.screen = Screen::Map;
        if f4x_core::spell::hero::HeroSummon::Resurrection
            .is_in(self.game.content().rules.spells.get(spell))
        {
            self.open_resurrect(spell, true);
            return;
        }
        if self.game.content().rules.spells.get(spell).target == SpellTarget::EnemyWizard {
            self.open_wizard_pick(spell, true);
            return;
        }
        if self.game.content().rules.spells.get(spell).target == SpellTarget::GlobalEnchantment {
            self.open_global_pick(spell, true);
            return;
        }
        let t = Targeting {
            spell,
            resolve: true,
        };
        if let Some(cities) = self.city_choices(spell) {
            self.pick_city_for(t, cities);
            return;
        }
        self.targeting = Some(t);
    }

    pub(crate) fn begin_cast(&mut self, spell: SpellId) {
        let def = self.game.content().rules.spells.get(spell);
        if let Some(craft) = f4x_core::item::crafting::Craft::from_spell(def) {
            self.open_craft(craft);
            return;
        }
        if self.game.spell_takes_extra_mana(spell) {
            self.cast_extra = 0;
            self.modals.open(crate::extra_mana::ExtraMana::new(spell));
            return;
        }
        self.cast_extra = 0;
        self.continue_cast(spell);
    }

    pub(crate) fn chosen_extra(&self, spell: SpellId) -> i32 {
        if self.game.spell_takes_extra_mana(spell) {
            self.cast_extra
        } else {
            0
        }
    }

    pub(crate) fn continue_cast(&mut self, spell: SpellId) {
        let needs = self.game.spell_needs_target(self.me, spell);
        let cost = self
            .game
            .casting_cost_with_extra(self.me, spell, self.chosen_extra(spell));
        let instant = self.game.wizard(self.me).map_or(0, |m| m.skill_left());
        let mana = self
            .game
            .player(self.me)
            .map_or(0, |p| p.treasury().mana.floor());
        if needs && cost <= instant.min(mana) {
            if f4x_core::spell::hero::HeroSummon::Resurrection
                .is_in(self.game.content().rules.spells.get(spell))
            {
                self.open_resurrect(spell, false);
                return;
            }
            if self.game.content().rules.spells.get(spell).target == SpellTarget::EnemyWizard {
                self.open_wizard_pick(spell, false);
                return;
            }
            if self.game.content().rules.spells.get(spell).target == SpellTarget::GlobalEnchantment
            {
                self.open_global_pick(spell, false);
                return;
            }
            let t = Targeting {
                spell,
                resolve: false,
            };
            if let Some(cities) = self.city_choices(spell) {
                self.pick_city_for(t, cities);
                return;
            }
            self.targeting = Some(t);
            self.screen = Screen::Map;
            return;
        }
        let extra = self.chosen_extra(spell);
        let events = self.game.apply(
            self.me,
            Command::CastSpell {
                extra,
                player: self.me,
                spell,
                target: None,
            },
        );
        self.note(events);
        self.screen = Screen::Map;
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_combat_entry(
        &mut self,
        view: (f32, f32, f32),
        name: &str,
        realm: Option<Realm>,
        entry: CombatEntry,
        x: f32,
        y: f32,
    ) {
        let ink = Color::new(0.2, 0.12, 0.05, 1.0);
        let grey = Color::new(0.55, 0.5, 0.45, 1.0);
        let color = if entry.icons == 0 { grey } else { ink };
        self.draw_styled(view, &Style::nearest(1, color), name, x, y);
        let cost = if let Some((left, max, _)) = entry.charges {
            self.text_with(
                "battle.charges",
                &Args::new().count("left", left).count("max", max),
            )
        } else if entry.cost == 0 {
            "?".to_string()
        } else {
            let more = if entry.extra { "+" } else { "" };
            self.text_with(
                "magic.mp",
                &Args::new().text("n", format!("{}{more}", entry.cost)),
            )
        };
        self.draw_styled(view, &Style::nearest(1, color).right(), &cost, x + 121.0, y);
        if let Some((_, _, Some(turns))) = entry.charges {
            let back = self.text_with("battle.recharge", &Args::new().count("n", turns));
            self.draw_styled(
                view,
                &Style::nearest(1, grey).right(),
                &back,
                x + 121.0,
                y + 6.0,
            );
        }
        let symbol = realm_symbol(realm);
        for t in 0..entry.icons.min(40) {
            let (col, row) = (t % 20, t / 20);
            let at = (x + 1.0 + 6.0 * col as f32, y + 5.0 + 6.0 * row as f32);
            self.draw_symbols(view, &symbol, at, None);
        }
    }

    pub(crate) fn aim_at(&mut self, t: Targeting, pos: f4x_core::map::Position) {
        let def = self.game.content().rules.spells.get(t.spell);
        let target = match def.target {
            SpellTarget::OwnUnit | SpellTarget::EnemyUnit | SpellTarget::AnyUnit => {
                let units = self.game.units().units_at(pos);
                let wanted = units.into_iter().find(|&u| {
                    let mine = self.game.units().unit_owner(u) == Some(self.me);
                    match def.target {
                        SpellTarget::OwnUnit => mine,
                        SpellTarget::EnemyUnit => !mine,
                        _ => true,
                    }
                });
                wanted.map(Target::Unit)
            }
            SpellTarget::OwnCity | SpellTarget::EnemyCity => {
                self.game.economy().city_at(pos).map(Target::City)
            }
            SpellTarget::EnemyWizard => self
                .game
                .economy()
                .city_at(pos)
                .and_then(|c| self.game.economy().city_owner(c))
                .or_else(|| {
                    self.game
                        .units()
                        .units_at(pos)
                        .into_iter()
                        .find_map(|u| self.game.units().unit_owner(u))
                })
                .filter(|&o| o != self.me)
                .map(Target::Player),
            _ => Some(Target::Tile(pos)),
        };
        if f4x_core::spell::city::CityEffect::SpellWard
            .is_in(self.game.content().rules.spells.get(t.spell))
        {
            match target {
                Some(Target::City(city))
                    if self.game.economy().city_owner(city) == Some(self.me)
                        && !self.game.fully_warded(city) =>
                {
                    self.modals.open(crate::view::Ward {
                        spell: t.spell,
                        city,
                        resolve: t.resolve,
                    });
                }
                _ => {
                    self.log.push(self.text("spell.choose_unwarded"));
                    self.targeting = Some(t);
                }
            }
            return;
        }
        if let Some(Target::Unit(unit)) = target {
            let recalls = self.game.content().rules.spells.get(t.spell).has_hook_arg(
                f4x_core::spell::special::RECALL,
                f4x_core::spell::special::RECALL_ANYONE,
            );
            if recalls && self.game.has_several_circles(self.me) {
                let cities = self.circle_cities();
                let prompt = self.text("battle.choose_circle");
                self.pick_city(prompt, cities, move |app, city| {
                    match city.and_then(|c| app.circle_position(c)) {
                        Some(at) => app.cast_on(t, Target::UnitAt(unit, at)),
                        None => app.log.push(app.text("log.cast_cancelled")),
                    }
                });
                return;
            }
        }
        let Some(target) = target else {
            self.log.push(self.text("spell.no_valid_target"));
            self.targeting = Some(t);
            return;
        };
        self.cast_on(t, target);
    }

    pub(crate) fn cast_on(&mut self, t: Targeting, target: Target) {
        let cmd = if t.resolve {
            Command::ResolveCast {
                player: self.me,
                target,
            }
        } else {
            Command::CastSpell {
                extra: self.chosen_extra(t.spell),
                player: self.me,
                spell: t.spell,
                target: Some(target),
            }
        };
        let events = self.game.apply(self.me, cmd.clone());
        if Self::refused_as_pointless(&events) {
            self.ask_cast_anyway(cmd, t.spell, Some(t));
            return;
        }
        let rejected = events
            .iter()
            .any(|e| matches!(e, f4x_core::world::Event::Rejected(_)));
        self.note(events);
        if rejected {
            self.targeting = Some(t);
        }
    }

    pub fn test_book_view(&mut self, view: &str) {
        let (filter, sort) = view.split_once(',').unwrap_or((view, "name"));
        self.book_prefs.filter = match filter {
            "all" => BookFilter::All,
            "known" => BookFilter::Known,
            "battle" => BookFilter::KnownBattle,
            _ => BookFilter::KnownOverland,
        };
        self.book_prefs.sort = if sort == "cost" {
            BookSort::ManaCost
        } else {
            BookSort::Name
        };
    }

    pub fn open_spellbook(&mut self) {
        if self.refuse_banished_spells() {
            return;
        }
        if let Some(spell) = self.game.wizard(self.me).and_then(|m| m.casting_paid()) {
            if self.game.spell_needs_target(self.me, spell) {
                self.aim_paid_spell(spell);
                return;
            }
        }
        let mut ui = BookUi {
            sort: self.book_prefs.sort,
            filter: self.book_prefs.filter,
            last_left: self.book_prefs.last_left,
            ..Default::default()
        };
        let spells = ui.castable_spells(self);
        ui.pages = self.book_pages_sorted(&spells, SMALL_PAGE, Some(ui.sort));
        let mut left = ui.last_left.min(ui.pages.len().saturating_sub(2));
        if let Some(c) = self.game.wizard(self.me).and_then(|m| m.casting()) {
            if let Some(i) = ui.pages.iter().position(|p| p.spells.contains(&c.spell)) {
                left = i - i % 2;
            }
        }
        ui.left = left - left % 2;
        self.open_page(Screen::Spellbook, ui);
    }
}

impl BookUi {
    fn castable_spells(&self, app: &App) -> Vec<SpellId> {
        let Some(m) = app.game.wizard(app.me) else {
            return Vec::new();
        };
        let spells = &app.game.content().rules.spells;
        let works_in = |s: SpellId, context| spells.get(s).contexts.contains(&context);
        match self.filter {
            BookFilter::All => spells.iter().map(|(id, _)| id).collect(),
            BookFilter::Known => m.known().iter().copied().collect(),
            BookFilter::KnownOverland => m
                .known()
                .iter()
                .copied()
                .filter(|&s| works_in(s, CastContext::Overland))
                .collect(),
            BookFilter::KnownBattle => m
                .known()
                .iter()
                .copied()
                .filter(|&s| works_in(s, CastContext::Battle))
                .collect(),
        }
    }

    fn answer_book_ask(&mut self, app: &mut App, ask: BookAsk, input: &Input) {
        match ask {
            BookAsk::Say(key) => {
                let text = app.text(key);
                if app.info_box(&text, input) {
                    self.ask = None;
                }
            }
            BookAsk::Learn(spell) => {
                let name_term = app
                    .names
                    .spell_term(app.game.content().rules.spells.get(spell).num);
                let researching = app
                    .game
                    .wizard(app.me)
                    .and_then(|m| m.researching())
                    .is_some();
                let text = app.text_with(
                    if researching {
                        "spell.learn_next_queue"
                    } else {
                        "spell.learn_next"
                    },
                    &Args::new().term("spell", name_term.clone()),
                );
                match app.confirm_box(&text, input) {
                    Some(true) => {
                        self.ask = None;
                        if researching {
                            app.queued_research = Some(spell);
                            app.log.push(
                                app.text_with(
                                    "spell.queued",
                                    &Args::new().term("spell", name_term),
                                ),
                            );
                        } else {
                            let events = app.game.apply(
                                app.me,
                                Command::SetResearch {
                                    player: app.me,
                                    spell,
                                },
                            );
                            app.note(events);
                        }
                    }
                    Some(false) => self.ask = None,
                    None => {}
                }
            }
        }
    }

    fn refilter_book(&mut self, app: &mut App) {
        let spells = self.castable_spells(app);
        self.pages = app.book_pages_sorted(&spells, SMALL_PAGE, Some(self.sort));
        self.left = 0;
        self.last_left = 0;
    }

    pub(crate) fn book_spell_at(&self, x: f32, y: f32) -> Option<SpellHit> {
        let left = self.left;
        for (side, page_i) in [(0usize, left), (1, left + 1)] {
            let page = self.pages.get(page_i)?;
            let x0 = if side == 0 { 32.0 } else { 164.0 };
            for (i, &spell) in page.spells.iter().enumerate() {
                let area = (x0, 29.0 + 22.0 * i as f32, 121.0, 17.0);
                if x >= area.0 && x < area.0 + area.2 && y >= area.1 && y < area.1 + area.3 {
                    return Some(SpellHit {
                        spell,
                        area,
                        cost_here: self
                            .combat
                            .as_ref()
                            .and_then(|entries| entries.get(&spell))
                            .map(|entry| entry.cost),
                    });
                }
            }
        }
        None
    }

    fn choose_spell_to_cast(&mut self, app: &mut App, spell: SpellId) {
        let casting = app.game.wizard(app.me).and_then(|m| m.casting());
        match casting {
            Some(c) if c.spell == spell => self.replace = Some((spell, true)),
            Some(_) => self.replace = Some((spell, false)),
            None => app.begin_cast(spell),
        }
    }

    pub(crate) fn draw_spellbook(
        &mut self,
        app: &mut App,
        lay: &Layout,
        view: (f32, f32, f32),
        input: &Input,
    ) {
        let (pages, left) = (self.pages.len(), self.left);
        self.draw_book_spread(
            app,
            lay,
            view,
            left,
            left + 1,
            (left >= 2, left + 2 < pages),
            input,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_book_spread(
        &mut self,
        app: &mut App,
        lay: &Layout,
        view: (f32, f32, f32),
        left_i: usize,
        right_i: usize,
        corners: (bool, bool),
        input: &Input,
    ) {
        if self.combat.is_none() {
            let full = lay.rect(crate::resolution::SCREEN);
            draw_rectangle(
                full.x,
                full.y,
                full.w,
                full.h,
                Color::new(0.1, 0.08, 0.06, 1.0),
            );
        }
        if app.draw_pic(lay, "spells", 0, 0, 16.0, 10.0).is_none() {
            let r = lay.rect((16.0, 10.0, 285.0, 186.0));
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.55, 0.4, 0.2, 1.0));
        }
        if corners.0 {
            app.draw_pic(lay, "spells", 1, 0, 29.0, 14.0);
        }
        if corners.1 {
            app.draw_pic(lay, "spells", 2, 0, 274.0, 14.0);
        }
        for (side, page_i) in [(0usize, left_i), (1, right_i)] {
            let x0 = if side == 0 { 32.0 } else { 164.0 };
            self.draw_book_page(app, view, page_i, side == 1, x0, (x0 + 54.0, 16.0), 0.0);
        }
        if self.combat.is_none() {
            let line = app.text(self.filter.text_key());
            let hover = ui::hit(lay.rect((32.0, 184.0, 130.0, 12.0)), true, input).hovered();
            let ink = if hover {
                Color::new(1.0, 0.95, 0.6, 1.0)
            } else {
                Color::new(0.85, 0.72, 0.45, 1.0)
            };
            app.draw_styled(view, &Style::nearest(1, ink).center(), &line, 97.0, 187.0);
            let line = app.text(self.sort.text_key());
            let hover = ui::hit(lay.rect((200.0, 184.0, 116.0, 12.0)), true, input).hovered();
            let ink = if hover {
                Color::new(1.0, 0.95, 0.6, 1.0)
            } else {
                Color::new(0.85, 0.72, 0.45, 1.0)
            };
            app.draw_styled(view, &Style::nearest(1, ink).center(), &line, 258.0, 187.0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_book_page(
        &mut self,
        app: &mut App,
        view: (f32, f32, f32),
        page_i: usize,
        right: bool,
        x0: f32,
        title: (f32, f32),
        dy: f32,
    ) {
        let Some(page) = self.pages.get(page_i).cloned() else {
            return;
        };
        let starts_realm = page_i == 0
            || self
                .pages
                .get(page_i - 1)
                .is_none_or(|p| p.title != page.title);
        if !right || starts_realm {
            app.draw_styled(
                view,
                &Style::inked(4, Ink::Set(font_ramp::BOOK_TITLE)).center(),
                &page.title,
                title.0,
                title.1,
            );
        }
        for (i, &spell) in page.spells.iter().enumerate() {
            self.draw_book_entry(app, view, spell, x0, 31.0 + 22.0 * i as f32 + dy);
        }
    }

    fn draw_book_entry(
        &mut self,
        app: &mut App,
        view: (f32, f32, f32),
        spell: SpellId,
        x: f32,
        y: f32,
    ) {
        let def = app.game.content().rules.spells.get(spell).clone();
        let shown = app.names.spell(def.num).to_string();
        if let Some(entry) = self.combat.as_ref().and_then(|m| m.get(&spell)).copied() {
            app.draw_combat_entry(view, &shown, Some(def.realm), entry, x, y);
            return;
        }
        let casting = app
            .game
            .wizard(app.me)
            .and_then(|m| m.casting())
            .filter(|c| c.spell == spell);
        let cost = casting.map_or_else(
            || app.game.casting_cost(app.me, spell, false),
            |c| c.remaining,
        );
        let usable = app.book_spell_usable(spell);
        let known = app.game.wizard(app.me).is_some_and(|m| m.knows(spell));
        let ink = if usable {
            Color::new(0.2, 0.12, 0.05, 1.0)
        } else if known {
            Color::new(0.5, 0.38, 0.26, 1.0)
        } else {
            Color::new(0.8, 0.77, 0.72, 1.0)
        };
        let symbol_tint = if known {
            WHITE
        } else {
            Color::new(0.75, 0.75, 0.75, 0.55)
        };
        let hot = crate::cycle::SMALL_BOOK.colour(get_time());
        let style = if casting.is_some() {
            Style::nearest(1, hot)
        } else if usable {
            Style::inked(1, Ink::Set(font_ramp::BOOK_NAME))
        } else {
            Style::nearest(1, ink)
        };
        let shown = app.names.spell(def.num).to_string();
        app.draw_styled(view, &style, &shown, x, y);
        if def.reform {
            // It is in force once it is researched, and is never cast.
            app.draw_styled(
                view,
                &style.right(),
                &app.text("spell.reform"),
                x + 121.0,
                y,
            );
            return;
        }
        app.draw_styled(
            view,
            &style.right(),
            &app.text_with("magic.mp", &Args::new().count("n", cost.max(0))),
            x + 121.0,
            y,
        );
        let skill = app
            .game
            .wizard(app.me)
            .map_or(0, |m| m.casting_skill(&app.game.content().rules));
        let mana = app
            .game
            .player(app.me)
            .map_or(0, |p| p.treasury().mana.floor());
        let income = app.cache.income(&app.game, app.me).split.mana.floor();
        let limit = skill.min(mana + income).max(0);
        let turns = if limit == 0 {
            40
        } else {
            (cost / limit).min(40)
        };
        let realm_symbol = realm_symbol(Some(def.realm));
        if turns < 1 {
            let instant = app
                .game
                .wizard(app.me)
                .map_or(0, |m| m.skill_left())
                .min(mana)
                >= cost;
            let asks_first = def.is(SpellTag::Crafting)
                || HeroSummon::of(&def) == Some(HeroSummon::Resurrection);
            if instant && !asks_first {
                let word = app.text("spell.instant");
                app.draw_styled(view, &Style::nearest(1, ink), &word, x + 9.0, y + 7.0);
            } else if instant {
                let word = app.text("spell.special");
                app.draw_styled(view, &Style::nearest(1, ink), &word, x + 9.0, y + 7.0);
            } else {
                app.draw_symbols(view, &realm_symbol, (x + 1.0, y + 5.0), Some(symbol_tint));
            }
        } else {
            for t in 0..turns {
                let (col, row) = (t % 20, t / 20);
                let at = (x + 1.0 + 6.0 * col as f32, y + 5.0 + 6.0 * row as f32);
                app.draw_symbols(view, &realm_symbol, at, Some(symbol_tint));
            }
        }
    }
}

impl Page for BookUi {
    fn spell_at(&self, _app: &App, x: f32, y: f32) -> Option<SpellHit> {
        self.book_spell_at(x, y)
    }

    fn start_test_turn(&mut self, app: &mut App, forward: bool, seconds: f64) {
        Book::start_test_turn(self, app, forward, seconds);
    }

    fn frame(&mut self, app: &mut App, input: &Input) {
        self.frame_in(app, input);
        app.book_prefs = BookPrefs {
            sort: self.sort,
            filter: self.filter,
            last_left: self.last_left,
        };
    }
}

impl Book for BookUi {
    const BIG: bool = false;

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
        input: &Input,
    ) {
        self.draw_book_spread(app, lay, view, left_i, right_i, (left_i != 0, true), input);
    }

    fn draw_turn_leaf(
        &mut self,
        app: &mut App,
        _lay: &Layout,
        view: (f32, f32, f32),
        page_i: usize,
    ) {
        self.draw_book_page(app, view, page_i, page_i % 2 == 1, 0.0, (62.0, 30.0), 17.0);
    }
}

impl BookUi {
    fn frame_in(&mut self, app: &mut App, input: &Input) {
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        if let Some(ask) = self.ask {
            clear_background(Color::new(0.03, 0.03, 0.05, 1.0));
            self.draw_spellbook(app, &lay, view, input);
            self.answer_book_ask(app, ask, input);
            return;
        }
        if let Some((spell, abort_only)) = self.replace {
            clear_background(Color::new(0.03, 0.03, 0.05, 1.0));
            self.draw_spellbook(app, &lay, view, input);
            let casting = app
                .game
                .wizard(app.me)
                .and_then(|m| m.casting())
                .map(|c| {
                    app.names
                        .spell_term(app.game.content().rules.spells.get(c.spell).num)
                })
                .unwrap_or_default();
            let question = app.text_with("spell.abort", &Args::new().term("spell", casting));
            match app.confirm_box(&question, input) {
                Some(true) => {
                    self.replace = None;
                    let events = app
                        .game
                        .apply(app.me, Command::CancelCast { player: app.me });
                    app.note(events);
                    if !abort_only
                        && app
                            .game
                            .wizard(app.me)
                            .is_some_and(|m| m.casting().is_none())
                    {
                        app.begin_cast(spell);
                    }
                }
                Some(false) => self.replace = None,
                None => {}
            }
            return;
        }
        if self.turn.is_some() && !app.book_turn_frame(self, input) {
            return;
        }
        let pages = self.pages.len();
        let left = self.left;
        let (_, wheel) = input.mouse_wheel();
        if (input.key_pressed(KeyCode::Right) || input.key_pressed(KeyCode::F) || wheel < 0.0)
            && left + 2 < pages
        {
            app.turn_book_page(self, true, input);
            return;
        }
        if (input.key_pressed(KeyCode::Left) || input.key_pressed(KeyCode::B) || wheel > 0.0)
            && left >= 2
        {
            app.turn_book_page(self, false, input);
            return;
        }
        let click_in =
            |x: f32, y: f32, w: f32, h: f32| ui::hit(lay.rect((x, y, w, h)), true, input).clicked();
        if click_in(29.0, 14.0, 14.0, 13.0) && left >= 2 {
            app.turn_book_page(self, false, input);
            return;
        }
        if click_in(274.0, 14.0, 14.0, 13.0) && left + 2 < pages {
            app.turn_book_page(self, true, input);
            return;
        }
        let ribbon = click_in(175.0, 166.0, 19.0, 30.0);
        if ribbon || input.key_pressed(KeyCode::Escape) || input.key_pressed(KeyCode::V) {
            self.last_left = self.left;
            app.screen = Screen::Map;
            return;
        }
        if click_in(200.0, 184.0, 116.0, 12.0) || input.key_pressed(KeyCode::S) {
            self.sort = self.sort.next();
            self.refilter_book(app);
            return;
        }
        if click_in(32.0, 184.0, 130.0, 12.0) || input.key_pressed(KeyCode::Tab) {
            self.filter = self.filter.next();
            self.refilter_book(app);
            return;
        }
        let left = self.left;
        for (side, page_i) in [(0usize, left), (1, left + 1)] {
            let Some(page) = self.pages.get(page_i) else {
                continue;
            };
            let x0 = if side == 0 { 32.0 } else { 164.0 };
            for (i, &spell) in page.spells.iter().enumerate() {
                if click_in(x0, 29.0 + 22.0 * i as f32, 121.0, 17.0) {
                    if app.book_spell_usable(spell) {
                        self.last_left = left;
                        self.choose_spell_to_cast(app, spell);
                        return;
                    }
                    if !app.game.wizard(app.me).is_some_and(|m| m.knows(spell)) {
                        self.last_left = left;
                        self.ask = Some(app.why_not_learnable(spell));
                        return;
                    }
                    self.last_left = left;
                    app.ask_spell_help(SpellHit {
                        spell,
                        area: (x0, 29.0 + 22.0 * i as f32, 121.0, 17.0),
                        cost_here: None,
                    });
                    return;
                }
            }
        }
        clear_background(Color::new(0.03, 0.03, 0.05, 1.0));
        self.draw_spellbook(app, &lay, view, input);
    }
}

#[cfg(test)]
mod filter_tests {
    use super::BookFilter;

    #[test]
    fn the_filter_cycles_through_the_four_lists_and_starts_on_known_overland() {
        assert_eq!(BookFilter::default(), BookFilter::KnownOverland);
        let mut f = BookFilter::All;
        let seen: Vec<_> = (0..5)
            .map(|_| {
                let now = f;
                f = f.next();
                now
            })
            .collect();
        assert_eq!(
            seen,
            [
                BookFilter::All,
                BookFilter::Known,
                BookFilter::KnownOverland,
                BookFilter::KnownBattle,
                BookFilter::All
            ]
        );
    }
}
