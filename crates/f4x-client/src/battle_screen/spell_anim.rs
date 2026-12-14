//! Spells cast in a battle, as the original plays them (`Combat_Spell_Animation`): the spell's
//! picture on its target, a bolt flying in, a stroke of lightning, or the screen tinted in the
//! realm's colour, under the line that says who cast what.
//!
//! Tests: none, because it only draws and needs a window.

use super::*;
use crate::frame::Layout;
use crate::gfx::{draw_rectangle, draw_texture_ex, screen_height, screen_width};
use crate::spell_art::Role;
use crate::spell_art::{Motion, Struck, Wall};
use crate::spell_fx::{self, SpellFx};
use battle_anim::{BOLT_FRAME, SPELL_FRAME};
use f4x_def::rules::effects::Effect;

impl App {
    /// Turn a cast into the animation the original plays for it: `caster` is the wizard's side
    /// or the casting unit, `before` the battle as it stood.
    pub(super) fn spell_animation(
        &mut self,
        ui: &mut BattleUi,
        before: &Battle,
        spell: SpellId,
        caster: Result<Side, usize>,
    ) -> Option<Anim> {
        let (num, realm, summons, name, is_field) = {
            let def = self.game.content().rules.spells.get(spell);
            let summons = def
                .effects
                .iter()
                .any(|e| matches!(e.effect, Effect::Summon { .. }));
            (
                def.num,
                // The realm's art folder is named by its alias.
                def.realm.alias().to_string(),
                summons,
                self.names.spell_term(def.num),
                f4x_battle::battlemagic::field::Field::of(def).is_some(),
            )
        };
        let fx = spell_fx::fx_for(self.art.spells(), num, &realm, summons, is_field);
        let side = match caster {
            Ok(side) => side,
            Err(unit) => before.unit(unit)?.side,
        };
        // The Settings screen's Spell Animations covers the spells you throw ("animations
        // dealing with spells you have thrown", help 690); the rivals' casts still play.
        if before.player_of(side) == crate::view::HUMAN
            && !self.prefs.get(crate::preferences::Pref::SpellAnimations)
        {
            return None;
        }
        let line = match caster {
            Ok(side) => self.text_with(
                "battle.side_cast",
                &Args::new()
                    .text("caster", self.player_label(before.player_of(side)))
                    .term("spell", name),
            ),
            Err(unit) => {
                let u = before.unit(unit)?;
                let args = Args::new()
                    .term("unit", self.battle_unit_term(u))
                    .count("figures", u.figures_start)
                    .term("spell", name);
                self.text_with("battle.unit_cast", &args)
            }
        };
        // A wall rises where the wall will stand.
        if let Some(Motion::Rise(wall)) = self.art.spells().play(num).motion {
            let wall = match wall {
                Wall::Fire => Some(false),
                Wall::Darkness => Some(true),
                Wall::Stone => None,
            };
            let frames = match wall {
                Some(false) => 8,
                _ => crate::battle_anim::STONE_RISE_FRAMES,
            };
            return Some(Anim::WallRise { wall, frames, line });
        }
        // Call Chaos plays what it did to each unit.
        let chaos: Vec<(usize, u8)> = if fx == SpellFx::Chaos {
            ui.chaos.clone()
        } else {
            Vec::new()
        };
        // Spells that strike a side's units play over each of them, a few frames apart.
        let cells: Vec<(Pos, usize)> = match self.art.spells().play(num).side {
            _ if !chaos.is_empty() => chaos
                .iter()
                .filter_map(|&(u, _)| before.unit(u).map(|u| (u.cell, (u.id * 3) % 5)))
                .collect(),
            Some(struck) => {
                let target = if struck == Struck::Enemies {
                    side.other()
                } else {
                    side
                };
                before
                    .active_units(target)
                    .map(|u| (u.cell, (u.id * 3) % 5))
                    .collect()
            }
            None => ui.cast_target.into_iter().map(|c| (c, 0)).collect(),
        };
        let frames = match fx {
            SpellFx::Cell { ref lbx, entry, .. } | SpellFx::Ground { ref lbx, entry } => {
                self.art.frames(lbx, entry).max(1)
            }
            SpellFx::Chaos => {
                let effects: Vec<_> = (1..8)
                    .filter_map(|n| spell_fx::chaos_effect(self.art.spells(), n))
                    .collect();
                effects
                    .iter()
                    .map(|(lbx, entry, _)| self.art.frames(lbx, *entry))
                    .max()
                    .unwrap_or(1)
            }
            SpellFx::Bolt { bolt, .. } => bolt.frames(),
            SpellFx::Lightning | SpellFx::Tint { .. } => 1,
        };
        // Without a square to play on only the tint plays (a message, for the rest).
        let plays = matches!(fx, SpellFx::Tint { .. }) || !cells.is_empty();
        Some(Anim::Spell {
            fx: if plays {
                fx
            } else {
                SpellFx::Tint { realm: 5 }
            },
            frames,
            cells: if plays { cells } else { Vec::new() },
            outcomes: chaos.iter().map(|&(_, o)| o).collect(),
            line,
            sound: self
                .audio
                .table
                .spells
                .get(&num)
                .and_then(|&cast| crate::audio::spell_sound(cast)),
        })
    }

    /// The spell that lays Call Lightning over the battle, whose picture and sound a stroke takes.
    fn call_lightning(&self) -> Option<u16> {
        crate::spell_of::spell_of(
            &self.game.content().rules,
            f4x_battle::battlemagic::field::BATTLEFIELD,
            Some("call_lightning"),
        )
    }

    /// One bolt of Call Lightning on the square of a unit, with the sound of Lightning Bolt.
    pub(super) fn lightning_bolt(&self, cell: Pos) -> Vec<Anim> {
        let cast = self
            .call_lightning()
            .and_then(|num| self.audio.table.spells.get(&num).copied());
        let sound = cast.and_then(crate::audio::spell_sound);
        let mut out: Vec<Anim> = cast.map(|cast| Anim::Sound { cast }).into_iter().collect();
        out.push(Anim::Spell {
            fx: SpellFx::Lightning,
            frames: 1,
            cells: vec![(cell, 0)],
            outcomes: Vec::new(),
            line: String::new(),
            sound,
        });
        out
    }

    /// The point on the screen (in the grid's native pixels) of a square for the pictures of
    /// spells (`Combat_Grid_Screen_Coordinates` with an offset of 4 and 4).
    fn spell_point(pos: Pos, turn: Turn) -> (f32, f32) {
        let (x, y) = cell_origin(pos, turn);
        (x + 14.0, y + 8.0)
    }

    /// Draw the picture of the spell being played.
    pub(super) fn draw_spell_fx(&mut self, ui: &mut BattleUi, (ox, oy, scale): (f32, f32, f32)) {
        let Some((
            Anim::Spell {
                fx,
                frames,
                cells,
                outcomes,
                ..
            },
            t,
        )) = ui.playing.clone()
        else {
            return;
        };
        let place = |app: &mut App, lbx: &str, entry: usize, frame: usize, at: (f32, f32)| {
            if let Some(tex) = app.art.picture(lbx, entry, frame) {
                draw_texture_ex(
                    tex,
                    ox + at.0 * scale,
                    oy + at.1 * scale,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(crate::resolution::logical_size(tex) * scale),
                        ..Default::default()
                    },
                );
            }
        };
        match fx {
            SpellFx::Cell { lbx, entry, big } => {
                for (pos, delay) in cells {
                    let frame = (t / SPELL_FRAME) as isize - delay as isize;
                    if frame < 0 || frame as usize >= frames {
                        continue;
                    }
                    let (px, py) = Self::spell_point(pos, ui.turn);
                    let from = if big { (28.0, 30.0) } else { (14.0, 25.0) };
                    place(
                        self,
                        &lbx,
                        entry,
                        frame as usize,
                        (px - from.0, py - from.1),
                    );
                }
            }
            SpellFx::Ground { lbx, entry } => {
                // Slowly, on the square's ground (`cmbt_cell_effect`).
                let frame = (t / (2.0 * SPELL_FRAME)) as usize;
                if frame < frames {
                    for (pos, _) in cells {
                        let (x, y) = cell_origin(pos, ui.turn);
                        place(self, &lbx, entry, frame, (x, y - 18.0));
                    }
                }
            }
            SpellFx::Chaos => {
                for (&(pos, delay), &outcome) in cells.iter().zip(&outcomes) {
                    let Some((lbx, entry, big)) =
                        spell_fx::chaos_effect(self.art.spells(), outcome)
                    else {
                        continue;
                    };
                    let frame = (t / SPELL_FRAME) as isize - delay as isize;
                    if frame < 0 {
                        continue;
                    }
                    let (px, py) = Self::spell_point(pos, ui.turn);
                    let from = if big { (28.0, 30.0) } else { (14.0, 25.0) };
                    place(
                        self,
                        &lbx,
                        entry,
                        frame as usize,
                        (px - from.0, py - from.1),
                    );
                }
            }
            SpellFx::Bolt { lbx, entry, bolt } => {
                let Some(&(pos, _)) = cells.first() else {
                    return;
                };
                let (px, py) = Self::spell_point(pos, ui.turn);
                let (rest, start, step) = bolt.path();
                let rest = (px + rest.0, py + rest.1);
                // Eleven quick frames of flight, then the burst where it landed.
                let flight = 11.0 * BOLT_FRAME;
                let frame_num = if t < flight {
                    (t / BOLT_FRAME) as usize
                } else {
                    11 + ((t - flight) / SPELL_FRAME) as usize
                };
                if frame_num >= frames {
                    return;
                }
                let picture = match bolt {
                    spell_fx::Bolt::Fireball => frame_num,
                    spell_fx::Bolt::Doom => frame_num / 4,
                    _ if frame_num == frames - 1 => 3,
                    _ => frame_num % 3,
                };
                let at = if frame_num > 10 {
                    rest
                } else {
                    (
                        rest.0 + start.0 + step.0 * frame_num as f32,
                        rest.1 + start.1 + step.1 * frame_num as f32,
                    )
                };
                place(self, &lbx, entry, picture, at);
            }
            SpellFx::Lightning => {
                let Some(&(pos, _)) = cells.first() else {
                    return;
                };
                // A pause, two flickering frames of the stroke, a pause.
                if (0.28..0.5).contains(&t) {
                    let (px, py) = Self::spell_point(pos, ui.turn);
                    let frame = (t * 20.0) as usize % 4;
                    let picture = self
                        .call_lightning()
                        .and_then(|num| self.art.spell_picture(num, &Role::Cast));
                    if let Some((lbx, entry)) = picture {
                        place(self, &lbx, entry, frame, (px, py - 199.0));
                    }
                }
            }
            SpellFx::Tint { .. } => {}
        }
    }

    /// The tint of a battlefield spell over the whole screen, and the line telling who cast what
    /// (`Combat_Cast_Spell_Message`) over the map's top.
    pub(super) fn draw_spell_overlay(&mut self, ui: &mut BattleUi) {
        let lay = Layout::new();
        let (tint, line, t) = match ui.playing.clone() {
            Some((Anim::Spell { fx, line, .. }, t)) => (Some(fx), line, t),
            Some((Anim::WallRise { line, .. }, t)) => (None, line, t),
            _ => return,
        };
        if let Some(SpellFx::Tint { realm }) = tint {
            let (r, g, b) = spell_fx::realm_tint(realm);
            // Up to 40 percent of the colour and back again.
            let phase = (t / 0.9).clamp(0.0, 1.0);
            let strength = 0.4 * (1.0 - (2.0 * phase - 1.0).abs());
            draw_rectangle(
                0.0,
                0.0,
                screen_width(),
                screen_height(),
                Color::new(r, g, b, strength),
            );
        }
        if line.is_empty() {
            return;
        }
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let width = self.art.text_width(1, &line);
        let (x1, x2) = (160.0 - width / 2.0 - 5.0, 165.0 + width / 2.0);
        Self::draw_hud_box(&lay, (x1, 5.0, x2 - x1, 11.0));
        let ink = self.art.minimap().named("scan_text", WHITE);
        self.flat_text(view, 1, &line, (160.0, 7.0), Align::Center, ink, BLACK);
    }
}
