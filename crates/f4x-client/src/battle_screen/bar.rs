//! The battle screen's panel along the bottom, laid out like the original's
//! (`Combat_Screen_Draw`, `Draw_Active_Unit_Window`, `Tactical_Combat_Draw_Buttons`,
//! `Draw_Combat_Unit_Display` in `Combat.c`): the two wizards' names, the casting skill, mana and
//! range, the selected unit with its attacks, moves and damage bar, the six buttons, and a small
//! window with the stats of the unit under the pointer.
use super::*;
use crate::font::{rgb, Ink, Style};
use crate::font_ramp;
use crate::frame::Layout;
use crate::gfx::{draw_rectangle, draw_texture_ex, get_time};
use crate::input::Input;
use crate::spell_art::Role;
use crate::spell_of::spell_of;
use f4x_battle::UnitNow;
use f4x_core::rules::unit_flag::UnitFlag;
use f4x_def::half_int::HalfInt;
use f4x_lang::symbol::stat;

/// Top of the panel (`combat_background_bottom`), and of the buttons and text in it.
const BAR_Y: f32 = 164.0;
const BUTTONS_Y: f32 = 168.0;
const LEFT_BUTTONS_X: f32 = 144.0;
const RIGHT_BUTTONS_X: f32 = 170.0;
/// The two turn buttons over the map's bottom left corner (half a gold button each): each press
/// turns the view of the field a quarter turn the way its arrow points (task 450). The top right
/// is the box of a unit's abilities, the top left the Game button and the log.
const TURN_BACK_BUTTON: (f32, f32, f32, f32) = (3.0, 152.0, 13.0, 10.0);
const TURN_ON_BUTTON: (f32, f32, f32, f32) = (17.0, 152.0, 13.0, 10.0);
/// An upright half circle with its arrow down at the right end: a quarter turn clockwise. The
/// other button's arrow is its mirror.
const TURN_ARROW: [&str; 7] = [
    "...####....",
    "..#....#...",
    ".#......#..",
    ".#......#..",
    ".#....#####",
    ".......###.",
    "........#..",
];
/// The Game button over the map's top left corner: it opens the save slots (task 867).
const GAME_BUTTON: (f32, f32, f32, f32) = (3.0, 3.0, 26.0, 10.0);
/// Where the lines of the log start, right of the Game button.
const LOG_X: f32 = 32.0;
/// The window of the unit under the pointer (`x1, y1`).
const SCAN: (f32, f32, f32, f32) = (156.0, 4.0, 68.0, 39.0);

/// The symbol of a unit's melee attack (`Battle_Unit_Melee_Attack_Icon`): the weapon quality
/// picks the sword, as on the unit sheet.
fn melee_icon(u: &UnitNow) -> Option<char> {
    (u.melee() > 0).then(|| crate::unit_sheet::melee_icon(u.weapon_quality))
}

/// The icon for its ranged attack (`Battle_Unit_Ranged_Attack_Icon`): a bow for missiles, the
/// magic bolt for spell shots; thrown weapons and breath get none.
fn ranged_icon(u: &BattleUnit) -> Option<char> {
    match u.ranged_kind {
        RangedKind::Missile => Some(stat::BOW),
        RangedKind::Magic => Some(stat::BOLT),
        RangedKind::None | RangedKind::Short => None,
    }
}

/// The symbol of how it moves: walking, flying, sailing or swimming.
fn move_mode(u: &BattleUnit) -> char {
    if u.flag(UnitFlag::Flies) {
        stat::FLY
    } else if u.sails || u.swims {
        stat::SWIM
    } else {
        stat::WALK
    }
}

/// The length of a unit's damage bar (`Draw_Active_Unit_Damage_Bar`), none when it is dead.
fn damage_bar(u: &BattleUnit) -> Option<(i32, &'static str)> {
    let max = u.per_figure() * u.figures_start as i32;
    let lost = (u.figures_start - u.figures) as i32 * u.per_figure() + u.front_damage.max(0);
    let current = max - lost;
    if current <= 0 || max <= 0 {
        return None;
    }
    let length = current * 20 / max - 1;
    let colour = match length {
        13.. => "bar_green",
        6.. => "bar_yellow",
        _ => "bar_red",
    };
    Some((length, colour))
}

/// The enchantments on one side's strip, in the original's order
/// (`combat_enchantment_icon_segs`), by the hook and argument of their spells: the battlefield
/// spells and Counter Magic.
fn enchantment_icons(battle: &Battle, side: Side) -> Vec<(&'static str, &'static str)> {
    use f4x_battle::battlemagic::field::{Field, BATTLEFIELD};
    let mut icons: Vec<(usize, &str, &str)> = battle
        .fields()
        .filter(|&(s, _, _)| s == side)
        .map(|(_, field, _)| match field {
            Field::TrueLight => (0, BATTLEFIELD, field.name()),
            Field::Darkness => (1, BATTLEFIELD, field.name()),
            Field::WarpReality => (2, BATTLEFIELD, field.name()),
            Field::BlackPrayer => (3, BATTLEFIELD, field.name()),
            Field::Wrack | Field::GateOfHades => (4, BATTLEFIELD, field.name()),
            Field::MetalFires | Field::BlazingMarch => (5, BATTLEFIELD, field.name()),
            Field::Prayer => (6, BATTLEFIELD, field.name()),
            Field::HighPrayer => (7, BATTLEFIELD, field.name()),
            Field::SupremeLight => (7, BATTLEFIELD, field.name()),
            Field::Terror => (8, BATTLEFIELD, field.name()),
            Field::CallLightning => (9, BATTLEFIELD, field.name()),
            Field::MassInvisibility => (11, BATTLEFIELD, field.name()),
            Field::Entangle => (12, BATTLEFIELD, field.name()),
            Field::ManaLeak => (13, BATTLEFIELD, field.name()),
            Field::Blur => (14, BATTLEFIELD, field.name()),
        })
        .collect();
    if battle.counter_magic[side.index()] > 0 {
        icons.push((10, "counter_effect", "counter_magic"));
    }
    icons.sort();
    icons
        .into_iter()
        .map(|(_, hook, arg)| (hook, arg))
        .collect()
}

/// "0.5x", "1x", "1.5x": the range multiplier of casting (`Draw_Spell_Information_Window`).
fn range_text(tenths: i32) -> String {
    match tenths {
        ..=9 => format!("0.{tenths}x"),
        _ if tenths % 10 == 0 => format!("{}x", tenths / 10),
        _ => format!("{}.{}x", tenths / 10, tenths % 10),
    }
}

impl App {
    /// The view of the field: the scale and the window point of the grid's origin, for the view
    /// `scroll` native pixels from the field's middle (the middle of the 24 by 24 field is where
    /// the middle of the original's was).
    pub(super) fn battle_view(scroll: (f32, f32)) -> (f32, f32, f32) {
        let lay = Layout::new();
        let (mx, my) = super::field_middle_shift();
        // The window's first row shows the cells whose origins are 144 pixels left of the grid's
        // origin and 72 below it, 8 pixels above the window (`Combat_Screen_Map_Draw`).
        (
            lay.scale,
            lay.origin.x + (144.0 + mx + scroll.0) * lay.scale,
            lay.origin.y + (-80.0 + my + scroll.1) * lay.scale,
        )
    }

    /// Whether a window point is on the map, not on the panel or the box of the selected unit's
    /// spells.
    pub(super) fn on_map(&self, ui: &mut BattleUi, point: Vec2) -> bool {
        Layout::new()
            .rect((0.0, 0.0, crate::resolution::DESIGN_W, BAR_Y))
            .contains(point)
            && !ui.box_rect.is_some_and(|r| r.contains(point))
            && !Self::on_field_button(point)
    }

    /// Whether a window point is on one of the buttons over the map (Turn, Game).
    pub(super) fn on_field_button(point: Vec2) -> bool {
        [TURN_BACK_BUTTON, TURN_ON_BUTTON, GAME_BUTTON]
            .into_iter()
            .any(|b| Layout::new().rect(b).contains(point))
    }

    /// Text in the panel's font colours: light, with a dark shadow down and to the right.
    fn bar_text(
        &mut self,
        view: (f32, f32, f32),
        style: usize,
        text: &str,
        (x, y): (f32, f32),
        align: Align,
    ) {
        let ink = self.art.minimap().named("combat_text", WHITE);
        let shadow = self.art.minimap().named("combat_outline", BLACK);
        self.flat_text(view, style, text, (x, y), align, ink, shadow);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn flat_text(
        &mut self,
        (ox, oy, s): (f32, f32, f32),
        style: usize,
        text: &str,
        (x, y): (f32, f32),
        align: Align,
        ink: Color,
        shadow: Color,
    ) {
        let width = self.art.text_width(style, text);
        let left = match align {
            Align::Left => x,
            Align::Center => x - width / 2.0,
            Align::Right => x - width,
        };
        let at = |d: f32| (ox + (left + d) * s, oy + (y + d) * s);
        self.art.draw_flat_text(style, text, at(1.0), s, shadow);
        self.art.draw_flat_text(style, text, at(0.0), s, ink);
    }

    pub(super) fn draw_battle_panel(
        &mut self,
        ui: &mut BattleUi,
        battle: &Battle,
        my_turn: bool,
        hovered: Option<Pos>,
        input: &Input,
    ) {
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        self.draw_pic(&lay, "backgrnd", 3, 0, 0.0, BAR_Y);

        // The two names: the opponent's on the left, yours on the right.
        let mine = Self::human_side(battle).unwrap_or(Side::Attacker);
        let ours = battle.player_of(mine);
        let theirs = battle.player_of(mine.other());
        for (player, x) in [(theirs, 40.0), (ours, 278.0)] {
            let name = self.player_label(player);
            // `Set_Font_Colors_15(4, ...)` with the four colours of the banner, `Shadow_Down`, and
            // `Set_Outline_Color(241)` of the combat palette.
            let ramp = font_ramp::BATTLE_NAME_0 + usize::from(self.banner_index(player.0).min(5));
            self.draw_styled(
                view,
                &Style::inked(4, Ink::Set(ramp))
                    .shadow()
                    .edge(rgb(0x30, 0x34, 0x3C))
                    .center(),
                &name,
                x,
                167.0,
            );
        }

        // The combat turn (1.50 note 109), above the skill, mana and range block.
        let turn = self.text_with("battle.turn", &Args::new().count("turn", battle.turn));
        self.bar_text(view, 0, &turn, (218.0, 167.0), Align::Center);

        // Skill, mana and range (`Draw_Spell_Information_Window`).
        let (skill, mana, range) = Self::my_caster(battle)
            .map_or((0, HalfInt::default(), 10), |c| {
                (c.skill_left, c.mana, c.range)
            });
        for (i, (label, value)) in [
            (self.text("battle.skill"), skill.to_string()),
            (self.text("battle.mana"), mana.to_string()),
            (self.text("battle.range"), range_text(range)),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 172.0 + 9.0 * i as f32;
            self.bar_text(view, 0, &label, (200.0, y), Align::Left);
            self.bar_text(view, 0, &value, (236.0, y), Align::Right);
        }

        // The enchantments in force, four to a strip: the opponent's at the left, yours at the
        // right.
        for (side, left) in [(mine.other(), 8.0), (mine, 247.0)] {
            for (i, (hook, arg)) in enchantment_icons(battle, side)
                .into_iter()
                .take(4)
                .enumerate()
            {
                let rules = &self.game.content().rules;
                let icon = spell_of(rules, hook, Some(arg))
                    .and_then(|num| self.art.spell_picture(num, &Role::FieldIcon));
                if let Some((file, at)) = icon {
                    self.draw_pic(&lay, &file, at, 0, left + 17.0 * i as f32, 179.0);
                }
            }
        }
        self.draw_active_unit(ui, battle);
        let sel = ui.selected;
        let mut order = None;
        // The selected unit casts its own spells when it has any it can cast now (a hero, a
        // creature caster); otherwise the Spell button is the wizard's.
        let unit_caster = sel.filter(|&u| {
            my_turn
                && (self.game.battle_unit_spells(u).iter().any(|s| s.castable)
                    || self.game.can_summon_demon(u))
        });
        let can_cast = my_turn
            && ui.aiming.is_none()
            && ui.fallen_list.is_none()
            && (unit_caster.is_some()
                || Self::my_caster(battle).is_some_and(|c| !c.cast_this_turn));
        let (lx, rx) = (LEFT_BUTTONS_X, RIGHT_BUTTONS_X);
        let row = |i: f32| BUTTONS_Y + 10.0 * i;
        if self.battle_button(&lay, "battle.button_spell", (lx, row(0.0)), can_cast, input)
            || (can_cast && input.key_pressed(KeyCode::S))
        {
            ui.spell_list = !ui.spell_list;
            ui.spell_unit = unit_caster.filter(|_| ui.spell_list);
        }
        if self.battle_button(&lay, "ui.button_wait", (rx, row(0.0)), my_turn, input)
            || (my_turn && input.key_pressed(KeyCode::W))
        {
            self.select_next(ui, sel);
        }
        // Done ends the selected unit's turn; with no unit left that can act it ends the side's.
        if self.battle_button(&lay, "ui.button_done", (rx, row(2.0)), my_turn, input) {
            let active = sel.filter(|&u| battle.unit(u).is_some_and(super::unfinished));
            order = Some(match active {
                Some(unit) => BattleCommand::Done { unit },
                None => BattleCommand::EndTurn,
            });
        }
        // Auto hands your side to the computer; pressed again, it takes it back.
        let auto = ui.auto;
        if self.battle_button(
            &lay,
            "battle.button_auto",
            (rx, row(1.0)),
            my_turn || auto,
            input,
        ) || ((my_turn || auto) && input.key_pressed(KeyCode::A))
        {
            ui.auto = !auto;
            ui.aiming = None;
            ui.spell_list = false;
            ui.spell_unit = None;
            ui.fallen_list = None;
        }
        // The two arrows (or R, and Shift+R) turn the view of the field a quarter turn the way they
        // point: the right one clockwise, the left one back. The turn is only a view.
        let mirrored: Vec<String> = TURN_ARROW
            .iter()
            .map(|r| r.chars().rev().collect())
            .collect();
        let mirrored: Vec<&str> = mirrored.iter().map(String::as_str).collect();
        let shift = input.key_down(KeyCode::LeftShift) || input.key_down(KeyCode::RightShift);
        let key = input.key_pressed(KeyCode::R);
        let (bx, by, bw, _) = TURN_BACK_BUTTON;
        let back = Self::battle_icon_button(&lay, (bx, by), bw, &mirrored, input) || key && shift;
        let (ox, oy, ow, _) = TURN_ON_BUTTON;
        let on = Self::battle_icon_button(&lay, (ox, oy), ow, &TURN_ARROW, input) || key && !shift;
        if back || on {
            ui.turn = ui.turn.step(back);
        }
        // Game (or the game menu's key) opens the save slots; OK there comes back to the fight.
        if self.battle_button(
            &lay,
            "battle.button_game",
            (GAME_BUTTON.0, GAME_BUTTON.1),
            true,
            input,
        ) {
            self.open_slots(false);
            return;
        }
        // Info lists the effects in force.
        let has_info = self
            .game
            .battle_info(HUMAN)
            .is_some_and(|info| !info.is_empty());
        if (self.battle_button(&lay, "battle.button_info", (lx, row(1.0)), has_info, input)
            || (has_info && input.key_pressed(KeyCode::U)))
            && !ui.info_open
        {
            ui.info_open = true;
            return;
        }
        if self.battle_button(&lay, "battle.button_flee", (lx, row(2.0)), my_turn, input)
            || (my_turn && input.key_pressed(KeyCode::F))
        {
            ui.confirm_flee = true;
        }
        if ui.confirm_flee {
            let question = self.text("battle.flee_question");
            match self.confirmation_box(&lay, &question, input) {
                Some(true) => order = Some(BattleCommand::Flee),
                Some(false) => ui.confirm_flee = false,
                None => {}
            }
        }
        if let Some(order) = order {
            let done = match order {
                BattleCommand::Done { unit } => Some(unit),
                _ => None,
            };
            self.battle_order(ui, order);
            match done {
                Some(unit) => self.select_next(ui, Some(unit)),
                None => ui.selected = None,
            }
            ui.confirm_flee = false;
        }

        // The last lines of the fight, at the top of the map.
        let line = self.art.text_height(1) + 2.0;
        let lines: Vec<String> = ui.log.iter().rev().take(3).rev().cloned().collect();
        for (i, text) in lines.iter().enumerate() {
            let at = (LOG_X, 3.0 + line * i as f32);
            self.draw_styled(view, &Style::flat(1, LIGHTGRAY).shadow(), text, at.0, at.1);
        }
        self.draw_scanned_unit(battle, hovered, view);
        self.draw_unit_specials(ui, battle, my_turn, input);
        if let Some(u) = ui.placing.and_then(|p| battle.unit(p)) {
            let hint = self.text_with(
                "battle.surface_hint",
                &Args::new().term("unit", self.battle_unit_term(u)),
            );
            let y = 3.0 + line * 3.0;
            self.draw_styled(view, &Style::flat(1, LIGHTGRAY).shadow(), &hint, LOG_X, y);
        }
    }

    /// The selected unit in the middle of the panel (`Draw_Active_Unit_Window`).
    /// The vortex picked for steering stands where a unit would: its picture, its name and what to
    /// do with it.
    fn draw_active_vortex(&mut self, ui: &BattleUi, battle: &Battle, lay: &Layout) {
        if !ui
            .steering
            .and_then(|i| battle.vortices.get(i))
            .is_some_and(|v| v.owner == battle.active && !v.steered)
        {
            return;
        }
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let art = spell_of(&self.game.content().rules, "battle_effect", Some("vortex"))
            .and_then(|num| self.art.spell_picture(num, &Role::Vortex));
        let figure = art.and_then(|(lbx, entry)| {
            let frames = self.art.frames(&lbx, entry).max(1);
            self.art
                .picture(&lbx, entry, (get_time() / 0.1) as usize % frames)
        });
        if let Some(tex) = figure {
            let at = lay.point(
                84.0 + (32.0 - crate::resolution::logical_w(tex)) / 2.0,
                173.0 + (25.0 - crate::resolution::logical_h(tex)) / 2.0,
            );
            draw_texture_ex(
                tex,
                at.x,
                at.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(crate::resolution::logical_size(tex) * lay.scale),
                    ..Default::default()
                },
            );
        }
        let (name, hint) = (
            self.text("battle.vortex_name"),
            self.text("battle.vortex_hint"),
        );
        self.bar_text(view, 0, &name, (112.0, 167.0), Align::Center);
        self.bar_text(view, 0, &hint, (120.0, 176.0), Align::Left);
    }

    fn draw_active_unit(&mut self, ui: &mut BattleUi, battle: &Battle) {
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let Some(u) = ui.selected.and_then(|i| battle.unit(i)) else {
            self.draw_active_vortex(ui, battle, &lay);
            return;
        };
        let n = battle.now_of(u);
        let owner = battle.player_of(u.side).0;
        let banner = self.banner_index(owner);
        let units = &self.game.content().rules.units;
        let art = u
            .unit_id
            .and_then(|id| self.art.unit_row(units.get(id).num));
        let unit_type = art;
        if let Some(tex) = unit_type.and_then(|t| self.art.figure(t, 2, 0, banner).cloned()) {
            // Centred in the 32 by 25 box at (84, 173).
            let at = lay.point(
                84.0 + (32.0 - crate::resolution::logical_w(&tex)) / 2.0,
                173.0 + (25.0 - crate::resolution::logical_h(&tex)) / 2.0,
            );
            draw_texture_ex(
                &tex,
                at.x,
                at.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(crate::resolution::logical_size(&tex) * lay.scale),
                    ..Default::default()
                },
            );
        }
        self.bar_text(
            view,
            0,
            &self.battle_unit_name(u),
            (112.0, 167.0),
            Align::Center,
        );
        if let Some(icon) = melee_icon(&n) {
            self.bar_text(
                view,
                0,
                &n.melee().to_string(),
                (126.0, 174.0),
                Align::Right,
            );
            self.draw_shadowed_symbols(view, icon.encode_utf8(&mut [0; 4]), (128.0, 172.0));
        }
        if let Some(icon) = ranged_icon(u) {
            self.bar_text(
                view,
                0,
                &n.ranged().to_string(),
                (126.0, 181.0),
                Align::Right,
            );
            self.draw_shadowed_symbols(view, icon.encode_utf8(&mut [0; 4]), (128.0, 179.0));
        }
        self.bar_text(
            view,
            0,
            &self.texts.half_amount(u.moves_left),
            (126.0, 188.0),
            Align::Right,
        );
        self.draw_shadowed_symbols(view, move_mode(u).encode_utf8(&mut [0; 4]), (128.0, 186.0));
        self.draw_pic(&lay, "compix", 18, 0, 117.0, 194.0);
        self.draw_damage_bar(&lay, u, (118.0, 195.0));
    }

    /// A one pixel tall bar for what is left of a unit's hit points.
    fn draw_damage_bar(&mut self, lay: &Layout, u: &BattleUnit, (x, y): (f32, f32)) {
        let Some((length, colour)) = damage_bar(u) else {
            return;
        };
        let colour = self.art.minimap().named(colour, GREEN);
        let r = lay.rect((x, y, (length + 1) as f32, 1.0));
        draw_rectangle(r.x, r.y, r.w, r.h, colour);
    }

    pub(super) fn draw_hud_box(lay: &Layout, rect: (f32, f32, f32, f32)) -> Color {
        let r = lay.rect(rect);
        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.1, 0.09, 0.12, 0.92));
        let (light, dark) = (
            Color::new(0.5, 0.45, 0.4, 1.0),
            Color::new(0.1, 0.08, 0.06, 1.0),
        );
        let px = lay.scale;
        draw_rectangle(r.x, r.y, px, r.h, light);
        draw_rectangle(r.x, r.y, r.w, px, light);
        draw_rectangle(r.x + r.w - px, r.y, px, r.h, dark);
        draw_rectangle(r.x, r.y + r.h - px, r.w, px, dark);
        dark
    }

    /// The little window with the stats of the unit under the pointer
    /// (`Draw_Combat_Unit_Display`), at the top of the map, left of the box of spells and abilities.
    fn draw_scanned_unit(&mut self, battle: &Battle, hovered: Option<Pos>, view: (f32, f32, f32)) {
        if !self
            .prefs
            .get(crate::preferences::Pref::AutoUnitInformation)
        {
            return;
        }
        let Some(u) = hovered.and_then(|p| Self::seen_unit_at(battle, p)) else {
            return;
        };
        let n = battle.now_of(u);
        let lay = Layout::new();
        let (x, y, w, h) = SCAN;
        let dark = Self::draw_hud_box(&lay, (x, y, w, h));
        let ink = self.art.minimap().named("scan_text", WHITE);
        let black = Color::new(0.0, 0.0, 0.0, 1.0);
        let text = |app: &mut App, s: &str, at: (f32, f32), align: Align| {
            app.flat_text(view, 0, s, at, align, ink, black);
        };
        text(
            self,
            &self.battle_unit_name(u),
            (x + w / 2.0, y + 2.0),
            Align::Center,
        );
        if let Some(icon) = melee_icon(&n) {
            text(
                self,
                &n.melee().to_string(),
                (x + 9.0, y + 10.0),
                Align::Right,
            );
            self.draw_shadowed_symbols(view, icon.encode_utf8(&mut [0; 4]), (x + 11.0, y + 8.0));
        }
        if let Some(icon) = ranged_icon(u) {
            text(
                self,
                &n.ranged().to_string(),
                (x + 9.0, y + 17.0),
                Align::Right,
            );
            self.draw_shadowed_symbols(view, icon.encode_utf8(&mut [0; 4]), (x + 11.0, y + 15.0));
        }
        text(
            self,
            &self.texts.half_amount(u.moves_left),
            (x + 9.0, y + 24.0),
            Align::Right,
        );
        self.draw_shadowed_symbols(
            view,
            move_mode(u).encode_utf8(&mut [0; 4]),
            (x + 11.0, y + 22.0),
        );
        let hits = self.text("battle.hits_label");
        text(self, &hits, (x + 3.0, y + 32.0), Align::Left);
        let back = lay.rect((x + 19.0, y + 34.0, 20.0, 2.0));
        draw_rectangle(back.x, back.y, back.w, back.h, dark);
        self.draw_damage_bar(&lay, u, (x + 19.0, y + 34.0));
        text(
            self,
            &n.defense().to_string(),
            (x + 48.0, y + 10.0),
            Align::Right,
        );
        self.draw_pic(&lay, "compix", 70, 0, x + 50.0, y + 8.0);
        text(
            self,
            &n.resistance().to_string(),
            (x + 48.0, y + 17.0),
            Align::Right,
        );
        self.draw_pic(&lay, "compix", 75, 0, x + 50.0, y + 15.0);
        if u.mana > 0 {
            text(
                self,
                &u.mana.to_string(),
                (x + 48.0, y + 24.0),
                Align::Right,
            );
            let mana_short = self
                .names
                .resource_short(f4x_def::rules::Resource::Mana)
                .to_string();
            text(self, &mana_short, (x + 51.0, y + 24.0), Align::Left);
        } else if u.ammo > 0 {
            text(
                self,
                &u.ammo.to_string(),
                (x + 48.0, y + 24.0),
                Align::Right,
            );
            let ammo = self.text("battle.ammo_label");
            text(self, &ammo, (x + 51.0, y + 24.0), Align::Left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_range_of_casting_reads_as_a_multiplier() {
        assert_eq!(range_text(5), "0.5x");
        assert_eq!(range_text(10), "1x");
        assert_eq!(range_text(15), "1.5x");
        assert_eq!(range_text(20), "2x");
    }
}
