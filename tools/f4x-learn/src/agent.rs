//! Plays a battle as a series of agent decisions (`docs/learning-ai.md` 7.3 and 9).

use f4x_core::battle::spell::LegalCast;
use f4x_core::battle::{Battle, BattleCommand, Side};
use f4x_core::world::World;

use crate::act::{self, WizardOptions};
use crate::env::BattleEnv;
use crate::obs::{Brief, ObsSpec, Observation};
use crate::policy;

#[derive(Debug, Clone)]
pub enum Request {
    Wizard {
        options: WizardOptions,
        casts: Vec<LegalCast>,
    },
    Unit {
        unit: usize,
        slot: usize,
        mask: Vec<bool>,
        advice: Option<usize>,
    },
}

#[derive(Debug, Clone)]
pub struct Pending {
    pub side: Side,
    pub obs: Observation,
    pub request: Request,
}

pub enum Next {
    Auto(BattleCommand),
    Ask(Box<Pending>),
}

pub fn next_for_agent(
    world: &World,
    spec: &ObsSpec,
    side: Side,
    brief: Brief,
    wizard_turn: &mut [u32; 2],
) -> Result<Next, String> {
    let battle = world.battle().ok_or("no battle")?;
    let turn = battle.turn;
    if wizard_turn.iter().any(|&t| t > turn) {
        *wizard_turn = [0; 2];
    }
    if wizard_turn[side.index()] != turn {
        wizard_turn[side.index()] = turn;
        let obs = spec.observe(world, side, brief).ok_or("no observation")?;
        let casts = world.legal_battle_casts();
        let options = act::wizard_options(&casts, brief.may_flee, &obs);
        if options.any() {
            return Ok(Next::Ask(Box::new(Pending {
                side,
                obs,
                request: Request::Wizard { options, casts },
            })));
        }
    }
    let scripted = policy::scripted_command(battle);
    let unit = match &scripted {
        BattleCommand::EndTurn => return Ok(Next::Auto(BattleCommand::EndTurn)),
        BattleCommand::Move { unit, .. }
        | BattleCommand::Attack { unit, .. }
        | BattleCommand::Shoot { unit, .. }
        | BattleCommand::AttackWall { unit, .. }
        | BattleCommand::ShootWall { unit, .. }
        | BattleCommand::Done { unit } => *unit,
        other => return Err(format!("the scripted AI gave {other:?}")),
    };
    let obs = spec.observe(world, side, brief).ok_or("no observation")?;
    let legal = battle.legal_commands();
    let mask = act::unit_mask(&legal, unit, &obs);
    let slot = (0..crate::obs::MAX_UNITS)
        .find(|&t| obs.unit_mask[t] && obs.unit_ids[t] == unit)
        .ok_or("the acting unit has no token")?;
    let advice = act::unit_index(&scripted, &obs);
    Ok(Next::Ask(Box::new(Pending {
        side,
        obs,
        request: Request::Unit {
            unit,
            slot,
            mask,
            advice,
        },
    })))
}

pub struct Driver<'a> {
    pub env: BattleEnv,
    spec: &'a ObsSpec,
    pub briefs: [Brief; 2],
    wizard_turn: [u32; 2],
}

impl<'a> Driver<'a> {
    pub fn new(env: BattleEnv, spec: &'a ObsSpec, brief: Brief) -> Self {
        Self {
            env,
            spec,
            briefs: [brief; 2],
            wizard_turn: [0; 2],
        }
    }

    pub fn set_brief(&mut self, side: Side, brief: Brief) {
        self.briefs[side.index()] = brief;
        self.env
            .world
            .set_battle_mana_budget(side, brief.mana_budget);
    }

    pub fn advance(
        &mut self,
        agents: [bool; 2],
        opponent: &mut dyn FnMut(&Battle, Side) -> BattleCommand,
    ) -> Result<Option<Pending>, String> {
        loop {
            if self.env.done() {
                return Ok(None);
            }
            let Some(side) = self.env.to_play() else {
                return Ok(None);
            };
            let battle = self.env.battle().ok_or("no battle")?;
            if !agents[side.index()] {
                let c = opponent(battle, side);
                self.env.step(c)?;
                continue;
            }
            match next_for_agent(
                &self.env.world,
                self.spec,
                side,
                self.briefs[side.index()],
                &mut self.wizard_turn,
            )? {
                Next::Auto(c) => {
                    self.env.step(c)?;
                }
                Next::Ask(p) => return Ok(Some(*p)),
            }
        }
    }

    pub fn answer_unit(&mut self, pending: &Pending, index: usize) -> Result<(), String> {
        let Request::Unit { unit, .. } = &pending.request else {
            return Err("not a unit decision".into());
        };
        let c = act::unit_command(index, *unit, &pending.obs).ok_or("no such order")?;
        self.env.step(c)?;
        Ok(())
    }

    pub fn answer_wizard(
        &mut self,
        pending: &Pending,
        choice: usize,
        aim: usize,
        mana_bin: usize,
    ) -> Result<(), String> {
        let Request::Wizard { casts, .. } = &pending.request else {
            return Err("not a wizard decision".into());
        };
        match choice {
            act::SKIP => Ok(()),
            act::FLEE => self.env.step(BattleCommand::Flee).map(|_| ()),
            c => {
                let cmd = act::wizard_cast(casts, &pending.obs, c - act::SPELL, aim, mana_bin)
                    .ok_or("no such cast")?;
                self.env.step(cmd).map(|_| ())
            }
        }
    }
}
