//! The wizard entity.

use crate::player::{PlayerId, BANNER_CHOICES};
use crate::rules::RaceId;
use crate::wizard::sheet::{
    self, Books, Candidates, Fame, KnownSpells, Origin, PowerSplit, Research, Retorts, Skill,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Portrait(pub u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Banner(pub u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapitalRace(pub Option<RaceId>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerLink(pub hecs::Entity);

pub(crate) fn player_id_of(ecs: &hecs::World, wizard: hecs::Entity) -> Option<PlayerId> {
    let player = ecs.get::<&PlayerLink>(wizard).ok()?.0;
    ecs.get::<&PlayerId>(player).ok().map(|p| *p)
}

pub(crate) type WizardBundle = (
    Name,
    Portrait,
    Banner,
    CapitalRace,
    PlayerLink,
    Books,
    Retorts,
    Skill,
    PowerSplit,
    Research,
    KnownSpells,
    Candidates,
    Fame,
    Origin,
    sheet::PowerStores,
);

pub fn portrait_of(num: u16) -> u8 {
    u8::try_from(num).unwrap_or(u8::MAX)
}

pub(crate) fn bundle(
    id: PlayerId,
    name: String,
    player: hecs::Entity,
    wizards: &[crate::rules::WizardDef],
) -> WizardBundle {
    let (books, retorts, skill, split, research, spells, candidates, fame, origin, runes) =
        sheet::bundle();
    (
        Name(name),
        Portrait(
            wizards
                .get(usize::from(id.0) % wizards.len().max(1))
                .map_or(0, |w| portrait_of(w.num)),
        ),
        Banner(id.0 % BANNER_CHOICES),
        CapitalRace(None),
        PlayerLink(player),
        books,
        retorts,
        skill,
        split,
        research,
        spells,
        candidates,
        fame,
        origin,
        runes,
    )
}

#[derive(Clone, Copy)]
pub struct Wizard<'a> {
    ecs: &'a hecs::World,
    entity: hecs::Entity,
}

impl<'a> Wizard<'a> {
    pub(crate) fn new(ecs: &'a hecs::World, entity: hecs::Entity) -> Self {
        Self { ecs, entity }
    }

    pub fn entity(&self) -> hecs::Entity {
        self.entity
    }

    pub(crate) fn ecs(&self) -> &'a hecs::World {
        self.ecs
    }

    pub(crate) fn component<T: hecs::Component>(&self) -> Option<hecs::Ref<'a, T>> {
        self.ecs.get::<&T>(self.entity).ok()
    }

    pub fn name(&self) -> String {
        self.ecs
            .get::<&Name>(self.entity)
            .map(|n| n.0.clone())
            .unwrap_or_default()
    }

    pub fn gender(&self) -> f4x_def::text::Gender {
        self.ecs
            .get::<&f4x_def::text::Gender>(self.entity)
            .map_or_else(|_| f4x_def::text::Gender::default(), |g| *g)
    }

    pub fn portrait(&self) -> u8 {
        self.ecs.get::<&Portrait>(self.entity).map_or(0, |p| p.0)
    }

    pub fn banner(&self) -> u8 {
        self.ecs
            .get::<&Banner>(self.entity)
            .map_or(crate::player::NEUTRAL_BANNER, |b| b.0)
    }

    pub fn capital_race(&self) -> Option<RaceId> {
        self.ecs.get::<&CapitalRace>(self.entity).ok()?.0
    }

    pub fn global_instances(&self) -> Vec<(crate::rules::SpellId, crate::world::serial::Serial)> {
        let spells = crate::spell::instance::Spells::new(self.ecs);
        spells
            .globals_of(self.entity)
            .into_iter()
            .filter_map(|i| {
                let serial = *self.ecs.get::<&crate::world::serial::Serial>(i).ok()?;
                Some((spells.def(i)?, serial))
            })
            .collect()
    }

    pub fn any_global(&self, wanted: impl Fn(crate::rules::SpellId) -> bool) -> bool {
        crate::spell::instance::Spells::new(self.ecs).any_global_of(self.entity, wanted)
    }

    pub fn player(&self) -> Option<hecs::Entity> {
        Some(self.ecs.get::<&PlayerLink>(self.entity).ok()?.0)
    }
}

pub fn of_player(ecs: &hecs::World, player: hecs::Entity) -> Option<hecs::Entity> {
    Some(ecs.get::<&crate::player::WizardLink>(player).ok()?.0)
}

pub fn find(ecs: &hecs::World, id: PlayerId) -> Option<Wizard<'_>> {
    let player = crate::player::find_entity(ecs, id)?;
    Some(Wizard::new(ecs, of_player(ecs, player)?))
}

pub fn player_name(ecs: &hecs::World, id: PlayerId) -> String {
    if let Some(w) = find(ecs, id) {
        return w.name();
    }
    ecs.query::<(
        &crate::city::City,
        &crate::player::Owner,
        &crate::world::serial::Serial,
    )>()
    .iter()
    .filter(|(_, o, _)| crate::player::id_of(ecs, o.0) == Some(id))
    .min_by_key(|(_, _, s)| s.0)
    .map(|(c, _, _)| c.name.clone())
    .unwrap_or_default()
}

/// Every wizard with its player, in the order of the players.
pub(crate) fn by_player(ecs: &hecs::World) -> Vec<(PlayerId, Wizard<'_>)> {
    let mut found: Vec<(PlayerId, Wizard<'_>)> = ecs
        .query::<(&PlayerId, &crate::player::WizardLink)>()
        .iter()
        .filter(|(&id, _)| id != crate::player::MONSTERS)
        .map(|(&id, link)| (id, Wizard::new(ecs, link.0)))
        .collect();
    found.sort_by_key(|&(id, _)| id);
    found
}

pub fn all(ecs: &hecs::World) -> Vec<Wizard<'_>> {
    crate::player::ids(ecs)
        .into_iter()
        .filter_map(|id| find(ecs, id))
        .collect()
}
