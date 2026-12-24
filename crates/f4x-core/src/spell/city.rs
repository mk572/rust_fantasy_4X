//! City enchantments that are more than stat changes.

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

pub const CITY_EFFECT: &str = "city_effect";

crate::hook::effect_enum! {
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

const IN_BATTLE: &[CityEffect] = &[
    CityEffect::FlyingFortress,
    CityEffect::CloudOfShadow,
    CityEffect::HeavenlyLight,
    CityEffect::SpellWard,
    CityEffect::Consecration,
    CityEffect::UranusBlessing,
];

pub fn defends_in_battle(def: &crate::rules::SpellDef) -> bool {
    def.hook_args(crate::hook::WALL).is_some() || IN_BATTLE.iter().any(|e| e.is_in(def))
}

pub const WARD_REALMS: &[Realm] = crate::rules::BOOK_REALMS;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpellWards(pub Vec<Realm>);

impl World {
    pub fn check_raise_wall_of_stone(&self, city: hecs::Entity) -> Result<(), TargetError> {
        if self
            .economy()
            .city_has_building(city, self.content.rules.config.spell_effects.city_walls)
        {
            return Err(TargetError::Walled);
        }
        Ok(())
    }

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

    pub fn fully_warded(&self, city: hecs::Entity) -> bool {
        WARD_REALMS
            .iter()
            .all(|&r| self.economy().city_warded_against(city, r))
    }

    pub fn add_spell_ward(&mut self, city: hecs::Entity, realm: crate::rules::Realm) {
        let mut wards = self.economy().city_wards(city);
        if !wards.contains(&realm) {
            wards.push(realm);
        }
        self.put(city, SpellWards(wards));
    }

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

    pub(crate) fn upkeep_count(&self, city: hecs::Entity, spell: crate::rules::SpellId) -> i32 {
        if CityEffect::SpellWard.is_in(self.content.rules.spells.get(spell)) {
            (self.economy().city_wards(city).len() as i32).max(1)
        } else {
            1
        }
    }
}

impl Economy<'_> {
    pub fn city_has_enchantment(&self, city: hecs::Entity, spell: SpellId) -> bool {
        self.city_spells(city).iter().any(|&(s, _)| s == spell)
    }

    pub fn city_has_effect(&self, city: hecs::Entity, effect: CityEffect) -> bool {
        self.city_spells(city)
            .iter()
            .any(|&(s, _)| effect.is_in(self.content.rules.spells.get(s)))
    }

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

    pub fn evil_presence_is_wasted_on(&self, city: hecs::Entity) -> bool {
        self.city_owner(city)
            .and_then(|o| self.wizard(o))
            .is_some_and(|m| m.books_in(Realm::Death) > 0)
    }

    pub(crate) fn evil_presence_active(&self, city: hecs::Entity) -> bool {
        self.city_has_effect(city, CityEffect::EvilPresence)
            && !self.evil_presence_is_wasted_on(city)
    }
}

impl Economy<'_> {
    pub fn city_wards(&self, city: hecs::Entity) -> Vec<Realm> {
        if !self.city_has_effect(city, CityEffect::SpellWard) {
            return Vec::new();
        }
        self.ecs
            .get::<&SpellWards>(city)
            .map(|w| w.0.clone())
            .unwrap_or_default()
    }

    pub fn city_warded_against(&self, city: hecs::Entity, realm: Realm) -> bool {
        self.city_wards(city).contains(&realm)
    }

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
