//! The item crafting screen, the original's `Item_Make_Screen` (`ItemMake.c`): the wizard designs
//! the item that Enchant Item or Create Artifact makes.

use crate::font::{rgb, Effect, Ink, Style};
use crate::font_ramp;
use crate::gfx::clear_background;
use crate::input::Input;
use crate::page::Page;
use crate::text::Args;
use crate::ui;
use f4x_core::item::crafting::{
    available_powers, build, check, made_name, spell_charges, Craft, ItemDesign,
};
use f4x_core::world::{Command, Event};
use f4x_def::rules::ItemPowerId;
use f4x_def::rules::SpellId;
use f4x_def::rules::{CastContext, ItemKind, ItemPowerDef, ItemRules, Rules};
use macroquad::prelude::*;

use crate::craft_art::TAB_KEYS;
use crate::frame::{Disabled, Layout};
use crate::view::{App, Screen};

pub(crate) const KINDS: &[ItemKind] = &[
    ItemKind::Sword,
    ItemKind::Mace,
    ItemKind::Axe,
    ItemKind::Bow,
    ItemKind::Staff,
    ItemKind::Wand,
    ItemKind::Misc,
    ItemKind::Shield,
    ItemKind::Chainmail,
    ItemKind::Platemail,
];
const EDGE_SPELL: Color = rgb(0x8E, 0x5D, 0x24);
const EDGE_PICKED: Color = rgb(0x49, 0x38, 0x24);

fn power_style(picked: bool) -> Style {
    let ramp = if picked {
        font_ramp::CRAFT_POWER_ON
    } else {
        font_ramp::CRAFT_POWER_OFF
    };
    Style::inked(3, Ink::Set(ramp))
        .effect(Effect::ShadowUp)
        .edge(rgb(0x49, 0x34, 0x2C))
}

const NAME_LEN: usize = 29;
const COLUMN_ROWS: usize = 16;
const SPELLS_PER_PAGE: usize = 28;

#[derive(Debug, Clone)]
pub(crate) struct CraftUi {
    pub craft: Craft,
    pub design: ItemDesign,
    pub typing: bool,
    pub spells: Option<SpellPick>,
    pub give_up: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SpellPick {
    pub page: usize,
    pub chosen: Option<(usize, SpellId)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Row {
    Power(ItemPowerId),
    Gap,
}

pub(crate) fn columns(powers: &[&ItemPowerDef]) -> [Vec<Row>; 3] {
    let mut plain: Vec<Row> = Vec::new();
    let mut last_group = None;
    for p in powers.iter().filter(|p| p.bonus.is_some()) {
        if last_group.is_some_and(|g| g != p.group) {
            plain.push(Row::Gap);
        }
        last_group = Some(p.group);
        plain.push(Row::Power(ItemPowerId::new(p.num)));
    }
    let mut first = plain.len();
    let mut second = Vec::new();
    if plain.len() > COLUMN_ROWS {
        first = plain[..=COLUMN_ROWS]
            .iter()
            .rposition(|r| *r == Row::Gap)
            .unwrap_or(COLUMN_ROWS);
        second = plain.split_off(first);
        if second.first() == Some(&Row::Gap) {
            second.remove(0);
        }
    }
    plain.truncate(first);
    let special = powers
        .iter()
        .filter(|p| p.bonus.is_none())
        .map(|p| Row::Power(ItemPowerId::new(p.num)))
        .collect();
    [plain, second, special]
}

impl CraftUi {
    pub(crate) fn new(craft: Craft) -> CraftUi {
        let kind = KINDS[0];
        CraftUi {
            craft,
            design: ItemDesign {
                name: String::new(),
                kind,
                icon: kind.icon_range().0,
                powers: Vec::new(),
                charges: None,
            },
            typing: false,
            spells: None,
            give_up: false,
            message: None,
        }
    }

    pub(crate) fn used(&self) -> usize {
        self.design.powers.len() + usize::from(self.design.charges.is_some())
    }

    pub(crate) fn set_kind(&mut self, kind: ItemKind, allowed: &[ItemPowerId], rules: &Rules) {
        self.design.kind = kind;
        self.design.icon = kind.icon_range().0;
        self.design.powers.retain(|p| allowed.contains(p));
        if !spell_charges(rules).is_some_and(|c| allowed.contains(&c)) {
            self.design.charges = None;
        }
    }

    pub(crate) fn step_icon(&mut self, forward: bool) {
        let (first, last) = self.design.kind.icon_range();
        let at = self.design.picture();
        self.design.icon = match (forward, at) {
            (true, a) if a >= last => first,
            (true, a) => a + 1,
            (false, a) if a <= first => last,
            (false, a) => a - 1,
        };
    }
}

pub(crate) fn toggle_power(
    design: &mut ItemDesign,
    power: &ItemPowerDef,
    groups: &dyn Fn(ItemPowerId) -> Option<u8>,
    rules: &ItemRules,
) -> Result<(), &'static str> {
    if let Some(at) = design
        .powers
        .iter()
        .position(|p| *p == ItemPowerId::new(power.num))
    {
        design.powers.remove(at);
        return Ok(());
    }
    let same = (power.group != rules.free_group)
        .then(|| {
            design
                .powers
                .iter()
                .position(|&p| groups(p) == Some(power.group))
        })
        .flatten();
    if let Some(at) = same {
        design.powers.remove(at);
    }
    design.powers.retain(|p| !power.clashes.contains(p));
    if design.powers.len() + usize::from(design.charges.is_some()) >= rules.max_powers {
        return Err("craft.too_many");
    }
    design.powers.push(ItemPowerId::new(power.num));
    Ok(())
}

impl App {
    pub(crate) fn open_craft(&mut self, craft: Craft) {
        self.open_page(Screen::Craft, CraftUi::new(craft));
    }

    fn craft_allowed(&self, craft: Craft, kind: ItemKind) -> Vec<ItemPowerId> {
        let rules = &self.game.content().rules;
        self.game
            .wizard(self.me)
            .map(|m| {
                available_powers(kind, craft, &m, rules)
                    .iter()
                    .map(|p| ItemPowerId::new(p.num))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn charge_spells(&self) -> Vec<(SpellId, String)> {
        let rules = &self.game.content().rules;
        let Some(m) = self.game.wizard(self.me) else {
            return Vec::new();
        };
        m.known()
            .into_iter()
            .map(|s| (s, rules.spells.get(s)))
            .filter(|(_, d)| d.contexts.contains(&CastContext::Battle))
            .map(|(s, d)| (s, self.names.spell(d.num).to_string()))
            .collect()
    }

    fn craft_price(&self, ui: &CraftUi) -> i32 {
        let rules = &self.game.content().rules;
        let value = build(&ui.design, rules).worth(rules) as i32;
        let reduction = self
            .game
            .wizard(self.me)
            .zip(ui.craft.spell_in(rules))
            .map(|(m, s)| m.cost_reduction(rules, rules.spells.get(s), false))
            .unwrap_or(0);
        value - value * reduction / 100
    }

    fn craft_name(&self, ui: &CraftUi) -> String {
        if ui.typing || !ui.design.name.is_empty() {
            return ui.design.name.clone();
        }
        self.names.made_name(
            &made_name(&ui.design, &self.game.content().rules),
            &self.texts,
        )
    }

    fn leave_name(&self, ui: &mut CraftUi) {
        ui.typing = false;
        let default = {
            let mut bare = ui.design.clone();
            bare.name.clear();
            self.names
                .made_name(&made_name(&bare, &self.game.content().rules), &self.texts)
        };
        if ui.design.name == default || ui.design.name.trim().is_empty() {
            ui.design.name.clear();
        }
    }

    fn finish_craft(&mut self, ui: &mut CraftUi) {
        let content = self.game.content().clone();
        let rules = &content.rules;
        let wizard_ok = self
            .game
            .wizard(self.me)
            .map(|m| check(&ui.design, ui.craft, &m, rules));
        if let Some(Err(e)) = wizard_ok {
            ui.message = Some(self.text(e.key()));
            return;
        }
        self.leave_name(ui);
        let events = self.game.apply(
            self.me,
            Command::CraftItem {
                player: self.me,
                craft: ui.craft,
                design: ui.design.clone(),
            },
        );
        let refused = events.iter().find_map(|e| match e {
            Event::Rejected(why) => Some(self.text(why.key())),
            _ => None,
        });
        match refused {
            Some(text) => ui.message = Some(text),
            None => {
                self.note(events);
                self.screen = Screen::Map;
            }
        }
    }

    fn craft_spell_list(&mut self, lay: &Layout, ui: &mut CraftUi, input: &Input) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let (bx, by) = (28.0, 12.0);
        let spells = self.charge_spells();
        let click = input.mouse_pressed(MouseButton::Left);
        self.draw_pic(lay, "spells", 0, 0, bx, by);
        let title = self.text("craft.choose_spell");
        self.draw_styled(
            view,
            &Style::inked(4, Ink::Set(font_ramp::ITEM_TITLE))
                .effect(Effect::Outline)
                .center(),
            &title,
            160.0,
            2.0,
        );
        let Some(pick) = ui.spells.as_mut() else {
            return;
        };
        let pages = spells.len().div_ceil(SPELLS_PER_PAGE).max(1);
        pick.page = pick.page.min(pages - 1);
        if pick.page > 0 {
            let at = (bx + 13.0, by + 4.0);
            let look = (click, Disabled::Frame(0));
            if self.pic_button(lay, ("spells", 1), at, look, input) {
                pick.page -= 1;
            }
        }
        if pick.page + 1 < pages {
            let at = (bx + 258.0, by + 4.0);
            let look = (click, Disabled::Frame(0));
            if self.pic_button(lay, ("spells", 2), at, look, input) {
                pick.page += 1;
            }
        }
        let first = pick.page * SPELLS_PER_PAGE;
        let mut chosen = None;
        for (i, (id, name)) in spells.iter().skip(first).take(SPELLS_PER_PAGE).enumerate() {
            let (x, y) = (
                bx + 30.0 + (i / 14) as f32 * 130.0,
                by + 7.0 + (i % 14) as f32 * 10.0,
            );
            let picked = pick.chosen.as_ref().is_some_and(|(at, _)| *at == i);
            self.draw_styled(
                view,
                &if picked {
                    Style::inked(1, Ink::Set(font_ramp::flat(166)))
                        .shadow()
                        .edge(EDGE_PICKED)
                } else {
                    Style::inked(1, Ink::Set(font_ramp::flat(39)))
                        .shadow()
                        .edge(EDGE_SPELL)
                },
                name,
                x,
                y,
            );
            if pick.chosen.is_none()
                && ui::hit(lay.rect((x - 2.0, y - 1.0, 105.0, 10.0)), click, input).clicked()
            {
                chosen = Some((i, *id));
            }
        }
        if chosen.is_some() {
            pick.chosen = chosen;
        }
        let mut done = None;
        if let Some((at, id)) = pick.chosen {
            let (col, row) = (at / 14, (at % 14) as f32);
            let row = row.clamp(1.0, 11.0);
            let charges_x = bx + 155.0 - 140.0 * col as f32;
            let charges_y = by + row * 10.0 - 4.0;
            self.draw_pic(lay, "spellscr", 37, 0, charges_x, charges_y);
            let word = self.text("craft.charges");
            self.draw_styled(
                view,
                &Style::nearest(1, Color::new(0.95, 0.88, 0.6, 1.0)).center(),
                &word,
                bx + 204.0 - 140.0 * col as f32,
                by + row * 10.0 + 1.0,
            );
            for n in 0..self.game.content().rules.config.item.max_charges {
                let (x, y) = (
                    bx + 158.0 + 23.0 * n as f32 - 140.0 * col as f32,
                    by + 11.0 + row * 10.0 + 10.0 * col as f32,
                );
                let pic = ("spellscr", 38 + n as usize);
                if self.pic_button(lay, pic, (x, y), (click, Disabled::Frame(0)), input) {
                    done = Some((id, n + 1));
                }
            }
        }
        let leave = click
            && pick.chosen.is_none()
            && !ui::hit(lay.rect((bx, by, 290.0, 170.0)), true, input).hovered()
            || input.key_pressed(KeyCode::Escape);
        if let Some(charges) = done {
            ui.design.charges = Some(charges);
            ui.spells = None;
        } else if leave {
            ui.spells = None;
        }
    }
}

impl Page for CraftUi {
    fn frame(&mut self, app: &mut App, input: &Input) {
        let ui = self;
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        clear_background(BLACK);
        app.draw_pic(&lay, "spellscr", 13, 0, 0.0, 0.0);
        let busy = ui.spells.is_some() || ui.give_up;
        let click = input.mouse_pressed(MouseButton::Left) && !busy;
        let allowed = app.craft_allowed(ui.craft, ui.design.kind);

        for (i, kind) in KINDS.iter().copied().enumerate() {
            let (x, y) = (156.0 + 33.0 * (i % 5) as f32, 3.0 + 15.0 * (i / 5) as f32);
            let on = kind == ui.design.kind;
            let rect = app.craft_tab(&lay, TAB_KEYS[i], on, (x, y), (!busy, input));
            if ui::hit(rect, click, input).clicked() {
                ui.set_kind(
                    kind,
                    &app.craft_allowed(ui.craft, kind),
                    &app.game.content().rules,
                );
                ui.message = None;
            }
        }

        let file = app.art.item_type_file(ui.design.picture());
        app.draw_pic(&lay, &file, 0, 0, 4.0, 5.0);
        for (forward, x, entry) in [(false, 4.0, 35), (true, 17.0, 36)] {
            let look = (click, Disabled::Frame(0));
            if app.pic_button(&lay, ("spellscr", entry), (x, 24.0), look, input) {
                ui.step_icon(forward);
            }
        }

        let name_box = lay.rect((30.0, 13.0, 118.0, 10.0));
        if input.mouse_pressed(MouseButton::Left) && !busy {
            let inside = ui::hit(name_box, true, input).hovered();
            if inside && !ui.typing {
                ui.design.name = app.craft_name(ui);
                ui.typing = true;
            } else if !inside && ui.typing {
                app.leave_name(ui);
            }
        }
        if ui.typing && !busy {
            for c in input.typed() {
                if !c.is_control() && ui.design.name.chars().count() < NAME_LEN {
                    ui.design.name.push(c);
                }
            }
            if input.key_pressed(KeyCode::Backspace) {
                ui.design.name.pop();
            }
            if input.key_pressed(KeyCode::Enter) {
                app.leave_name(ui);
            }
        }
        let shown = if ui.typing {
            format!("{}_", ui.design.name)
        } else {
            app.craft_name(ui)
        };
        app.draw_styled(
            view,
            &Style::nearest(1, Color::new(0.95, 0.88, 0.6, 1.0)),
            &shown,
            33.0,
            15.0,
        );

        let content = app.game.content().clone();
        let rules = &content.rules;
        let on_offer: Vec<&ItemPowerDef> = rules
            .item_powers
            .defs()
            .iter()
            .filter(|p| allowed.contains(&ItemPowerId::new(p.num)))
            .collect();
        let group_of = |id: ItemPowerId| rules.item_powers.try_get(id).map(|p| p.group);
        let [first, second, special] = columns(&on_offer);
        for (col, rows) in [first, second, special].into_iter().enumerate() {
            let x = 10.0 + 85.0 * col as f32 + if col == 2 { 17.0 } else { 0.0 };
            let mut y = 41.0;
            for row in rows {
                let Row::Power(id) = row else {
                    y += 3.0;
                    continue;
                };
                let Some(power) = rules.item_powers.try_get(id) else {
                    continue;
                };
                let charges = rules.item_powers.try_get(id).is_some_and(|p| p.holds_spell);
                let chosen = if charges {
                    ui.design.charges.is_some()
                } else {
                    ui.design.powers.contains(&id)
                };
                if let (true, Some((spell, n))) = (charges && chosen, ui.design.charges) {
                    let spell = rules
                        .spells
                        .try_get(spell)
                        .map_or_else(f4x_lang::text::Term::default, |s| {
                            app.names.spell_term(s.num)
                        });
                    let line = app.text_with(
                        "item.name_charges",
                        &Args::new().term("spell", spell).count("n", n as i32),
                    );
                    app.draw_styled(view, &power_style(chosen), &line, x, y);
                } else if col == 2 {
                    let shown = app.names.item_power(power.num).to_string();
                    app.draw_styled(view, &power_style(chosen), &shown, x, y);
                } else {
                    let shown = app.names.item_power(power.num).to_string();
                    let (num, rest) = shown.split_once(' ').unwrap_or(("", &shown));
                    app.draw_styled(view, &power_style(chosen).right(), num, x + 10.0, y);
                    app.draw_styled(view, &power_style(chosen), rest, x + 14.0, y);
                }
                let width = if col == 2 { 98.0 } else { 78.0 };
                if ui::hit(lay.rect((x, y - 2.0, width, 9.0)), click, input).clicked() {
                    ui.message = None;
                    if charges {
                        if ui.design.charges.is_some() {
                            ui.design.charges = None;
                        } else if ui.used() >= rules.config.item.max_powers {
                            ui.message = Some(app.text("craft.too_many"));
                        } else {
                            ui.spells = Some(SpellPick::default());
                        }
                    } else if let Err(key) =
                        toggle_power(&mut ui.design, power, &group_of, &rules.config.item)
                    {
                        ui.message = Some(app.text(key));
                    }
                }
                y += 11.0;
            }
        }

        let price = app.craft_price(ui);
        let cost_label = app.text("craft.cost");
        let cost = Style::inked(3, Ink::Set(font_ramp::CRAFT_COST))
            .shadow()
            .edge(rgb(0x41, 0x2C, 0x24));
        let at = app.draw_styled(view, &cost, &cost_label, 198.0, 185.0);
        app.draw_styled(view, &cost, &price.to_string(), 198.0 + at + 4.0, 185.0);
        let ok_rect = Some(app.craft_ok(&lay, (281.0, 180.0), (!busy, input)));
        if let Some(message) = &ui.message {
            app.draw_styled(
                view,
                &Style::nearest(1, Color::new(1.0, 0.5, 0.4, 1.0)).center(),
                message,
                160.0,
                170.0,
            );
        }
        let ok = !busy
            && !ui.typing
            && (ok_rect.is_some_and(|r| ui::hit(r, click, input).clicked())
                || input.key_pressed(KeyCode::Escape));
        if ok {
            if ui.used() == 0 {
                ui.give_up = true;
            } else {
                app.finish_craft(ui);
            }
        }

        if ui.spells.is_some() {
            app.craft_spell_list(&lay, ui, input);
        }
        if ui.give_up && busy {
            let question = app.text("craft.give_up");
            match app.confirm_box(&question, input) {
                Some(true) => {
                    app.screen = Screen::Map;
                }
                Some(false) => ui.give_up = false,
                None => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_app::shipped;
    use f4x_def::testdir::TestResult;

    fn power(id: u16) -> Result<&'static ItemPowerDef, String> {
        shipped::content()
            .rules
            .item_powers
            .by_num(id)
            .ok_or(format!("no item power {id}"))
    }

    fn item_rules() -> ItemRules {
        shipped::content().rules.config.item.clone()
    }

    fn group_of(id: ItemPowerId) -> Option<u8> {
        shipped::content()
            .rules
            .item_powers
            .try_get(id)
            .map(|p| p.group)
    }

    #[test]
    fn a_plain_power_replaces_the_one_of_its_group() -> TestResult {
        let mut ui = CraftUi::new(Craft::EnchantItem);
        toggle_power(
            &mut ui.design,
            power(0 /* attack_1 */)?,
            &group_of,
            &item_rules(),
        )?;
        toggle_power(
            &mut ui.design,
            power(6 /* defense_1 */)?,
            &group_of,
            &item_rules(),
        )?;
        toggle_power(
            &mut ui.design,
            power(1 /* attack_2 */)?,
            &group_of,
            &item_rules(),
        )?;
        assert_eq!(
            ui.design.powers,
            [
                ItemPowerId::new(6 /* defense_1 */),
                ItemPowerId::new(1 /* attack_2 */)
            ]
        );
        toggle_power(
            &mut ui.design,
            power(1 /* attack_2 */)?,
            &group_of,
            &item_rules(),
        )?;
        assert_eq!(ui.design.powers, [ItemPowerId::new(6 /* defense_1 */)]);
        Ok(())
    }

    #[test]
    fn the_places_are_all_there_are_and_the_charges_take_one() -> TestResult {
        let rules = item_rules();
        let mut ui = CraftUi::new(Craft::CreateArtifact);
        ui.design.charges = Some((SpellId::new(82 /* fire_bolt */), 2));
        let special: Vec<u16> = shipped::content()
            .rules
            .item_powers
            .defs()
            .iter()
            .filter(|p| p.group == rules.free_group && p.bonus.is_none())
            .map(|p| p.num)
            .filter(|&n| {
                ItemPowerId::new(n)
                    != spell_charges(&shipped::content().rules).expect("the spell power")
            })
            .collect();
        assert!(special.len() > rules.max_powers);
        for &id in &special[..rules.max_powers - 1] {
            toggle_power(&mut ui.design, power(id)?, &group_of, &rules)?;
        }
        assert_eq!(ui.used(), rules.max_powers);
        assert_eq!(
            toggle_power(
                &mut ui.design,
                power(special[rules.max_powers - 1])?,
                &group_of,
                &rules
            ),
            Err("craft.too_many")
        );
        Ok(())
    }

    #[test]
    fn the_picture_steps_round_the_kinds_range() {
        let mut ui = CraftUi::new(Craft::EnchantItem);
        let (first, last) = ItemKind::Sword.icon_range();
        ui.step_icon(false);
        assert_eq!(ui.design.icon, last);
        ui.step_icon(true);
        assert_eq!(ui.design.icon, first);
        ui.step_icon(true);
        assert_eq!(ui.design.icon, first + 1);
    }

    #[test]
    fn a_new_kind_keeps_the_powers_it_can_have() {
        let mut ui = CraftUi::new(Craft::EnchantItem);
        ui.design.powers = vec![
            ItemPowerId::new(4 /* attack_5 */),
            ItemPowerId::new(6 /* defense_1 */),
        ];
        ui.design.charges = Some((SpellId::new(82 /* fire_bolt */), 1));
        ui.set_kind(
            ItemKind::Shield,
            &[ItemPowerId::new(6 /* defense_1 */)],
            &shipped::content().rules,
        );
        assert_eq!(ui.design.powers, [ItemPowerId::new(6 /* defense_1 */)]);
        assert_eq!(ui.design.charges, None);
        assert_eq!(ui.design.icon, ItemKind::Shield.icon_range().0);
    }

    #[test]
    fn plain_powers_split_in_two_columns_at_a_group_and_the_special_ones_stand_apart() {
        let all: Vec<&ItemPowerDef> = shipped::content()
            .rules
            .item_powers
            .defs()
            .iter()
            .filter(|p| p.kinds.contains(&ItemKind::Misc))
            .collect();
        let plain = all.iter().filter(|p| p.bonus.is_some()).count();
        let [a, b, c] = columns(&all);
        assert!(a.len() <= COLUMN_ROWS && b.len() <= COLUMN_ROWS);
        assert_eq!(a.last().map(|r| *r != Row::Gap), Some(true));
        assert_eq!(b.first().map(|r| *r != Row::Gap), Some(true));
        let powers = |rows: &[Row]| rows.iter().filter(|r| **r != Row::Gap).count();
        assert_eq!(powers(&a) + powers(&b), plain);
        assert_eq!(powers(&c), all.len() - plain);
        assert!(
            !b.is_empty(),
            "this many plain powers need the second column"
        );
    }
}
