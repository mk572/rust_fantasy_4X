//! City enchantments whose effects are more than stat changes. Most are read by name
//! from the city's enchantment list where they matter (`city/economy.rs` for unrest, `battle/` for
//! sieges, `turn.rs` for what happens each turn); this file holds the shared lookups and what
//! casting does.
//!
//! - **Wall of Stone** builds City Walls in a friendly city that has none (the original's
//!   `Cast_Wall_Of_Stone`); it is not an enchantment, so nothing can dispel it.
//! - **Evil Presence**: the magic power of the city's religious buildings (shrine, temple,
//!   parthenon, cathedral) is destroyed, unless the city's owner can use death magic.
//! - **Cloud of Shadow**, **Wall of Fire**, **Wall of Darkness**, **Flying Fortress**: read when
//!   a battle starts at the city (`battle/world.rs`).
//! - **Chaos Rift**: see [`World::process_chaos_rifts`].
//!
//! Tests: `tests/it/c9_spell_city.rs`.

use crate::city::economy::{Buildings, Economy};
use crate::city::production::ProductionItem;
use crate::map::Position;
use crate::player::PlayerId;
use crate::rules::damage_type::DamageType;
use crate::rules::Realm;
use crate::rules::SpellId;
use crate::spell::target_error::TargetError;
use crate::world::rng::GameRng;
use crate::world::{Event, World};
use rand::Rng as _;

/// The hook of the city enchantments the engine reads by effect: casting only enchants the city.
/// Its arguments are the [`CityEffect`]s the spell gives; a spell with rules of its own (stat
/// changes) may carry it too.
pub const CITY_EFFECT: &str = "city_effect";

crate::hook::effect_enum! {
    /// The effects the engine reads from the enchantments on a city.
    pub enum CityEffect in CITY_EFFECT;
    GaiasBlessing = "gaias_blessing",
    StreamOfLife = "stream_of_life",
    Pestilence = "pestilence",
    Famine = "famine",
    ChaosRift = "chaos_rift",
    EvilPresence = "evil_presence",
    Consecration = "consecration",
    NaturesEye = "natures_eye",
    DarkRituals = "dark_rituals",
    HeavenlyLight = "heavenly_light",
    CloudOfShadow = "cloud_of_shadow",
    FlyingFortress = "flying_fortress",
    SpellWard = "spell_ward",
    Drought = "drought",
    DarkRitual = "dark_ritual",
    AltarOfPeace = "altar_of_peace",
    UranusBlessing = "uranus_blessing",
}

/// The city effects that change the battles fought at the city (`World::battle_at` reads them).
const IN_BATTLE: &[CityEffect] = &[
    CityEffect::FlyingFortress,
    CityEffect::CloudOfShadow,
    CityEffect::HeavenlyLight,
    CityEffect::SpellWard,
    CityEffect::Consecration,
    CityEffect::UranusBlessing,
];

/// Whether a spell on a city defends it in the battles fought there: a wall (Wall of Stone, of
/// Fire, of Darkness) or an effect the battle reads (Flying Fortress, Cloud of Shadow, Heavenly
/// Light, the wards). For the AI to weigh it by the garrison it guards (task 876).
pub fn defends_in_battle(def: &crate::rules::SpellDef) -> bool {
    def.hook_args(crate::hook::WALL).is_some() || IN_BATTLE.iter().any(|e| e.is_in(def))
}

/// The realms a Spell Ward can be set against.
pub const WARD_REALMS: &[Realm] = crate::rules::BOOK_REALMS;

/// The realms a city has Spell Wards against (the ward spell itself, with its caster and its
/// upkeep, is in the city's enchantments; this says which realms it was set to). Read through
/// [`World::city_wards`], which ignores it once the spell is gone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpellWards(pub Vec<Realm>);

impl World {
    /// Whether the city may be given walls by Wall of Stone: it has none (a city with walls
    /// built or replaced is refused).
    pub fn check_raise_wall_of_stone(&self, city: hecs::Entity) -> Result<(), TargetError> {
        if self
            .economy()
            .city_has_building(city, self.content.rules.config.spell_effects.city_walls)
        {
            return Err(TargetError::Walled);
        }
        Ok(())
    }

    /// Drought on a neutral city: the units defending it walk away.
    pub(crate) fn desert_neutral_garrison(&mut self, city: hecs::Entity) {
        if self.economy().city_owner(city) != Some(crate::player::MONSTERS) {
            return;
        }
        let Ok(at) = self.ecs.get::<&crate::map::Position>(city).map(|p| *p) else {
            return;
        };
        for unit in self.units().units_at(at) {
            self.remove_unit(unit, crate::hero::Fate::Released);
        }
    }

    /// Wall of Stone: the city gets City Walls.
    pub(crate) fn wall_of_stone(&mut self, city: hecs::Entity) -> Vec<Event> {
        let walls = self.content.rules.config.spell_effects.city_walls;
        if self.check_raise_wall_of_stone(city).is_err() {
            return Vec::new();
        }
        if let Ok(mut b) = self.ecs.get::<&mut Buildings>(city) {
            b.0.push(walls);
        }
        vec![Event::ProductionCompleted {
            city,
            item: ProductionItem::Building(walls),
        }]
    }

    /// Chaos Rift: every turn each unit inside the city sustains five Lightning Bolts of strength 8
    /// (armour piercing, stopped by magic immunity), and there is a 5 percent chance that a
    /// building falls (one that no other building needs). This is the help text's rule.
    /// Mark an outpost a strike has hit, under `strikes_end_outposts`: it is abandoned as its
    /// owner's turn begins. A fortress stays.
    pub(crate) fn mark_struck_outpost(&mut self, city: hecs::Entity) {
        if self
            .content
            .rules
            .config
            .spell_effects
            .changes
            .strikes_end_outposts
            && self.city_population(city).figures == 0
            && !self.economy().is_fortress_city(city)
        {
            if let Ok(at) = self.ecs.get::<&Position>(city).map(|p| *p) {
                self.extras.struck_outposts.push(at);
            }
        }
    }

    /// As `player`'s turn begins: struck outposts are abandoned, and Consecration purifies the
    /// land of its cities.
    pub(crate) fn process_city_aftermath(
        &mut self,
        player: PlayerId,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let changes = &self.content.rules.config.spell_effects.changes;
        let (ends, purifies) = (changes.strikes_end_outposts, changes.consecration_purifies);
        let mut events = Vec::new();
        if !ends && !purifies {
            return events;
        }
        let cities: Vec<_> = self
            .economy()
            .cities()
            .into_iter()
            .filter(|(_, c, _)| c.owner == player)
            .map(|(entity, _, at)| (entity, at))
            .collect();
        for (city, at) in cities {
            if let Some(i) = self.extras.struck_outposts.iter().position(|&p| p == at) {
                self.extras.struck_outposts.remove(i);
                events.extend(self.remove_city(city, rng));
                continue;
            }
            if purifies
                && self
                    .economy()
                    .city_has_effect(city, CityEffect::Consecration)
            {
                let area: Vec<_> = self.economy().city_area(at).into_iter().collect();
                for (square, _) in area {
                    events.extend(self.purify_square(square));
                }
            }
        }
        events
    }

    pub(crate) fn process_chaos_rifts(
        &mut self,
        player: crate::player::PlayerId,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        use crate::rules::effects::DamageTraits;
        use f4x_def::rules::attack_nature::AttackNature;
        use f4x_def::rules::realm::Realm;
        use rand::SeedableRng;
        let mut events = Vec::new();
        let rifts: Vec<hecs::Entity> = self
            .economy()
            .cities()
            .into_iter()
            .map(|(city, _, _)| city)
            .filter(|&c| {
                self.economy().city_owner(c) == Some(player)
                    && self.economy().city_has_effect(c, CityEffect::ChaosRift)
            })
            .collect();
        for city in rifts {
            let Ok(at) = self.ecs.get::<&crate::map::Position>(city).map(|p| *p) else {
                continue;
            };
            let traits = DamageTraits {
                armor_piercing: true,
                ..Default::default()
            };
            let nature = AttackNature::magical(Realm::Chaos, &[DamageType::Lightning]);
            let mut local = rand_pcg::Pcg64Mcg::seed_from_u64(rng.next_u64() ^ 0xC4A0);
            let mut units_lost = 0;
            for unit in self.units().units_at(at) {
                for _ in 0..self.content.rules.config.spell_effects.chaos_rift_bolts {
                    if self.spell_hit_overland_unit(
                        unit,
                        self.content.rules.config.spell_effects.chaos_rift_strength,
                        &traits,
                        nature,
                        &mut local,
                    ) {
                        units_lost += 1;
                        break;
                    }
                }
            }
            let mut building = None;
            if rng.roll(100)
                <= self
                    .content
                    .rules
                    .config
                    .spell_effects
                    .chaos_rift_building_percent
            {
                let candidates: Vec<crate::rules::BuildingId> = self
                    .ecs
                    .get::<&Buildings>(city)
                    .map(|b| b.0.clone())
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|&b| self.economy().first_dependant(city, b).is_none())
                    .collect();
                if !candidates.is_empty() {
                    let pick = candidates[rng.roll(candidates.len() as u32) as usize - 1];
                    // The candidates were chosen as destroyable just above.
                    let gone = self.destroy_building(city, pick);
                    debug_assert!(gone.is_ok(), "a chosen building could not fall: {gone:?}");
                    building = gone.ok().map(|()| pick);
                }
            }
            events.push(Event::ChaosRiftStrikes {
                city,
                units_lost,
                building,
            });
        }
        events
    }

    /// Whether a Spell Ward against `realm` can be put on the city: it is one of the five realms
    /// and not warded yet.
    pub fn check_ward(
        &self,
        city: hecs::Entity,
        realm: crate::rules::Realm,
    ) -> Result<(), TargetError> {
        if !WARD_REALMS.contains(&realm) {
            return Err(TargetError::NotWardRealm);
        }
        if self.economy().city_warded_against(city, realm) {
            return Err(TargetError::Warded);
        }
        Ok(())
    }

    /// Whether every realm a Spell Ward can name is warded already.
    pub fn fully_warded(&self, city: hecs::Entity) -> bool {
        WARD_REALMS
            .iter()
            .all(|&r| self.economy().city_warded_against(city, r))
    }

    /// Set a Spell Ward against `realm` on the city. The first ward of a city starts its list
    /// afresh, so wards left over from a spell that was dispelled or lost with the city are gone.
    pub fn add_spell_ward(&mut self, city: hecs::Entity, realm: crate::rules::Realm) {
        let mut wards = self.economy().city_wards(city);
        if !wards.contains(&realm) {
            wards.push(realm);
        }
        self.put(city, SpellWards(wards));
    }

    /// The city whose Spell Ward turns `spell` away when it is cast at `target`: a spell aimed
    /// at an enemy city, or at an enemy unit standing in one, of a realm the city is warded
    /// against (the original's `Apply_Automatic_Spell_Counters`).
    pub(crate) fn ward_turns_away(
        &self,
        player: PlayerId,
        spell: crate::rules::SpellId,
        target: Option<crate::rules::exec::Target>,
    ) -> Option<hecs::Entity> {
        use crate::rules::exec::Target;
        use crate::rules::SpellTarget;
        let def = self.content.rules.spells.get(spell);
        let city = match (def.target, target?) {
            (SpellTarget::EnemyCity, Target::City(c))
                if self.economy().city_owner(c) != Some(player) =>
            {
                c
            }
            (SpellTarget::EnemyUnit, Target::Unit(u)) => {
                let at = self.units().unit_position(u)?;
                self.economy()
                    .city_at(at)
                    .filter(|&c| self.economy().city_owner(c) != Some(player))?
            }
            (SpellTarget::Tile, Target::Tile(at)) if self.is_square_spell(spell) => self
                .economy()
                .city_at(at)
                .filter(|&c| self.economy().city_owner(c) != Some(player))?,
            _ => return None,
        };
        if self
            .content
            .rules
            .config
            .spell_effects
            .changes
            .earthquake_ignores_wards
            && crate::spell::wizard::CityStrike::Earthquake.is_in(def)
        {
            return None;
        }
        self.economy()
            .city_shielded_realms(city)
            .contains(&def.realm)
            .then_some(city)
    }

    /// How many times the city's enchantment `spell` is paid for each turn: a Spell Ward costs
    /// its upkeep for every realm it guards.
    pub(crate) fn upkeep_count(&self, city: hecs::Entity, spell: crate::rules::SpellId) -> i32 {
        if CityEffect::SpellWard.is_in(self.content.rules.spells.get(spell)) {
            (self.economy().city_wards(city).len() as i32).max(1)
        } else {
            1
        }
    }
}

impl Economy<'_> {
    /// Whether the city carries the lasting spell, whoever cast it.
    pub fn city_has_enchantment(&self, city: hecs::Entity, spell: SpellId) -> bool {
        self.city_spells(city).iter().any(|&(s, _)| s == spell)
    }

    /// Whether the city carries an enchantment with this effect, whoever cast it.
    pub fn city_has_effect(&self, city: hecs::Entity, effect: CityEffect) -> bool {
        self.city_spells(city)
            .iter()
            .any(|&(s, _)| effect.is_in(self.content.rules.spells.get(s)))
    }

    /// The enchantment that gives the city this effect, if it has one.
    pub fn held_city_effect(
        &self,
        city: Option<hecs::Entity>,
        effect: CityEffect,
    ) -> Option<SpellId> {
        self.city_spells(city?)
            .iter()
            .map(|&(s, _)| s)
            .find(|&s| effect.is_in(self.content.rules.spells.get(s)))
    }

    /// Whether the city carries a city wall spell (the `wall` hook) of this kind (`"fire"`,
    /// `"darkness"`), whoever cast it.
    pub fn city_has_wall(&self, city: hecs::Entity, kind: &str) -> bool {
        self.city_spells(city).iter().any(|&(s, _)| {
            self.content
                .rules
                .spells
                .get(s)
                .hook_args(crate::hook::WALL)
                .is_some_and(|a| a.iter().any(|x| x == kind))
        })
    }

    /// Evil Presence does nothing to a city whose owner can use death magic.
    pub fn evil_presence_is_wasted_on(&self, city: hecs::Entity) -> bool {
        self.city_owner(city)
            .and_then(|o| self.wizard(o))
            .is_some_and(|m| m.books_in(Realm::Death) > 0)
    }

    /// Whether Evil Presence is destroying the city's religious buildings' power: the spell is
    /// on the city and its owner cannot use death magic.
    pub(crate) fn evil_presence_active(&self, city: hecs::Entity) -> bool {
        self.city_has_effect(city, CityEffect::EvilPresence)
            && !self.evil_presence_is_wasted_on(city)
    }
}

impl Economy<'_> {
    /// The realms the city is warded against.
    pub fn city_wards(&self, city: hecs::Entity) -> Vec<Realm> {
        if !self.city_has_effect(city, CityEffect::SpellWard) {
            return Vec::new();
        }
        self.ecs
            .get::<&SpellWards>(city)
            .map(|w| w.0.clone())
            .unwrap_or_default()
    }

    /// Whether the city is warded against spells of `realm`.
    pub fn city_warded_against(&self, city: hecs::Entity, realm: Realm) -> bool {
        self.city_wards(city).contains(&realm)
    }

    /// The realms whose spells cannot be cast on the city or the units in it: the Spell Ward's,
    /// and death and chaos under Consecration.
    pub fn city_shielded_realms(&self, city: hecs::Entity) -> Vec<Realm> {
        let mut realms = self.city_wards(city);
        if self.city_has_effect(city, CityEffect::Consecration) {
            for &realm in &self.content.rules.config.spell_effects.consecration_realms {
                if !realms.contains(&realm) {
                    realms.push(realm);
                }
            }
        }
        realms
    }

    /// Whether a Spell Ward on the city keeps the unit out: it is a fantastic creature (or a
    /// summoned one) of a realm the city is warded against. The help says "any": the owner's own
    /// creatures too.
    pub fn ward_bars_creature(&self, city: hecs::Entity, unit: hecs::Entity) -> bool {
        use crate::rules::UnitKind;
        if self.content.rules.battle.changes.ward_weakens.is_some() {
            return false;
        }
        let Some(def) = self.units().unit_def(unit) else {
            return false;
        };
        def.kind == UnitKind::Summoned
            && def.realm.is_some_and(|r| self.city_warded_against(city, r))
    }
}
