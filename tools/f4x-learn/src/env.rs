//! The battle environment: one battle stepped one command at a time, through the rules' own entry
//! point, so it never offers a refused command.

use f4x_core::battle::{Battle, BattleCommand, BattleEvent, Side};
use f4x_core::world::World;
use f4x_def::content::Content;

use crate::build::{build, ATTACKER, DEFENDER};
use crate::reward::{hit_points, is_hurt, unit_value};
use crate::scenario::BattleScenario;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Outcome {
    pub winner: Option<Side>,
    pub sent: [u32; 2],
    pub lost: [u32; 2],
    pub saved_by_fleeing: [u32; 2],
    pub mana_spent: [i32; 2],
    pub fled: [bool; 2],
    pub unique_spells: [u32; 2],
    pub sent_value: [f32; 2],
    pub lost_value: [f32; 2],
    pub saved_value: [f32; 2],
    pub saved_hurt_value: [f32; 2],
    pub standing_hurt_value: [f32; 2],
    pub end_hit_points: [i32; 2],
}

#[derive(Debug, Clone, Copy)]
struct Note {
    side: Side,
    value: f32,
    active: bool,
    hurt: bool,
    hit_points: i32,
}

impl Outcome {
    pub fn destroyed_by(&self, side: Side) -> u32 {
        self.lost[side.other().index()]
    }
}

#[derive(Debug, Clone)]
pub struct Step {
    pub events: Vec<BattleEvent>,
    pub done: bool,
}

pub struct BattleEnv {
    pub world: World,
    pub scenario: BattleScenario,
    pub outcome: Outcome,
    alive: [u32; 2],
    cast: [Vec<f4x_def::rules::SpellId>; 2],
    notes: Vec<Note>,
    died: Vec<bool>,
    fled_value: [f32; 2],
    fled_hurt_value: [f32; 2],
    fled_count: [u32; 2],
    alive_value: [f32; 2],
    ended: bool,
    pub steps: u32,
    pub step_limit: u32,
}

pub const STEP_LIMIT: u32 = 20_000;

impl BattleEnv {
    pub fn new(content: &Content, scenario: BattleScenario) -> Result<Self, String> {
        f4x_ai::battle::install();
        let world = build(content, &scenario)?;
        let battle = world.battle().ok_or("no battle")?;
        let mut sent = [0u32; 2];
        let mut sent_value = [0.0f32; 2];
        for u in &battle.units {
            sent[u.side.index()] += 1;
            sent_value[u.side.index()] += unit_value(content, u);
        }
        let mut env = Self {
            world,
            scenario,
            outcome: Outcome {
                sent,
                sent_value,
                ..Outcome::default()
            },
            alive: sent,
            cast: [Vec::new(), Vec::new()],
            notes: Vec::new(),
            died: Vec::new(),
            fled_value: [0.0; 2],
            fled_hurt_value: [0.0; 2],
            fled_count: [0; 2],
            alive_value: sent_value,
            ended: false,
            steps: 0,
            step_limit: STEP_LIMIT,
        };
        env.note_units();
        Ok(env)
    }

    fn note_units(&mut self) {
        if let Some(b) = self.world.battle() {
            let content = self.world.content();
            let notes: Vec<Note> = b
                .units
                .iter()
                .map(|u| Note {
                    side: u.side,
                    value: unit_value(content, u),
                    active: u.is_active(),
                    hurt: is_hurt(u),
                    hit_points: hit_points(u).0,
                })
                .collect();
            self.died.resize(notes.len(), false);
            self.notes = notes;
        }
    }

    pub fn battle(&self) -> Option<&Battle> {
        self.world.battle()
    }

    pub fn done(&self) -> bool {
        self.outcome.winner.is_some() || !self.world.in_battle() || self.steps >= self.step_limit
    }

    pub fn to_play(&self) -> Option<Side> {
        self.battle().map(|b| b.active)
    }

    pub fn actions(&self) -> Vec<BattleCommand> {
        let Some(b) = self.battle() else {
            return Vec::new();
        };
        let mut out = b.legal_commands();
        for lc in self.world.legal_battle_casts() {
            let mut manas = vec![lc.least_mana];
            if lc.most_mana > lc.least_mana {
                manas.push(lc.most_mana);
            }
            for &aim in &lc.aims {
                for &mana in &manas {
                    out.push(BattleCommand::Cast {
                        spell: lc.spell,
                        aim,
                        mana,
                    });
                }
            }
        }
        let summoners: Vec<usize> = b
            .active_units(b.active)
            .map(|u| u.id)
            .filter(|&u| self.world.can_summon_demon(u))
            .collect();
        out.extend(
            summoners
                .into_iter()
                .map(|unit| BattleCommand::SummonDemon { unit }),
        );
        for (unit, lc) in self.world.legal_unit_casts() {
            let mut manas = vec![lc.least_mana];
            if lc.most_mana > lc.least_mana {
                manas.push(lc.most_mana);
            }
            for &aim in &lc.aims {
                for &mana in &manas {
                    out.push(BattleCommand::UnitCast {
                        unit,
                        spell: lc.spell,
                        aim,
                        mana,
                    });
                }
            }
        }
        out
    }

    pub fn step(&mut self, command: BattleCommand) -> Result<Step, String> {
        if self.done() {
            return Err("the battle is over".into());
        }
        self.note_units();
        let events = self
            .world
            .battle_command(command)
            .map_err(|e| format!("refused: {e:?}"))?;
        self.steps += 1;
        let mut seen = Vec::new();
        for e in &events {
            if let f4x_core::world::Event::Battle(b) = e {
                seen.push(b.clone());
            }
        }
        for b in &seen {
            match b {
                BattleEvent::UnitDied { unit } => {
                    if let Some(&n) = self.notes.get(*unit) {
                        let i = n.side.index();
                        self.outcome.lost[i] += 1;
                        self.outcome.lost_value[i] += n.value;
                        self.alive[i] = self.alive[i].saturating_sub(1);
                        self.alive_value[i] -= n.value;
                        self.died[*unit] = true;
                    }
                }
                BattleEvent::Fled { side } => {
                    let i = side.index();
                    self.outcome.fled[i] = true;
                    self.outcome.saved_by_fleeing[i] = self.alive[i];
                    self.fled_count[i] = self.alive[i];
                    self.alive[i] = 0;
                    for (k, n) in self.notes.iter().enumerate() {
                        if n.side == *side && n.active && !self.died[k] {
                            self.fled_value[i] += n.value;
                            if n.hurt {
                                self.fled_hurt_value[i] += n.value;
                            }
                        }
                    }
                    self.outcome.saved_value[i] = self.fled_value[i];
                    self.outcome.saved_hurt_value[i] = self.fled_hurt_value[i];
                }
                BattleEvent::SpellCast {
                    side, mana, spell, ..
                } => {
                    self.outcome.mana_spent[side.index()] += mana.ceil();
                    let seen = &mut self.cast[side.index()];
                    if !seen.contains(spell) {
                        seen.push(*spell);
                        self.outcome.unique_spells[side.index()] += 1;
                    }
                }
                BattleEvent::Ended { winner } => self.outcome.winner = Some(*winner),
                _ => {}
            }
        }
        for e in &events {
            if let f4x_core::world::Event::UnitsLostFleeing { player, units } = e {
                let side = if *player == ATTACKER {
                    Side::Attacker
                } else {
                    Side::Defender
                };
                let i = side.index();
                let saved = &mut self.outcome.saved_by_fleeing[i];
                *saved = saved.saturating_sub(*units);
                // Which units were lost is not said: take them in proportion.
                let kept = self.fled_count[i].saturating_sub(*units) as f32
                    / self.fled_count[i].max(1) as f32;
                self.outcome.saved_value[i] = self.fled_value[i] * kept;
                self.outcome.saved_hurt_value[i] = self.fled_hurt_value[i] * kept;
            }
        }
        if self.outcome.winner.is_some() && !self.ended {
            self.ended = true;
            for (k, n) in self.notes.iter().enumerate() {
                if n.active && !self.died[k] {
                    self.outcome.end_hit_points[n.side.index()] += n.hit_points;
                }
            }
        }
        if self.outcome.winner.is_some() && self.outcome.standing_hurt_value == [0.0; 2] {
            for (k, n) in self.notes.iter().enumerate() {
                if n.active && n.hurt && !self.died[k] && !self.outcome.fled[n.side.index()] {
                    self.outcome.standing_hurt_value[n.side.index()] += n.value;
                }
            }
        }
        Ok(Step {
            events: seen,
            done: self.done(),
        })
    }
}

pub const WIZARDS: [f4x_core::player::PlayerId; 2] = [ATTACKER, DEFENDER];
