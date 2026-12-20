//! The spell instance: a spell cast that lasts, as an entity (`docs/ecs-structure.md` section 3.4).
//!
//! An instant spell does its work and leaves nothing behind. A spell that lasts (an enchantment,
//! a cast in progress) is an entity with [`SpellCast`], [`Caster`], [`SpellTarget`] and a
//! [`Serial`], made by [`World::spawn_spell`]. It has no timer: a spell of the game is either instant
//! or lasts until it is dispelled or its caster loses it (`SpellDef::duration`). It goes when it
//! is dispelled or cancelled ([`World::despawn_spell`]), when its target goes
//! ([`World::despawn_with_spells`], used wherever a unit, city or feature is removed) and when its
//! caster is defeated ([`World::despawn_spells_of`]). Queries come back oldest first, so that
//! anything the player or the AI can see happens in a fixed order.
//!
//! Tests: `tests/it/c9_spell.rs` (a lasting spell takes hold, is turned off, dispelled, given up) and the save
//! round trips of `tests/it/c4_persist.rs`.

use crate::player::PlayerId;
use crate::rules::SpellId;
use crate::wizard::entity::PlayerLink;
use crate::world::serial::Serial;
use crate::world::World;

/// Which spell this is: its definition in `crates/f4x-def/content/spells.ron`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpellCast {
    pub def: SpellId,
}

/// The wizard entity that cast the spell and pays for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caster(pub hecs::Entity);

/// What the spell is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellTarget {
    /// The whole world (Evil Omens and the other global enchantments).
    Global,
    Wizard(hecs::Entity),
    City(hecs::Entity),
    Unit(hecs::Entity),
    Feature(hecs::Entity),
    /// The battle being fought; the instance is in the battle's own world.
    Battlefield,
}

impl SpellTarget {
    /// The entity the spell is on, for the targets that are entities.
    pub fn entity(self) -> Option<hecs::Entity> {
        match self {
            SpellTarget::Wizard(e)
            | SpellTarget::City(e)
            | SpellTarget::Unit(e)
            | SpellTarget::Feature(e) => Some(e),
            SpellTarget::Global | SpellTarget::Battlefield => None,
        }
    }
}

/// On a unit enchantment that was made permanent (`SpellDef::sealable`, `Stat::SealsEnchantments`):
/// it costs no upkeep and no dispel reaches it. It goes with its unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sealed;

/// On a cast in progress: the mana still owed. A cast in progress is an instance of this kind,
/// targeted at its caster, until it is paid and resolved; it is no enchantment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owed(pub i32);

/// On a cast in progress: the mana put into it beyond its cost (`Command::CastSpell::extra`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extra(pub i32);

/// On an entity (a unit, city, wizard or feature) that has an instance on it: the instances, in
/// the order they were made. It spares a query over the world, which is the most common question
/// asked (every stat of a unit asks it, and so does every city's economy). Kept by
/// [`spawn_instance`] and [`despawn_instance`], the only places that make or end an instance, and
/// taken off when the last instance goes.
#[derive(Debug, Clone)]
struct Enchanted(Vec<hecs::Entity>);

/// On a wizard that keeps a spell going on the whole world: the same list for the globals.
#[derive(Debug, Clone)]
struct KeepsGlobal(Vec<hecs::Entity>);

/// A new instance in `ecs`, with the markers that go with it.
pub(crate) fn spawn_instance(
    ecs: &mut hecs::World,
    def: SpellId,
    caster: hecs::Entity,
    target: SpellTarget,
    serial: Serial,
) -> hecs::Entity {
    let instance = ecs.spawn((SpellCast { def }, Caster(caster), target, serial));
    if target == SpellTarget::Global {
        let listed = match ecs.get::<&mut KeepsGlobal>(caster) {
            Ok(mut list) => {
                list.0.push(instance);
                true
            }
            Err(_) => false,
        };
        if !listed {
            crate::world::put_in(ecs, caster, KeepsGlobal(vec![instance]));
        }
    }
    if let Some(e) = target.entity() {
        let listed = match ecs.get::<&mut Enchanted>(e) {
            Ok(mut list) => {
                list.0.push(instance);
                true
            }
            Err(_) => false,
        };
        if !listed {
            crate::world::put_in(ecs, e, Enchanted(vec![instance]));
        }
    }
    instance
}

/// Remove one instance, and the markers it was the last reason for.
fn despawn_instance(ecs: &mut hecs::World, instance: hecs::Entity) {
    let target = ecs.get::<&SpellTarget>(instance).ok().map(|t| *t);
    let caster = ecs.get::<&Caster>(instance).ok().map(|c| c.0);
    let _ = ecs.despawn(instance);
    if let (Some(SpellTarget::Global), Some(c)) = (target, caster) {
        let emptied = ecs.get::<&mut KeepsGlobal>(c).is_ok_and(|mut list| {
            list.0.retain(|&i| i != instance);
            list.0.is_empty()
        });
        if emptied {
            crate::world::strip_in::<KeepsGlobal>(ecs, c);
        }
    }
    if let Some(e) = target.and_then(SpellTarget::entity) {
        let emptied = ecs.get::<&mut Enchanted>(e).is_ok_and(|mut list| {
            list.0.retain(|&i| i != instance);
            list.0.is_empty()
        });
        if emptied {
            crate::world::strip_in::<Enchanted>(ecs, e);
        }
    }
}

/// A read handle on the spell instances of a world.
#[derive(Clone, Copy)]
pub struct Spells<'a> {
    ecs: &'a hecs::World,
}

impl<'a> Spells<'a> {
    pub(crate) fn new(ecs: &'a hecs::World) -> Self {
        Self { ecs }
    }

    /// Every spell instance, oldest first.
    pub fn all(&self) -> Vec<hecs::Entity> {
        self.matching(|_, _, _| true)
    }

    /// The instances on a target, oldest first.
    pub fn on(&self, target: SpellTarget) -> Vec<hecs::Entity> {
        let mut found = match self.listed(target) {
            Some(mut list) => {
                list.sort_by_key(|&i| self.ecs.get::<&Serial>(i).ok().map(|s| *s));
                list
            }
            None => self.matching(|_, _, t| t == target),
        };
        // A lens (`unit::bare`) may hide some of a unit's lasting spells.
        if let Some(e) = target.entity().filter(|&e| crate::unit::bare::watching(e)) {
            found.retain(|&i| {
                self.def(i)
                    .is_none_or(|d| !crate::unit::bare::spell_hidden(e, d))
            });
        }
        found
    }

    /// The instances an entity's list holds: empty for an entity that has none, `None` for a
    /// target that is no entity or is gone (the query decides).
    fn listed(&self, target: SpellTarget) -> Option<Vec<hecs::Entity>> {
        let e = target.entity()?;
        match self.ecs.get::<&Enchanted>(e) {
            Ok(list) => Some(list.0.clone()),
            Err(hecs::ComponentError::NoSuchEntity) => None,
            Err(_) => Some(Vec::new()),
        }
    }

    /// The instances a wizard cast, oldest first.
    pub fn of_caster(&self, caster: hecs::Entity) -> Vec<hecs::Entity> {
        self.matching(|_, c, _| c == caster)
    }

    /// The enchantments on a city with the player who cast each, oldest first.
    pub fn city_enchantments(&self, city: hecs::Entity) -> Vec<(SpellId, PlayerId)> {
        self.enchantments_on(SpellTarget::City(city))
    }

    /// The enchantments on a unit with the player who cast each, oldest first.
    pub fn unit_enchantments(&self, unit: hecs::Entity) -> Vec<(SpellId, PlayerId)> {
        self.enchantments_on(SpellTarget::Unit(unit))
    }

    /// Is the spell on the unit, whoever cast it?
    pub fn unit_has(&self, unit: hecs::Entity, spell: SpellId) -> bool {
        self.has(SpellTarget::Unit(unit), spell)
    }

    /// Is the instance permanent ([`Sealed`])?
    pub fn is_sealed(&self, instance: hecs::Entity) -> bool {
        self.ecs.satisfies::<&Sealed>(instance)
    }

    /// [`Spells::enchantments_on`] without the permanent ones: what a dispel can meet.
    pub fn dispellable_on(&self, target: SpellTarget) -> Vec<(SpellId, PlayerId)> {
        self.on(target)
            .into_iter()
            .filter(|&i| !self.is_sealed(i))
            .filter_map(|i| Some((self.def(i)?, self.caster_player(i)?)))
            .collect()
    }

    pub fn enchantments_on(&self, target: SpellTarget) -> Vec<(SpellId, PlayerId)> {
        self.on(target)
            .into_iter()
            .filter_map(|i| Some((self.def(i)?, self.caster_player(i)?)))
            .collect()
    }

    /// The player behind the wizard that cast an instance.
    pub fn caster_player(&self, instance: hecs::Entity) -> Option<PlayerId> {
        let wizard = self.caster(instance)?;
        let player = self.ecs.get::<&PlayerLink>(wizard).ok()?.0;
        crate::player::id_of(self.ecs, player)
    }

    /// The cast a wizard is paying for, if any.
    pub fn cast_of(&self, caster: hecs::Entity) -> Option<hecs::Entity> {
        self.ecs
            .query::<(hecs::Entity, (&Owed, &Caster))>()
            .iter()
            .find(|(_, (_, c))| c.0 == caster)
            .map(|(e, _)| e)
    }

    /// The lasting spells a wizard keeps going on the whole world, oldest first.
    pub fn globals_of(&self, caster: hecs::Entity) -> Vec<hecs::Entity> {
        let Ok(list) = self.ecs.get::<&KeepsGlobal>(caster) else {
            return Vec::new();
        };
        let mut found: Vec<(Serial, hecs::Entity)> = list
            .0
            .iter()
            .filter_map(|&i| Some((*self.ecs.get::<&Serial>(i).ok()?, i)))
            .collect();
        found.sort();
        found.into_iter().map(|(_, e)| e).collect()
    }

    /// Does the wizard keep a global spell going for which `wanted` holds? (No list built, no sort.)
    pub fn any_global_of(&self, caster: hecs::Entity, wanted: impl Fn(SpellId) -> bool) -> bool {
        let Ok(list) = self.ecs.get::<&KeepsGlobal>(caster) else {
            return false;
        };
        list.0
            .iter()
            .any(|&i| self.ecs.get::<&SpellCast>(i).is_ok_and(|c| wanted(c.def)))
    }

    /// The instances of one spell, oldest first.
    pub fn of_def(&self, def: SpellId) -> Vec<hecs::Entity> {
        self.matching(|d, _, _| d == def)
    }

    /// Is the spell on the target (whoever cast it)?
    pub fn has(&self, target: SpellTarget, def: SpellId) -> bool {
        if target
            .entity()
            .is_some_and(|e| crate::unit::bare::spell_hidden(e, def))
        {
            return false;
        }
        if let Some(list) = self.listed(target) {
            return list
                .iter()
                .any(|&i| self.ecs.get::<&SpellCast>(i).is_ok_and(|c| c.def == def));
        }
        self.ecs
            .query::<(hecs::Entity, (&SpellCast, &SpellTarget))>()
            .iter()
            .any(|(_, (cast, t))| cast.def == def && *t == target)
    }

    /// The spell an instance is of.
    pub fn def(&self, instance: hecs::Entity) -> Option<SpellId> {
        Some(self.ecs.get::<&SpellCast>(instance).ok()?.def)
    }

    /// The wizard that cast an instance.
    pub fn caster(&self, instance: hecs::Entity) -> Option<hecs::Entity> {
        Some(self.ecs.get::<&Caster>(instance).ok()?.0)
    }

    /// What an instance is on.
    pub fn target(&self, instance: hecs::Entity) -> Option<SpellTarget> {
        self.ecs.get::<&SpellTarget>(instance).ok().map(|t| *t)
    }

    fn matching(
        &self,
        keep: impl Fn(SpellId, hecs::Entity, SpellTarget) -> bool,
    ) -> Vec<hecs::Entity> {
        let mut found: Vec<(Serial, hecs::Entity)> = self
            .ecs
            .query::<(hecs::Entity, (&SpellCast, &Caster, &SpellTarget, &Serial))>()
            .iter()
            .filter(|(_, (cast, caster, target, _))| keep(cast.def, caster.0, **target))
            .map(|(e, (.., serial))| (*serial, e))
            .collect();
        found.sort();
        found.into_iter().map(|(_, e)| e).collect()
    }
}

/// Remove from `ecs` the instances on `target` that `gone` picks, by spell and by the player who
/// cast it. For code that has the world and not the game.
pub(crate) fn remove_on(
    ecs: &mut hecs::World,
    target: SpellTarget,
    gone: impl Fn(SpellId, PlayerId) -> bool,
) {
    let spells = Spells::new(ecs);
    let doomed: Vec<hecs::Entity> = spells
        .on(target)
        .into_iter()
        .filter(|&i| {
            matches!((spells.def(i), spells.caster_player(i)), (Some(s), Some(c)) if gone(s, c))
        })
        .collect();
    for instance in doomed {
        despawn_instance(ecs, instance);
    }
}

/// Take instances off the list of the entity they are on, or put them back (the instances stay in
/// the world): for a look at the entity as if the spell were off.
pub(crate) fn set_listed(
    ecs: &mut hecs::World,
    entity: hecs::Entity,
    instances: &[hecs::Entity],
    listed: bool,
) {
    if let Ok(mut list) = ecs.get::<&mut Enchanted>(entity) {
        list.0.retain(|i| !instances.contains(i));
        if listed {
            list.0.extend_from_slice(instances);
        }
        return;
    }
    if listed {
        crate::world::put_in(ecs, entity, Enchanted(instances.to_vec()));
    }
}

impl World {
    /// The spell instances of the game.
    pub fn spells(&self) -> Spells<'_> {
        Spells::new(&self.ecs)
    }

    /// Cast a lasting spell: a new instance on `target`, paid for by the wizard `caster`.
    pub(crate) fn spawn_spell(
        &mut self,
        def: SpellId,
        caster: hecs::Entity,
        target: SpellTarget,
    ) -> hecs::Entity {
        let serial = self.take_serial();
        spawn_instance(&mut self.ecs, def, caster, target, serial)
    }

    /// A lasting spell of `caster` is put on a city; a wizard has each spell on a city once.
    pub(crate) fn add_city_enchantment(
        &mut self,
        city: hecs::Entity,
        spell: SpellId,
        caster: PlayerId,
    ) {
        self.add_enchantment(SpellTarget::City(city), spell, caster);
    }

    /// `caster`'s `spell` on a city ends (turned off, dispelled, or not paid for).
    pub(crate) fn remove_city_enchantment(
        &mut self,
        city: hecs::Entity,
        spell: SpellId,
        caster: PlayerId,
    ) {
        self.remove_enchantment(SpellTarget::City(city), spell, caster);
    }

    /// A lasting spell of `caster` is put on a unit; a wizard has each spell on a unit once.
    pub(crate) fn add_unit_enchantment(
        &mut self,
        unit: hecs::Entity,
        spell: SpellId,
        caster: PlayerId,
    ) {
        self.add_enchantment(SpellTarget::Unit(unit), spell, caster);
    }

    /// `caster`'s `spell` on a unit ends (turned off, dispelled, or not paid for).
    pub(crate) fn remove_unit_enchantment(
        &mut self,
        unit: hecs::Entity,
        spell: SpellId,
        caster: PlayerId,
    ) {
        self.remove_enchantment(SpellTarget::Unit(unit), spell, caster);
    }

    /// Does the wizard's every unit enchantment of a `sealable` kind stay for good (Tattoo Magic)?
    pub(crate) fn seals_enchantments(&self, player: PlayerId) -> bool {
        self.wizard(player).is_some_and(|w| {
            w.stat(
                &self.content.rules,
                crate::rules::Stat::SealsEnchantments,
                0,
            ) > 0
        })
    }

    /// Make `caster`'s `spell` on a unit permanent: no upkeep, no dispel.
    pub(crate) fn seal_unit_enchantment(
        &mut self,
        unit: hecs::Entity,
        spell: SpellId,
        caster: PlayerId,
    ) {
        let spells = self.spells();
        let held = spells
            .on(SpellTarget::Unit(unit))
            .into_iter()
            .find(|&i| spells.def(i) == Some(spell) && spells.caster_player(i) == Some(caster));
        if let Some(instance) = held {
            self.put(instance, Sealed);
        }
    }

    pub(crate) fn add_enchantment(
        &mut self,
        target: SpellTarget,
        spell: SpellId,
        caster: PlayerId,
    ) {
        let Some(wizard) = self.wizard(caster).map(|w| w.entity()) else {
            return;
        };
        if self
            .spells()
            .enchantments_on(target)
            .contains(&(spell, caster))
        {
            return;
        }
        self.spawn_spell(spell, wizard, target);
    }

    pub(crate) fn remove_enchantment(
        &mut self,
        target: SpellTarget,
        spell: SpellId,
        caster: PlayerId,
    ) {
        remove_on(&mut self.ecs, target, |s, c| s == spell && c == caster);
    }

    /// A wizard turns off one of their own spells on a target. False if it is not there.
    pub(crate) fn turn_off_enchantment(
        &mut self,
        target: SpellTarget,
        player: PlayerId,
        spell: SpellId,
    ) -> bool {
        if !self
            .spells()
            .enchantments_on(target)
            .contains(&(spell, player))
        {
            return false;
        }
        self.remove_enchantment(target, spell, player);
        true
    }

    /// A wizard begins paying `owed` mana for `spell` over turns.
    pub(crate) fn begin_casting(&mut self, player: PlayerId, spell: SpellId, owed: i32) {
        self.begin_casting_with(player, spell, owed, 0);
    }

    /// `begin_casting` for a spell with `extra` mana put into it.
    pub(crate) fn begin_casting_with(
        &mut self,
        player: PlayerId,
        spell: SpellId,
        owed: i32,
        extra: i32,
    ) {
        let Some(wizard) = self.wizard(player).map(|w| w.entity()) else {
            return;
        };
        let cast = self.spawn_spell(spell, wizard, SpellTarget::Wizard(wizard));
        self.put(cast, Owed(owed));
        if extra > 0 {
            self.put(cast, Extra(extra));
        }
    }

    /// The extra mana in the cast a wizard is paying for (zero when there is none).
    pub(crate) fn cast_extra(&self, player: PlayerId) -> i32 {
        let Some(wizard) = self.wizard(player).map(|w| w.entity()) else {
            return 0;
        };
        let Some(cast) = self.spells().cast_of(wizard) else {
            return 0;
        };
        self.ecs.get::<&Extra>(cast).map_or(0, |e| e.0)
    }

    /// Remove one instance (dispelled, cancelled, or its effect is over).
    pub(crate) fn despawn_spell(&mut self, instance: hecs::Entity) {
        despawn_instance(&mut self.ecs, instance);
    }

    /// Remove an entity, and with it every spell instance that is on it. Every unit, city and
    /// feature goes through here, so that no instance has a target that is gone and no ledger
    /// lists a unit that is.
    pub(crate) fn despawn_with_spells(&mut self, entity: hecs::Entity) {
        self.despawn_spells_on(entity);
        crate::unit::ledger::strike(&self.ecs, entity);
        if let Some(at) = self.units().unit_position(entity) {
            self.occupancy.removed(entity, at);
            self.city_index.razed(entity, at);
        }
        let _ = self.ecs.despawn(entity);
    }

    /// Remove every spell instance that is on `entity` (a hero's body that died keeps the hero's
    /// entity, but not the spells that were on the body).
    pub(crate) fn despawn_spells_on(&mut self, entity: hecs::Entity) {
        for instance in self.spells().all() {
            if self.spells().target(instance).and_then(SpellTarget::entity) == Some(entity) {
                self.despawn_spell(instance);
            }
        }
    }

    /// Remove every instance a wizard cast (the wizard is defeated).
    pub(crate) fn despawn_spells_of(&mut self, caster: hecs::Entity) {
        for instance in self.spells().of_caster(caster) {
            self.despawn_spell(instance);
        }
    }
}
