//! A stack that slides from square to square on the map, and the glow of enchanted units
//! (`Move_Units_Draw`, `Draw_Unit_Enchantment_Outline` in the original).

use crate::gfx::get_time;
use f4x_core::map::Position;
use f4x_core::world::Event;
use macroquad::prelude::*;

use crate::preferences::Pref;
use crate::view::{App, HUMAN};

pub(crate) const STEP_SECONDS: f64 = 0.16;

#[derive(Debug, Clone)]
pub(crate) struct Slide {
    pub units: Vec<hecs::Entity>,
    pub from: Position,
    pub to: Position,
    pub start: f64,
}

impl Slide {
    fn end(&self) -> f64 {
        self.start + STEP_SECONDS
    }
}

impl App {
    pub(crate) fn start_slide(&mut self, event: &Event) {
        let Event::UnitsMoved { units, from, to } = event else {
            return;
        };
        let step = from.x.abs_diff(to.x).max(from.y.abs_diff(to.y));
        if from.plane != to.plane || step != 1 || units.is_empty() {
            return;
        }
        let mine = units
            .iter()
            .any(|&u| self.game.units().unit_owner(u) == Some(HUMAN));
        if !mine {
            let seen = self.game.is_explored(HUMAN, *from) || self.game.is_explored(HUMAN, *to);
            let visible = units
                .iter()
                .any(|&u| self.game.economy().unit_visible_to(u, HUMAN));
            if !(self.prefs.get(Pref::EnemyMoves) && seen && visible) {
                return;
            }
            self.center_on(*to);
        }
        let now = get_time();
        let start = self
            .slides
            .iter()
            .filter(|s| s.units.iter().any(|u| units.contains(u)))
            .map(Slide::end)
            .fold(now, f64::max);
        self.slides.push(Slide {
            units: units.clone(),
            from: *from,
            to: *to,
            start,
        });
    }

    pub(crate) fn finish_slides(&mut self) {
        let now = get_time();
        self.slides.retain(|s| s.end() > now);
    }

    pub(crate) fn sliding(&self, plane: f4x_core::map::Plane) -> Vec<(Vec2, &Slide)> {
        let now = get_time();
        let mut shown: Vec<(Vec2, &Slide)> = Vec::new();
        for (i, s) in self.slides.iter().enumerate() {
            let earlier = self.slides[..i]
                .iter()
                .any(|e| e.end() > now && e.units.iter().any(|u| s.units.contains(u)));
            if earlier || s.end() <= now || s.from.plane != plane {
                continue;
            }
            let f = ((now - s.start) / STEP_SECONDS).clamp(0.0, 1.0) as f32;
            let at = vec2(
                s.from.x as f32 + (s.to.x as f32 - s.from.x as f32) * f,
                s.from.y as f32 + (s.to.y as f32 - s.from.y as f32) * f,
            );
            shown.push((at, s));
        }
        shown
    }

    pub(crate) fn is_sliding(&self, unit: hecs::Entity) -> bool {
        let now = get_time();
        self.slides
            .iter()
            .any(|s| s.end() > now && s.units.contains(&unit))
    }

    pub(crate) fn unit_glow_realm(&self, unit: hecs::Entity) -> Option<usize> {
        let ids: Vec<f4x_def::rules::SpellId> = self
            .game
            .units()
            .unit_enchantments(unit)
            .into_iter()
            .map(|(s, _)| s)
            .collect();
        crate::battle_screen::realm_of_spells(&self.art.spells().glow, &ids)
    }
}

pub(crate) fn glow_step() -> usize {
    (get_time() * 8.0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_core::map::Plane;
    use f4x_def::testdir::TestResult;

    #[test]
    fn only_a_single_step_on_one_plane_slides() -> TestResult {
        let mut app = App::for_test();
        let unit = *app
            .game
            .units()
            .player_units(HUMAN)
            .first()
            .ok_or("the human has no unit")?;
        let from = app.game.units().unit_position(unit).ok_or("no position")?;
        let moved = |units: Vec<hecs::Entity>, to| Event::UnitsMoved { units, from, to };
        let far = Position {
            x: from.x + 2,
            ..from
        };
        let other_plane = Position {
            plane: if from.plane == Plane::Arcanus {
                Plane::Myrror
            } else {
                Plane::Arcanus
            },
            ..from
        };
        app.start_slide(&moved(vec![unit], far));
        app.start_slide(&moved(vec![unit], other_plane));
        app.start_slide(&moved(
            Vec::new(),
            Position {
                x: from.x + 1,
                ..from
            },
        ));
        app.start_slide(&Event::TurnStarted { turn: 2 });
        assert!(app.slides.is_empty());
        Ok(())
    }

    #[test]
    fn a_rivals_step_slides_only_with_enemy_moves_on() -> TestResult {
        let mut app = App::for_test();
        let rival = *app
            .game
            .units()
            .player_units(f4x_core::player::PlayerId(1))
            .first()
            .ok_or("the rival has no unit")?;
        let from = app.game.units().unit_position(rival).ok_or("no position")?;
        let step = Event::UnitsMoved {
            units: vec![rival],
            from,
            to: Position {
                x: from.x + 1,
                ..from
            },
        };
        app.prefs.set(Pref::EnemyMoves, false);
        app.start_slide(&step);
        assert!(app.slides.is_empty());
        Ok(())
    }
}
