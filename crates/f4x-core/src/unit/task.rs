//! Unit tasks, kept in the army ledger.

use crate::map::Position;
use crate::world::serial::Serial;

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Tasks {
    #[serde(default)]
    pub roles: Registry,
    #[serde(default)]
    pub assemblies: Vec<Assembly>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Change {
    Claim {
        serial: Serial,
        role: Role,
        to: Option<Position>,
    },
    ClaimAll {
        serials: Vec<Serial>,
        role: Role,
    },
    Assign {
        role: Role,
        serials: Vec<Serial>,
    },
    Release {
        serial: Serial,
        role: Role,
    },
    ReleaseAny {
        serial: Serial,
    },
    ReleaseRole {
        role: Role,
    },
    ReleaseMany {
        serials: Vec<Serial>,
        role: Role,
    },
    SetBases {
        bases: Vec<(Serial, Role, Option<Position>)>,
    },
    SetTarget {
        serial: Serial,
        role: Role,
        to: Option<Position>,
    },
    Stage {
        serial: Serial,
        role: Role,
        to: Option<Position>,
        objective: Position,
    },
    SetCrossing {
        serial: Serial,
        crossing: Option<Crossing>,
    },
    BoardAt {
        serial: Serial,
        ship: Serial,
        tile: Position,
    },
    Unboard {
        serial: Serial,
    },
    Tie {
        serial: Serial,
        with: Serial,
    },
    Group {
        serials: Vec<Serial>,
        role: Role,
        party: u32,
        with: Option<Serial>,
    },
    PlanShip {
        ship: Serial,
        planned: u32,
        capacity: u32,
        to: Position,
        #[serde(default)]
        dest: Option<Position>,
    },
    Depart {
        ship: Serial,
        to: Position,
    },
    Track {
        serial: Serial,
        at: Position,
        ordered: bool,
    },
    ClearTrack {
        serial: Serial,
    },
    RestartPlan {
        serial: Serial,
    },
    BeginMuster {
        kind: MusterKind,
        rally: Position,
        objective: Option<Position>,
        serials: Vec<Serial>,
    },
    JoinMuster {
        party: u32,
        serials: Vec<Serial>,
    },
    EndMuster {
        party: u32,
    },
    EndMusters {
        kind: MusterKind,
    },
    TidyMusters,
    SetAssembly(Assembly),
    DropAssemblies {
        targets: Vec<Position>,
    },
    Import(Box<Tasks>),
}

impl Tasks {
    pub(crate) fn apply(&mut self, change: Change, round: u32, lives: impl Fn(Serial) -> bool) {
        let living = |serials: Vec<Serial>| -> Vec<Serial> {
            serials.into_iter().filter(|&s| lives(s)).collect()
        };
        let roles = &mut self.roles;
        match change {
            Change::Claim { serial, role, to } => {
                if lives(serial) {
                    match roles.claim(serial, role, round, to) {
                        // Who asked sees in the roles that more pressing work was kept.
                        Ok(()) | Err(_) => {}
                    }
                }
            }
            Change::ClaimAll { serials, role } => {
                roles.claim_all(living(serials), role, round);
            }
            Change::Assign { role, serials } => roles.assign(role, living(serials), round),
            Change::Release { serial, role } => {
                roles.release(serial, role, round);
            }
            Change::ReleaseAny { serial } => roles.release_any(serial, round),
            Change::ReleaseRole { role } => roles.release_role(role, round),
            Change::ReleaseMany { serials, role } => roles.release_many(&serials, role, round),
            Change::SetBases { bases } => {
                for (serial, role, to) in bases {
                    if lives(serial) {
                        roles.set_base(serial, role, to, round);
                    }
                }
            }
            Change::SetTarget { serial, role, to } => roles.set_target(serial, role, to, round),
            Change::Stage {
                serial,
                role,
                to,
                objective,
            } => roles.stage(serial, role, to, objective, round),
            Change::SetCrossing { serial, crossing } => roles.set_crossing(serial, crossing),
            Change::BoardAt { serial, ship, tile } => roles.board_at(serial, ship, tile),
            Change::Unboard { serial } => roles.unboard(serial),
            Change::Tie { serial, with } => roles.tie(serial, with),
            Change::Group {
                serials,
                role,
                party,
                with,
            } => roles.group(&serials, role, party, with),
            Change::PlanShip {
                ship,
                planned,
                capacity,
                to,
                dest,
            } => {
                if lives(ship) {
                    roles.plan_ship(ship, planned as usize, capacity as usize, round, to, dest);
                }
            }
            Change::Depart { ship, to } => roles.depart(ship, to),
            Change::Track {
                serial,
                at,
                ordered,
            } => {
                roles.track(serial, at, ordered);
            }
            Change::ClearTrack { serial } => roles.clear_track(serial),
            Change::RestartPlan { serial } => roles.restart_plan(serial, round),
            Change::BeginMuster {
                kind,
                rally,
                objective,
                serials,
            } => {
                roles.begin_muster(kind, rally, objective, &living(serials), round);
            }
            Change::JoinMuster { party, serials } => {
                roles.join_muster(party, &living(serials), round);
            }
            Change::EndMuster { party } => roles.end_muster(party, round),
            Change::EndMusters { kind } => roles.end_musters(kind, round),
            Change::TidyMusters => roles.tidy_musters(),
            Change::SetAssembly(assembly) => {
                match self
                    .assemblies
                    .iter_mut()
                    .find(|a| a.target == assembly.target)
                {
                    Some(held) => *held = assembly,
                    None => self.assemblies.push(assembly),
                }
            }
            Change::DropAssemblies { targets } => {
                self.assemblies.retain(|a| !targets.contains(&a.target));
            }
            Change::Import(tasks) => {
                *self = *tasks;
                self.roles.keep_living(lives);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Assembly {
    pub target: Position,
    pub beside: Option<Position>,
    pub rally: Option<Position>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Role {
    Garrison,
    Scout,
    PlanarScout,
    Raid,
    Muster,
    March,
    SeaParty,
    Settle,
    Escort,
    Perimeter,
    Meld,
    Road,
    Bridge,
    TransportFree,
    TransportSpace,
    TransportReady,
    Transporting,
    AwaitingOrders,
    MoveTo,
    Reinforce,
    Rest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Crossing {
    Sea,
    Plane,
    Bridge,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Assignment {
    pub role: Role,
    pub since: u32,
    #[serde(default)]
    pub planned: u32,
    pub to: Option<Position>,
    #[serde(default)]
    pub objective: Option<Position>,
    #[serde(default)]
    pub party: Option<u32>,
    #[serde(default)]
    pub with: Option<Serial>,
    #[serde(default)]
    pub crossing: Option<Crossing>,
    #[serde(default)]
    pub boarding: Option<Position>,
    pub last_pos: Option<Position>,
    pub stuck: u32,
}

impl Assignment {
    fn awaiting(turn: u32) -> Assignment {
        Assignment {
            role: Role::AwaitingOrders,
            since: turn,
            planned: turn,
            to: None,
            objective: None,
            party: None,
            with: None,
            crossing: None,
            boarding: None,
            last_pos: None,
            stuck: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MusterKind {
    Raid,
    Campaign,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Muster {
    pub kind: MusterKind,
    pub rally: Position,
    pub objective: Option<Position>,
    pub since: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Registry {
    map: std::collections::BTreeMap<Serial, Assignment>,
    #[serde(default)]
    musters: std::collections::BTreeMap<u32, Muster>,
}

impl Registry {
    pub fn role_of(&self, serial: Serial) -> Option<Role> {
        self.map.get(&serial).map(|a| a.role)
    }

    pub fn is(&self, serial: Serial, role: Role) -> bool {
        self.role_of(serial) == Some(role)
    }

    pub fn has_role(&self, serial: Serial) -> bool {
        self.map.get(&serial).is_some_and(|a| !a.role.is_base())
    }

    pub fn is_free(&self, serial: Serial) -> bool {
        self.map
            .get(&serial)
            .is_none_or(|a| a.role.is_base() && a.role != Role::Garrison)
    }

    pub fn target_of(&self, serial: Serial, role: Role) -> Option<Position> {
        self.map
            .get(&serial)
            .filter(|a| a.role == role)
            .and_then(|a| a.to)
    }

    pub fn members(&self, role: Role) -> Vec<Serial> {
        self.map
            .iter()
            .filter(|(_, a)| a.role == role)
            .map(|(s, _)| *s)
            .collect()
    }

    pub fn is_scouting(&self, serial: Serial) -> bool {
        self.role_of(serial)
            .is_some_and(|r| matches!(r, Role::Scout | Role::PlanarScout | Role::SeaParty))
    }

    pub fn scouting(&self) -> Vec<Serial> {
        self.map
            .iter()
            .filter(|(_, a)| matches!(a.role, Role::Scout | Role::PlanarScout | Role::SeaParty))
            .map(|(s, _)| *s)
            .collect()
    }

    pub fn escort_of(&self, charge: Serial) -> Option<Serial> {
        self.map
            .iter()
            .find(|(_, a)| a.role == Role::Escort && a.with == Some(charge))
            .map(|(s, _)| *s)
    }

    pub fn plan_ship(
        &mut self,
        ship: Serial,
        planned: usize,
        capacity: usize,
        turn: u32,
        to: Position,
        dest: Option<Position>,
    ) -> bool {
        let role = if planned >= capacity {
            Role::TransportReady
        } else {
            Role::TransportSpace
        };
        let planned = match self.role_of(ship) {
            Some(Role::TransportSpace | Role::TransportReady) => {
                if let Some(a) = self.map.get_mut(&ship) {
                    a.role = role;
                    a.to = Some(to);
                }
                true
            }
            _ => self.claim(ship, role, turn, Some(to)).is_ok(),
        };
        if planned {
            if let Some(a) = self.map.get_mut(&ship) {
                a.objective = dest;
            }
        }
        planned
    }

    pub fn depart(&mut self, ship: Serial, to: Position) {
        if let Some(a) = self
            .map
            .get_mut(&ship)
            .filter(|a| matches!(a.role, Role::TransportSpace | Role::TransportReady))
        {
            a.role = Role::Transporting;
            a.to = Some(to);
        }
    }

    pub fn transition(&mut self, serial: Serial, from: Role, role: Role, to: Option<Position>) {
        if let Some(a) = self.map.get_mut(&serial).filter(|a| a.role == from) {
            a.role = role;
            a.to = to;
        }
    }

    pub fn planar(&self) -> Option<Serial> {
        self.members(Role::PlanarScout).first().copied()
    }

    pub(crate) fn keep_living(&mut self, lives: impl Fn(Serial) -> bool) {
        self.map.retain(|&s, _| lives(s));
        self.tidy_musters();
    }

    pub fn track(&mut self, serial: Serial, at: Position, ordered: bool) -> u32 {
        let Some(a) = self.map.get_mut(&serial) else {
            return 0;
        };
        if a.last_pos == Some(at) && ordered {
            a.stuck += 1;
        } else {
            a.stuck = 0;
        }
        a.last_pos = Some(at);
        a.stuck
    }

    pub fn clear_track(&mut self, serial: Serial) {
        if let Some(a) = self.map.get_mut(&serial) {
            a.stuck = 0;
            a.last_pos = None;
        }
    }

    pub fn count(&self, role: Role) -> usize {
        self.map.values().filter(|a| a.role == role).count()
    }

    pub fn any(&self, role: Role) -> bool {
        self.map.values().any(|a| a.role == role)
    }

    pub fn claim_all(
        &mut self,
        serials: impl IntoIterator<Item = Serial>,
        role: Role,
        turn: u32,
    ) -> Vec<Serial> {
        serials
            .into_iter()
            .filter(|&s| self.claim(s, role, turn, None).is_ok())
            .collect()
    }

    pub fn assign(&mut self, role: Role, serials: impl IntoIterator<Item = Serial>, turn: u32) {
        self.release_role(role, turn);
        self.claim_all(serials, role, turn);
    }

    pub fn release_role(&mut self, role: Role, turn: u32) {
        self.retain(turn, |_, a| a.role != role);
    }

    pub fn release_many(&mut self, serials: &[Serial], role: Role, turn: u32) {
        self.retain(turn, |s, a| a.role != role || !serials.contains(&s));
    }

    pub fn set_target(&mut self, serial: Serial, role: Role, to: Option<Position>, turn: u32) {
        if let Some(a) = self.map.get_mut(&serial).filter(|a| a.role == role) {
            if a.to != to {
                a.planned = turn;
                a.crossing = None;
                if a.boarding.take().is_some() {
                    a.with = None;
                }
            }
            a.to = to;
        }
    }

    pub fn objective_of(&self, serial: Serial, role: Role) -> Option<Position> {
        self.map
            .get(&serial)
            .filter(|a| a.role == role)
            .and_then(|a| a.objective.or(a.to))
    }

    pub fn objectives(&self, role: Role) -> Vec<Position> {
        self.map
            .values()
            .filter(|a| a.role == role)
            .filter_map(|a| a.objective.or(a.to))
            .collect()
    }

    pub fn stage(
        &mut self,
        serial: Serial,
        role: Role,
        to: Option<Position>,
        objective: Position,
        turn: u32,
    ) {
        if let Some(a) = self.map.get_mut(&serial).filter(|a| a.role == role) {
            if a.objective.or(a.to) != Some(objective) {
                a.planned = turn;
                a.crossing = None;
            } else if a.to != to {
                a.crossing = None;
            }
            a.to = to;
            a.objective = Some(objective);
        }
    }

    pub fn set_crossing(&mut self, serial: Serial, crossing: Option<Crossing>) {
        if let Some(a) = self.map.get_mut(&serial) {
            a.crossing = crossing;
        }
    }

    pub fn board_at(&mut self, serial: Serial, ship: Serial, tile: Position) {
        if let Some(a) = self.map.get_mut(&serial) {
            a.with = Some(ship);
            a.boarding = Some(tile);
        }
    }

    pub fn tie(&mut self, serial: Serial, with: Serial) {
        if let Some(a) = self.map.get_mut(&serial) {
            a.with = Some(with);
        }
    }

    pub fn unboard(&mut self, serial: Serial) {
        if let Some(a) = self.map.get_mut(&serial) {
            a.with = None;
            a.boarding = None;
        }
    }

    pub fn boarding_of(&self, serial: Serial) -> Option<Position> {
        self.map.get(&serial).and_then(|a| a.boarding)
    }

    pub fn boarding_at(&self, tile: Position) -> Vec<Serial> {
        self.map
            .iter()
            .filter(|(_, a)| a.boarding == Some(tile))
            .map(|(s, _)| *s)
            .collect()
    }

    pub fn tied_with(&self, ship: Serial) -> Vec<Serial> {
        self.map
            .iter()
            .filter(|(_, a)| a.with == Some(ship))
            .map(|(s, _)| *s)
            .collect()
    }

    pub fn waiting_for_ship(&self) -> Vec<(Serial, Position)> {
        self.needing(Crossing::Sea)
            .into_iter()
            .filter(|&(s, _)| self.map.get(&s).is_some_and(|a| a.boarding.is_none()))
            .collect()
    }

    pub fn destination_of(&self, serial: Serial) -> Option<Position> {
        self.map.get(&serial).and_then(|a| a.to)
    }

    pub fn crossing_of(&self, serial: Serial) -> Option<Crossing> {
        self.map.get(&serial).and_then(|a| a.crossing)
    }

    pub fn needing(&self, crossing: Crossing) -> Vec<(Serial, Position)> {
        let mut found: Vec<_> = self
            .map
            .iter()
            .filter(|(_, a)| a.crossing == Some(crossing))
            .filter_map(|(s, a)| a.to.map(|p| (*s, p)))
            .collect();
        found.sort_by_key(|&(s, _)| s);
        found
    }

    pub fn restart_plan(&mut self, serial: Serial, turn: u32) {
        if let Some(a) = self.map.get_mut(&serial) {
            a.planned = turn;
        }
    }

    pub fn plans(&self, role: Role) -> Vec<(Serial, u32, Option<Position>)> {
        self.map
            .iter()
            .filter(|(_, a)| a.role == role)
            .map(|(s, a)| (*s, a.planned, a.to))
            .collect()
    }

    pub fn targeted(&self, role: Role) -> Vec<(Serial, Position)> {
        self.map
            .iter()
            .filter(|(_, a)| a.role == role)
            .filter_map(|(s, a)| a.to.map(|p| (*s, p)))
            .collect()
    }

    pub fn new_party(&self) -> u32 {
        self.map
            .values()
            .filter_map(|a| a.party)
            .chain(self.musters.keys().copied())
            .max()
            .map_or(1, |m| m + 1)
    }

    pub fn begin_muster(
        &mut self,
        kind: MusterKind,
        rally: Position,
        objective: Option<Position>,
        serials: &[Serial],
        turn: u32,
    ) -> Option<u32> {
        let party = self.new_party();
        let taken = self.join_muster_party(party, rally, serials, turn);
        if taken == 0 {
            return None;
        }
        self.musters.insert(
            party,
            Muster {
                kind,
                rally,
                objective,
                since: turn,
            },
        );
        Some(party)
    }

    pub fn join_muster(&mut self, party: u32, serials: &[Serial], turn: u32) -> usize {
        let Some(rally) = self.musters.get(&party).map(|m| m.rally) else {
            return 0;
        };
        self.join_muster_party(party, rally, serials, turn)
    }

    fn join_muster_party(
        &mut self,
        party: u32,
        rally: Position,
        serials: &[Serial],
        turn: u32,
    ) -> usize {
        let mut taken = 0;
        for &s in serials {
            if self.claim(s, Role::Muster, turn, Some(rally)).is_ok() {
                if let Some(a) = self.map.get_mut(&s) {
                    a.party = Some(party);
                }
                taken += 1;
            }
        }
        taken
    }

    pub fn musters(&self) -> Vec<(u32, Muster, Vec<Serial>)> {
        self.musters
            .iter()
            .map(|(&id, &m)| {
                let members = self
                    .map
                    .iter()
                    .filter(|(_, a)| a.role == Role::Muster && a.party == Some(id))
                    .map(|(s, _)| *s)
                    .collect();
                (id, m, members)
            })
            .collect()
    }

    pub fn any_muster(&self, kind: MusterKind) -> bool {
        self.musters.values().any(|m| m.kind == kind)
    }

    pub fn muster_of(&self, serial: Serial) -> Option<(u32, Muster)> {
        let a = self.map.get(&serial).filter(|a| a.role == Role::Muster)?;
        let id = a.party?;
        self.musters.get(&id).map(|&m| (id, m))
    }

    pub fn end_muster(&mut self, party: u32, turn: u32) {
        self.musters.remove(&party);
        self.retain(turn, |_, a| {
            !(a.role == Role::Muster && a.party == Some(party))
        });
    }

    pub fn end_musters(&mut self, kind: MusterKind, turn: u32) {
        let ids: Vec<u32> = self
            .musters
            .iter()
            .filter(|(_, m)| m.kind == kind)
            .map(|(&id, _)| id)
            .collect();
        for id in ids {
            self.end_muster(id, turn);
        }
    }

    pub fn in_muster(&self, serial: Serial, kind: MusterKind) -> bool {
        self.muster_of(serial).is_some_and(|(_, m)| m.kind == kind)
    }

    pub fn tidy_musters(&mut self) {
        let live: Vec<u32> = self
            .map
            .values()
            .filter(|a| a.role == Role::Muster)
            .filter_map(|a| a.party)
            .collect();
        self.musters.retain(|id, _| live.contains(id));
    }

    pub fn group(&mut self, serials: &[Serial], role: Role, party: u32, with: Option<Serial>) {
        for s in serials {
            if let Some(a) = self.map.get_mut(s).filter(|a| a.role == role) {
                a.party = Some(party);
                a.with = with;
            }
        }
    }

    pub fn members_of(&self, party: u32) -> Vec<Serial> {
        self.map
            .iter()
            .filter(|(_, a)| a.party == Some(party))
            .map(|(s, _)| *s)
            .collect()
    }

    pub fn party_of(&self, serial: Serial) -> Option<u32> {
        self.map.get(&serial).and_then(|a| a.party)
    }

    pub fn with_of(&self, serial: Serial) -> Option<Serial> {
        self.map.get(&serial).and_then(|a| a.with)
    }

    pub fn targets(&self, role: Role) -> Vec<Position> {
        self.map
            .values()
            .filter(|a| a.role == role)
            .filter_map(|a| a.to)
            .collect()
    }

    pub fn assigned(&self) -> Vec<Serial> {
        self.map
            .iter()
            .filter(|(_, a)| !a.role.is_base())
            .map(|(s, _)| *s)
            .collect()
    }

    pub fn base_differs(&self, serial: Serial, role: Role, to: Option<Position>) -> bool {
        self.map
            .get(&serial)
            .is_none_or(|a| a.role.is_base() && (a.role != role || a.to != to))
    }

    pub fn set_base(&mut self, serial: Serial, role: Role, to: Option<Position>, turn: u32) {
        if !self.base_differs(serial, role, to) {
            return;
        }
        match self.map.get_mut(&serial) {
            Some(a) if a.role == role => a.to = to,
            _ => {
                let mut a = Assignment::awaiting(turn);
                a.role = role;
                a.to = to;
                self.map.insert(serial, a);
            }
        }
    }

    pub fn get(&self, serial: Serial) -> Option<&Assignment> {
        self.map.get(&serial)
    }

    pub fn claim(
        &mut self,
        serial: Serial,
        role: Role,
        turn: u32,
        to: Option<Position>,
    ) -> Result<(), Role> {
        match self.map.get_mut(&serial) {
            Some(held) if held.role == role => {
                if to.is_some() && held.to != to {
                    held.to = to;
                    held.planned = turn;
                    held.crossing = None;
                }
                Ok(())
            }
            Some(held) if held.role.priority() <= role.priority() => Err(held.role),
            _ => {
                self.map.insert(
                    serial,
                    Assignment {
                        role,
                        since: turn,
                        planned: turn,
                        to,
                        objective: None,
                        party: None,
                        with: None,
                        crossing: None,
                        boarding: None,
                        last_pos: None,
                        stuck: 0,
                    },
                );
                Ok(())
            }
        }
    }

    pub fn release(&mut self, serial: Serial, role: Role, turn: u32) -> bool {
        if self.is(serial, role) {
            self.map.insert(serial, Assignment::awaiting(turn));
            true
        } else {
            false
        }
    }

    pub fn release_any(&mut self, serial: Serial, turn: u32) {
        if self.map.contains_key(&serial) {
            self.map.insert(serial, Assignment::awaiting(turn));
        }
    }

    pub fn retain(&mut self, turn: u32, mut keep: impl FnMut(Serial, &Assignment) -> bool) {
        for (s, a) in self.map.iter_mut() {
            if !keep(*s, a) {
                *a = Assignment::awaiting(turn);
            }
        }
    }
}

impl Role {
    pub fn is_transport(self) -> bool {
        matches!(
            self,
            Role::TransportSpace | Role::TransportReady | Role::Transporting
        )
    }

    pub fn is_base(self) -> bool {
        matches!(
            self,
            Role::MoveTo | Role::Garrison | Role::TransportFree | Role::AwaitingOrders
        )
    }

    fn priority(self) -> u8 {
        match self {
            Role::Rest => 0,
            Role::Settle => 1,
            Role::Bridge => 2,
            Role::TransportReady => 3,
            Role::Transporting => 3,
            Role::SeaParty => 4,
            Role::PlanarScout => 5,
            Role::TransportSpace => 6,
            Role::Perimeter => 8,
            Role::Reinforce => 8,
            Role::Raid => 9,
            Role::March => 10,
            Role::Muster => 11,
            Role::Escort => 12,
            Role::Meld => 13,
            Role::Road => 14,
            Role::Scout => 15,
            Role::MoveTo => 16,
            Role::Garrison => 17,
            Role::TransportFree => 18,
            Role::AwaitingOrders => 19,
        }
    }
}
