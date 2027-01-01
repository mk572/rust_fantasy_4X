//! Whose command it is.

use crate::player::PlayerId;
use crate::world::{Command, World};

impl World {
    pub fn command_actor(&self, command: &Command) -> Option<PlayerId> {
        self.command_actor_in(None, command)
    }

    pub fn command_actor_in(
        &self,
        battle: Option<&crate::battle::Battle>,
        command: &Command,
    ) -> Option<PlayerId> {
        let first =
            |units: &[hecs::Entity]| units.first().and_then(|&u| self.units().unit_owner(u));
        let city = |c: hecs::Entity| self.economy().city_owner(c);
        match command {
            Command::Anyway(inner) => self.command_actor_in(battle, inner),
            Command::Battle(_) => battle.map(|b| b.player_of(b.active)),
            Command::Diplomacy(talk) => Some(talk.speaker()),
            Command::CreateUnit { owner, .. } | Command::FoundCity { owner, .. } => Some(*owner),
            Command::MoveStack { units, .. }
            | Command::GoTo { units, .. }
            | Command::ClearOrders { units }
            | Command::SetStandby { units, .. }
            | Command::EnterSite { units, .. }
            | Command::Purify { units }
            | Command::BuildRoad { units, .. }
            | Command::Meld { units }
            | Command::ShiftPlane { units }
            | Command::EarthGate { units, .. } => first(units),
            Command::Defend { fighters, .. } => first(fighters),
            Command::BeginBattle { attackers, .. } | Command::AutoResolve { attackers, .. } => {
                first(attackers)
            }
            Command::DismissUnit { unit }
            | Command::SetBridge { unit, .. }
            | Command::SettleOutpost { unit, .. } => first(&[*unit]),
            Command::SetProduction { city: c, .. }
            | Command::SetBuildQueue { city: c, .. }
            | Command::BuyProduction { city: c }
            | Command::SetFarmers { city: c, .. }
            | Command::SetAutoBuild { city: c, .. }
            | Command::SellBuilding { city: c, .. }
            | Command::RenameCity { city: c, .. } => city(*c),
            Command::TurnOffUnitSpell { player, .. }
            | Command::MoveItem { player, .. }
            | Command::CraftItem { player, .. }
            | Command::ScrapItem { player, .. }
            | Command::SellItem { player, .. }
            | Command::AcceptOffer { player, .. }
            | Command::RejectOffer { player, .. }
            | Command::PlaceFortress { player, .. }
            | Command::Resign { player }
            | Command::RazeCity { player, .. }
            | Command::BalanceFarmers { player }
            | Command::Task { player, .. }
            | Command::WalkTasks { player, .. }
            | Command::CheckTasks { player, .. }
            | Command::SetTaxRate { player, .. }
            | Command::SetGrandVizier { player, .. }
            | Command::SetPowerSplit { player, .. }
            | Command::ReleaseUpkeep { player, .. }
            | Command::ReleaseTroops { player, .. }
            | Command::SetResearch { player, .. }
            | Command::CastSpell { player, .. }
            | Command::ResolveCast { player, .. }
            | Command::CancelCast { player }
            | Command::TurnOffSpell { player, .. }
            | Command::TurnOffCitySpell { player, .. }
            | Command::Alchemy { player, .. }
            | Command::SaveLocation { player, .. } => Some(*player),
        }
    }

    pub fn may_command(&self, player: PlayerId, command: &Command) -> bool {
        self.may_command_in(None, player, command)
    }

    pub fn may_command_in(
        &self,
        battle: Option<&crate::battle::Battle>,
        player: PlayerId,
        command: &Command,
    ) -> bool {
        self.command_actor_in(battle, command)
            .is_none_or(|p| p == player)
            && ordered_units(command)
                .iter()
                .all(|&u| self.units().unit_owner(u).is_none_or(|p| p == player))
    }
}

fn ordered_units(command: &Command) -> &[hecs::Entity] {
    match command {
        Command::Anyway(inner) => ordered_units(inner),
        Command::MoveStack { units, .. }
        | Command::GoTo { units, .. }
        | Command::ClearOrders { units }
        | Command::SetStandby { units, .. }
        | Command::EnterSite { units, .. }
        | Command::Purify { units }
        | Command::BuildRoad { units, .. }
        | Command::Meld { units }
        | Command::ShiftPlane { units }
        | Command::EarthGate { units, .. }
        | Command::WalkTasks { units, .. } => units,
        Command::BeginBattle { attackers, .. } | Command::AutoResolve { attackers, .. } => {
            attackers
        }
        Command::Defend { fighters, .. } => fighters,
        _ => &[],
    }
}
