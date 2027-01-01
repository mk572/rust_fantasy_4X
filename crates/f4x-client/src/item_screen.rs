//! The Item screen, the original's `Item_Screen` (`ItemScrn.c`): the wizard's heroes in two columns
//! with their three item slots, the fortress vault below, the anvil, the gold and mana, and the
//! Alchemy and OK buttons, over the Army list.

use crate::font::{Ink, Style};
use crate::font_ramp;
use crate::gfx::{clear_background, draw_texture_ex, draw_triangle, Texture2D};
use crate::input::Input;
use crate::page::Page;
use crate::panel_button_art::Panel;
use crate::text::Args;
use crate::ui;
use f4x_core::item::armory::{ItemError, ItemSpot, Spot};
use f4x_core::item::Item;
use f4x_core::world::Command;
use f4x_def::rules::{Resource, SlotKind};
use macroquad::prelude::*;

use crate::frame::Layout;
use crate::view::{App, Screen};

const WINDOW: (f32, f32) = (17.0, 2.0);
const HEROES: usize = 6;

#[derive(Debug, Clone, Default)]
pub(crate) struct ItemUi {
    pub held: Option<ItemSpot>,
    pub confirm: Option<(ItemSpot, ItemSpot)>,
    pub card: Option<Item>,
    pub message: Option<String>,
    pub vault_offset: usize,
    pub hero_offset: usize,
}

const VAULT_SLOTS: usize = 4;

pub(crate) fn hero_pages_for(count: usize) -> usize {
    count.div_ceil(HEROES).max(1)
}

pub(crate) fn vault_pages_for(used: usize) -> usize {
    (used + 1).div_ceil(VAULT_SLOTS).max(1)
}

#[cfg(test)]
pub(crate) const SLOT_LINES: &[&str] = &[
    "slot_sword",
    "slot_bow",
    "slot_sword_or_staff",
    "slot_staff",
    "slot_misc",
    "slot_armor",
];

pub(crate) fn slot_line(kind: SlotKind) -> &'static str {
    match kind {
        SlotKind::Sword => "slot_sword",
        SlotKind::Bow => "slot_bow",
        SlotKind::SwordOrStaff => "slot_sword_or_staff",
        SlotKind::Staff => "slot_staff",
        SlotKind::Misc => "slot_misc",
        SlotKind::Armor => "slot_armor",
    }
}

pub(crate) fn hero_square(slot: usize) -> (f32, f32) {
    (
        WINDOW.0 + 14.0 + (slot % 2) as f32 * 135.0,
        WINDOW.1 + 12.0 + (slot / 2) as f32 * 46.0,
    )
}

pub(crate) fn refusal(error: ItemError) -> &'static str {
    match error {
        ItemError::WrongSlot => "item.wrong_slot",
        ItemError::NoMana => "item.no_mana",
        ItemError::WouldDrown => "item.would_drown",
        ItemError::CannotLearn => "item.cannot_learn",
        ItemError::NoSuchPlace | ItemError::Empty | ItemError::Transfer => "",
    }
}

impl App {
    pub(crate) fn open_item_screen(&mut self) {
        self.open_page(Screen::Items, ItemUi::default());
    }

    fn item_at(&self, spot: ItemSpot) -> Option<Item> {
        use f4x_core::item::armory::ItemWorld;
        match spot {
            ItemSpot::Vault(i) => self.game.items().armory(self.me).vault.get(i)?.clone(),
            ItemSpot::Hero(unit, slot) => self.game.items().hero_item(unit, slot),
        }
    }

    fn vault_pages(&self) -> usize {
        let used = self
            .game
            .items()
            .armory(self.me)
            .vault
            .iter()
            .rposition(Option::is_some)
            .map_or(0, |last| last + 1);
        vault_pages_for(used)
    }

    fn draw_item_in_hand(&mut self, lay: &Layout, item: &Item, input: &Input) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let (mx, my) = input.mouse_position();
        let (x, y) = (
            (mx - lay.origin.x) / lay.scale - 5.0,
            (my - lay.origin.y) / lay.scale - 5.0,
        );
        self.draw_pic(lay, &self.art.item_file(item), 0, 0, x, y);
        let name = self.names.item_name(item, &self.texts);
        self.draw_styled(view, &Style::shadowed(1), &name, x + 20.0, y + 4.0);
    }

    fn scroll_arrow(
        &self,
        lay: &Layout,
        at: (f32, f32),
        dir: i32,
        enabled: bool,
        input: &Input,
    ) -> bool {
        let (ax, ay) = at;
        let (x, y, scale) = (lay.origin.x, lay.origin.y, lay.scale);
        let tip = if dir < 0 { ax } else { ax + 9.0 };
        let base = if dir < 0 { ax + 9.0 } else { ax };
        let color = if enabled {
            Color::new(0.95, 0.85, 0.5, 1.0)
        } else {
            Color::new(0.4, 0.36, 0.25, 1.0)
        };
        draw_triangle(
            vec2(x + tip * scale, y + (ay + 9.0) * scale),
            vec2(x + base * scale, y + (ay + 1.0) * scale),
            vec2(x + base * scale, y + (ay + 17.0) * scale),
            color,
        );
        ui::hit(lay.rect((ax - 1.0, ay, 11.0, 18.0)), enabled, input).hovered()
    }
}
impl ItemUi {
    fn same_location(&self, app: &App, hero: hecs::Entity) -> bool {
        let source = match self.held {
            Some(ItemSpot::Hero(unit, _)) => app.game.units().unit_position(unit),
            _ => app.game.wizard(app.me).and_then(|w| w.fortress()),
        };
        source.is_some() && source == app.game.units().unit_position(hero)
    }

    fn item_click(&mut self, app: &mut App, to: ItemSpot) {
        self.message = None;
        match self.held {
            None => {
                if app.item_at(to).is_some() {
                    self.held = Some(to);
                }
            }
            Some(from) if from == to => self.held = None,
            Some(from) => self.try_move(app, from, to, false),
        }
    }

    fn try_move(&mut self, app: &mut App, from: ItemSpot, to: ItemSpot, pay: bool) {
        let taught = app.item_at(from).and_then(|i| i.teaches);
        let taught = taught.filter(|_| matches!(to, ItemSpot::Hero(..)));
        let before = app.item_at(to).filter(|_| taught.is_none());
        let events = app.game.apply(
            app.me,
            Command::MoveItem {
                player: app.me,
                from,
                to,
                pay,
            },
        );
        let error = events.iter().find_map(|e| match e {
            f4x_core::world::Event::Rejected(f4x_core::world::Rejection::Item(err)) => Some(*err),
            _ => None,
        });
        match error {
            Some(ItemError::Transfer) => self.confirm = Some((from, to)),
            Some(err) => {
                let key = refusal(err);
                self.message = Some(if key.is_empty() {
                    String::new()
                } else {
                    app.text(key)
                });
            }
            None => {
                self.held = before.map(|_| from);
                if let (Some(a), ItemSpot::Hero(hero, _)) = (taught, to) {
                    let args = Args::new()
                        .text("hero", app.game.units().hero_name(hero).unwrap_or_default())
                        .term("ability", app.names.ability_term(a.num()));
                    self.message = Some(app.text_with("item.learned", &args));
                }
                app.note(events);
            }
        }
    }

    fn scrap_held(&mut self, app: &mut App) {
        let spot = match self.held {
            Some(ItemSpot::Vault(i)) => Spot::Vault(i),
            _ => return,
        };
        let events = app.game.apply(
            app.me,
            Command::ScrapItem {
                player: app.me,
                from: spot,
            },
        );
        app.note(events);
        self.held = None;
    }

    fn sell_held(&mut self, app: &mut App) {
        let spot = match self.held {
            Some(ItemSpot::Vault(i)) => Spot::Vault(i),
            _ => return,
        };
        let mut events = app.game.apply(
            app.me,
            Command::SellItem {
                player: app.me,
                from: spot,
            },
        );
        events.extend(app.answer_resales());
        app.note(events);
        self.held = None;
    }

    fn item_modals(&mut self, app: &mut App, lay: &Layout, input: &Input) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        if let Some(item) = self.card.clone() {
            app.draw_item_card(lay, &item, 50.0, 60.0);
            if input.mouse_pressed(MouseButton::Left)
                || input.mouse_pressed(MouseButton::Right)
                || input.key_pressed(KeyCode::Escape)
            {
                self.card = None;
            }
        }
        if let Some((from, to)) = self.confirm {
            app.draw_pic(lay, "newgame", 44, 0, 67.0, 40.0);
            app.draw_pic(lay, "newgame", 45, 0, 67.0, 152.0);
            let text = app.text_with(
                "item.transfer_ask",
                &Args::new().count("mana", app.game.content().rules.config.item.transfer_mana),
            );
            let lines = app.bm_wrap(1, &text, 160.0);
            for (i, line) in lines.iter().enumerate() {
                app.draw_styled(
                    view,
                    &Style::sh_nearest(1, Color::new(0.93, 0.88, 0.68, 1.0)).center(),
                    line,
                    160.0,
                    80.0 + i as f32 * 8.0,
                );
            }
            if input.key_pressed(KeyCode::Y) || input.key_pressed(KeyCode::Enter) {
                self.confirm = None;
                self.try_move(app, from, to, true);
            } else if input.key_pressed(KeyCode::N) || input.key_pressed(KeyCode::Escape) {
                self.confirm = None;
            }
        }
    }
}

fn hero_background() -> Texture2D {
    thread_local! {
        static TEX: std::cell::RefCell<Option<Texture2D>> = const { std::cell::RefCell::new(None) };
    }
    TEX.with(|t| {
        t.borrow_mut()
            .get_or_insert_with(|| {
                let tex = Texture2D::from_file_with_format(
                    include_bytes!("../assets/item/hero_background.png"),
                    Some(ImageFormat::Png),
                );
                tex.set_filter(FilterMode::Nearest);
                tex
            })
            .clone()
    })
}

fn draw_hero_background(lay: &Layout, at: (f32, f32)) {
    let tex = hero_background();
    let p = lay.point(at.0, at.1);
    draw_texture_ex(
        &tex,
        p.x,
        p.y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(tex.width(), tex.height()) * lay.scale),
            ..Default::default()
        },
    );
}

impl Page for ItemUi {
    fn frame(&mut self, app: &mut App, input: &Input) {
        clear_background(BLACK);
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let (wx, wy) = WINDOW;
        app.draw_pic(&lay, "armylist", 0, 0, 0.0, 0.0);
        draw_hero_background(&lay, (wx, wy));
        app.draw_vault_title(&lay, (wx, wy));
        let busy = self.card.is_some() || self.confirm.is_some();
        let left = input.mouse_pressed(MouseButton::Left) && !busy;
        let right = input.mouse_pressed(MouseButton::Right) && !busy;
        let heroes = app.game.units().hero_units(app.me);
        let held = self.held.is_some();
        let ink = Color::new(0.95, 0.85, 0.5, 1.0);
        let mut card_at = None;

        let hero_pages = hero_pages_for(heroes.len());
        self.hero_offset = self.hero_offset.min((hero_pages - 1) * HEROES);
        let shown = heroes.iter().skip(self.hero_offset).take(HEROES);
        for (i, &hero) in shown.enumerate() {
            let (x1, y1) = hero_square(i);
            app.draw_pic(&lay, "armylist", 6, 0, x1, y1);
            let portrait = app
                .game
                .units()
                .unit_def(hero)
                .and_then(|d| app.art.hero_portrait(d.num));
            if let Some(p) = portrait {
                app.draw_portrait(&lay, p, x1 + 1.0, y1 + 1.0);
            }
            let name = app.game.units().hero_name(hero).unwrap_or_default();
            app.draw_styled(
                view,
                &Style::inked(1, Ink::Set(font_ramp::ITEM_NAME)).shadow(),
                &name,
                x1 + 37.0,
                y1,
            );
            if held {
                if self.same_location(app, hero) {
                    app.draw_styled(
                        view,
                        &Style::inked(1, Ink::Set(font_ramp::ITEM_SAME)).shadow(),
                        &app.text("item.same_location"),
                        x1 + 37.0,
                        y1 + 7.0,
                    );
                } else {
                    app.draw_styled(
                        view,
                        &Style::sh_set(1, 2),
                        &app.text("item.teleport"),
                        x1 + 37.0,
                        y1 + 7.0,
                    );
                }
            }
            if right && ui::hit(lay.rect((x1, y1, 32.0, 32.0)), true, input).hovered() {
                app.open_unit_sheet(hero);
                return;
            }
            let kinds = app
                .game
                .units()
                .unit_def(hero)
                .and_then(|d| d.hero.as_ref().map(|h| h.slots()))
                .unwrap_or([SlotKind::Misc; 3]);
            for (slot, &kind) in kinds.iter().enumerate() {
                let (sx, sy) = (x1 + 40.0 + slot as f32 * 29.0, y1 + 15.0);
                let spot = ItemSpot::Hero(hero, slot);
                match app.item_at(spot) {
                    Some(item) => {
                        app.draw_pic(&lay, &app.art.item_file(&item), 0, 0, sx, sy);
                    }
                    None => {
                        app.draw_line_picture(&lay, slot_line(kind), sx + 1.0, sy + 2.0);
                    }
                }
                if ui::hit(lay.rect((sx, sy + 1.0, 22.0, 18.0)), true, input).hovered() {
                    if left {
                        self.item_click(app, spot);
                    } else if right {
                        card_at = app.item_at(spot);
                    }
                }
            }
        }

        if hero_pages > 1 {
            let page = self.hero_offset / HEROES;
            for (dir, ax) in [(-1i32, wx + 88.0), (1, wx + 124.0)] {
                let enabled = if dir < 0 {
                    page > 0
                } else {
                    page + 1 < hero_pages
                };
                if app.scroll_arrow(&lay, (ax, wy + 142.0), dir, enabled, input) && left {
                    let page = if dir < 0 { page - 1 } else { page + 1 };
                    self.hero_offset = page * HEROES;
                }
            }
            let label = format!("{}/{}", page + 1, hero_pages);
            app.draw_styled(
                view,
                &Style::shadowed(1).center(),
                &label,
                wx + 111.0,
                wy + 147.0,
            );
        }

        let pages = app.vault_pages();
        self.vault_offset = self.vault_offset.min((pages - 1) * VAULT_SLOTS);
        let page = self.vault_offset / VAULT_SLOTS;
        for (dir, ax) in [(-1i32, wx + 40.0), (1, wx + 139.0)] {
            let enabled = if dir < 0 { page > 0 } else { page + 1 < pages };
            if app.scroll_arrow(&lay, (ax, wy + 170.0), dir, enabled, input) && left {
                let page = if dir < 0 { page - 1 } else { page + 1 };
                self.vault_offset = page * VAULT_SLOTS;
            }
        }
        for slot in 0..VAULT_SLOTS {
            let (sx, sy) = (wx + 52.0 + slot as f32 * 21.0, wy + 170.0);
            let spot = ItemSpot::Vault(self.vault_offset + slot);
            if let Some(item) = app.item_at(spot) {
                app.draw_pic(&lay, &app.art.item_file(&item), 0, 0, sx, sy);
            }
            if ui::hit(lay.rect((sx, sy + 2.0, 20.0, 16.0)), true, input).hovered() {
                if left {
                    self.item_click(app, spot);
                } else if right {
                    card_at = app.item_at(spot);
                }
            }
        }

        let (gold, mana) = app.game.player(app.me).map_or((0, 0), |p| {
            (p.treasury().gold.floor(), p.treasury().mana.floor())
        });
        let style = if gold > 19999 || mana > 19999 { 0 } else { 1 };
        app.draw_styled(
            view,
            &Style::shadowed(style).right(),
            &gold.to_string(),
            wx + 166.0,
            wy + 164.0,
        );
        app.draw_styled(
            view,
            &Style::shadowed(style).right(),
            &mana.to_string(),
            wx + 200.0,
            wy + 164.0,
        );
        let gold_short = app.names.resource_short(Resource::Gold).to_string();
        app.draw_styled(
            view,
            &Style::shadowed(0),
            &gold_short,
            wx + 169.0,
            wy + 164.0,
        );
        let mana_short = app.names.resource_short(Resource::Mana).to_string();
        app.draw_styled(
            view,
            &Style::shadowed(0),
            &mana_short,
            wx + 203.0,
            wy + 164.0,
        );
        let alchemy = !held
            && app.panel_button(
                &lay,
                Panel::StoneAlchemy,
                "magic.alchemy",
                (wx + 219.0, wy + 155.0),
                input,
            );
        let ok = !held
            && app.panel_button(
                &lay,
                Panel::StoneOk,
                "ui.button_ok_mixed",
                (wx + 219.0, wy + 175.0),
                input,
            );
        if left && ui::hit(lay.rect((wx + 9.0, wy + 155.0, 39.0, 34.0)), true, input).hovered() {
            self.scrap_held(app);
        }
        if held && input.key_pressed(KeyCode::S) {
            self.sell_held(app);
        }
        if let Some(item) = card_at {
            self.card = Some(item);
        }

        if let Some(spot) = self.held {
            match app.item_at(spot) {
                Some(item) => app.draw_item_in_hand(&lay, &item, input),
                None => self.held = None,
            }
        }
        if let Some(message) = self.message.clone() {
            app.draw_styled(view, &Style::shadowed(1).center(), &message, 160.0, 150.0);
        }
        self.item_modals(app, &lay, input);

        if alchemy {
            app.open_magic_alchemy();
        } else if !busy && !held && (ok || input.key_pressed(KeyCode::Escape)) {
            app.open_page(Screen::ArmyList, crate::army_screen::ArmyUi::default());
        }
        let _ = ink;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vault_grows_a_page_when_the_last_slot_is_full() {
        assert_eq!(vault_pages_for(0), 1);
        assert_eq!(vault_pages_for(3), 1, "slot four is still free");
        assert_eq!(
            vault_pages_for(4),
            2,
            "four items need a free slot after them"
        );
        assert_eq!(vault_pages_for(7), 2);
        assert_eq!(vault_pages_for(8), 3);
    }

    #[test]
    fn heroes_scroll_six_to_a_page() {
        assert_eq!(hero_pages_for(0), 1);
        assert_eq!(hero_pages_for(6), 1);
        assert_eq!(hero_pages_for(7), 2);
        assert_eq!(hero_pages_for(35), 6);
    }

    #[test]
    fn heroes_stand_in_two_columns_of_three() {
        assert_eq!(hero_square(0), (31.0, 14.0));
        assert_eq!(hero_square(1), (166.0, 14.0));
        assert_eq!(hero_square(5), (166.0, 106.0));
    }

    #[test]
    fn every_slot_kind_has_its_own_picture() {
        let kinds = [
            SlotKind::Sword,
            SlotKind::Bow,
            SlotKind::SwordOrStaff,
            SlotKind::Staff,
            SlotKind::Armor,
            SlotKind::Misc,
        ];
        let mut icons: Vec<_> = kinds.into_iter().map(slot_line).collect();
        icons.sort_unstable();
        icons.dedup();
        assert_eq!(icons.len(), 6);
    }

    #[test]
    fn the_refusals_have_words_and_the_transfer_has_none_here() {
        assert_eq!(refusal(ItemError::WouldDrown), "item.would_drown");
        assert!(refusal(ItemError::Transfer).is_empty());
    }
}
