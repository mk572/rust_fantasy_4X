//! What a player may know; the AI reads the game through this, like a human.

use crate::rules::unit_flag::UnitFlag;
use crate::rules::Ability;

mod knowledge;
mod turn;
use f4x_def::half_int::HalfInt;
pub use knowledge::{GoodsKind, MapNews, Mirror};
use std::cell::OnceCell;

use crate::city::economy::CityEconomy;
use crate::city::production::{Production, ProductionError, ProductionItem};
use crate::diplomacy::Proposal;
use crate::map::terrain::TerrainClass;
use crate::map::Position;
use crate::player::{PlayerId, Treasury};
use crate::world::serial::Serial;
use f4x_def::content::Content;

use crate::player::finance::Budget;

use crate::rules::{Realm, SpellDef, SpellId, Stat, UnitDef, UnitId};
use crate::spell::target_error::TargetError;
use crate::unit::pathing::grid::{Known, Unexplored};
use crate::wizard::magic::MagicError;
use crate::world::World;

/// As the original's `Enemy_City_Screen`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CityReport {
    pub city: hecs::Entity,
    pub owner: PlayerId,
    pub position: Position,
    pub race: Option<crate::rules::RaceId>,
    pub fortress: bool,
    pub figures: u32,
    pub farmers: u32,
    pub workers: u32,
    pub rebels: u32,
    pub buildings: Vec<crate::rules::BuildingId>,
    pub enchantments: Vec<(SpellId, PlayerId)>,
    pub garrison: Vec<hecs::Entity>,
    pub summoning_circle: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CitySpecials {
    pub gold: f32,
    pub mana: f32,
    pub food: f32,
    pub unit_cost_percent: f32,
    pub nightshade: u32,
    pub terrain_production: f32,
    pub rivers: u32,
}

impl CitySpecials {
    pub fn is_empty(&self) -> bool {
        *self == CitySpecials::default()
    }
}

pub struct PlayerView<'a> {
    world: &'a World,
    me: PlayerId,
    seen: [OnceCell<crate::map::layer::Layer<bool>>; 2],
    memo: OnceCell<Option<f32>>,
}

impl<'a> PlayerView<'a> {
    pub fn new(world: &'a World, me: PlayerId) -> Self {
        Self {
            world,
            me,
            seen: [OnceCell::new(), OnceCell::new()],
            memo: OnceCell::new(),
        }
    }

    pub fn me(&self) -> PlayerId {
        self.me
    }

    pub fn memo(&self, compute: impl FnOnce() -> Option<f32>) -> Option<f32> {
        *self.memo.get_or_init(compute)
    }

    pub fn content(&self) -> &'a std::sync::Arc<Content> {
        self.world.content()
    }

    pub fn city_name_for(&self, race: crate::rules::RaceId, index: usize) -> String {
        self.world.city_name_for(race, index)
    }

    pub fn treasury(&self) -> Treasury {
        self.world.player(self.me).map_or(
            Treasury {
                gold: HalfInt::ZERO,
                mana: HalfInt::ZERO,
            },
            |p| p.treasury(),
        )
    }

    pub fn is_defeated(&self) -> bool {
        self.world.player(self.me).is_some_and(|p| p.is_defeated())
    }

    pub fn out_of_diplomacy(&self) -> bool {
        self.world.out_of_diplomacy(self.me)
    }

    pub fn offers(&self) -> Vec<crate::player::offer::Offer> {
        self.world.offers(self.me)
    }

    pub fn wizard(&self) -> Option<crate::wizard::entity::Wizard<'a>> {
        self.world.wizard(self.me)
    }

    pub fn budget(&self) -> Budget {
        self.world.budget(self.me)
    }

    pub fn budget_at_tax(&self, rate: u8) -> Budget {
        self.world.budget_at_tax(self.me, rate)
    }

    pub fn research_choices(&self) -> Vec<SpellId> {
        self.world
            .wizard(self.me)
            .map(|w| w.candidates())
            .unwrap_or_default()
    }

    pub fn casting_cost(&self, spell: SpellId) -> i32 {
        self.world.casting_cost(self.me, spell, false)
    }

    pub fn spell_facts(&self, spell: SpellId) -> Option<crate::spell::facts::SpellFacts> {
        self.world.spell_facts(self.me, spell)
    }

    pub fn rival_mastery_casters(&self) -> Vec<(PlayerId, i32)> {
        let mut found = self.world.mastery_casters();
        found.retain(|&(p, _)| p != self.me);
        found
    }

    pub fn round(&self) -> u32 {
        self.world.round()
    }

    pub fn mastery_open(&self) -> bool {
        self.world.mastery_open_to(self.me)
    }

    pub fn is_rival_wizard(&self, other: PlayerId) -> bool {
        other != self.me && self.world.is_wizard(other)
    }

    pub fn is_diplomat(&self, other: PlayerId) -> bool {
        other != self.me
            && self.world.takes_part_in_diplomacy(other)
            && !self.world.is_dormant(other)
    }

    pub fn rival_at_war_has_books(&self, realms: &[Realm]) -> bool {
        self.rivals_at_war().into_iter().any(|p| {
            self.world
                .wizard(p)
                .is_some_and(|w| realms.iter().any(|&r| w.books_in(r) > 0))
        })
    }

    pub fn foes_at_war(&self) -> Vec<PlayerId> {
        self.at_war_among(|p| self.is_diplomat(p))
    }

    pub fn rivals_at_war(&self) -> Vec<PlayerId> {
        self.at_war_among(|p| self.is_rival_wizard(p))
    }

    fn at_war_among(&self, among: impl Fn(PlayerId) -> bool) -> Vec<PlayerId> {
        let mut players = self.world.player_ids();
        players.retain(|&p| {
            among(p)
                && self.world.player(p).is_some_and(|q| !q.is_defeated())
                && self.treaty_with(p) == crate::diplomacy::Treaty::War
        });
        players
    }

    pub fn met_by_both(&self, victim: PlayerId) -> u32 {
        let d = &self.world.diplomacy;
        self.world
            .player_ids()
            .into_iter()
            .filter(|&w| w != self.me && w != victim && self.world.is_wizard(w))
            .filter(|&w| d.have_met(self.me, w) && d.have_met(w, victim))
            .count() as u32
    }

    pub fn treaty_with(&self, other: PlayerId) -> crate::diplomacy::Treaty {
        self.world.treaty(self.me, other)
    }

    pub fn peace_period_with(&self, other: PlayerId) -> bool {
        self.world
            .diplomacy
            .stance(self.me, other)
            .is_some_and(|s| s.peace_duration > 0)
    }

    pub fn income(&self) -> crate::wizard::magic_income::Income {
        self.world.income(self.me)
    }

    pub fn income_at_split(
        &self,
        mana: u8,
        research: u8,
        skill: u8,
    ) -> Option<crate::wizard::magic_income::Income> {
        self.world.income_at_split(self.me, mana, research, skill)
    }

    pub fn research_cost(&self, spell: SpellId) -> i32 {
        self.world
            .wizard(self.me)
            .map_or(0, |m| m.research_cost(self.world.content(), spell))
    }

    pub fn paid_spell(&self) -> Option<SpellId> {
        self.world.wizard(self.me).and_then(|m| m.casting_paid())
    }

    pub fn spell_needs_target(&self, spell: SpellId) -> bool {
        self.world.spell_needs_target(self.me, spell)
    }

    pub fn can_aim(&self, spell: SpellId, target: Option<crate::rules::exec::Target>) -> bool {
        if let Some(crate::rules::exec::Target::Tile(at)) = target {
            if !self.knows_square_for(spell, at) {
                return false;
            }
        }
        match self.world.check_target(self.me, spell, target) {
            Ok(()) => true,
            // An enemy out of sight is not known to be in the way.
            Err(MagicError::Target(TargetError::EnemyOnSquare)) => match target {
                Some(crate::rules::exec::Target::Tile(at)) => !self.sees(at),
                _ => false,
            },
            Err(_) => false,
        }
    }

    /// Whether the player knows enough of the square to say if the spell can be cast on it.
    fn knows_square_for(&self, spell: SpellId, at: Position) -> bool {
        use crate::spell::dispel::CounterEffect;
        use crate::spell::terraform::TerrainEffect;
        let def = self.world.content.rules.spells.get(spell);
        if self.world.is_square_spell(spell) {
            return self.known_army_at(at).iter().any(|&u| !self.is_my_unit(u));
        }
        if matches!(CounterEffect::of(def), Some((CounterEffect::Dispel, _))) {
            return self.sees(at);
        }
        match TerrainEffect::of(def) {
            None | Some(TerrainEffect::EarthLore) => true,
            Some(_) => self.explored(at),
        }
    }

    pub fn hero_to_summon(&self, spell: SpellId) -> bool {
        self.world.units().hero_to_summon(self.me, spell)
    }

    pub fn unit_enchantments(&self, unit: hecs::Entity) -> Vec<SpellId> {
        self.world
            .units()
            .unit_enchantments(unit)
            .into_iter()
            .map(|(s, _)| s)
            .collect()
    }

    pub fn city_enchantments(&self, city: hecs::Entity) -> Vec<SpellId> {
        self.world
            .spells()
            .city_enchantments(city)
            .into_iter()
            .map(|(s, _)| s)
            .collect()
    }

    pub fn city_curses(&self, city: hecs::Entity) -> Vec<SpellId> {
        self.world
            .spells()
            .city_enchantments(city)
            .into_iter()
            .filter(|&(_, caster)| caster != self.me)
            .map(|(s, _)| s)
            .collect()
    }

    pub fn city_works(&self, city: Position, at: Position) -> bool {
        self.world.map().is_some_and(|m| {
            crate::city::economy::works(
                self.world.content.rules.config.city.area_radius,
                m.width(),
                city,
                at,
            )
        })
    }

    pub fn alchemy_percent(&self) -> i32 {
        self.world.alchemy_percent(self.me)
    }

    pub fn global_attack_strength(&self, spell: SpellId, extra: u32) -> Option<u32> {
        self.world.global_attack_strength(self.me, spell, extra)
    }

    pub fn global_attack_certain(&self, spell: SpellId) -> bool {
        self.world.global_attack_certain(spell)
    }

    pub fn global_difficulty(&self, instance: hecs::Entity) -> Option<u32> {
        let spells = self.world.spells();
        let (spell, caster) = (spells.def(instance)?, spells.caster_player(instance)?);
        Some(self.world.dispel_difficulty(spell, Some(caster)))
    }

    pub fn dispel_odds(&self, spell: SpellId, held: SpellId, caster: PlayerId) -> f32 {
        self.world.dispel_odds(self.me, spell, held, caster)
    }

    pub fn resurrection_pick(&self) -> Option<usize> {
        self.world.units().ai_resurrection_pick(self.me)
    }

    pub fn expected_unminding(&self) -> f32 {
        World::expected_unminding(&self.content().rules, self.casting_power())
    }

    pub fn expected_drain(&self) -> f32 {
        self.world.expected_drain()
    }

    pub fn global_caster(&self, instance: hecs::Entity) -> Option<PlayerId> {
        self.world.spells().caster_player(instance)
    }

    pub fn casting_of(&self, other: PlayerId) -> Option<SpellId> {
        let seen = self
            .world
            .detect_magic_view(self.me)
            .into_iter()
            .find(|&(p, _)| p == other)
            .map(|(_, s)| s);
        seen.or_else(|| {
            self.rival_mastery_casters()
                .iter()
                .any(|&(p, _)| p == other)
                .then(|| {
                    self.world
                        .wizard(other)
                        .and_then(|w| w.casting())
                        .map(|c| c.spell)
                })
                .flatten()
        })
    }

    pub fn book_share(&self, who: PlayerId, realms: &[Realm]) -> f32 {
        if who != self.me && !self.world.diplomacy.have_met(self.me, who) {
            return 0.0;
        }
        self.world.wizard(who).map_or(0.0, |w| {
            let total = w.total_books().max(1) as f32;
            realms.iter().map(|&r| w.books_in(r) as f32).sum::<f32>() / total
        })
    }

    pub fn city_curses_by(&self, city: hecs::Entity) -> Vec<(SpellId, PlayerId)> {
        self.world
            .spells()
            .city_enchantments(city)
            .into_iter()
            .filter(|&(_, caster)| caster != self.me)
            .collect()
    }

    pub fn strike_preview_by(
        &self,
        caster: PlayerId,
        spell: SpellId,
        target: Option<crate::rules::exec::Target>,
    ) -> crate::spell::strike::StrikePreview {
        let mut preview = self.world.strike_preview(caster, spell, target);
        preview.units.retain(|l| l.owner == self.me);
        preview.buildings.retain(|l| l.owner == self.me);
        preview.cities.retain(|l| l.owner == self.me);
        preview
    }

    pub fn globals_of_enemies(&self) -> Vec<(SpellId, hecs::Entity)> {
        let spells = self.world.spells();
        self.world
            .rival_globals(self.me)
            .into_iter()
            .filter(|&i| {
                spells
                    .caster_player(i)
                    .is_some_and(|o| self.treaty_with(o) == crate::diplomacy::Treaty::War)
            })
            .filter_map(|i| spells.def(i).map(|s| (s, i)))
            .collect()
    }

    pub fn casting_power(&self) -> i32 {
        self.world
            .wizard(self.me)
            .map_or(0, |w| w.casting_skill(&self.world.content().rules))
            + self.world.hero_casting_skill(self.me)
            + self.world.overland_building_skill(self.me)
            + self.world.difficulty_skill(self.me)
            - self.world.overland_skill_lost(self.me)
            - self.world.time_stop_skill_lost(self.me)
    }

    pub fn proposals_to_me(&self) -> Vec<Proposal> {
        self.world
            .diplomacy
            .proposals()
            .iter()
            .filter(|p| p.to == self.me)
            .copied()
            .collect()
    }

    pub fn my_heroes(&self) -> Vec<hecs::Entity> {
        self.world.units().hero_units(self.me)
    }

    pub fn hero_level(&self, hero: hecs::Entity) -> usize {
        if !self.is_my_unit(hero) {
            return 0;
        }
        self.world.units().unit_level(hero)
    }

    pub fn hero_can_learn(&self, hero: hecs::Entity, ability: crate::rules::Ability) -> bool {
        self.is_my_unit(hero) && self.world.units().can_learn(hero, ability)
    }

    pub fn armory(&self) -> crate::item::armory::Armory {
        self.world.items().armory(self.me)
    }

    pub fn hero_free_slots(&self, hero: hecs::Entity) -> Vec<(usize, crate::rules::SlotKind)> {
        use crate::item::armory::ItemWorld;
        let items = self.world.items();
        let Some(slots) = items.hero_slots(self.me, hero) else {
            return Vec::new();
        };
        let used: Vec<u8> = items.carried(hero).iter().map(|(s, _)| *s).collect();
        slots
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !used.contains(&(*i as u8)))
            .collect()
    }

    pub fn fortress(&self) -> Option<Position> {
        self.world.wizard(self.me).and_then(|w| w.fortress())
    }

    pub fn tasks(&self) -> crate::unit::ledger::TasksRef<'a> {
        self.world.player_tasks(self.me)
    }

    pub fn my_units(&self) -> Vec<hecs::Entity> {
        self.world.units().player_units(self.me)
    }

    pub fn unit_is_hiding(&self, unit: hecs::Entity) -> bool {
        self.world.units().unit_is_hiding(unit)
    }

    pub fn my_cities(&self) -> Vec<(hecs::Entity, Position)> {
        self.world.economy().cities_of(self.me)
    }

    pub fn my_unit(&self, serial: Serial) -> Option<hecs::Entity> {
        self.world.units().player_unit(self.me, serial)
    }

    pub fn serial_of(&self, entity: hecs::Entity) -> Serial {
        self.world.units().serial_of(entity)
    }

    pub fn sort_by_serial(&self, entities: &mut [hecs::Entity]) {
        self.world.units().sort_by_serial(entities);
    }

    pub fn unit_def(&self, unit: hecs::Entity) -> Option<&'a UnitDef> {
        self.world.units().unit_def(unit)
    }

    pub fn own_position(&self, unit: hecs::Entity) -> Option<Position> {
        if !self.is_my_unit(unit) {
            return None;
        }
        self.world.units().unit_position(unit)
    }

    pub fn seen_position(&self, unit: hecs::Entity) -> Option<Position> {
        let at = self.world.units().unit_position(unit)?;
        (self.is_my_unit(unit)
            || (self.sees(at) && self.world.economy().unit_visible_to(unit, self.me)))
        .then_some(at)
    }

    pub fn unit_stat(&self, unit: hecs::Entity, stat: Stat) -> i32 {
        self.world.units().unit_stat(unit, stat)
    }

    pub fn unit_max_moves(&self, unit: hecs::Entity) -> HalfInt {
        self.world.units().unit_max_moves(unit)
    }

    pub fn unit_sight(&self, unit: hecs::Entity) -> HalfInt {
        self.world.units().unit_sight(unit)
    }

    pub fn unit_moves_left(&self, unit: hecs::Entity) -> HalfInt {
        if !self.is_my_unit(unit) {
            return HalfInt::ZERO;
        }
        self.world.units().unit_moves_left(unit)
    }

    pub fn unit_hits(&self, unit: hecs::Entity) -> (u32, u32) {
        self.world.units().unit_hits(unit)
    }

    pub fn is_walker(&self, unit: hecs::Entity) -> bool {
        self.world.economy().is_walker(unit)
    }

    pub fn is_walker_in_stack(&self, unit: hecs::Entity) -> bool {
        self.world.economy().is_walker_in_stack(unit)
    }

    pub fn unit_has_ability(&self, unit: hecs::Entity, ability: Ability) -> bool {
        self.world.units().unit_has_ability(unit, ability)
    }

    pub fn unit_can_meld(&self, unit: hecs::Entity) -> bool {
        self.world.units().unit_can_meld(unit)
    }

    pub fn unit_is_healer(&self, unit: hecs::Entity) -> bool {
        self.world.units().unit_is_healer(unit)
    }

    pub fn unit_has_flag(
        &self,
        unit: hecs::Entity,
        flag: crate::rules::unit_flag::UnitFlag,
    ) -> bool {
        self.world.units().unit_has_flag(unit, flag)
    }

    pub fn unit_is_settler(&self, unit: hecs::Entity) -> bool {
        self.world.units().unit_is_settler(unit)
    }

    pub fn unit_is_ship_or_flier(&self, unit: hecs::Entity) -> bool {
        self.world.units().is_ship_or_flier(unit)
    }

    pub fn seen_units_of(&self, player: PlayerId) -> Vec<hecs::Entity> {
        let units = self.world.units();
        units
            .player_units(player)
            .into_iter()
            .filter(|&u| {
                units.unit_position(u).is_some_and(|at| self.sees(at))
                    && self.world.economy().unit_visible_to(u, self.me)
            })
            .collect()
    }

    pub fn unit_has_magical_weapon(&self, unit: hecs::Entity) -> bool {
        self.world.units().unit_has_magical_weapon(unit)
    }

    pub fn unit_mobility(&self, unit: hecs::Entity) -> f32 {
        self.world.units().unit_mobility(unit)
    }

    pub fn party_mobility(&self, units: &[hecs::Entity]) -> f32 {
        self.world.units().party_mobility(units)
    }

    pub fn unit_power(&self, unit: hecs::Entity) -> f32 {
        self.world.units().unit_power(unit)
    }

    pub fn unit_power_with_spell(&self, unit: hecs::Entity, spell: SpellId) -> f32 {
        self.world.units().unit_power_with_spell(unit, spell)
    }

    /// Whether a global enchantment of the caster makes a unit in sight better (above 0) or worse.
    pub fn global_sway(&self, unit: hecs::Entity, spell: SpellId, caster: PlayerId) -> i32 {
        self.world.units().global_sway(unit, spell, caster)
    }

    pub fn city_ore_veins(&self, city: hecs::Entity, ore: f4x_def::map::FeatureId) -> i32 {
        if !self.is_my_city(city) {
            return 0;
        }
        self.world.economy().city_ore_veins(city, ore)
    }

    pub fn count_in_city(&self, city: hecs::Entity, per: f4x_def::rules::CityCount) -> u32 {
        if !self.is_my_city(city) {
            return 0;
        }
        self.world.economy().count_in_city(city, per)
    }

    pub fn city_ore_halves(&self, city: hecs::Entity, ore: f4x_def::map::FeatureId) -> i32 {
        if !self.is_my_city(city) {
            return 0;
        }
        self.world.economy().city_ore_halves(city, ore)
    }

    pub fn unit_has_order(&self, unit: hecs::Entity) -> bool {
        self.is_my_unit(unit) && self.world.unit_has_order(unit)
    }

    pub fn unit_destination(&self, unit: hecs::Entity) -> Option<Position> {
        (self
            .is_my_unit(unit)
            .then(|| self.world.unit_destination(unit)))
        .flatten()
    }

    pub fn nodes(&self) -> Vec<crate::feature::entity::NodeInfo> {
        self.world
            .economy()
            .nodes()
            .into_iter()
            .filter(|n| self.explored(n.pos))
            .collect()
    }

    pub fn unit_builds_road(&self, unit: hecs::Entity) -> bool {
        self.is_my_unit(unit) && self.world.unit_building_road(unit)
    }

    pub fn unit_order(&self, unit: hecs::Entity) -> Option<crate::unit::Order> {
        (self.is_my_unit(unit).then(|| self.world.unit_order(unit))).flatten()
    }

    pub fn road_possible(&self, at: Position) -> bool {
        self.explored(at) && self.world.turns_to_build_road(at).is_some()
    }

    pub fn has_road(&self, at: Position) -> bool {
        self.explored(at)
            && self
                .world
                .map()
                .is_some_and(|m| m.plane(at.plane).has_road(at.x as i32, at.y as i32))
    }

    pub fn path(&self, units: &[hecs::Entity], to: Position) -> Option<Vec<Position>> {
        self.known(|k| self.world.find_path_known(units, to, k))
    }

    pub(crate) fn plan_path(&self, units: &[hecs::Entity], to: Position) -> Option<Vec<Position>> {
        let explored = |at: Position| self.explored(at);
        let sees = |at: Position| self.sees_now(at);
        self.world.find_path_known(
            units,
            to,
            &Known {
                explored: &explored,
                sees: &sees,
                unexplored: Unexplored::Flat,
            },
        )
    }

    pub(crate) fn planned_way(
        &self,
        units: &[hecs::Entity],
        from: Position,
        to: Position,
    ) -> Option<Vec<(Position, u32)>> {
        let explored = |at: Position| self.explored(at);
        let sees = |at: Position| self.sees_now(at);
        self.world.way_known(
            units,
            from,
            to,
            &Known {
                explored: &explored,
                sees: &sees,
                unexplored: Unexplored::Flat,
            },
        )
    }

    pub(crate) fn planned<R>(&self, search: impl FnOnce(&Known) -> R) -> R {
        let explored = |at: Position| self.explored(at);
        let sees = |at: Position| self.sees_now(at);
        search(&Known {
            explored: &explored,
            sees: &sees,
            unexplored: Unexplored::Flat,
        })
    }

    fn known<R>(&self, search: impl FnOnce(&Known) -> R) -> R {
        let explored = |at: Position| self.explored(at);
        let sees = |at: Position| self.sees(at);
        search(&Known {
            explored: &explored,
            sees: &sees,
            unexplored: Unexplored::Closed,
        })
    }

    pub fn way(
        &self,
        units: &[hecs::Entity],
        from: Position,
        to: Position,
    ) -> Option<Vec<(Position, u32)>> {
        self.known(|k| self.world.way_known(units, from, to, k))
    }

    pub fn passengers_of(&self, ship: hecs::Entity) -> Vec<hecs::Entity> {
        self.world.economy().passengers_of(ship)
    }

    pub fn unit_food(&self, unit: hecs::Entity) -> f4x_def::half_int::HalfInt {
        self.world.units().unit_food(unit)
    }

    pub fn food_of(&self, units: &[hecs::Entity]) -> f4x_def::half_int::HalfInt {
        self.world.units().food_of(units)
    }

    pub fn city_race(&self, city: hecs::Entity) -> Option<f4x_def::rules::RaceId> {
        self.world.economy().city_race(city)
    }

    pub fn my_race(&self) -> Option<f4x_def::rules::RaceId> {
        self.wizard()
            .and_then(|w| w.capital_race())
            .or_else(|| self.world.race_of_player(self.me))
    }

    pub fn city_buildings(&self, city: hecs::Entity) -> Vec<crate::rules::BuildingId> {
        if !self.is_my_city(city) {
            return Vec::new();
        }
        self.world.city_buildings(city)
    }

    fn is_my_city(&self, city: hecs::Entity) -> bool {
        self.world.economy().city_owner(city) == Some(self.me)
    }

    pub fn city_production(&self, city: hecs::Entity) -> Production {
        if !self.is_my_city(city) {
            return Production::default();
        }
        self.world.economy().city_production(city)
    }

    pub fn can_build(
        &self,
        city: hecs::Entity,
        item: ProductionItem,
    ) -> Result<(), ProductionError> {
        if !self.is_my_city(city) {
            return Err(ProductionError::NotACity);
        }
        self.world.economy().can_build(city, item)
    }

    /// The items the own city can build one after another, in this order; the others are left out.
    pub fn valid_queue(&self, city: hecs::Entity, items: &[ProductionItem]) -> Vec<ProductionItem> {
        if !self.is_my_city(city) {
            return Vec::new();
        }
        self.world.economy().valid_queue(city, items)
    }

    pub fn city_queue(&self, city: hecs::Entity) -> Vec<ProductionItem> {
        if !self.is_my_city(city) {
            return Vec::new();
        }
        self.world.economy().city_queue(city)
    }

    pub fn item_cost(&self, city: hecs::Entity, item: ProductionItem) -> u32 {
        self.world.economy().item_cost(city, item)
    }

    /// What the own city makes by itself, without Housing or Trade Goods.
    pub fn city_economy_idle(&self, city: hecs::Entity) -> Option<CityEconomy> {
        self.city_economy_supposing(city, crate::city::economy::Supposed::Producing(city, None))
    }

    /// What the own city would make with one more building, to compare with `city_economy_idle`.
    pub fn city_economy_with_building(
        &self,
        city: hecs::Entity,
        building: crate::rules::BuildingId,
    ) -> Option<CityEconomy> {
        self.city_economy_supposing(
            city,
            crate::city::economy::Supposed::Building(city, building),
        )
    }

    pub fn production_remaining(&self, city: hecs::Entity) -> HalfInt {
        if !self.is_my_city(city) {
            return HalfInt::ZERO;
        }
        self.world.economy().production_remaining(city)
    }

    pub fn buy_cost(&self, city: hecs::Entity) -> Option<HalfInt> {
        if !self.is_my_city(city) {
            return None;
        }
        self.world.economy().buy_cost(city)
    }

    pub fn city_economy(&self, city: hecs::Entity) -> Option<CityEconomy> {
        if !self.is_my_city(city) {
            return None;
        }
        self.world.kept_city_economy(city)
    }

    pub fn my_city_output(&self, city: hecs::Entity) -> Option<crate::world::tally::CityOutput> {
        if !self.is_my_city(city) {
            return None;
        }
        let at = self.world.city_position(city)?;
        self.world.tally().city_at(at).copied()
    }

    pub fn strength(&self, player: PlayerId) -> crate::world::tally::Strength {
        self.world.tally().strength(player)
    }

    pub fn city_economy_with_spell(
        &self,
        city: hecs::Entity,
        spell: SpellId,
    ) -> Option<CityEconomy> {
        self.city_economy_under(city, spell, self.me)
    }

    pub fn city_starting_xp(&self, city: hecs::Entity, spell: Option<SpellId>) -> Option<u32> {
        if !self.is_my_city(city) {
            return None;
        }
        Some(match spell {
            Some(spell) => self.world.city_starting_xp_supposing(
                city,
                crate::city::economy::Supposed::City(city, spell, self.me),
            ),
            None => self.world.economy().city_starting_xp(city),
        })
    }

    pub fn city_economy_under(
        &self,
        city: hecs::Entity,
        spell: SpellId,
        caster: PlayerId,
    ) -> Option<CityEconomy> {
        if !self.is_my_city(city) {
            return None;
        }
        use crate::city::economy::Supposed;
        let supposed = match self.spell(spell).target {
            f4x_def::rules::SpellTarget::OwnCity | f4x_def::rules::SpellTarget::EnemyCity => {
                Supposed::City(city, spell, caster)
            }
            _ => Supposed::Global(caster, spell),
        };
        self.world.city_economy_supposing(city, supposed)
    }

    pub fn city_economy_without(
        &self,
        city: hecs::Entity,
        spell: SpellId,
        caster: PlayerId,
    ) -> Option<CityEconomy> {
        if !self.is_my_city(city) {
            return None;
        }
        use crate::city::economy::Supposed;
        let lifted = match self.spell(spell).target {
            f4x_def::rules::SpellTarget::OwnCity | f4x_def::rules::SpellTarget::EnemyCity => {
                Supposed::LiftedCity(city, spell)
            }
            _ => Supposed::LiftedGlobal(caster, spell),
        };
        self.world.city_economy_supposing(city, lifted)
    }

    pub fn farming_headroom(&self) -> f4x_def::half_int::HalfInt {
        let economy = self.world.economy();
        self.my_cities()
            .into_iter()
            .filter_map(|(city, _)| {
                let now = self.world.kept_city_economy(city)?;
                let more = economy.city_economy_with(city, now.farmers + now.workers / 2)?;
                Some((more.food - now.food).max(f4x_def::half_int::HalfInt::ZERO))
            })
            .sum()
    }

    pub fn garrison(&self, at: Position) -> Vec<hecs::Entity> {
        if !self.explored(at) {
            return Vec::new();
        }
        let sees = self.sees(at);
        let mut units = self.world.economy().garrison(at);
        units.retain(|&u| {
            self.world.units().unit_owner(u) == Some(self.me)
                || (sees && self.world.economy().unit_visible_to(u, self.me))
        });
        units
    }

    pub fn difficulty(&self) -> u8 {
        self.world.difficulty()
    }

    /// What the options of the game add to a computer wizard's wish for war on a player.
    pub fn war_wish_against(&self, other: PlayerId) -> i32 {
        if self.world.is_human(other) {
            self.world.option_rules().ai_war_on_human
        } else {
            0
        }
    }

    pub fn diplomacy_is_over(&self) -> bool {
        self.world.diplomacy_is_over()
    }

    /// Whether the options of the game leave this player free to declare war on another.
    pub fn may_start_war_on(&self, other: PlayerId) -> bool {
        !(self.world.is_human(other)
            && !self.world.is_human(self.me)
            && self.world.option_rules().ai_spares_human)
    }

    /// How far from the cities of the humans the options of the game keep a computer wizard's own, and those cities.
    pub fn cities_to_keep_off(&self) -> (u32, Vec<Position>) {
        let far = self.world.option_rules().ai_keeps_off_human;
        if far == 0 {
            return (far, Vec::new());
        }
        let humans = self.world.humans();
        let cities = (humans.into_iter())
            .filter(|&h| h != self.me)
            .flat_map(|h| self.world.economy().cities_of(h))
            .map(|(_, at)| at)
            .collect();
        (far, cities)
    }

    pub fn settings(&self) -> &'a crate::world::setting::GameSettings {
        self.world.settings()
    }

    pub fn land_size(&self) -> i32 {
        self.world.land_size()
    }

    pub fn city_allowance(&self) -> i32 {
        self.world.city_allowance()
    }

    pub fn trespassers(&self) -> Vec<PlayerId> {
        self.world.trespassers(self.me)
    }

    pub fn diagonal_extra_cost(&self) -> bool {
        self.world.settings.basic.diagonal_extra_cost
    }

    pub fn explored(&self, at: Position) -> bool {
        self.world.is_explored(self.me, at)
    }

    pub fn unexplored_near(&self, at: Position, look: HalfInt) -> u32 {
        let mut n = 0;
        let reach = crate::map::fog::squares_seen(look) as i32;
        for dy in -reach..=reach {
            for dx in (-reach..=reach)
                .filter(|&dx| crate::map::fog::in_sight(dx, dy, look, self.diagonal_extra_cost()))
            {
                if let Some(p) = self.shift(at, dx, dy) {
                    if !self.explored(p) {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    pub fn explored_share(&self, plane: crate::map::Plane) -> f32 {
        let Some(grid) = self.world.map().map(|m| m.plane(plane)) else {
            return 0.0;
        };
        let (w, h) = (grid.width(), grid.height());
        let seen = (0..h)
            .flat_map(|y| (0..w).map(move |x| Position { plane, x, y }))
            .filter(|&p| self.explored(p))
            .count();
        seen as f32 / (w * h).max(1) as f32
    }

    pub fn sees(&self, at: Position) -> bool {
        if let Some(sees) = self.world.cached_sees(self.me, at) {
            return sees;
        }
        let seen = self.seen[at.plane.index()]
            .get_or_init(|| self.world.economy().visibility(self.me, at.plane));
        seen.at(at).copied().unwrap_or(false)
    }

    /// As `sees`, also in the middle of a command.
    fn sees_now(&self, at: Position) -> bool {
        if let Some(sees) = self.world.current_sees(self.me, at) {
            return sees;
        }
        let seen = self.seen[at.plane.index()]
            .get_or_init(|| self.world.economy().visibility(self.me, at.plane));
        seen.at(at).copied().unwrap_or(false)
    }

    pub fn square_change(
        &self,
        spell: SpellId,
        at: Position,
    ) -> Option<crate::map::ground::SquareChange> {
        self.explored(at)
            .then(|| self.world.square_change(self.me, spell, at))
            .flatten()
    }

    pub fn fortress_change(
        &self,
        spell: SpellId,
        city: hecs::Entity,
    ) -> Option<crate::city::economy::Supposed> {
        self.world.fortress_change(self.me, spell, city)
    }

    pub fn city_economy_supposing(
        &self,
        city: hecs::Entity,
        supposed: crate::city::economy::Supposed,
    ) -> Option<CityEconomy> {
        if !self.is_my_city(city) {
            return None;
        }
        self.world.city_economy_supposing(city, supposed)
    }

    pub fn power_change(&self, supposed: crate::city::economy::Supposed) -> i32 {
        self.world.power_change(self.me, supposed)
    }

    pub fn node_power_after(
        &self,
        node: &crate::feature::entity::NodeInfo,
        change: &crate::map::ground::SquareChange,
    ) -> i32 {
        if !self.explored(node.pos) {
            return 0;
        }
        if change.warped && change.at == node.pos {
            self.world.node_power(&crate::feature::entity::NodeInfo {
                warped: true,
                ..node.clone()
            })
        } else {
            self.world.node_power(node)
        }
    }

    pub fn roads_to_enchant(&self, at: Position) -> usize {
        if !self.explored(at) {
            return 0;
        }
        self.world.roads_to_enchant(at, |p| self.explored(p))
    }

    pub fn strike_preview(
        &self,
        spell: SpellId,
        target: Option<crate::rules::exec::Target>,
    ) -> crate::spell::strike::StrikePreview {
        let mut preview = self.world.strike_preview(self.me, spell, target);
        let units = self.world.units();
        preview.units.retain(|l| {
            l.owner == self.me
                || units.unit_position(l.unit).is_some_and(|at| self.sees(at))
                    && self.world.economy().unit_visible_to(l.unit, self.me)
        });
        let known = |city: hecs::Entity, owner: PlayerId| {
            owner == self.me
                || self
                    .world
                    .city_position(city)
                    .is_some_and(|at| self.explored(at))
        };
        preview.buildings.retain(|l| known(l.city, l.owner));
        preview.cities.retain(|l| known(l.city, l.owner));
        preview
    }

    pub fn known_cities(&self) -> Vec<(hecs::Entity, PlayerId, Position)> {
        self.world
            .economy()
            .city_places(|owner, p| owner != self.me && self.explored(p))
    }

    pub fn is_fortress_city(&self, city: hecs::Entity) -> bool {
        self.world.economy().is_fortress_city(city)
    }

    pub fn city_at(&self, at: Position) -> Option<hecs::Entity> {
        self.explored(at)
            .then(|| self.world.economy().city_at(at))
            .flatten()
    }

    /// Whether these units are creatures of the wild, which leaves that player alone.
    pub fn wild_spares(&self, units: &[hecs::Entity], player: PlayerId) -> bool {
        self.me == crate::player::MONSTERS
            && self.world.wild_of(player).is_some()
            && (units.iter()).any(|&u| {
                use f4x_def::rules::UnitKind::{Summoned, Undead};
                (self.unit_def(u)).is_some_and(|d| matches!(d.kind, Summoned | Undead))
            })
    }

    pub fn city_owner(&self, city: hecs::Entity) -> Option<PlayerId> {
        self.world.economy().city_owner(city)
    }

    pub fn city_report(&self, city: hecs::Entity) -> Option<CityReport> {
        let economy = self.world.economy();
        let owner = economy.city_owner(city)?;
        let position = self.world.city_position(city)?;
        if owner == self.me || !self.explored(position) {
            return None;
        }
        let figures = self.world.kept_city_economy(city).unwrap_or_default();
        let units = self.world.units();
        let mut garrison: Vec<hecs::Entity> = units
            .units_at(position)
            .into_iter()
            .filter(|&u| units.unit_owner(u) == Some(owner))
            .filter(|&u| {
                units.has_global_effect(
                    self.me,
                    crate::spell::global_enchantment::GlobalEffect::Clairvoyance,
                ) || !units.unit_has_flag(u, UnitFlag::Invisible)
            })
            .filter(|&u| !units.unit_is_stealthy(u))
            .collect();
        self.sort_by_serial(&mut garrison);
        Some(CityReport {
            city,
            owner,
            position,
            race: economy.city_race(city),
            fortress: economy.is_fortress_city(city),
            figures: figures.figures,
            farmers: figures.farmers,
            workers: figures.workers,
            rebels: figures.rebels,
            buildings: self.world.city_buildings(city),
            enchantments: self.world.spells().city_enchantments(city),
            garrison,
            summoning_circle: self.world.wizard(owner).and_then(|w| w.summon_at())
                == Some(position),
        })
    }

    pub fn city_specials(&self, city: hecs::Entity) -> Option<CitySpecials> {
        if !self.is_my_city(city) {
            return None;
        }
        let at = self.world.city_position(city)?;
        Some(self.site_specials(at))
    }

    pub fn site_specials(&self, at: Position) -> CitySpecials {
        let mut out = CitySpecials::default();
        let Some(map) = self.world.map() else {
            return out;
        };
        let grid = map.plane(at.plane);
        let features = &self.world.content().features;
        let nightshade = features.id_numbered(16 /* nightshade */);
        for (p, _) in self.world.economy().city_area(at) {
            if !self.explored(p) {
                continue;
            }
            if grid.has_river(p.x as i32, p.y as i32) {
                out.rivers += 1;
            }
            out.terrain_production +=
                self.world.economy().site_square(self.me, p).production as f32;
            let Some(id) = grid.mineral(p.x as i32, p.y as i32) else {
                continue;
            };
            if Some(id) == nightshade {
                out.nightshade += 1;
            }
            let Some(def) = features.try_get(id) else {
                continue;
            };
            out.gold += def.city.gold.as_f32();
            out.mana += def.city.mana.as_f32();
            out.food += def.city.food.as_f32();
            out.unit_cost_percent += def.city.unit_cost_percent as f32;
        }
        out
    }

    pub fn map_size(&self) -> Option<(u32, u32)> {
        self.world.map().map(|m| (m.width(), m.height()))
    }

    pub fn min_city_distance(&self) -> u32 {
        u32::from(self.world.settings().rules.min_city_distance)
    }

    pub fn max_city_size(&self) -> u32 {
        u32::from(self.world.settings().rules.max_city_size)
    }

    pub fn tile_limit(&self, at: crate::map::Position) -> usize {
        if !self.explored(at) {
            return self.max_tile();
        }
        self.world.tile_limit(at)
    }

    pub fn max_tile(&self) -> usize {
        self.world.max_tile()
    }

    pub fn is_garrison(&self, unit: hecs::Entity) -> bool {
        self.world.units().is_garrison(unit)
    }

    pub fn max_battle_side(&self) -> usize {
        self.world.max_battle_side()
    }

    pub fn hostile_at(&self, at: Position) -> Option<Vec<hecs::Entity>> {
        if !self.sees(at) {
            return None;
        }
        let units = self.world.economy().hostile_at(at, self.me)?;
        Some(
            units
                .into_iter()
                .filter(|&u| self.world.economy().unit_visible_to(u, self.me))
                .collect(),
        )
    }

    pub fn enemies_near(&self, at: Position, radius: i32) -> Vec<(Position, Vec<hecs::Entity>)> {
        self.units_of_near(&self.rivals_at_war(), at, radius)
    }

    pub fn foes_near(&self, at: Position, radius: i32) -> Vec<(Position, Vec<hecs::Entity>)> {
        self.units_of_near(&self.foes_at_war(), at, radius)
    }

    fn units_of_near(
        &self,
        at_war: &[PlayerId],
        at: Position,
        radius: i32,
    ) -> Vec<(Position, Vec<hecs::Entity>)> {
        let mut found = Vec::new();
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let Some(square) = self.shift(at, dx, dy) else {
                    continue;
                };
                let Some(units) = self.hostile_at(square) else {
                    continue;
                };
                let units: Vec<_> = units
                    .into_iter()
                    .filter(|&u| {
                        self.world
                            .units()
                            .unit_owner(u)
                            .is_some_and(|o| at_war.contains(&o))
                    })
                    .collect();
                if !units.is_empty() {
                    found.push((square, units));
                }
            }
        }
        found
    }

    pub fn terrain_class(&self, at: Position) -> Option<TerrainClass> {
        self.explored(at)
            .then(|| self.world.economy().terrain_class_at(at))
            .flatten()
    }

    pub fn has_river(&self, at: Position) -> bool {
        self.explored(at)
            && self
                .world
                .map()
                .is_some_and(|m| m.plane(at.plane).has_river(at.x as i32, at.y as i32))
    }

    pub fn node_power(&self, node: &crate::feature::entity::NodeInfo) -> i32 {
        if self.explored(node.pos) {
            self.world.node_power(node)
        } else {
            0
        }
    }

    pub fn is_corrupted(&self, at: Position) -> bool {
        self.explored(at) && self.world.is_corrupted(at)
    }

    pub fn volcano_owner(&self, at: Position) -> Option<PlayerId> {
        self.explored(at)
            .then(|| self.world.economy().volcano_at(at))
            .flatten()
    }

    pub fn change_terrain_result(&self, at: Position) -> Option<TerrainClass> {
        self.explored(at)
            .then(|| self.world.change_terrain_result(at).ok())
            .flatten()
    }

    pub fn transmute_result(&self, at: Position) -> Option<crate::map::FeatureId> {
        self.explored(at)
            .then(|| self.world.transmute_result(at).ok())
            .flatten()
    }

    pub fn city_ore_weapons(&self, city: hecs::Entity) -> Option<u8> {
        self.is_my_city(city)
            .then(|| self.world.city_ore_weapons(city, self.me))
    }

    pub fn has_enchanted_road(&self, at: Position) -> bool {
        self.explored(at)
            && self.world.map().is_some_and(|m| {
                let grid = m.plane(at.plane);
                (at.plane == crate::map::Plane::Myrror && grid.has_road(at.x as i32, at.y as i32))
                    || grid.has_enchanted_road(at.x as i32, at.y as i32)
            })
    }

    pub fn in_node(&self, at: Position) -> bool {
        self.explored(at) && self.world.economy().node_covering(at).is_some()
    }

    pub fn has_lair(&self, at: Position) -> bool {
        self.world.economy().lair_at(at).is_some() && (self.explored(at) || self.stands_at(at))
    }

    /// The guards of a site stand on a square their player may never have explored.
    fn stands_at(&self, at: Position) -> bool {
        let units = self.world.units();
        units
            .units_at(at)
            .iter()
            .any(|&u| units.unit_owner(u) == Some(self.me))
    }

    pub fn lair_sites(&self) -> Vec<Position> {
        self.world
            .economy()
            .lair_squares()
            .into_iter()
            .map(|(at, _)| at)
            .filter(|&p| self.explored(p))
            .collect()
    }

    pub fn lair_apparent(&self, at: Position) -> Option<u32> {
        if !self.explored(at) {
            return None;
        }
        self.world.economy().lair_at(at)?.apparent
    }

    pub fn towers(&self) -> Vec<(Position, bool)> {
        let economy = self.world.economy();
        let mut found = Vec::new();
        for (lair, intact) in economy.lair_squares() {
            if !economy.is_tower(lair) {
                continue;
            }
            for plane in crate::map::Plane::all() {
                let at = Position { plane, ..lair };
                if self.explored(at) {
                    found.push((at, intact));
                }
            }
        }
        found
    }

    pub fn can_shift_plane(&self, units: &[hecs::Entity]) -> bool {
        let Ok(to) = self.world.economy().can_shift_plane(units) else {
            return false;
        };
        if units
            .first()
            .and_then(|&u| self.world.units().unit_position(u))
            .is_some_and(|from| self.world.economy().tower_mirror(from).is_some())
        {
            return true;
        }
        self.world.economy().hostile_at(to, self.me).is_none()
            && self.world.units().units_at(to).len() + units.len() <= self.world.tile_limit(to)
    }

    pub fn vacant_zones(&self) -> Vec<Position> {
        self.world
            .economy()
            .lair_squares()
            .into_iter()
            .map(|(at, _)| at)
            .filter(|&p| self.explored(p) && self.world.vacant_zone(p).is_some())
            .collect()
    }

    pub fn lair_guards(&self, at: Position) -> Option<Vec<(UnitId, u32)>> {
        self.world.economy().lair_guards_known_to(at, self.me)
    }

    pub fn can_found_city(&self, at: Position) -> bool {
        self.explored(at) && self.world.can_found_city(at).is_ok()
    }

    pub fn shift(&self, from: Position, dx: i32, dy: i32) -> Option<Position> {
        let grid = self.world.map()?.plane(from.plane);
        let y = from.y as i32 + dy;
        (0..grid.height() as i32).contains(&y).then(|| Position {
            plane: from.plane,
            x: grid.wrap_x(from.x as i32 + dx),
            y: y as u32,
        })
    }

    pub fn distance(&self, a: Position, b: Position) -> Option<u32> {
        if a.plane != b.plane {
            return None;
        }
        let map = self.world.map()?;
        Some(map.plane(a.plane).chebyshev((a.x, a.y), (b.x, b.y)))
    }

    pub fn can_reach(&self, units: &[hecs::Entity], to: Position) -> bool {
        self.path(units, to).is_some()
    }

    pub fn can_plan_to(&self, units: &[hecs::Entity], to: Position) -> bool {
        self.plan_path(units, to).is_some()
    }

    pub fn reachable(&self, units: &[hecs::Entity]) -> crate::fast::FastSet<Position> {
        self.known(|k| self.world.reachable_squares_known(units, k))
    }

    pub fn reachable_from(
        &self,
        units: &[hecs::Entity],
        from: Position,
    ) -> crate::fast::FastSet<Position> {
        self.known(|k| self.world.reachable_squares_from_known(units, from, k))
    }

    pub fn reaches_any(&self, units: &[hecs::Entity], targets: &[Position]) -> bool {
        self.known(|k| self.world.reaches_any_known(units, targets, k))
    }

    pub fn unreached_region(
        &self,
        units: &[hecs::Entity],
        targets: &[Position],
    ) -> Option<crate::fast::FastSet<Position>> {
        self.known(|k| self.world.unreached_region_known(units, targets, k))
    }

    pub fn reach_signature(
        &self,
        units: &[hecs::Entity],
    ) -> Option<crate::unit::pathing::ReachSignature> {
        self.world.reach_signature(units)
    }

    pub fn spell(&self, spell: SpellId) -> &'a SpellDef {
        self.world.content().rules.spells.get(spell)
    }
}
