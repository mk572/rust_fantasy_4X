//! The question before an attack: moving into an enemy stack or city asks whether to fight it,
//! leave it to the computer (Auto-resolve) or call the attack off, as a box over the map.

use crate::input::Input;
use crate::text::Args;
use f4x_core::world::Command;
use macroquad::prelude::*;

use crate::fighter_pick::PickStep;
use crate::modal::{keep, kind, Modal};
use crate::view::App;

#[derive(Debug, Clone)]
pub struct PendingAttack {
    pub attackers: Vec<hecs::Entity>,
    pub defenders: Vec<hecs::Entity>,
    pub defending: bool,
}

#[derive(Debug, Clone)]
pub struct ManaAsk {
    pub amount: u32,
    pub reserve: u32,
    typed: bool,
}

enum ManaStep {
    Asking(ManaAsk),
    Back,
    Fought,
}

pub(crate) struct AttackAsk {
    pub(crate) attack: PendingAttack,
    mana: Option<ManaAsk>,
    pick: Option<crate::fighter_pick::FighterPick>,
}

impl AttackAsk {
    pub(crate) fn new(attack: PendingAttack) -> Self {
        Self {
            attack,
            mana: None,
            pick: None,
        }
    }
}

impl Modal for AttackAsk {
    fn kind(&self) -> &'static str {
        kind::ATTACK
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.attack_prompt_frame(*self, input))
    }
}

impl App {
    fn start_auto_battle(&mut self, attack: PendingAttack) -> Option<AttackAsk> {
        let reserve = self
            .game
            .player(self.me)
            .map_or(0, |p| p.treasury().mana.floor());
        match self.game.strategic_mana_default(self.me) {
            Some(amount) => Some(AttackAsk {
                attack,
                mana: Some(ManaAsk {
                    amount,
                    reserve: reserve.max(0) as u32,
                    typed: false,
                }),
                pick: None,
            }),
            None => {
                self.run_auto_battle(attack, None);
                None
            }
        }
    }

    pub fn open_test_auto_attack(&mut self, question_only: bool) {
        let attackers = self.game.units().player_units(self.me);
        let Some(pos) = attackers
            .first()
            .and_then(|&u| self.game.units().unit_position(u))
        else {
            return;
        };
        let rules = &self.game.content().rules;
        let Some(kind) = rules
            .units
            .defs()
            .iter()
            .find(|d| d.kind == f4x_def::rules::UnitKind::Normal && d.race.is_some())
            .map(|d| f4x_def::rules::UnitId::new(d.num))
        else {
            return;
        };
        let defender = self
            .game
            .world_mut()
            .spawn_unit(f4x_core::player::MONSTERS, pos, kind);
        if let Some(t) = self.game.world_mut().treasury_mut(self.me) {
            t.mana = t.mana.max(f4x_def::half_int::HalfInt::from_int(120));
        }
        let attack = PendingAttack {
            attackers,
            defenders: vec![defender],
            defending: false,
        };
        let ask = if question_only {
            Some(AttackAsk::new(attack))
        } else {
            self.start_auto_battle(attack)
        };
        if let Some(ask) = ask {
            self.modals.open(ask);
        }
    }

    pub fn open_test_pick(&mut self) {
        let Some(pos) = self
            .game
            .units()
            .player_units(self.me)
            .first()
            .and_then(|&u| self.game.units().unit_position(u))
        else {
            return;
        };
        let kinds: Vec<_> = {
            let rules = &self.game.content().rules;
            rules
                .units
                .defs()
                .iter()
                .filter(|d| d.kind == f4x_def::rules::UnitKind::Normal && d.race.is_some())
                .map(|d| f4x_def::rules::UnitId::new(d.num))
                .collect()
        };
        for i in 0..14usize.saturating_sub(self.own_units_at(pos).len()) {
            self.game
                .world_mut()
                .spawn_unit(self.me, pos, kinds[i % kinds.len()]);
        }
        let attackers = self.own_units_at(pos);
        let defender = self
            .game
            .world_mut()
            .spawn_unit(f4x_core::player::MONSTERS, pos, kinds[0]);
        let pick = self.new_fighter_pick(&attackers, true, false);
        let attack = PendingAttack {
            attackers,
            defenders: vec![defender],
            defending: false,
        };
        self.modals.open(AttackAsk {
            attack,
            mana: None,
            pick: Some(pick),
        });
    }

    pub(crate) fn run_auto_battle(&mut self, attack: PendingAttack, mana: Option<u32>) {
        self.auto_battle(if attack.defending {
            Command::Defend {
                attackers: attack.attackers,
                fighters: attack.defenders,
                auto: true,
                mana,
            }
        } else {
            Command::AutoResolve {
                attackers: attack.attackers,
                defenders: attack.defenders,
                mana_budget: mana.map(|m| (self.me, m)),
            }
        });
    }

    fn mana_ask_frame(
        &mut self,
        attack: &PendingAttack,
        mut ask: ManaAsk,
        input: &Input,
    ) -> ManaStep {
        let lay = crate::frame::Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let line = self.art.text_height(4) + 2.0;
        let title = self.text("attack.mana_title");
        let info = self.text_with(
            "attack.mana_line",
            &Args::new().count("reserve", ask.reserve),
        );
        let lines: Vec<(f32, String)> = [title, info]
            .iter()
            .flat_map(|t| self.bm_wrap(4, t, 166.0))
            .map(|l| (0.0, l))
            .collect();
        let paragraph = line * lines.len() as f32 + 22.0;
        let (x, y) = (
            68.0,
            ((crate::resolution::DESIGN_H - (paragraph + 34.0)) / 2.0).floor(),
        );
        let edge = self
            .art
            .picture("resource", 1, 0)
            .map_or(24.0, crate::resolution::logical_h);
        let below = y + paragraph + 10.0;
        self.draw_pic_rows(&lay, "resource", 0, x, y, y, below + edge - 4.0);
        self.draw_pic_rows(
            &lay,
            "resource",
            1,
            x,
            below,
            below + edge - 6.0,
            below + edge,
        );
        self.draw_box_text(view, &lines, x + 9.0, y + 9.0, line);
        let row = y + 9.0 + line * lines.len() as f32 + 2.0;
        let (less_label, more_label) =
            (self.text("attack.mana_less"), self.text("attack.mana_more"));
        let less = ask.amount > 0 && self.red_button(&lay, &less_label, x + 18.0, row, input);
        let more =
            ask.amount < ask.reserve && self.red_button(&lay, &more_label, x + 118.0, row, input);
        let amount = crate::font::Style::outlined(5).center();
        self.draw_styled(view, &amount, &ask.amount.to_string(), x + 92.5, row - 1.0);
        let (ok_label, back_label) = (self.text("attack.mana_ok"), self.text("ui.back"));
        let at = below + 7.0;
        let ok = self.red_button(&lay, &ok_label, x + 100.0, at, input);
        let back = self.red_button(&lay, &back_label, x + 36.0, at, input);
        let step = |ask: &mut ManaAsk, up: bool, by: u32| {
            ask.typed = true;
            ask.amount = if up {
                (ask.amount + by).min(ask.reserve)
            } else {
                ask.amount.saturating_sub(by)
            };
        };
        if less || input.key_pressed(KeyCode::Down) {
            step(&mut ask, false, 1);
        }
        if more || input.key_pressed(KeyCode::Up) {
            step(&mut ask, true, 1);
        }
        if input.key_pressed(KeyCode::PageDown) {
            step(&mut ask, false, 10);
        }
        if input.key_pressed(KeyCode::PageUp) {
            step(&mut ask, true, 10);
        }
        for c in input.typed() {
            if let Some(d) = c.to_digit(10) {
                let base = if ask.typed { ask.amount } else { 0 };
                ask.typed = true;
                ask.amount = (base * 10 + d).min(ask.reserve);
            }
        }
        if input.key_pressed(KeyCode::Backspace) {
            ask.typed = true;
            ask.amount /= 10;
        }
        if back || input.key_pressed(KeyCode::Escape) {
            ManaStep::Back
        } else if ok || input.key_pressed(KeyCode::Enter) {
            self.run_auto_battle(attack.clone(), Some(ask.amount));
            ManaStep::Fought
        } else {
            ManaStep::Asking(ask)
        }
    }

    pub(crate) fn attack_prompt_frame(
        &mut self,
        AttackAsk {
            mut attack,
            mana,
            pick,
        }: AttackAsk,
        input: &Input,
    ) -> Option<AttackAsk> {
        let alive = |u: &hecs::Entity| self.game.units().unit_owner(*u).is_some();
        if !attack.attackers.iter().all(alive) || !attack.defenders.iter().all(alive) {
            return None;
        }
        if let Some(ask) = mana {
            return match self.mana_ask_frame(&attack, ask, input) {
                ManaStep::Asking(ask) => Some(AttackAsk {
                    attack,
                    mana: Some(ask),
                    pick: None,
                }),
                ManaStep::Back => Some(AttackAsk::new(attack)),
                ManaStep::Fought => None,
            };
        }
        if let Some(pick) = pick {
            let auto = pick.auto;
            return match self.fighter_pick_frame(pick, input) {
                PickStep::Picking(pick) => Some(AttackAsk {
                    attack,
                    mana: None,
                    pick: Some(pick),
                }),
                PickStep::Back => None,
                PickStep::Done(chosen) => {
                    if attack.defending {
                        attack.defenders = chosen;
                    } else {
                        attack.attackers = chosen;
                    }
                    self.fight_or_auto(attack, auto)
                }
            };
        }
        // The original asks nothing before a fight; this is built from its box.
        let lay = crate::frame::Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let title = self.text(if attack.defending {
            "attack.attacked"
        } else {
            "attack.attack"
        });
        let question = format!("{title} {}", self.attack_line(&attack));
        let line = self.art.text_height(4) + 2.0;
        let mut lines: Vec<(f32, String)> = self
            .bm_wrap(4, &question, 166.0)
            .into_iter()
            .map(|l| (0.0, l))
            .collect();
        if let Some(forecast) = self.forecast_line(&attack) {
            lines.extend(
                self.bm_wrap(4, &forecast, 166.0)
                    .into_iter()
                    .map(|l| (0.0, l)),
            );
        }
        let paragraph = line * lines.len() as f32;
        let (x, y) = (
            68.0,
            ((crate::resolution::DESIGN_H - (paragraph + 34.0)) / 2.0).floor(),
        );
        let edge = self
            .art
            .picture("resource", 1, 0)
            .map_or(24.0, crate::resolution::logical_h);
        let below = y + paragraph + 10.0;
        self.draw_pic_rows(&lay, "resource", 0, x, y, y, below + edge - 4.0);
        self.draw_pic_rows(
            &lay,
            "resource",
            1,
            x,
            below,
            below + edge - 6.0,
            below + edge,
        );
        self.draw_box_text(view, &lines, x + 9.0, y + 9.0, line);
        let at = y + paragraph + 17.0;
        let (fight_label, auto_label, cancel_label) = (
            self.text("attack.fight"),
            self.text("attack.auto"),
            self.text("ui.cancel"),
        );
        let fight = self.red_button(&lay, &fight_label, x + 121.0, at, input);
        let auto = self.red_button(&lay, &auto_label, x + 67.0, at, input);
        let cancel = !attack.defending && self.red_button(&lay, &cancel_label, x + 13.0, at, input);
        let fight = fight || input.key_pressed(KeyCode::Enter) || input.key_pressed(KeyCode::Y);
        let auto = auto || input.key_pressed(KeyCode::A);
        let cancel = cancel
            || (!attack.defending
                && (input.key_pressed(KeyCode::Escape) || input.key_pressed(KeyCode::N)));
        if cancel {
            None
        } else if fight || auto {
            let auto = auto
                || self
                    .prefs
                    .get(crate::preferences::Pref::StrategicCombatOnly)
                || self.game.option_rules().battles_automatic;
            let mine = if attack.defending {
                &attack.defenders
            } else {
                &attack.attackers
            };
            if mine.len() > self.game.max_battle_side() {
                let pick = self.new_fighter_pick(mine, !attack.defending, auto);
                return Some(AttackAsk {
                    attack,
                    mana: None,
                    pick: Some(pick),
                });
            }
            self.fight_or_auto(attack, auto)
        } else {
            Some(AttackAsk::new(attack))
        }
    }

    fn fight_or_auto(&mut self, attack: PendingAttack, auto: bool) -> Option<AttackAsk> {
        if auto {
            self.start_auto_battle(attack)
        } else {
            let (attackers, defenders) = (attack.attackers, attack.defenders);
            self.begin_battle(if attack.defending {
                Command::Defend {
                    attackers,
                    fighters: defenders,
                    auto: false,
                    mana: None,
                }
            } else {
                Command::BeginBattle {
                    attackers,
                    defenders,
                }
            });
            None
        }
    }

    fn forecast_line(&self, attack: &PendingAttack) -> Option<String> {
        if !self.game.settings().rules.combat_forecast {
            return None;
        }
        let (mine, theirs) = if attack.defending {
            (&attack.defenders, &attack.attackers)
        } else {
            (&attack.attackers, &attack.defenders)
        };
        let forecast = self.game.combat_forecast(mine, theirs)?;
        Some(self.text(forecast.text_key()))
    }

    fn attack_line(&self, attack: &PendingAttack) -> String {
        let owner = attack
            .defenders
            .first()
            .and_then(|&u| self.game.units().unit_owner(u));
        let counts = |args: Args| {
            args.count("attackers", attack.attackers.len())
                .count("defenders", attack.defenders.len())
        };
        if attack.defending {
            let by = attack
                .attackers
                .first()
                .and_then(|&u| self.game.units().unit_owner(u))
                .unwrap_or(f4x_core::player::MONSTERS);
            let args = counts(self.wizard_arg(Args::new(), "by", by));
            return self.text_with("attack.line_defending", &args);
        }
        match owner {
            Some(p) if p != f4x_core::player::MONSTERS => {
                let args = counts(self.wizard_arg(Args::new(), "owner", p));
                self.text_with("attack.line_wizard", &args)
            }
            _ => self.text_with("attack.line_monster", &counts(Args::new())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_core::player::{PlayerId, MONSTERS};
    use f4x_def::testdir::TestResult;

    fn attack(
        app: &App,
        defender_owner: PlayerId,
        defending: bool,
    ) -> Result<PendingAttack, String> {
        let mine = app.game.units().player_units(app.me);
        let theirs: Vec<_> = app
            .game
            .units()
            .player_units(defender_owner)
            .into_iter()
            .filter(|&u| !app.game.units().unit_is_hiding(u))
            .collect();
        if mine.is_empty() || theirs.is_empty() {
            return Err(format!("no units for {:?} and {defender_owner:?}", app.me));
        }
        let (attackers, defenders) = if defending {
            (theirs, mine)
        } else {
            (mine, theirs)
        };
        Ok(PendingAttack {
            attackers,
            defenders,
            defending,
        })
    }

    #[test]
    fn the_forecast_line_appears_only_when_the_setting_is_on() -> TestResult {
        let mut app = App::for_test();
        let rival = PlayerId(1);
        let pending = attack(&app, rival, false)?;
        assert_eq!(app.forecast_line(&pending), None, "off by default");
        let mut snapshot = app.game.snapshot();
        snapshot.settings.rules.combat_forecast = true;
        let restored = snapshot.restore(app.game.content().clone())?;
        let dice = f4x_core::world::rng::GameRng::resume(app.game.seed(), app.game.draws());
        app.game = crate::revised::Revised::new(f4x_master::Game::new(restored, dice));
        let pending = attack(&app, rival, false)?;
        let line = app
            .forecast_line(&pending)
            .ok_or("no forecast with the setting on")?;
        let forecast = app
            .game
            .combat_forecast(&pending.attackers, &pending.defenders)
            .ok_or("the sides have no worth")?;
        assert_eq!(line, app.text(forecast.text_key()));
        let defending = attack(&app, rival, true)?;
        let reverse = app
            .game
            .combat_forecast(&defending.defenders, &defending.attackers)
            .ok_or("the sides have no worth")?;
        assert_eq!(
            app.forecast_line(&defending),
            Some(app.text(reverse.text_key()))
        );
        Ok(())
    }

    #[test]
    fn the_question_names_who_attacks_whom() -> TestResult {
        let mut app = App::for_test();
        let rival = PlayerId(1);
        let line = app.attack_line(&attack(&app, rival, false)?);
        assert!(
            line.starts_with("2 of your units attack 2 units of "),
            "{line}"
        );
        let line = app.attack_line(&attack(&app, rival, true)?);
        assert!(
            line.contains("attacks your 2 units with 2 units."),
            "{line}"
        );

        let at = app
            .game
            .units()
            .unit_position(app.game.units().player_units(app.me)[0])
            .ok_or("the human has no unit")?;
        let kind = app
            .game
            .content()
            .rules
            .units
            .id_numbered(154 /* magic_spirit */)
            .ok_or("no magic_spirit")?;
        app.game.spawn_unit(MONSTERS, at, kind);
        let line = app.attack_line(&attack(&app, MONSTERS, false)?);
        assert_eq!(line, "2 of your units attack 1 monster unit.");
        Ok(())
    }

    fn held(app: &mut App) -> Result<PendingAttack, String> {
        let rival = PlayerId(1);
        let target = *app
            .game
            .units()
            .player_units(app.me)
            .first()
            .ok_or("none")?;
        let at = app.game.units().unit_position(target).ok_or("no square")?;
        let kind = app.game.units().unit_kind_id(target).ok_or("no kind")?;
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let beside = f4x_core::map::Position {
                x: at.x.saturating_add_signed(dx),
                y: at.y.saturating_add_signed(dy),
                ..at
            };
            if beside == at || !app.game.units().units_at(beside).is_empty() {
                continue;
            }
            let unit = app.game.world_mut().spawn_unit(rival, beside, kind);
            let events = app.game.apply(
                rival,
                Command::AutoResolve {
                    attackers: vec![unit],
                    defenders: vec![target],
                    mana_budget: None,
                },
            );
            if events.is_empty() {
                return app.next_defence().ok_or_else(|| "not held".into());
            }
        }
        Err("no square beside the human's unit".into())
    }

    #[test]
    fn a_rivals_attack_is_asked_in_the_middle_of_the_round_and_the_round_goes_on_after_it(
    ) -> TestResult {
        let mut app = App::for_test();
        let round = app.game.round();
        let pending = held(&mut app)?;
        app.turn_events = Some(Vec::new());
        app.resume_turn();
        assert!(app.modals.has(kind::ATTACK), "the attack is asked at once");
        assert!(app.turn_events.is_some(), "the round waits for the answer");
        assert_eq!(app.game.round(), round, "the round has not ended");

        app.modals.remove(kind::ATTACK);
        app.run_auto_battle(pending, None);
        assert!(app.next_defence().is_none(), "the attack is answered");
        app.resume_turn();
        assert!(!app.modals.has(kind::ATTACK));
        assert!(app.turn_events.is_none(), "the round goes on");
        Ok(())
    }

    #[test]
    fn an_attack_whose_unit_is_gone_is_not_asked() -> TestResult {
        let mut app = App::for_test();
        let pending = held(&mut app)?;
        app.game
            .world_mut()
            .scenario_remove_unit(pending.attackers[0]);
        assert!(app.next_defence().is_none());
        Ok(())
    }
}
