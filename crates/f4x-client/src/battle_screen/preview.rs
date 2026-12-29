//! What the selected unit's attack on the enemy under the mouse is expected to do: the numbers the
//! battle AI reads (`Battle::attack_preview`), none of them worked out here.

use super::*;
use crate::input::Input;
use f4x_battle::odds::{AttackPreview, EffectOdds, Toll};

const WIDTH: f32 = 104.0;
const LINE: f32 = 7.0;
const TOP: f32 = 45.0;
/// The box stands on the right, and on the left while the mouse is where it would be.
const RIGHT: f32 = 120.0;
const LEFT: f32 = 4.0;
const DEALT: f32 = 74.0;
const TAKEN: f32 = 100.0;

/// An attack the player may order with a click on `cell`: the target, and whether it is shot at.
pub(super) fn attack_on(
    battle: &Battle,
    selected: Option<usize>,
    target: &BattleUnit,
) -> Option<(usize, bool)> {
    let unit = selected
        .and_then(|i| battle.unit(i))
        .filter(|u| unfinished(u) && u.can_attack() && u.side != target.side)?;
    if distance(unit.cell, target.cell) == 1 {
        return Some((unit.id, false));
    }
    let open = can_shoot(battle, unit) && !battle.blocked_by_darkness(unit.id, target.id);
    open.then_some((unit.id, true))
}

fn percent(chance: f32) -> i64 {
    (chance * 100.0).round() as i64
}

impl App {
    pub(super) fn draw_attack_preview(
        &mut self,
        ui: &BattleUi,
        battle: &Battle,
        my_turn: bool,
        hovered: Option<Pos>,
        input: &Input,
    ) {
        let busy = ui.aiming.is_some()
            || ui.placing.is_some()
            || ui.spell_list
            || ui.info_open
            || ui.confirm_flee;
        let wanted = self.prefs.get(crate::preferences::Pref::AttackPreview);
        if !my_turn || busy || !wanted {
            return;
        }
        let Some(target) = hovered.and_then(|cell| Self::seen_unit_at(battle, cell)) else {
            return;
        };
        let Some((unit, shot)) = attack_on(battle, ui.selected, target) else {
            return;
        };
        let unit = &battle.units[unit];
        let preview = battle.attack_preview(unit, target, shot);
        let effects = battle.attack_effects(unit, target, shot);
        let rows = self.preview_rows(&preview, shot);
        let notes = self.preview_effects(&effects);
        let lay = Layout::new();
        let mouse = (input.mouse_position().0 - lay.origin.x) / lay.scale;
        let x = if mouse < RIGHT - 16.0 { RIGHT } else { LEFT };
        let lines = rows.len() + notes.len() + 1;
        Self::draw_hud_box(&lay, (x, TOP, WIDTH, 4.0 + LINE * lines as f32));
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let ink = self.art.minimap().named("scan_text", WHITE);
        let line = |app: &mut App, i: usize, cells: [&str; 3]| {
            let y = TOP + 3.0 + LINE * i as f32;
            for (text, at, align) in [
                (cells[0], 3.0, Align::Left),
                (cells[1], DEALT, Align::Right),
                (cells[2], TAKEN, Align::Right),
            ] {
                app.flat_text(view, 0, text, (x + at, y), align, ink, BLACK);
            }
        };
        let title = self.text(if shot {
            "battle.preview_shot"
        } else {
            "battle.preview_melee"
        });
        let (ours, theirs) = (
            self.text("battle.preview_dealt"),
            if shot {
                String::new()
            } else {
                self.text("battle.preview_taken")
            },
        );
        line(self, 0, [&title, &ours, &theirs]);
        for (i, [name, ours, theirs]) in rows.iter().chain(&notes).enumerate() {
            line(self, i + 1, [name, ours, theirs]);
        }
    }

    fn preview_rows(&self, p: &AttackPreview, shot: bool) -> Vec<[String; 3]> {
        let share = |chance: f32| {
            self.text_with(
                "battle.preview_percent",
                &Args::new().count("n", percent(chance)),
            )
        };
        let mean = |amount: f32| {
            let tenths = (amount * 10.0).round() as i64;
            self.text_with(
                "battle.preview_amount",
                &Args::new()
                    .count("whole", tenths / 10)
                    .count("tenths", tenths % 10),
            )
        };
        let row = |key: &str, of: &dyn Fn(&Toll) -> String| {
            let theirs = if shot { String::new() } else { of(&p.taken) };
            [self.text(key), of(&p.dealt), theirs]
        };
        vec![
            row("battle.preview_hit", &|t| share(t.hit_chance)),
            row("battle.preview_block", &|t| share(t.block_chance)),
            row("battle.preview_damage", &|t| mean(t.damage)),
            row("battle.preview_figures", &|t| mean(t.kills)),
            row("battle.preview_destroyed", &|t| share(t.dies)),
        ]
    }

    /// One line an ability, with its chance on either side.
    fn preview_effects(&self, effects: &[EffectOdds]) -> Vec<[String; 3]> {
        let mut rows: Vec<(f4x_def::rules::Ability, [String; 3])> = Vec::new();
        for e in effects {
            let at = rows
                .iter()
                .position(|(a, _)| *a == e.ability)
                .unwrap_or_else(|| {
                    let name = self.names.ability(e.ability.num()).to_string();
                    rows.push((e.ability, [name, String::new(), String::new()]));
                    rows.len() - 1
                });
            rows[at].1[if e.on_target { 1 } else { 2 }] = self.text_with(
                "battle.preview_percent",
                &Args::new().count("n", percent(e.chance)),
            );
        }
        rows.into_iter().map(|(_, row)| row).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::pointer::tests::fight;
    use super::*;
    use f4x_def::testdir::TestResult;

    #[test]
    fn only_an_attack_the_selected_unit_can_make_now_is_foretold() -> TestResult {
        let mut f = fight()?;
        let at = |b: &Battle, cell: Pos| b.unit_at(cell).map(|u| u.id).ok_or("no unit there");
        let (near, far) = (at(&f.battle, (5, 6))?, at(&f.battle, (5, 9))?);
        let on = |b: &Battle, target: usize| attack_on(b, Some(f.ours), &b.units[target]);
        assert_eq!(on(&f.battle, near), Some((f.ours, false)));
        assert_eq!(on(&f.battle, far), None, "it has no bow");
        assert_eq!(on(&f.battle, f.ours), None);
        assert_eq!(attack_on(&f.battle, None, &f.battle.units[near]), None);
        let me = &mut f.battle.units[f.ours];
        me.put_ranged_kind(RangedKind::Missile);
        me.force(f4x_def::rules::stats::Stat::Ranged, 3);
        me.set_ammo(4);
        assert_eq!(on(&f.battle, far), Some((f.ours, true)));
        f.battle.units[f.ours].attacked = true;
        assert_eq!(on(&f.battle, near), None);
        Ok(())
    }

    #[test]
    fn the_box_shows_what_the_ai_reads() -> TestResult {
        let f = fight()?;
        let target = f.battle.unit_at((5, 6)).ok_or("no enemy")?;
        let p = f
            .battle
            .attack_preview(&f.battle.units[f.ours], target, false);
        let rows = f.app.preview_rows(&p, false);
        let damage = f.app.text("battle.preview_damage");
        let row = rows
            .iter()
            .find(|r| r[0] == damage)
            .ok_or("no damage row")?;
        let read = |s: &str| s.replace(',', ".").parse::<f32>();
        assert!((read(&row[1])? - p.dealt.damage).abs() < 0.06);
        assert!((read(&row[2])? - p.taken.damage).abs() < 0.06);
        Ok(())
    }
}
