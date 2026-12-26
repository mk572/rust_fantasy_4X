//! A lasting spell as an entity (`docs/ecs-structure.md` 3.4).

use crate::player::PlayerId;
use crate::rules::SpellId;
use crate::wizard::entity::PlayerLink;
use crate::world::serial::Serial;
use crate::world::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpellCast {
    pub def: SpellId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caster(pub hecs::Entity);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellTarget {
    Global,
    Wizard(hecs::Entity),
    City(hecs::Entity),
    Unit(hecs::Entity),
    Feature(hecs::Entity),
    Battlefield,
}

impl SpellTarget {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sealed;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owed(pub i32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extra(pub i32);

#[derive(Debug, Clone)]
struct Enchanted(Vec<hecs::Entity>);

#[derive(Debug, Clone)]
struct KeepsGlobal(Vec<hecs::Entity>);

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

fn despawn_instance(ecs: &mut hecs::World, instance: hecs::Entity) {
    let target = ecs.get::<&SpellTarget>(instance).ok().map(|t| *t);
    let caster = ecs.get::<&Caster>(instance).ok().map(|c| c.0);
    crate::world::despawn_in(ecs, instance);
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

#[derive(Clone, Copy)]
pub struct Spells<'a> {
    ecs: &'a hecs::World,
}

impl<'a> Spells<'a> {
    pub(crate) fn new(ecs: &'a hecs::World) -> Self {
        Self { ecs }
    }

    pub fn all(&self) -> Vec<hecs::Entity> {
        self.matching(|_, _, _| true)
    }

    pub fn on(&self, target: SpellTarget) -> Vec<hecs::Entity> {
        let mut found = match self.listed(target) {
            Some(mut list) => {
                list.sort_by_key(|&i| self.ecs.get::<&Serial>(i).ok().map(|s| *s));
                list
            }
            None => self.matching(|_, _, t| t == target),
        };
        if let Some(e) = target.entity().filter(|&e| crate::unit::bare::watching(e)) {
            found.retain(|&i| {
                self.def(i)
                    .is_none_or(|d| !crate::unit::bare::spell_hidden(e, d))
            });
        }
        found
    }

    fn listed(&self, target: SpellTarget) -> Option<Vec<hecs::Entity>> {
        let e = target.entity()?;
        match self.ecs.get::<&Enchanted>(e) {
            Ok(list) => Some(list.0.clone()),
            Err(hecs::ComponentError::NoSuchEntity) => None,
            Err(_) => Some(Vec::new()),
        }
    }

    pub fn of_caster(&self, caster: hecs::Entity) -> Vec<hecs::Entity> {
        self.matching(|_, c, _| c == caster)
    }

    pub fn city_enchantments(&self, city: hecs::Entity) -> Vec<(SpellId, PlayerId)> {
        self.enchantments_on(SpellTarget::City(city))
    }

    pub fn unit_enchantments(&self, unit: hecs::Entity) -> Vec<(SpellId, PlayerId)> {
        self.enchantments_on(SpellTarget::Unit(unit))
    }

    pub fn unit_has(&self, unit: hecs::Entity, spell: SpellId) -> bool {
        self.has(SpellTarget::Unit(unit), spell)
    }

    pub fn is_sealed(&self, instance: hecs::Entity) -> bool {
        self.ecs.satisfies::<&Sealed>(instance)
    }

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

    pub fn caster_player(&self, instance: hecs::Entity) -> Option<PlayerId> {
        let wizard = self.caster(instance)?;
        // Nature has no wizard: its spells hang on the player itself.
        let player = (self.ecs.get::<&PlayerLink>(wizard)).map_or(wizard, |link| link.0);
        crate::player::id_of(self.ecs, player)
    }

    pub fn cast_of(&self, caster: hecs::Entity) -> Option<hecs::Entity> {
        self.ecs
            .query::<(hecs::Entity, (&Owed, &Caster))>()
            .iter()
            .find(|(_, (_, c))| c.0 == caster)
            .map(|(e, _)| e)
    }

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

    pub fn any_global_of(&self, caster: hecs::Entity, wanted: impl Fn(SpellId) -> bool) -> bool {
        let Ok(list) = self.ecs.get::<&KeepsGlobal>(caster) else {
            return false;
        };
        list.0
            .iter()
            .any(|&i| self.ecs.get::<&SpellCast>(i).is_ok_and(|c| wanted(c.def)))
    }

    pub fn of_def(&self, def: SpellId) -> Vec<hecs::Entity> {
        self.matching(|d, _, _| d == def)
    }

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

    pub fn def(&self, instance: hecs::Entity) -> Option<SpellId> {
        Some(self.ecs.get::<&SpellCast>(instance).ok()?.def)
    }

    pub fn caster(&self, instance: hecs::Entity) -> Option<hecs::Entity> {
        Some(self.ecs.get::<&Caster>(instance).ok()?.0)
    }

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
    pub fn spells(&self) -> Spells<'_> {
        Spells::new(&self.ecs)
    }

    pub(crate) fn spawn_spell(
        &mut self,
        def: SpellId,
        caster: hecs::Entity,
        target: SpellTarget,
    ) -> hecs::Entity {
        let serial = self.take_serial();
        spawn_instance(&mut self.ecs, def, caster, target, serial)
    }

    pub(crate) fn add_city_enchantment(
        &mut self,
        city: hecs::Entity,
        spell: SpellId,
        caster: PlayerId,
    ) {
        self.add_enchantment(SpellTarget::City(city), spell, caster);
    }

    pub(crate) fn remove_city_enchantment(
        &mut self,
        city: hecs::Entity,
        spell: SpellId,
        caster: PlayerId,
    ) {
        self.remove_enchantment(SpellTarget::City(city), spell, caster);
    }

    pub(crate) fn add_unit_enchantment(
        &mut self,
        unit: hecs::Entity,
        spell: SpellId,
        caster: PlayerId,
    ) {
        self.add_enchantment(SpellTarget::Unit(unit), spell, caster);
    }

    pub(crate) fn remove_unit_enchantment(
        &mut self,
        unit: hecs::Entity,
        spell: SpellId,
        caster: PlayerId,
    ) {
        self.remove_enchantment(SpellTarget::Unit(unit), spell, caster);
    }

    pub(crate) fn seals_enchantments(&self, player: PlayerId) -> bool {
        self.wizard(player).is_some_and(|w| {
            w.stat(
                &self.content.rules,
                crate::rules::Stat::SealsEnchantments,
                0,
            ) > 0
        })
    }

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
        let Some(wizard) = self.spell_holder(caster) else {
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

    /// Who can keep a spell: a wizard, and nature (the owner of the monsters) for what a climate does.
    pub(crate) fn spell_holder(&self, caster: PlayerId) -> Option<hecs::Entity> {
        if caster == crate::player::MONSTERS {
            return self.player_entity(caster);
        }
        self.wizard(caster).map(|w| w.entity())
    }

    pub(crate) fn remove_enchantment(
        &mut self,
        target: SpellTarget,
        spell: SpellId,
        caster: PlayerId,
    ) {
        remove_on(&mut self.ecs, target, |s, c| s == spell && c == caster);
        if target == SpellTarget::Global {
            self.hover_after(caster, spell);
        }
    }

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

    pub(crate) fn begin_casting(&mut self, player: PlayerId, spell: SpellId, owed: i32) {
        self.begin_casting_with(player, spell, owed, 0);
    }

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

    pub(crate) fn cast_extra(&self, player: PlayerId) -> i32 {
        let Some(wizard) = self.wizard(player).map(|w| w.entity()) else {
            return 0;
        };
        let Some(cast) = self.spells().cast_of(wizard) else {
            return 0;
        };
        self.ecs.get::<&Extra>(cast).map_or(0, |e| e.0)
    }

    pub(crate) fn despawn_spell(&mut self, instance: hecs::Entity) {
        let spells = self.spells();
        let global = spells.target(instance) == Some(SpellTarget::Global);
        let ended = (spells.caster_player(instance).zip(spells.def(instance))).filter(|_| global);
        despawn_instance(&mut self.ecs, instance);
        if let Some((caster, spell)) = ended {
            self.hover_after(caster, spell);
        }
    }

    pub(crate) fn despawn_with_spells(&mut self, entity: hecs::Entity) {
        self.despawn_spells_on(entity);
        crate::unit::ledger::strike(&self.ecs, entity);
        if let Some(at) = self.units().unit_position(entity) {
            self.occupancy.removed(entity, at);
            self.city_index.razed(entity, at);
        }
        crate::world::despawn_in(&mut self.ecs, entity);
    }

    pub(crate) fn despawn_spells_on(&mut self, entity: hecs::Entity) {
        for instance in self.spells().all() {
            if self.spells().target(instance).and_then(SpellTarget::entity) == Some(entity) {
                self.despawn_spell(instance);
            }
        }
    }

    pub(crate) fn despawn_spells_of(&mut self, caster: hecs::Entity) {
        for instance in self.spells().of_caster(caster) {
            self.despawn_spell(instance);
        }
    }
}
