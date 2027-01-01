//! The box at the top right of the battle screen with what the selected unit has beyond its
//! numbers: the spells it can cast (one click casts, or aims) and its abilities.

use super::*;
use crate::font::Style;
use crate::frame::Layout;
use crate::gfx::{draw_rectangle, draw_texture_ex};
use crate::input::Input;
use crate::ui;
use f4x_core::battle::spell::BattleSpell;
use f4x_def::rules::{Ability, SpellId};

const LEFT: f32 = 228.0;
const WIDTH: f32 = 90.0;
const TOP: f32 = 4.0;
const ROW: f32 = 19.0;
const SIDE: f32 = 6.0;
const EDGE_TOP: f32 = 9.0;
const EDGE_BOTTOM: f32 = 8.0;
const MOST_ROWS: usize = 7;

type Bound = (Option<Ability>, Option<SpellId>);

enum Row {
    Spell(BattleSpell, String),
    Demon(u32),
    Ability(Bound, Option<&'static str>, String),
    Merge(Bound, Option<&'static str>, String, bool),
    Up(usize, String),
}

impl App {
    fn draw_strip(&mut self, lay: &Layout, entry: usize, rows: (f32, f32), at: (f32, f32), w: f32) {
        let Some(tex) = self.art.picture("compix", entry, 0).cloned() else {
            return;
        };
        let (src_y, h) = rows;
        let full = crate::resolution::logical_w(&tex);
        let pieces = [
            (0.0, SIDE, at.0),
            (SIDE, w - 2.0 * SIDE, at.0 + SIDE),
            (full - SIDE, SIDE, at.0 + w - SIDE),
        ];
        for (src_x, width, x) in pieces {
            let to = lay.point(x, at.1);
            draw_texture_ex(
                &tex,
                to.x,
                to.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(width * lay.scale, h * lay.scale)),
                    source: Some(crate::resolution::pixel_rect(Rect::new(
                        src_x,
                        src_y,
                        width.min(full - 2.0 * SIDE).max(SIDE),
                        h,
                    ))),
                    ..Default::default()
                },
            );
        }
    }

    fn draw_specials_box(&mut self, lay: &Layout, height: f32) {
        self.draw_strip(lay, 58, (0.0, EDGE_TOP), (LEFT, TOP), WIDTH);
        let middle = self
            .art
            .picture("compix", 57, 0)
            .map_or(100.0, crate::resolution::logical_h);
        let body = height - EDGE_TOP - EDGE_BOTTOM;
        let mut done = 0.0;
        while done < body {
            let rows = (body - done).min(middle);
            self.draw_strip(lay, 57, (0.0, rows), (LEFT, TOP + EDGE_TOP + done), WIDTH);
            done += rows;
        }
        self.draw_strip(
            lay,
            56,
            (0.0, EDGE_BOTTOM),
            (LEFT, TOP + height - EDGE_BOTTOM),
            WIDTH,
        );
    }

    pub(super) fn draw_unit_specials(
        &mut self,
        ui: &mut BattleUi,
        battle: &Battle,
        my_turn: bool,
        input: &Input,
    ) {
        ui.box_rect = None;
        if ui.placing.is_some_and(|p| {
            !my_turn
                || !battle
                    .unit(p)
                    .is_some_and(|u| u.status == f4x_battle::Status::Merged && !u.merged_this_turn)
        }) {
            ui.placing = None;
        }
        let mut rows: Vec<Row> = Vec::new();
        let mine = self
            .human_side(battle)
            .filter(|&side| my_turn && side == battle.active);
        for u in battle.units.iter().filter(|u| {
            mine == Some(u.side) && u.status == f4x_battle::Status::Merged && !u.merged_this_turn
        }) {
            rows.push(Row::Up(
                u.id,
                self.text_with(
                    "battle.surface_row",
                    &Args::new().term("unit", self.battle_unit_term(u)),
                ),
            ));
        }
        let selected = ui.selected.and_then(|id| battle.unit(id));
        let id = selected.map_or(0, |u| u.id);
        let charges = selected.map_or_else(Vec::new, |_| self.game.battle_unit_charges(id));
        for s in selected.map_or_else(Vec::new, |_| self.game.battle_unit_spells(id)) {
            let name = self
                .names
                .spell(self.game.content().rules.spells.get(s.spell).num)
                .to_string();
            let name_term = self
                .names
                .spell_term(self.game.content().rules.spells.get(s.spell).num);
            let charge = charges.iter().find(|c| c.spell == s.spell);
            let label = if let Some(c) = charge {
                self.text_with(
                    "battle.charges_row",
                    &Args::new()
                        .term("spell", name_term.clone())
                        .count("left", c.left)
                        .count("max", c.max),
                )
            } else if s.cost > 0 {
                self.text_with(
                    "battle.spell_row",
                    &Args::new()
                        .term("spell", name_term.clone())
                        .count("cost", s.cost),
                )
            } else {
                name
            };
            rows.push(Row::Spell(
                BattleSpell {
                    spell: s.spell,
                    cost: s.cost,
                    takes_extra_mana: s.takes_extra_mana,
                    target: s.target,
                    castable: s.castable,
                },
                label,
            ));
        }
        for c in charges.iter().filter(|c| c.left == 0) {
            let def = self.game.content().rules.spells.get(c.spell);
            let term = self.names.spell_term(def.num);
            let label = match c.back_in {
                Some(n) => self.text_with(
                    "battle.charges_spent_row",
                    &Args::new()
                        .term("spell", term)
                        .count("left", c.left)
                        .count("max", c.max)
                        .count("n", n),
                ),
                None => self.text_with(
                    "battle.charges_row",
                    &Args::new()
                        .term("spell", term)
                        .count("left", c.left)
                        .count("max", c.max),
                ),
            };
            rows.push(Row::Spell(
                BattleSpell {
                    spell: c.spell,
                    cost: 0,
                    takes_extra_mana: false,
                    target: def.battle_target(),
                    castable: false,
                },
                label,
            ));
        }
        if let Some(unit) = selected {
            if unit.casting.demons > 0 {
                rows.push(Row::Demon(unit.casting.demons));
            }
            for special in self
                .battle_sheet(battle, id)
                .map(|s| s.specials)
                .unwrap_or_default()
            {
                if matches!(special.item, Some(crate::unit_sheet::ItemIcon::Power(_))) {
                    rows.push(Row::Merge(
                        (special.ability, special.spell),
                        special.icon,
                        self.text("battle.merge_row"),
                        unit.can_merge(),
                    ));
                } else {
                    rows.push(Row::Ability(
                        (special.ability, special.spell),
                        special.icon,
                        special.name,
                    ));
                }
            }
        }
        if !self.prefs.get(crate::preferences::Pref::AbilityBox) {
            rows.retain(|row| !matches!(row, Row::Ability(..)));
        }
        rows.truncate(MOST_ROWS);
        if rows.is_empty() {
            return;
        }
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let height = EDGE_TOP + EDGE_BOTTOM + rows.len() as f32 * ROW;
        ui.box_rect = Some(lay.rect((LEFT, TOP, WIDTH, height)));
        self.draw_specials_box(&lay, height);

        let light = Color::new(0.95, 0.93, 0.85, 1.0);
        let gold = Color::new(0.98, 0.86, 0.45, 1.0);
        let dim = Color::new(0.6, 0.55, 0.5, 1.0);
        let free = my_turn && ui.aiming.is_none() && ui.fallen_list.is_none();
        let mut cast: Option<BattleSpell> = None;
        let mut summon = false;
        let mut merge = false;
        let mut up = None;
        for (i, row) in rows.iter().enumerate() {
            let (x, y) = (LEFT + SIDE + 1.0, TOP + EDGE_TOP + i as f32 * ROW);
            let cell = lay.rect((x - 1.0, y, WIDTH - 2.0 * SIDE, ROW - 1.0));
            let (text, colour, picture, usable) = match row {
                Row::Spell(spell, label) => (
                    label.clone(),
                    gold,
                    ((None, None), None),
                    spell.castable && free,
                ),
                Row::Demon(left) => (
                    self.text_with("battle.demon_row", &Args::new().count("n", *left)),
                    gold,
                    ((None, None), None),
                    free && self.game.can_summon_demon(id),
                ),
                Row::Ability(a, icon, name) => (name.clone(), light, (*a, *icon), false),
                Row::Merge(a, icon, name, can) => (name.clone(), gold, (*a, *icon), *can && free),
                Row::Up(_, label) => (
                    label.clone(),
                    gold,
                    ((None, None), None),
                    free && ui.placing.is_none(),
                ),
            };
            let clickable = !matches!(row, Row::Ability(..));
            let hover = ui::hit(cell, usable, input).hovered();
            if hover {
                draw_rectangle(
                    cell.x,
                    cell.y,
                    cell.w,
                    cell.h,
                    Color::new(1.0, 1.0, 1.0, 0.18),
                );
            }
            let drawn = self.draw_special_icon(&lay, picture.0, picture.1, x, y + 1.0);
            let text_x = if drawn { x + 19.0 } else { x + 2.0 };
            let colour = if clickable && !usable { dim } else { colour };
            let room = LEFT + WIDTH - SIDE - text_x;
            let lines =
                crate::console_screen::wrap_by(&text, |part| self.art.text_width(1, part) <= room);
            let step = self.art.text_height(1) + 1.0;
            let first = y + 6.0 - step * (lines.len() - 1) as f32 / 2.0;
            for (n, line) in lines.iter().enumerate() {
                let at = first + step * n as f32;
                self.draw_styled(view, &Style::nearest(1, colour), line, text_x, at);
            }
            if hover && input.mouse_pressed(MouseButton::Left) {
                match row {
                    Row::Spell(spell, _) => cast = Some(*spell),
                    Row::Demon(_) => summon = true,
                    Row::Merge(..) => merge = true,
                    Row::Up(unit, _) => up = Some(*unit),
                    Row::Ability(..) => {}
                }
            }
        }
        if merge {
            self.battle_order(ui, BattleCommand::Merge { unit: id });
            ui.selected = None;
        } else if let Some(unit) = up {
            ui.placing = Some(unit);
        } else if let Some(spell) = cast {
            ui.spell_unit = Some(id);
            self.pick_spell(ui, &spell);
        } else if summon {
            ui.spell_list = false;
            ui.spell_unit = None;
            self.battle_order(ui, BattleCommand::SummonDemon { unit: id });
            ui.selected = None;
        }
    }
}
