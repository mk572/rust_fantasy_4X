//! Fortress, summoning circle, banishment and return.

use crate::city::economy::{CityRace, Economy};
use crate::city::FoundCityError;
use crate::map::Position;
use crate::player::PlayerId;
use crate::spell::special::SPELL_OF_RETURN;
use crate::wizard::entity::{CapitalRace, Wizard};
use crate::wizard::sheet::WizardMut;
use crate::world::rng::GameRng;
use f4x_def::half_int::HalfInt;

use crate::rules::RaceId;
use crate::world::{Event, World};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FortressError {
    UnknownPlayer,
    NotAllowed,
    Found(FoundCityError),
    NotYourCity,
    WrongState,
    CannotDestroyFortress,
}

impl FortressError {
    pub fn key(self) -> &'static str {
        match self {
            Self::UnknownPlayer => "refuse_map.fortress_error_unknown_player",
            Self::NotAllowed => "refuse_map.fortress_error_not_allowed",
            Self::Found(e) => e.key(),
            Self::NotYourCity => "refuse_map.fortress_error_not_your_city",
            Self::WrongState => "refuse_map.fortress_error_wrong_state",
            Self::CannotDestroyFortress => "refuse_map.fortress_error_cannot_destroy_fortress",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fortress(pub Position);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummonAt(pub Vec<Position>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Banishment {
    pub by: Option<PlayerId>,
}

impl Wizard<'_> {
    pub fn fortress(&self) -> Option<Position> {
        self.component::<Fortress>().map(|f| f.0)
    }

    pub fn summon_at(&self) -> Option<Position> {
        self.summon_circles().first().copied()
    }

    pub fn summon_circles(&self) -> Vec<Position> {
        self.component::<SummonAt>()
            .map(|s| s.0.clone())
            .unwrap_or_default()
    }

    pub fn summon_point(&self) -> Option<Position> {
        self.summon_at().or(self.fortress())
    }

    pub fn is_banished(&self) -> bool {
        self.component::<Banishment>().is_some()
    }

    pub fn banished_by(&self) -> Option<PlayerId> {
        self.component::<Banishment>().and_then(|b| b.by)
    }
}

pub(crate) fn can_place(wizard: &Wizard, defeated: bool) -> Result<(), FortressError> {
    if wizard.fortress().is_some() || wizard.is_banished() || defeated {
        return Err(FortressError::NotAllowed);
    }
    Ok(())
}

pub(crate) fn place_at(wizard: &mut WizardMut, pos: Position) {
    wizard.put(Some(Fortress(pos)));
    wizard.put(Some(SummonAt(vec![pos])));
}

pub(crate) fn put_circle(wizard: &mut WizardMut, pos: Position, keep: bool) {
    let mut circles = if keep {
        wizard.view().summon_circles()
    } else {
        Vec::new()
    };
    if !circles.contains(&pos) {
        circles.push(pos);
    }
    wizard.put(Some(SummonAt(circles)));
}

pub(crate) fn move_fortress_to(
    wizard: &mut WizardMut,
    pos: Position,
    keep: bool,
) -> Result<(), FortressError> {
    let view = wizard.view();
    let Some(old) = view.fortress() else {
        return Err(FortressError::WrongState);
    };
    let with_circle = view.summon_circles().contains(&old);
    wizard.put(Some(Fortress(pos)));
    if with_circle {
        put_circle(wizard, pos, keep);
    }
    Ok(())
}

pub(crate) fn return_to(wizard: &mut WizardMut, pos: Position) -> Result<(), FortressError> {
    if !wizard.view().is_banished() {
        return Err(FortressError::WrongState);
    }
    wizard.put::<Banishment>(None);
    place_at(wizard, pos);
    Ok(())
}

fn circle_lost(wizard: &mut WizardMut, pos: Position, falls_back: bool) {
    let view = wizard.view();
    let mut circles = view.summon_circles();
    if !circles.contains(&pos) {
        return;
    }
    circles.retain(|&c| c != pos);
    if circles.is_empty() && falls_back {
        circles.extend(view.fortress().filter(|&f| f != pos));
    }
    wizard.put((!circles.is_empty()).then_some(SummonAt(circles)));
}

pub(crate) fn circle_lost_to_capture(wizard: &mut WizardMut, pos: Position) {
    circle_lost(wizard, pos, true);
}

pub(crate) fn circle_lost_to_destruction(wizard: &mut WizardMut, pos: Position) {
    circle_lost(wizard, pos, true);
}

pub(crate) fn fortress_falls(wizard: &mut WizardMut) {
    wizard.put::<Fortress>(None);
    wizard.put::<SummonAt>(None);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fall {
    Banished,
    Defeated,
    Resigned,
}

pub(crate) fn banish_player(wizard: &mut WizardMut, by: PlayerId) {
    wizard.put(Some(Banishment { by: Some(by) }));
}

pub(crate) fn defeat_player(wizard: &mut WizardMut) {
    wizard.put::<Banishment>(None);
    fortress_falls(wizard);
}

impl Economy<'_> {
    pub fn fortress_city(&self, player: PlayerId) -> Option<hecs::Entity> {
        let pos = self.wizard(player)?.fortress()?;
        self.city_at(pos)
            .filter(|&c| self.city_owner(c) == Some(player))
    }

    pub fn is_fortress_city(&self, city: hecs::Entity) -> bool {
        self.city_owner(city)
            .is_some_and(|o| self.fortress_city(o) == Some(city))
    }

    pub(crate) fn own_city_pos(
        &self,
        player: PlayerId,
        city: hecs::Entity,
    ) -> Result<Position, FortressError> {
        if self.city_owner(city) != Some(player) {
            return Err(FortressError::NotYourCity);
        }
        self.ecs
            .get::<&Position>(city)
            .map(|p| *p)
            .map_err(|_| FortressError::NotYourCity)
    }

    pub(crate) fn city_count(&self, player: PlayerId) -> usize {
        let Some(entity) = crate::player::find_entity(self.ecs, player) else {
            return 0;
        };
        self.city_rows()
            .iter()
            .filter(|row| row.owner == entity)
            .count()
    }
}

impl World {
    pub fn summon_point(&self, player: PlayerId) -> Option<Position> {
        match self.wizard(player) {
            Some(w) => w.summon_point(),
            None => self.seat_of(player),
        }
    }

    pub fn summon_circles(&self, player: PlayerId) -> Vec<Position> {
        self.wizard(player)
            .map(|w| w.summon_circles())
            .unwrap_or_default()
    }

    pub fn has_several_circles(&self, player: PlayerId) -> bool {
        self.summon_circles(player).len() > 1
    }

    pub fn circle_in(&self, player: PlayerId, city: hecs::Entity) -> Option<Position> {
        let at = self.economy().own_city_pos(player, city).ok()?;
        self.summon_circles(player).contains(&at).then_some(at)
    }

    pub fn seat_of(&self, player: PlayerId) -> Option<Position> {
        self.economy()
            .cities()
            .into_iter()
            .filter(|(_, c, _)| c.owner == player)
            .max_by_key(|&(e, ..)| {
                (
                    self.economy().citizens(e),
                    std::cmp::Reverse(self.units().serial_of(e)),
                )
            })
            .and_then(|(e, ..)| self.ecs.get::<&Position>(e).ok().map(|p| *p))
    }

    pub fn place_fortress(
        &mut self,
        player: PlayerId,
        pos: Position,
        name: String,
        race: Option<RaceId>,
        population: u32,
    ) -> Result<Vec<Event>, FortressError> {
        can_place(
            &self.wizard(player).ok_or(FortressError::UnknownPlayer)?,
            self.player(player).is_some_and(|p| p.is_defeated()),
        )?;
        self.can_found_city(pos).map_err(FortressError::Found)?;
        let city = self.found_city(crate::city::growth::Founding::bare(
            player, pos, name, race, population,
        ));
        if let Some(mut w) = self.wizard_mut(player) {
            place_at(&mut w, pos);
        }
        self.wizard_set(player, CapitalRace(race));
        Ok(vec![
            Event::CityFounded { city, pos },
            Event::FortressPlaced { player, pos },
        ])
    }

    pub fn move_fortress(
        &mut self,
        player: PlayerId,
        city: hecs::Entity,
    ) -> Result<Vec<Event>, FortressError> {
        let pos = self.economy().own_city_pos(player, city)?;
        let keep = self.settings.rules.multiple_summoning_circles;
        let race = self.economy().city_race(city);
        match self.wizard_mut(player) {
            Some(mut w) => move_fortress_to(&mut w, pos, keep)?,
            None => return Err(FortressError::WrongState),
        }
        if race.is_some() {
            self.wizard_set(player, CapitalRace(race));
        }
        Ok(vec![Event::FortressMoved { player, pos }])
    }

    pub fn move_summoning_circle(
        &mut self,
        player: PlayerId,
        city: hecs::Entity,
    ) -> Result<Vec<Event>, FortressError> {
        let pos = self.economy().own_city_pos(player, city)?;
        let keep = self.settings.rules.multiple_summoning_circles;
        if let Some(mut w) = self.wizard_mut(player) {
            put_circle(&mut w, pos, keep);
        }
        Ok(vec![Event::SummoningCircleMoved { player, pos }])
    }

    pub fn return_to_fortress(
        &mut self,
        player: PlayerId,
        city: hecs::Entity,
    ) -> Result<Vec<Event>, FortressError> {
        let pos = self.economy().own_city_pos(player, city)?;
        let race = self.ecs.get::<&CityRace>(city).ok().map(|r| r.0);
        match self.wizard_mut(player) {
            Some(mut w) => return_to(&mut w, pos)?,
            None => return Err(FortressError::WrongState),
        }
        if race.is_some() {
            self.wizard_set(player, CapitalRace(race));
        }
        Ok(vec![Event::WizardReturned { player, pos }])
    }

    pub fn capture_city(
        &mut self,
        city: hecs::Entity,
        winner: PlayerId,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let Some(loser) = self.economy().city_owner(city) else {
            return Vec::new();
        };
        if loser == winner {
            return Vec::new();
        }
        let was_fortress = self.economy().is_fortress_city(city);
        let pos = self.ecs.get::<&Position>(city).map(|p| *p).ok();
        self.set_owner(city, winner);
        for (spell, caster) in self.spells().city_enchantments(city) {
            if caster == loser {
                self.remove_city_enchantment(city, spell, caster);
            }
        }
        if self.is_neutral_player(loser) {
            self.strip::<crate::city::autobuild::AutoBuild>(city);
        }
        let mut events = vec![Event::CityCaptured {
            city,
            from: loser,
            to: winner,
        }];
        if let (Some(pos), Some(mut w)) = (pos, self.wizard_mut(loser)) {
            circle_lost_to_capture(&mut w, pos);
        }
        self.city_lost_relations(loser);
        if was_fortress {
            events.extend(self.banish(loser, winner, rng));
        } else if self.is_wizard(loser) && self.economy().city_count(loser) == 0 {
            events.extend(self.defeat(loser, winner, Fall::Defeated, rng));
        }
        events
    }

    fn take_spoils(
        &mut self,
        loser: PlayerId,
        winner: PlayerId,
        fall: Fall,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        if fall != Fall::Resigned {
            self.add_fame(winner, self.content.rules.config.renown.fortress_prize_fame);
        }
        if self.settings.rules.defeat_loot {
            let (gold, mana) =
                self.treasury_mut(loser)
                    .map_or((HalfInt::ZERO, HalfInt::ZERO), |t| {
                        let gold = match fall {
                            Fall::Banished => HalfInt::ZERO,
                            Fall::Defeated | Fall::Resigned => t.take_half_gold(),
                        };
                        (gold, t.take_half_mana())
                    });
            if let Some(t) = self.treasury_mut(winner) {
                t.gold += gold;
                t.mana += mana;
            }
        }
        let mut events = self.conquest_spells(winner, loser, rng);
        if fall != Fall::Resigned {
            events.extend(self.take_book(winner, loser, rng));
        }
        events
    }

    fn conquest_spells(
        &mut self,
        winner: PlayerId,
        loser: PlayerId,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        if winner == loser || self.wizard(winner).is_none() || self.wizard(loser).is_none() {
            return Vec::new();
        }
        let mine = self.wizard(winner).map(|w| w.known()).unwrap_or_default();
        let spells = &self.content.rules.spells;
        let winner_sheet = self.wizard(winner);
        let mut pool: Vec<_> = self
            .wizard(loser)
            .map(|w| w.known())
            .unwrap_or_default()
            .into_iter()
            .filter(|s| !mine.contains(s))
            .filter(|&s| winner_sheet.is_some_and(|w| w.books_allow(spells.get(s))))
            .collect();
        let mut found = Vec::new();
        while found.len() < 2 && !pool.is_empty() {
            let pick = rng.roll(pool.len() as u32) as usize - 1;
            let spell = pool.remove(pick);
            self.learn_spell(winner, spell, rng);
            found.push(spell);
        }
        vec![Event::ConquestSpells {
            winner,
            loser,
            spells: found,
        }]
    }

    fn banish(&mut self, loser: PlayerId, winner: PlayerId, rng: &mut GameRng) -> Vec<Event> {
        let skill = self
            .wizard(loser)
            .map_or(0, |m| m.casting_skill(&self.content.rules))
            + self.hero_casting_skill(loser);
        let mana = self
            .player(loser)
            .map_or(HalfInt::ZERO, |p| p.treasury().mana);
        if let Some(mut w) = self.wizard_mut(loser) {
            fortress_falls(&mut w);
        }
        if self.economy().city_count(loser) == 0
            || skill < self.content.rules.config.wizard.resign_below_skill
            || mana < 1
            || !self.return_open_to(loser)
        {
            return self.defeat(loser, winner, Fall::Defeated, rng);
        }
        self.conquest_relations(winner, loser, false);
        let spell = crate::hook::spell_with_hook(&self.content.rules, SPELL_OF_RETURN);
        let cost = spell.map(|s| self.casting_cost(loser, s, false));
        if let Some(mut w) = self.wizard_mut(loser) {
            w.clear_casting();
            banish_player(&mut w, winner);
        }
        if let Some((spell, cost)) = spell.zip(cost) {
            self.begin_casting(loser, spell, cost);
        }
        let mut events = vec![Event::WizardBanished {
            player: loser,
            by: winner,
        }];
        // 1.50 note 502: no difference between human and computer.
        events.extend(self.take_spoils(loser, winner, Fall::Banished, rng));
        events
    }

    pub(crate) fn resume_return(&mut self, player: PlayerId) {
        let idle = self
            .wizard(player)
            .is_some_and(|w| w.is_banished() && w.casting().is_none());
        if !idle || !self.return_open_to(player) {
            return;
        }
        let Some(spell) = crate::hook::spell_with_hook(&self.content.rules, SPELL_OF_RETURN) else {
            return;
        };
        let cost = self.casting_cost(player, spell, false);
        self.begin_casting(player, spell, cost);
    }

    pub fn resign(
        &mut self,
        player: PlayerId,
        rng: &mut GameRng,
    ) -> Result<Vec<Event>, FortressError> {
        let w = self.wizard(player).ok_or(FortressError::UnknownPlayer)?;
        if !w.is_banished() || self.player(player).is_some_and(|p| p.is_defeated()) {
            return Err(FortressError::WrongState);
        }
        let banished_by = w.banished_by();
        let winner = banished_by
            .filter(|w| self.has_player(*w))
            .or_else(|| self.living_wizards().into_iter().find(|w| *w != player))
            .unwrap_or(player);
        Ok(self.defeat(player, winner, Fall::Resigned, rng))
    }

    fn cities_go_neutral(&mut self, loser: PlayerId) {
        let cities: Vec<_> = self
            .economy()
            .cities()
            .into_iter()
            .filter(|(_, c, _)| c.owner == loser)
            .collect();
        for (city, ..) in cities {
            self.make_city_neutral(city, loser);
        }
    }

    pub(crate) fn make_city_neutral(&mut self, city: hecs::Entity, owner: PlayerId) {
        let Some(pos) = self.ecs.get::<&Position>(city).ok().map(|p| *p) else {
            return;
        };
        let race = self
            .ecs
            .get::<&CityRace>(city)
            .map_or(crate::rules::RaceId::new(0 /* barbarian */), |r| r.0);
        let neutral = self.race_player(race);
        let garrison: Vec<_> = self
            .units()
            .units_at(pos)
            .into_iter()
            .filter(|&u| self.units().unit_owner(u) == Some(owner))
            .collect();
        for u in garrison {
            let normal = self.units().unit_def(u).is_some_and(|d| d.kind.is_normal());
            if normal {
                self.set_owner(u, neutral);
            } else {
                self.remove_unit(u, crate::hero::Fate::Released);
            }
        }
        self.set_owner(city, neutral);
    }

    pub(crate) fn defeat(
        &mut self,
        loser: PlayerId,
        winner: PlayerId,
        fall: Fall,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        if let Some(mut w) = self.wizard_mut(loser) {
            defeat_player(&mut w);
            w.clear_casting();
        }
        if let Some(e) = self.player_entity(loser) {
            self.put(e, crate::player::Defeat { by: Some(winner) });
        }
        self.cities_go_neutral(loser);
        self.aftermath(loser);
        self.conquest_relations(winner, loser, true);
        let mut events = vec![Event::WizardDefeated { player: loser }];
        events.extend(self.take_spoils(loser, winner, fall, rng));
        events
    }

    pub(crate) fn remove_city(&mut self, city: hecs::Entity, rng: &mut GameRng) -> Vec<Event> {
        match self.destroy_city(city, rng) {
            Ok(events) => events,
            Err(FortressError::CannotDestroyFortress) => Vec::new(),
            Err(_) => {
                let pos = self.ecs.get::<&Position>(city).map(|p| *p).ok();
                self.despawn_with_spells(city);
                pos.map(|pos| Event::CityDestroyed { pos })
                    .into_iter()
                    .collect()
            }
        }
    }

    pub fn destroy_city(
        &mut self,
        city: hecs::Entity,
        rng: &mut GameRng,
    ) -> Result<Vec<Event>, FortressError> {
        let owner = self
            .economy()
            .city_owner(city)
            .ok_or(FortressError::NotYourCity)?;
        if self.economy().is_fortress_city(city) {
            self.change_population(city, |p| p.figures = p.figures.max(1));
            return Err(FortressError::CannotDestroyFortress);
        }
        let pos = self
            .ecs
            .get::<&Position>(city)
            .map(|p| *p)
            .map_err(|_| FortressError::NotYourCity)?;
        let just_taken = self
            .ecs
            .get::<&crate::city::conquest::Conquered>(city)
            .is_ok();
        self.despawn_with_spells(city);
        if let Some(mut w) = self.wizard_mut(owner) {
            circle_lost_to_destruction(&mut w, pos);
        }
        if !just_taken {
            self.city_lost_relations(owner);
        }
        let mut events = vec![Event::CityDestroyed { pos }];
        if self.is_wizard(owner) && self.economy().city_count(owner) == 0 {
            events.extend(self.defeat(owner, owner, Fall::Defeated, rng));
        }
        Ok(events)
    }
}
