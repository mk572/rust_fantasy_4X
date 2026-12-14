//! The custom wizard's two making steps (`Newgame_Screen_4` and `_5`, `NewGame.c`): the picks
//! (drag in a realm's row to set its books, click a retort to take or drop it, eleven picks in
//! all) and, for each realm with two or more books, its starting spells (a click takes or drops
//! one; the commons are chosen up to `books - 1`, and with eleven books two uncommon and one
//! rare). The pick rules are the core's (`WizardBuild`, `retort_available`, `retort_cost`);
//! this file is the pictures and the clicks. The spells step stands where the original's does;
//! the picks step is laid out our way.

use crate::create_screen::CreateState;
use crate::gfx::{draw_rectangle, draw_rectangle_lines, draw_texture_ex};
use crate::input::Input;
use crate::text::{Args, Texts};
use crate::ui;
use f4x_core::wizard::magic::Retort;
use f4x_core::wizard::{
    all_retorts, retort_available, retort_cost, retort_excluded, retort_in_game,
};
use f4x_def::content::Content;
use f4x_def::rules::{Rarity, Realm};
use macroquad::prelude::*;

use crate::create_screen::Step;
use crate::frame::Layout;
use crate::newgame_flow::{book_base, ng_ink, ng_title};
use crate::view::App;

/// The realms in the order of the rows and of `TBL_Realm_Order`.
pub(crate) const REALM_ORDER: &[Realm] = &[
    Realm::Life,
    Realm::Death,
    Realm::Chaos,
    Realm::Nature,
    Realm::Sorcery,
];
/// The realms' colour on the spells step (`LIFE_WHITE` and the others of `MOX_DEF.h`), a palette index.
fn realm_colour(realm: Realm) -> u8 {
    match realm {
        Realm::Life => 13,
        Realm::Death => 114,
        Realm::Chaos => 201,
        Realm::Nature => 216,
        _ => 172,
    }
}

pub(crate) fn prerequisite_text(
    names: &crate::names::Names,
    content: &Content,
    texts: &Texts,
    retort: Retort,
) -> String {
    use f4x_def::rules::RetortNeed;
    let picks = |n: u8| texts.get("picks.n_picks", &Args::new().count("n", n));
    content
        .rules
        .retorts
        .get(retort)
        .requires
        .iter()
        .map(|need| match need {
            RetortNeed::Books(realm, n) => {
                let name = names.realm_term(*realm);
                texts.get(
                    "picks.in_realm",
                    &Args::new().count("n", *n).term("realm", name),
                )
            }
            RetortNeed::Realms(1, min) => texts.get(
                "picks.in_any_realm",
                &Args::new().text("picks", picks(*min)),
            ),
            RetortNeed::Realms(count, min) => texts.get(
                "picks.in_any_realms",
                &Args::new().text("picks", picks(*min)).count("n", *count),
            ),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The picks step's shelves, inside the outer portrait frame: the original's shelves without
/// their lettering, widened (`scripts/picks_shelves_text_free.py`), and where they stand.
const SHELVES: &[u8] = include_bytes!("../assets/new_game/picks_shelves.png");
const SHELVES_AT: (f32, f32) = (21.0, 8.0);
/// The rows of books on those shelves: their middle, the top of the first (a book's 21 rows end on
/// the plank), the step from shelf to shelf, and the realm name's place below the books' top.
const SHELF_MIDDLE: f32 = 79.0;
const SHELF_TOP: f32 = 7.0;
const SHELF_STEP: f32 = 25.0;
const SHELF_NAME: f32 = 4.0;
/// The retort box: its top, and the height of each of its two halves, a spell list picture of 39
/// rows (`newgame` 48 and 49) without the edge at the seam.
const RETORT_TOP: f32 = 26.0;
const RETORT_HALF: f32 = 38.0;

impl App {
    /// The box under a list of spells or retorts, from `top` down, with the name and help text of
    /// the entry the pointer is over (`hovered`: its name and help topic), so the player knows
    /// what they pick; `hint` when it is over none.
    fn pick_help_box(
        &mut self,
        lay: &Layout,
        top: f32,
        hint: &str,
        no_help: &str,
        hovered: Option<(String, Option<u16>)>,
    ) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let (x, w) = (167.0, 148.0);
        let bottom = 178.0;
        if bottom - top < 24.0 {
            return;
        }
        let r = lay.rect((x, top + 2.0, w, bottom - top - 2.0));
        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.1, 0.07, 0.05, 0.75));
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, Color::new(0.35, 0.25, 0.15, 1.0));
        let Some((name, topic)) = hovered else {
            let hint = self.text(hint);
            let lines = self.bm_wrap(0, &hint, w - 8.0);
            for (i, line) in lines.iter().enumerate() {
                self.draw_styled(
                    view,
                    &ng_ink(0, 50),
                    line,
                    x + 4.0,
                    top + 6.0 + 7.0 * i as f32,
                );
            }
            return;
        };
        let text = self
            .help
            .topic_of(topic)
            .map_or_else(|| self.text(no_help), |t| t.text.clone());
        self.draw_styled(view, &ng_ink(1, 178), &name, x + 4.0, top + 5.0);
        let rows = (((bottom - top - 2.0) - 17.0) / 7.0).floor().max(1.0) as usize;
        let mut lines = self.bm_wrap(0, &text, w - 8.0);
        if lines.len() > rows {
            lines.truncate(rows);
            if let Some(last) = lines.last_mut() {
                last.push_str("...");
            }
        }
        for (i, line) in lines.iter().enumerate() {
            self.draw_styled(
                view,
                &ng_ink(0, 50),
                line,
                x + 4.0,
                top + 15.0 + 7.0 * i as f32,
            );
        }
    }

    /// Draw the rectangle `part` of picture `entry` of `newgame` with its top left at `(x, y)`.
    fn ng_picture_part(&mut self, lay: &Layout, entry: usize, part: Rect, (x, y): (f32, f32)) {
        let Some(tex) = self.art_picture("newgame", entry, 0) else {
            return;
        };
        let k = tex.width() / crate::resolution::logical_size(&tex).x;
        let at = lay.point(x, y);
        draw_texture_ex(
            &tex,
            at.x,
            at.y,
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(part.x * k, part.y * k, part.w * k, part.h * k)),
                dest_size: Some(vec2(part.w, part.h) * lay.scale),
                ..Default::default()
            },
        );
    }
}
impl CreateState {
    /// Set the number of books of a realm, within the picks left and the Life and Death rule.
    fn set_books(&mut self, app: &mut App, realm: Realm, wanted: u8) {
        let current = i32::from(self.build.books_in(realm));
        let left = i32::from(self.picks_left(app));
        let chosen = app
            .options
            .settings(&app.game.content().as_loaded().settings);
        let most = i32::from(chosen.wizards.max_books_per_realm);
        let n = i32::from(wanted).min(current + left).clamp(0, most) as u8;
        if n == self.build.books_in(realm) {
            return;
        }
        let ban = chosen.rules.ban_life_and_death;
        let rival = match realm {
            Realm::Life if ban => Some(Realm::Death),
            Realm::Death if ban => Some(Realm::Life),
            _ => None,
        };
        if n > 0 && rival.is_some_and(|r| self.build.books_in(r) > 0) {
            self.warn = Some(app.text("picks.life_and_death"));
            return;
        }
        if n == 0 {
            self.build.books.remove(&realm);
        } else {
            self.build.books.insert(realm, n);
        }
        // A retort whose books are gone is dropped, with the reason.
        let books = self.build.books.clone();
        let lost: Vec<Retort> = self
            .build
            .retorts
            .iter()
            .copied()
            .filter(|&r| !retort_available(&app.game.content().as_loaded().rules, r, &books))
            .collect();
        for r in lost {
            self.build.retorts.remove(&r);
            let args = Args::new().term("retort", app.retort_term(r)).text(
                "needs",
                prerequisite_text(&app.names, app.game.content().as_loaded(), &app.texts, r),
            );
            self.warn = Some(app.text_with("picks.to_select", &args));
        }
    }

    /// What a retort costs in this game's settings: Alchemy is two picks with Adamant Alchemy,
    /// Myrran with 2-Pick Myrran.
    /// The screens read the content as loaded, so the costs of the rules are corrected here, as
    /// `World::apply_content_settings` does for the real game.
    fn retort_cost(&self, app: &App, retort: Retort) -> u8 {
        let rules = &app.game.content().as_loaded().rules;
        let chosen = app
            .options
            .settings(&app.game.content().as_loaded().settings)
            .rules;
        if (chosen.adamant_alchemy && retort == Retort::new(0 /* alchemy */))
            || (chosen.two_pick_myrran && retort == Retort::new(9 /* myrran */))
        {
            return 2;
        }
        retort_cost(rules, retort)
    }

    /// Whether the retort is in a game with the chosen settings.
    fn retort_in_game(&self, app: &App, retort: Retort) -> bool {
        let chosen = app
            .options
            .settings(&app.game.content().as_loaded().settings);
        retort_in_game(
            &app.game.content().as_loaded().rules,
            retort,
            chosen.world.heroes_enabled,
        )
    }

    /// Picks still to spend, with those costs.
    fn picks_left(&self, app: &App) -> i16 {
        let rules = &app.game.content().as_loaded().rules;
        let extra: i16 = self
            .build
            .retorts
            .iter()
            .map(|&r| i16::from(self.retort_cost(app, r)) - i16::from(retort_cost(rules, r)))
            .sum();
        self.build.picks_left(rules) - extra
    }

    /// Take or drop a retort.
    fn click_retort(&mut self, app: &mut App, retort: Retort) {
        if self.build.retorts.remove(&retort) {
            return;
        }
        let left = i32::from(self.picks_left(app));
        let cost = i32::from(self.retort_cost(app, retort));
        let message = if !self.retort_in_game(app, retort) {
            let args = Args::new().term("retort", app.retort_term(retort));
            Some(app.text_with("picks.needs_heroes", &args))
        } else if left <= 0 {
            Some(app.text("picks.all_made"))
        } else if self.build.retorts.len()
            >= app
                .game
                .content()
                .as_loaded()
                .rules
                .config
                .wizard
                .max_chosen_retorts
        {
            let most = app
                .game
                .content()
                .as_loaded()
                .rules
                .config
                .wizard
                .max_chosen_retorts;
            let most = Args::new().count("most", most as i32);
            Some(app.text_with("picks.too_many_retorts", &most))
        } else if retort_excluded(
            &app.game.content().as_loaded().rules,
            retort,
            &self.build.retorts,
        ) {
            let args = Args::new().term("retort", app.retort_term(retort));
            Some(app.text_with("picks.excluded", &args))
        } else if !retort_available(
            &app.game.content().as_loaded().rules,
            retort,
            &self.build.books,
        ) {
            let args = Args::new().term("retort", app.retort_term(retort)).text(
                "needs",
                prerequisite_text(
                    &app.names,
                    app.game.content().as_loaded(),
                    &app.texts,
                    retort,
                ),
            );
            Some(app.text_with("picks.to_select", &args))
        } else if cost > left {
            Some(app.text_with("picks.not_enough", &Args::new().count("cost", cost)))
        } else {
            None
        };
        match message {
            Some(m) => self.warn = Some(m),
            None => {
                self.build.retorts.insert(retort);
            }
        }
    }

    /// Screen 4: the books on the left, on shelves in the portrait frame, and the retorts on the
    /// right with the help of the one the pointer is over. Our layout: the original puts the books on
    /// the right and squeezes the retorts above them.
    pub(crate) fn step_picks(&mut self, app: &mut App, lay: &Layout, input: &Input) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        // The shelves cover the inside of the frame, and with it the background's game title.
        if let Some(tex) = app.art.embedded("picks_shelves", SHELVES) {
            let size = crate::resolution::logical_size(tex) * lay.scale;
            let at = lay.point(SHELVES_AT.0, SHELVES_AT.1);
            let params = DrawTextureParams {
                dest_size: Some(size),
                ..Default::default()
            };
            draw_texture_ex(tex, at.x, at.y, WHITE, params);
        }
        app.draw_pic(lay, "newgame", 47, 0, 181.0, 18.0);
        app.draw_pic(lay, "newgame", 51, 0, 196.0, 180.0);
        let title = app.text("picks.custom_wizard");
        app.draw_styled(view, &ng_title().center(), &title, 242.0, 1.0);
        let mouse: Vec2 = input.mouse_position().into();
        let live = self.ng_input();
        let dragging = live && !self.ignore_drag;
        let left = self.picks_left(app);

        // The rows of books, centred for the most books a realm may have: a drag sets the count
        // (eight pixels a book).
        let most = app
            .options
            .settings(&app.game.content().as_loaded().settings)
            .wizards
            .max_books_per_realm;
        let shelf_left = SHELF_MIDDLE - 4.0 * f32::from(most);
        let drag_left = shelf_left - 7.0;
        let drag_width = 8.0 * f32::from(most) + 8.0;
        let mut slide = None;
        for (i, realm) in REALM_ORDER.iter().enumerate() {
            let y = SHELF_TOP + SHELF_STEP * i as f32;
            let row = lay.rect((drag_left, y, drag_width, SHELF_STEP));
            if ui::hit(row, dragging, input).held() {
                let x = (mouse.x - lay.origin.x) / lay.scale - drag_left;
                slide = Some((*realm, (x / 8.0).floor().max(0.0) as u8));
            }
        }
        if let Some((realm, n)) = slide {
            self.set_books(app, realm, n);
        }
        for (i, &realm) in REALM_ORDER.iter().enumerate() {
            let y = SHELF_TOP + SHELF_STEP * i as f32;
            // The realm's name, which its books cover as they are added (as in the original).
            let name = app.names.realm(realm).to_string();
            app.draw_styled(
                view,
                &ng_ink(4, realm_colour(realm))
                    .shadow()
                    .edge(Color::new(0.0, 0.0, 0.0, 1.0))
                    .center(),
                &name,
                SHELF_MIDDLE,
                y + SHELF_NAME,
            );
            for k in 0..self.build.books_in(realm) {
                let var = self.rows[usize::from(k).min(10)];
                let entry = 24 + book_base(realm) + usize::from(var);
                app.draw_pic(lay, "newgame", entry, 0, shelf_left + 8.0 * f32::from(k), y);
            }
        }
        // The shelf under the frame: life, death, chaos, nature, sorcery.
        let build = self.build.clone();
        self.ng_shelf(app, lay, REALM_ORDER, &|r| build.books_in(r));

        // The retorts: two columns in a box two spell lists high, taller when a mod's list needs it.
        let all: Vec<Retort> = all_retorts(&app.game.content().as_loaded().rules).collect();
        let per_column = all.len().div_ceil(2).max(1);
        let extra = (7.0 * per_column as f32 + 6.0 - 2.0 * RETORT_HALF).max(0.0);
        let mut filled = 0.0;
        while filled < extra {
            let part = Rect::new(0.0, 1.0, 152.0, (extra - filled).min(RETORT_HALF - 2.0));
            app.ng_picture_part(lay, 49, part, (167.0, RETORT_TOP + RETORT_HALF + filled));
            filled += part.h;
        }
        for (entry, from, top) in [
            (48, 0.0, RETORT_TOP),
            (49, 1.0, RETORT_TOP + RETORT_HALF + extra),
        ] {
            let part = Rect::new(0.0, from, 152.0, RETORT_HALF);
            app.ng_picture_part(lay, entry, part, (167.0, top));
        }
        let mut clicked = None;
        let mut hovered = None;
        for (i, &retort) in all.iter().enumerate() {
            let (col, row) = (i / per_column, i % per_column);
            let x = 175.0 + 74.0 * col as f32;
            let y = RETORT_TOP + 3.0 + 7.0 * row as f32;
            let known = self.build.retorts.contains(&retort);
            let rules = &app.game.content().as_loaded().rules;
            let open = self.retort_in_game(app, retort)
                && retort_available(rules, retort, &self.build.books)
                && !retort_excluded(rules, retort, &self.build.retorts)
                && left >= i16::from(self.retort_cost(app, retort))
                && self.build.retorts.len() < rules.config.wizard.max_chosen_retorts;
            // `COL_NewG_Ret_Known` 178, `COL_Available_3` 50, `COL_NEWG_NA2` 22, the shadow 16.
            let ink = if known {
                178
            } else if open {
                50
            } else {
                22
            };
            let name = app.retort_name(retort);
            app.draw_styled(view, &ng_ink(0, 16), &name, x + 1.0, y + 1.0);
            app.draw_styled(view, &ng_ink(0, ink), &name, x, y);
            if known {
                app.draw_pic(lay, "newgame", 52, 0, x - 6.0, y + 1.0);
            }
            let cell = lay.rect((x - 5.0, y - 1.0, 70.0, 7.0));
            let state = ui::hit(cell, live, input);
            if state.hovered() {
                hovered = Some(retort);
            }
            if state.clicked() {
                clicked = Some(retort);
            }
        }
        let hovered = hovered.map(|r| {
            let help = app.game.content().as_loaded().rules.retorts.get(r).help;
            (app.retort_name(r), help)
        });
        app.pick_help_box(
            lay,
            RETORT_TOP + 2.0 * RETORT_HALF + extra,
            "picks.retort_hint",
            "picks.no_retort_help",
            hovered,
        );
        if let Some(r) = clicked {
            self.click_retort(app, r);
        }

        // The picks left, the abilities and the OK button.
        let left = self.picks_left(app);
        let count = app.text_with("picks.left", &Args::new().count("n", left));
        // `m_dark_colors` (31) on `m_light_colors` (187), the light one pixel right and below.
        app.draw_styled(view, &ng_ink(3, 187).center(), &count, 222.0, 186.0);
        app.draw_styled(view, &ng_ink(3, 31).center(), &count, 221.0, 185.0);
        self.ng_abilities(app, lay);
        let ok = left == 0;
        app.draw_small_ok(lay, input, (252.0, 182.0), ok);
        if ui::hit(lay.rect((251.0, 181.0, 32.0, 16.0)), live, input).clicked() {
            if ok {
                self.next_spells(app, 0);
            } else {
                self.warn = Some(app.text("picks.make_all"));
            }
        } else if live && input.key_pressed(KeyCode::Escape) {
            self.create_back(app);
        }
    }

    /// The sections of a realm's spell step: `(rarity, choices)` for each that is shown.
    pub(crate) fn spell_sections(&self, app: &App, realm: Realm) -> Vec<(Rarity, usize)> {
        let build = &self.build;
        let mut out = Vec::new();
        let common = build.spell_choices_of(
            &app.game.content().as_loaded().settings.spell_library,
            realm,
            Rarity::Common,
        );
        if (1..10).contains(&common) {
            out.push((Rarity::Common, common));
        }
        for rarity in [Rarity::Uncommon, Rarity::Rare] {
            let n = build.spell_choices_of(
                &app.game.content().as_loaded().settings.spell_library,
                realm,
                rarity,
            );
            if n > 0 {
                out.push((rarity, n));
            }
        }
        out
    }

    /// Go to the spells of the next realm from `from` that has any to choose, or on to the race.
    pub(crate) fn next_spells(&mut self, app: &mut App, from: usize) {
        for (i, &realm) in REALM_ORDER.iter().enumerate().skip(from) {
            if !self.spell_sections(app, realm).is_empty() {
                // Each realm starts with its default spells chosen.
                let sections = self.spell_sections(app, realm);
                self.build
                    .spells
                    .retain(|&s| app.game.content().as_loaded().rules.spells.get(s).realm != realm);
                for (rarity, n) in sections {
                    let defaults = f4x_core::wizard::magic::default_spells(
                        app.game.content().as_loaded(),
                        realm,
                        rarity,
                    );
                    self.build.spells.extend(defaults.into_iter().take(n));
                }
                self.step = Step::Spells(i);
                return;
            }
        }
        self.step = Step::Race;
    }

    /// Screen 5: the spells of one realm.
    pub(crate) fn step_spells(&mut self, app: &mut App, lay: &Layout, index: usize, input: &Input) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let Some(&realm) = REALM_ORDER.get(index) else {
            self.step = Step::Race;
            return;
        };
        let sections = self.spell_sections(app, realm);
        app.draw_pic(lay, "newgame", 47, 0, 181.0, 18.0);
        app.draw_pic(lay, "newgame", 51, 0, 196.0, 180.0);
        if let Some(p) = self.build.portrait {
            let entry = app.art.wizard(p).portrait;
            app.draw_pic(lay, &entry, 0, 0, 24.0, 10.0);
        }
        let realm_name = app.names.realm_term(realm);
        let ink = realm_colour(realm);
        let title = app.text_with(
            "picks.select_spells",
            &Args::new().term("realm", realm_name),
        );
        app.draw_styled(
            view,
            &ng_ink(4, ink)
                .shadow()
                .edge(Color::new(0.0, 0.0, 0.0, 1.0))
                .center(),
            &title,
            241.0,
            6.0,
        );
        let build = self.build.clone();
        self.ng_shelf(app, lay, REALM_ORDER, &|r| build.books_in(r));
        let live = self.ng_input();
        let pressed = input.mouse_pressed(MouseButton::Left) && live;
        let mut remaining = 0usize;
        let mut toggle = None;
        let mut refused = false;
        let mut hovered = None;
        for (s, &(rarity, want)) in sections.iter().enumerate() {
            let top = 39.0 + 51.0 * s as f32;
            app.draw_pic(lay, "newgame", 48 + s, 0, 167.0, 37.0 + 51.0 * s as f32);
            let label = app.text(match rarity {
                Rarity::Common => "picks.common",
                Rarity::Uncommon => "picks.uncommon",
                Rarity::Rare => "picks.rare",
                Rarity::VeryRare => "picks.very_rare",
            });
            app.draw_styled(
                view,
                &ng_ink(3, ink).shadow().edge(Color::new(0.0, 0.0, 0.0, 1.0)),
                &app.text_with(
                    "picks.rarity_row",
                    &Args::new().text("rarity", label).count("n", want),
                ),
                167.0,
                26.0 + 51.0 * s as f32,
            );
            let pool = if rarity == Rarity::Common {
                f4x_core::wizard::magic::default_spells(
                    app.game.content().as_loaded(),
                    realm,
                    rarity,
                )
            } else {
                f4x_core::wizard::magic::spells_of(app.game.content().as_loaded(), realm, rarity)
            };
            let pool = app.in_chosen_game(pool);
            let chosen = pool
                .iter()
                .filter(|id| self.build.spells.contains(id))
                .count();
            remaining += want.saturating_sub(chosen);
            for (k, id) in pool.iter().take(10).enumerate() {
                let (col, row) = (k / 5, k % 5);
                let x = 175.0 + 74.0 * col as f32;
                let y = top + 7.0 * row as f32 + 1.0;
                let name = app
                    .names
                    .spell(app.game.content().as_loaded().rules.spells.get(*id).num)
                    .to_string();
                let selected = self.build.spells.contains(id);
                // `m_select_spells_*_colors`: 178 chosen, 50 not, the shadow 16 one pixel to the right.
                app.draw_styled(view, &ng_ink(0, 16), &name, x + 1.0, y);
                app.draw_styled(
                    view,
                    &ng_ink(0, if selected { 178 } else { 50 }),
                    &name,
                    x,
                    y,
                );
                if selected {
                    app.draw_pic(lay, "newgame", 52, 0, 169.0 + 74.0 * col as f32, y);
                }
                let cell = lay.rect((170.0 + 74.0 * col as f32, top + 7.0 * row as f32, 70.0, 6.0));
                let state = ui::hit(cell, true, input);
                if state.hovered() {
                    hovered = Some(*id);
                }
                if pressed && state.hovered() {
                    if selected {
                        toggle = Some((*id, false));
                    } else if chosen < want {
                        toggle = Some((*id, true));
                    } else {
                        refused = true;
                    }
                }
            }
        }
        let help = hovered.map(|id| {
            let def = app.game.content().as_loaded().rules.spells.get(id);
            (app.names.spell(def.num).to_string(), def.help)
        });
        app.pick_help_box(
            lay,
            39.0 + 51.0 * sections.len() as f32,
            "picks.spell_hint",
            "picks.no_spell_help",
            help,
        );
        if let Some((id, add)) = toggle {
            if add {
                self.build.spells.push(id);
            } else {
                self.build.spells.retain(|&s| s != id);
            }
        }
        if refused {
            self.warn = Some(app.text("picks.none_left_here"));
        }
        let count = app.text_with("picks.left", &Args::new().count("n", remaining));
        // `m_dark_colors` (31) on `m_light_colors` (187), the light one pixel right and below.
        app.draw_styled(view, &ng_ink(3, 187).center(), &count, 222.0, 186.0);
        app.draw_styled(view, &ng_ink(3, 31).center(), &count, 221.0, 185.0);
        let name = self.build.name.clone();
        app.ng_name(lay, &name);
        self.ng_abilities(app, lay);
        let ok = remaining == 0;
        app.draw_small_ok(lay, input, (252.0, 182.0), ok);
        if ui::hit(lay.rect((251.0, 181.0, 32.0, 16.0)), live, input).clicked() {
            if ok {
                self.next_spells(app, index + 1);
            } else {
                self.warn = Some(app.text("picks.make_all"));
            }
        } else if live && input.key_pressed(KeyCode::Escape) {
            self.create_back(app);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_retort_that_is_refused_names_what_it_needs() {
        let content = crate::test_app::shipped::content();
        assert_eq!(
            prerequisite_text(
                crate::test_app::shipped::names(),
                content,
                crate::test_app::shipped::texts(),
                Retort::new(2) /* chaos_mastery */
            ),
            "4 picks in Chaos Magic"
        );
        assert_eq!(
            prerequisite_text(
                crate::test_app::shipped::names(),
                content,
                crate::test_app::shipped::texts(),
                Retort::new(7) /* sage_master */
            ),
            "1 pick in any 2 Realms of Magic"
        );
        assert!(prerequisite_text(
            crate::test_app::shipped::names(),
            content,
            crate::test_app::shipped::texts(),
            Retort::new(12) /* node_mastery */
        )
        .contains("1 pick in Sorcery Magic"));
        assert!(prerequisite_text(
            crate::test_app::shipped::names(),
            content,
            crate::test_app::shipped::texts(),
            Retort::new(0) /* alchemy */
        )
        .is_empty());
    }

    #[test]
    fn life_and_death_books_are_kept_apart_unless_the_setting_is_off() {
        let (life, death) = (Realm::Life, Realm::Death);
        for ban in [true, false] {
            let mut app = crate::App::for_test();
            let mut settings = app.options.settings(&app.game.content().settings);
            settings.rules.ban_life_and_death = ban;
            app.options.custom = Some(settings);
            let mut state = crate::create_screen::CreateState::empty();
            state.set_books(&mut app, life, 2);
            state.set_books(&mut app, death, 2);
            assert_eq!(state.build.books_in(life), 2);
            assert_eq!(
                state.build.books_in(death),
                if ban { 0 } else { 2 },
                "ban {ban}"
            );
            assert_eq!(state.warn.is_some(), ban, "ban {ban}");
        }
    }
}
