//! What one player may know of the game: all of its own, and of the others only what it can see
//! or has explored. An AI wizard reads the game through this and plays through
//! [`World::apply`], so it cannot see more than a human player does.
//!
//! The view borrows the game for as long as it lives, so it is made where it is read and let go
//! before a command is sent. It is cheap to make: what a player sees now (`visibility`) is worked
//! out the first time it is asked for.
//!
//! The rule it keeps: the *lists* are limited to what the player knows (its own units and
//! cities, the cities of others on squares it has explored, the units on squares it sees now,
//! the terrain, lairs and nodes of explored squares). A handle that comes out of a list (a unit
//! or a city) may then be asked about freely, as a player may look at a unit it sees.
//! Tests: `tests/it/c9_knowledge.rs`, and the modules of class 9 that read through a player's view.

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
use crate::unit::pathing::grid::{Known, Unexplored};
use crate::world::World;

/// What the player may read of another wizard's city: the enemy city screen of the original
/// (`Enemy_City_Screen`), which is what a human gets. The size and name, the race, the citizens,
/// the units standing in it (invisible ones left out), the enchantments with who cast each, and
/// the buildings. Not the production, the gold or the food: the screen shows none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CityReport {
    pub city: hecs::Entity,
    pub owner: PlayerId,
    pub position: Position,
    pub race: Option<crate::rules::RaceId>,
    /// The owner's fortress city (the screen calls it the capital).
    pub fortress: bool,
    /// Citizens in all (zero is an outpost).
    pub figures: u32,
    pub farmers: u32,
    pub workers: u32,
    pub rebels: u32,
    /// What is built, in build order (a replaced building stays in the list).
    pub buildings: Vec<crate::rules::BuildingId>,
    /// The lasting spells on the city, each with the wizard who cast it.
    pub enchantments: Vec<(SpellId, PlayerId)>,
    /// The owner's units standing in it, in creation order. Invisible units are not listed.
    pub garrison: Vec<hecs::Entity>,
    /// Does the owner's summoning circle stand in it? The cityscape draws it.
    pub summoning_circle: bool,
}

/// What the special tiles in a city's area give it, all of them counted (whoever else works a
/// tile too): what the city could specialize in.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CitySpecials {
    pub gold: f32,
    pub mana: f32,
    pub food: f32,
    /// Percent off the cost of military units (coal, iron).
    pub unit_cost_percent: f32,
    /// Nightshade plants.
    pub nightshade: u32,
    /// Percent of production the land itself gives (forest, hills, mountains, desert, nature and
    /// chaos nodes), over the whole area.
    pub terrain_production: f32,
    /// River squares (two food each, whatever they are laid on).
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
    seen: [OnceCell<Vec<bool>>; 2],
    /// A number the caller works out once for this view (see [`PlayerView::memo`]).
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

    /// One number of the caller's (the AI's average unit strength), worked out by `compute` on
    /// the first call and kept for the life of the view. A view borrows the game, so the game
    /// cannot change under it: the kept number is the one a new call would give. The view holds
    /// one slot; every caller of one view must ask for the same number.
    pub fn memo(&self, compute: impl FnOnce() -> Option<f32>) -> Option<f32> {
        *self.memo.get_or_init(compute)
    }

    // ---- the game and the player's own state ---------------------------------------

    /// The definitions of the game, which are public.
    pub fn content(&self) -> &'a Content {
        self.world.content()
    }

    /// Has the game ended?
    /// The name of the `index`th city of a race (see [`World::city_name_for`]).
    pub fn city_name_for(&self, race: crate::rules::RaceId, index: usize) -> String {
        self.world.city_name_for(race, index)
    }

    /// The player's gold and mana.
    pub fn treasury(&self) -> Treasury {
        self.world.player(self.me).map_or(
            Treasury {
                gold: HalfInt::ZERO,
                mana: HalfInt::ZERO,
            },
            |p| p.treasury(),
        )
    }

    /// Has the player lost everything?
    pub fn is_defeated(&self) -> bool {
        self.world.player(self.me).is_some_and(|p| p.is_defeated())
    }

    /// Whether nobody deals with the player any more (`World::out_of_diplomacy`): a defeated
    /// wizard, or a race with nothing left, which it may become during its own turn.
    pub fn out_of_diplomacy(&self) -> bool {
        self.world.out_of_diplomacy(self.me)
    }

    /// The offers made to the player at the turn change that wait for an answer.
    pub fn offers(&self) -> Vec<crate::player::offer::Offer> {
        self.world.offers(self.me)
    }

    /// The player's wizard, if it has one.
    pub fn wizard(&self) -> Option<crate::wizard::entity::Wizard<'a>> {
        self.world.wizard(self.me)
    }

    /// What the player's income and expenses come to this turn.
    pub fn budget(&self) -> Budget {
        self.world.budget(self.me)
    }

    /// [`PlayerView::budget`] as it would be with the tax rate at `rate`: what the player sees on
    /// its screen as it moves the rate, before it sets one.
    pub fn budget_at_tax(&self, rate: u8) -> Budget {
        self.world.budget_at_tax(self.me, rate)
    }

    /// The spells on offer for research.
    pub fn research_choices(&self) -> Vec<SpellId> {
        self.world
            .wizard(self.me)
            .map(|w| w.candidates())
            .unwrap_or_default()
    }

    /// What casting a spell overland costs the player.
    pub fn casting_cost(&self, spell: SpellId) -> i32 {
        self.world.casting_cost(self.me, spell, false)
    }

    /// The spell as the player's wizard sees it: its costs and upkeep (`World::spell_facts`).
    pub fn spell_facts(&self, spell: SpellId) -> Option<crate::spell::facts::SpellFacts> {
        self.world.spell_facts(self.me, spell)
    }

    /// The other wizards casting the Spell of Mastery and the mana each has still to pay.
    pub fn rival_mastery_casters(&self) -> Vec<(PlayerId, i32)> {
        let mut found = self.world.mastery_casters();
        found.retain(|&(p, _)| p != self.me);
        found
    }

    /// Whether the Spell of Mastery is open to the player (`RuleSettings::spell_of_mastery`).
    pub fn mastery_open(&self) -> bool {
        self.world.mastery_open_to(self.me)
    }

    /// Is the player another wizard (not the neutral player or the monsters)?
    pub fn is_rival_wizard(&self, other: PlayerId) -> bool {
        other != self.me && self.world.is_wizard(other)
    }

    /// Is the player another one that takes part in diplomacy: a wizard or the neutral player of a
    /// race (not the monsters)? A computer player talks to, quarrels with and makes treaties with
    /// these; what needs the wizard itself (the spells) still asks for it.
    pub fn is_diplomat(&self, other: PlayerId) -> bool {
        other != self.me
            && self.world.takes_part_in_diplomacy(other)
            && !self.world.is_dormant(other)
    }

    /// Whether a wizard the player is at war with has a book in one of `realms` (the books of a
    /// wizard are on show in the diplomacy screen).
    pub fn rival_at_war_has_books(&self, realms: &[Realm]) -> bool {
        self.rivals_at_war().into_iter().any(|p| {
            self.world
                .wizard(p)
                .is_some_and(|w| realms.iter().any(|&r| w.books_in(r) > 0))
        })
    }

    /// The players in diplomacy still in the game that the player is at war with: wizards and the
    /// players of the races alike (task 988; only the magic sets them apart). What needs the
    /// wizard itself asks [`PlayerView::rivals_at_war`].
    pub fn foes_at_war(&self) -> Vec<PlayerId> {
        self.world
            .player_ids()
            .into_iter()
            .filter(|&p| {
                self.is_diplomat(p)
                    && self.world.player(p).is_some_and(|q| !q.is_defeated())
                    && self.treaty_with(p) == crate::diplomacy::Treaty::War
            })
            .collect()
    }

    /// The wizards still in the game that the player is at war with.
    pub fn rivals_at_war(&self) -> Vec<PlayerId> {
        self.world
            .player_ids()
            .into_iter()
            .filter(|&p| {
                self.is_rival_wizard(p)
                    && self.world.player(p).is_some_and(|q| !q.is_defeated())
                    && self.treaty_with(p) == crate::diplomacy::Treaty::War
            })
            .collect()
    }

    /// How many wizards the player has met that have met `victim` too (the wizards' screen shows
    /// whom a met wizard knows): those Subversion sets against it.
    pub fn met_by_both(&self, victim: PlayerId) -> u32 {
        let d = &self.world.diplomacy;
        self.world
            .player_ids()
            .into_iter()
            .filter(|&w| w != self.me && w != victim && self.world.is_wizard(w))
            .filter(|&w| d.have_met(self.me, w) && d.have_met(w, victim))
            .count() as u32
    }

    /// The treaty the player has with another wizard (a player knows its own treaties).
    pub fn treaty_with(&self, other: PlayerId) -> crate::diplomacy::Treaty {
        self.world.treaty(self.me, other)
    }

    /// Whether a peace period still runs between the player and another: it has promised not to
    /// attack.
    pub fn peace_period_with(&self, other: PlayerId) -> bool {
        self.world
            .diplomacy
            .stance(self.me, other)
            .is_some_and(|s| s.peace_duration > 0)
    }

    /// What the player's power makes this turn: the split, the research and the mana upkeep.
    pub fn income(&self) -> crate::wizard::magic_income::Income {
        self.world.income(self.me)
    }

    /// [`PlayerView::income`] as it would be with the power split as given, as the player sees it
    /// on its screen before it sets one; `None` for a split the game refuses.
    pub fn income_at_split(
        &self,
        mana: u8,
        research: u8,
        skill: u8,
    ) -> Option<crate::wizard::magic_income::Income> {
        self.world.income_at_split(self.me, mana, research, skill)
    }

    /// What researching a spell would cost the player (the Spell of Mastery's depends on the
    /// spells it knows).
    pub fn research_cost(&self, spell: SpellId) -> i32 {
        self.world
            .wizard(self.me)
            .map_or(0, |m| m.research_cost(self.world.content(), spell))
    }

    /// A spell that has been paid for over several turns and now waits for its target (or takes
    /// effect at the turn's end).
    pub fn paid_spell(&self) -> Option<SpellId> {
        self.world.wizard(self.me).and_then(|m| m.casting_paid())
    }

    /// Does casting the spell ask for a target?
    pub fn spell_needs_target(&self, spell: SpellId) -> bool {
        self.world.spell_needs_target(self.me, spell)
    }

    /// Would the game accept the spell aimed at the target? (The rules the cast would be checked
    /// by; nothing is cast.)
    pub fn can_aim(&self, spell: SpellId, target: Option<crate::rules::exec::Target>) -> bool {
        self.world.check_target(self.me, spell, target).is_ok()
    }

    /// Is there a free hero a hero-bringing spell could find for the player? (`true` for any other
    /// spell.)
    pub fn hero_to_summon(&self, spell: SpellId) -> bool {
        self.world.units().hero_to_summon(self.me, spell)
    }

    /// The lasting spells on one of the player's units.
    pub fn unit_enchantments(&self, unit: hecs::Entity) -> Vec<SpellId> {
        self.world
            .units()
            .unit_enchantments(unit)
            .into_iter()
            .map(|(s, _)| s)
            .collect()
    }

    /// The lasting spells on a city.
    pub fn city_enchantments(&self, city: hecs::Entity) -> Vec<SpellId> {
        self.world
            .spells()
            .city_enchantments(city)
            .into_iter()
            .map(|(s, _)| s)
            .collect()
    }

    /// The lasting spells on a city that another wizard cast.
    pub fn city_curses(&self, city: hecs::Entity) -> Vec<SpellId> {
        self.world
            .spells()
            .city_enchantments(city)
            .into_iter()
            .filter(|&(_, caster)| caster != self.me)
            .map(|(s, _)| s)
            .collect()
    }

    /// Whether the square `at` is in the worked area of a city on `city` (`economy::works`).
    pub fn city_works(&self, city: Position, at: Position) -> bool {
        self.world
            .map()
            .is_some_and(|m| crate::city::economy::works(m.width(), city, at))
    }

    /// The percent of what the wizard puts into alchemy that comes back.
    pub fn alchemy_percent(&self) -> i32 {
        self.world.alchemy_percent(self.me)
    }

    /// The strength the wizard's cast of `spell` attacks a global enchantment with
    /// (`World::global_attack_strength`).
    pub fn global_attack_strength(&self, spell: SpellId, extra: u32) -> Option<u32> {
        self.world.global_attack_strength(self.me, spell, extra)
    }

    /// Whether a cast of `spell` on a global enchantment cannot fail.
    pub fn global_attack_certain(&self, spell: SpellId) -> bool {
        self.world.global_attack_certain(spell)
    }

    /// How hard the global enchantment `instance` is to dispel, its caster's retorts counted;
    /// `None` if there is no such instance.
    pub fn global_difficulty(&self, instance: hecs::Entity) -> Option<u32> {
        let spells = self.world.spells();
        let (spell, caster) = (spells.def(instance)?, spells.caster_player(instance)?);
        Some(self.world.dispel_difficulty(spell, Some(caster)))
    }

    /// The chance (0 to 1) that the player's `spell` ends `held`, cast by `caster`
    /// (`World::dispel_odds`).
    pub fn dispel_odds(&self, spell: SpellId, held: SpellId, caster: PlayerId) -> f32 {
        self.world.dispel_odds(self.me, spell, held, caster)
    }

    /// The fallen hero a computer wizard would bring back with Resurrection (`hero::kind`),
    /// if any.
    pub fn resurrection_pick(&self) -> Option<usize> {
        self.world.units().ai_resurrection_pick()
    }

    /// What Cruel Unminding takes on average, cast with the player's casting power
    /// (`World::expected_unminding`).
    pub fn expected_unminding(&self) -> f32 {
        World::expected_unminding(&self.content().rules, self.casting_power())
    }

    /// The mana Drain Power takes on average (`World::expected_drain`).
    pub fn expected_drain(&self) -> f32 {
        self.world.expected_drain()
    }

    /// Who keeps the global enchantment `instance` going.
    pub fn global_caster(&self, instance: hecs::Entity) -> Option<PlayerId> {
        self.world.spells().caster_player(instance)
    }

    /// The spell another wizard is casting, as the player's Detect Magic shows it, or the Spell
    /// of Mastery, which every wizard sees.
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

    /// The share of the spellbooks of wizard `who` (the player, or one it has met: the books are
    /// on show on the wizards' screen) in `realms`; 0 for one it has not met.
    pub fn book_share(&self, who: PlayerId, realms: &[Realm]) -> f32 {
        if who != self.me && !self.world.diplomacy.have_met(self.me, who) {
            return 0.0;
        }
        self.world.wizard(who).map_or(0.0, |w| {
            let total = w.total_books().max(1) as f32;
            realms.iter().map(|&r| w.books_in(r) as f32).sum::<f32>() / total
        })
    }

    /// The curses on one of the player's cities: the spells other wizards cast on it, with who
    /// cast each.
    pub fn city_curses_by(&self, city: hecs::Entity) -> Vec<(SpellId, PlayerId)> {
        self.world
            .spells()
            .city_enchantments(city)
            .into_iter()
            .filter(|&(_, caster)| caster != self.me)
            .collect()
    }

    /// What `spell`, cast and kept by `caster`, would strike at `target` (`World::strike_preview`),
    /// of what the player sees: another's strike as it falls on the player.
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

    /// The lasting spells on the whole world that wizards at war with the player keep going, with
    /// the instance to aim Disjunction at.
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

    /// How much of a spell the wizard pays for in a turn: its casting skill and the mana of its
    /// heroes at the fortress. A spell costing more takes more turns.
    pub fn casting_power(&self) -> i32 {
        self.world
            .wizard(self.me)
            .map_or(0, |w| w.casting_skill(&self.world.content().rules))
            + self.world.hero_casting_skill(self.me)
            + self.world.overland_building_skill(self.me)
    }

    /// The proposals other wizards have made to the player and it has not answered.
    pub fn proposals_to_me(&self) -> Vec<Proposal> {
        self.world
            .diplomacy
            .proposals()
            .iter()
            .filter(|p| p.to == self.me)
            .copied()
            .collect()
    }

    // ---- its own units and cities --------------------------------------------------

    /// The player's heroes.
    pub fn my_heroes(&self) -> Vec<hecs::Entity> {
        self.world.units().hero_units(self.me)
    }

    /// The player's vault and the items waiting after a reward.
    pub fn armory(&self) -> crate::item::armory::Armory {
        self.world.items().armory(self.me)
    }

    /// The empty slots of one of the player's heroes: the slot number and what it takes.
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

    /// The player's own fortress.
    pub fn fortress(&self) -> Option<Position> {
        self.world.wizard(self.me).and_then(|w| w.fortress())
    }

    /// What the player has set its units to do (`Command::Task`), borrowed from its army ledger.
    pub fn tasks(&self) -> crate::unit::ledger::TasksRef<'a> {
        self.world.player_tasks(self.me)
    }

    pub fn my_units(&self) -> Vec<hecs::Entity> {
        self.world.units().player_units(self.me)
    }

    /// Whether the unit hides in its lair (`unit::Hiding`): it takes no action.
    pub fn unit_is_hiding(&self, unit: hecs::Entity) -> bool {
        self.world.units().unit_is_hiding(unit)
    }

    /// The player's cities (outposts too) and where they stand, oldest first.
    pub fn my_cities(&self) -> Vec<(hecs::Entity, Position)> {
        self.world.economy().cities_of(self.me)
    }

    /// The player's own unit with this creation number, if it is alive and still the player's
    /// (from the army ledger).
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

    /// Where one of the player's own units stands; `None` for a unit that is another's (the
    /// player is not told where it is, `seen_position`).
    pub fn own_position(&self, unit: hecs::Entity) -> Option<Position> {
        if !self.is_my_unit(unit) {
            return None;
        }
        self.world.units().unit_position(unit)
    }

    /// Where a unit is as far as the player knows: its own unit anywhere, another's only on a
    /// square in sight and when the player can make it out (task 952).
    pub fn seen_position(&self, unit: hecs::Entity) -> Option<Position> {
        let at = self.world.units().unit_position(unit)?;
        (self.is_my_unit(unit)
            || (self.sees(at) && self.world.economy().unit_visible_to(unit, self.me)))
        .then_some(at)
    }

    pub fn unit_stat(&self, unit: hecs::Entity, stat: Stat) -> i32 {
        self.world.units().unit_stat(unit, stat)
    }

    /// The movement the unit has in a turn.
    pub fn unit_max_moves(&self, unit: hecs::Entity) -> HalfInt {
        self.world.units().unit_max_moves(unit)
    }

    /// How far the unit sees, in squares.
    pub fn unit_sight(&self, unit: hecs::Entity) -> HalfInt {
        self.world.units().unit_sight(unit)
    }

    /// Movement points the unit has left this turn.
    pub fn unit_moves_left(&self, unit: hecs::Entity) -> HalfInt {
        self.world.units().unit_moves_left(unit)
    }

    /// `(current, maximum)` hit points over all figures.
    pub fn unit_hits(&self, unit: hecs::Entity) -> (u32, u32) {
        self.world.units().unit_hits(unit)
    }

    /// Whether the unit is a walker, by nature and by what it carries or has cast on it
    /// (`Economy::is_walker`): the only kind a ship fetches or a land route is planned for.
    pub fn is_walker(&self, unit: hecs::Entity) -> bool {
        self.world.economy().is_walker(unit)
    }

    /// [`PlayerView::is_walker`] for the unit in the stack it stands in
    /// (`Economy::is_walker_in_stack`): a stack with a Wind Walker is carried through the air.
    pub fn is_walker_in_stack(&self, unit: hecs::Entity) -> bool {
        self.world.economy().is_walker_in_stack(unit)
    }

    pub fn unit_has_ability(&self, unit: hecs::Entity, ability: Ability) -> bool {
        self.world.units().unit_has_ability(unit, ability)
    }

    /// Whether the unit is a spirit that can meld with a node.
    pub fn unit_can_meld(&self, unit: hecs::Entity) -> bool {
        self.world.units().unit_can_meld(unit)
    }

    /// Whether the unit heals the units that stand with it.
    pub fn unit_is_healer(&self, unit: hecs::Entity) -> bool {
        self.world.units().unit_is_healer(unit)
    }

    /// Whether one of the unit's abilities sets the flag (`Units::unit_has_flag`).
    pub fn unit_has_flag(
        &self,
        unit: hecs::Entity,
        flag: crate::rules::unit_flag::UnitFlag,
    ) -> bool {
        self.world.units().unit_has_flag(unit, flag)
    }

    /// Whether the unit can found a city.
    pub fn unit_is_settler(&self, unit: hecs::Entity) -> bool {
        self.world.units().unit_is_settler(unit)
    }

    /// Whether the unit sails or flies (a ship, a transport, a flier): what Wind Mastery speeds
    /// or slows.
    pub fn unit_is_ship_or_flier(&self, unit: hecs::Entity) -> bool {
        self.world.units().is_ship_or_flier(unit)
    }

    /// The units of `player` the player sees now (on a square in sight, and made out): what it
    /// knows of another's army.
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

    /// Whether the unit's weapons are magical (heroes, fantastic creatures, a flaming or blessed
    /// weapon): they hurt what normal weapons barely scratch.
    pub fn unit_has_magical_weapon(&self, unit: hecs::Entity) -> bool {
        self.world.units().unit_has_magical_weapon(unit)
    }

    /// How quickly the unit gets to a square (`unit::mobility`).
    pub fn unit_mobility(&self, unit: hecs::Entity) -> f32 {
        self.world.units().unit_mobility(unit)
    }

    /// How quickly a party gets to a square: the slowest unit's pace, unless the stack is carried.
    pub fn party_mobility(&self, units: &[hecs::Entity]) -> f32 {
        self.world.units().party_mobility(units)
    }

    /// What the unit adds to a battle at full health (`UnitView::unit_power`, the measured ratings).
    pub fn unit_power(&self, unit: hecs::Entity) -> f32 {
        self.world.units().unit_power(unit)
    }

    /// What the unit would add to a battle with the spell lasting on it (`UnitView::unit_power_with_spell`).
    pub fn unit_power_with_spell(&self, unit: hecs::Entity, spell: SpellId) -> f32 {
        self.world.units().unit_power_with_spell(unit, spell)
    }

    /// Is the unit walking a path it was ordered to?
    pub fn unit_has_order(&self, unit: hecs::Entity) -> bool {
        self.world.unit_has_order(unit)
    }

    /// The square the unit's standing order walks to (the end of its path).
    pub fn unit_destination(&self, unit: hecs::Entity) -> Option<Position> {
        self.world.unit_destination(unit)
    }

    /// The magic nodes on explored squares: where each stands, who holds it, whether a Guardian
    /// Spirit does, whether it is warped.
    pub fn nodes(&self) -> Vec<crate::feature::entity::NodeInfo> {
        self.world
            .economy()
            .nodes()
            .into_iter()
            .filter(|n| self.explored(n.pos))
            .collect()
    }

    /// Is the engineer at work on a road?
    pub fn unit_builds_road(&self, unit: hecs::Entity) -> bool {
        self.world.unit_building_road(unit)
    }

    /// The unit's standing order.
    pub fn unit_order(&self, unit: hecs::Entity) -> Option<crate::unit::Order> {
        self.world.unit_order(unit)
    }

    /// Whether a road can be built on the square (not on water): a way that crosses water (a ship's
    /// square) is no way for a road.
    pub fn road_possible(&self, at: Position) -> bool {
        self.world.turns_to_build_road(at).is_some()
    }

    /// Is there a road on an explored square?
    pub fn has_road(&self, at: Position) -> bool {
        self.explored(at)
            && self
                .world
                .map()
                .is_some_and(|m| m.plane(at.plane).has_road(at.x as i32, at.y as i32))
    }

    /// The squares of the way the stack would walk to `to` (the start left out), `None` when it
    /// has none.
    pub fn path(&self, units: &[hecs::Entity], to: Position) -> Option<Vec<Position>> {
        self.known(|k| self.world.find_path_known(units, to, k))
    }

    /// The path an order to walk to `to` is planned on (task 953): over the squares the player
    /// has explored as they are, and over the others as open ground at one step each, whatever
    /// is there; of the units, only those in sight, and the explored cities and lairs, stop it.
    /// What the walk meets that was not known, it stops at (`World::go_to`).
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

    /// [`PlayerView::way`] as an order is planned: the squares not explored are open ground
    /// (`PlayerView::plan_path`), so the way and its turns are what the player expects, not what
    /// is there (task 953).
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

    /// [`PlayerView::known`] for an order as it is planned: the squares not explored are open
    /// ground (task 953).
    pub(crate) fn planned<R>(&self, search: impl FnOnce(&Known) -> R) -> R {
        let explored = |at: Position| self.explored(at);
        let sees = |at: Position| self.sees_now(at);
        search(&Known {
            explored: &explored,
            sees: &sees,
            unexplored: Unexplored::Flat,
        })
    }

    /// Run a search over what this player knows of the map: the squares it has not explored are
    /// not walked over and a target on one is not answered (task 953).
    fn known<R>(&self, search: impl FnOnce(&Known) -> R) -> R {
        let explored = |at: Position| self.explored(at);
        let sees = |at: Position| self.sees(at);
        search(&Known {
            explored: &explored,
            sees: &sees,
            unexplored: Unexplored::Closed,
        })
    }

    /// The way the stack would walk from `from` (its square or another) to `to`, each square
    /// with the turns until it stands there (`World::way`).
    pub fn way(
        &self,
        units: &[hecs::Entity],
        from: Position,
        to: Position,
    ) -> Option<Vec<(Position, u32)>> {
        self.known(|k| self.world.way_known(units, from, to, k))
    }

    /// The units aboard a ship (they stay aboard in a port until they step ashore).
    pub fn passengers_of(&self, ship: hecs::Entity) -> Vec<hecs::Entity> {
        self.world.economy().passengers_of(ship)
    }

    /// The food a unit eats per turn.
    pub fn unit_food(&self, unit: hecs::Entity) -> f4x_def::half_int::HalfInt {
        self.world.units().unit_food(unit)
    }

    /// The food these units eat together per turn.
    pub fn food_of(&self, units: &[hecs::Entity]) -> f4x_def::half_int::HalfInt {
        self.world.units().food_of(units)
    }

    /// The race of a city.
    pub fn city_race(&self, city: hecs::Entity) -> Option<f4x_def::rules::RaceId> {
        self.world.economy().city_race(city)
    }

    /// The player's own people: a wizard's capital race, an independent race player's race.
    pub fn my_race(&self) -> Option<f4x_def::rules::RaceId> {
        self.wizard()
            .and_then(|w| w.capital_race())
            .or_else(|| self.world.race_of_player(self.me))
    }

    /// What one of the player's own cities has built (nothing for another's: see `city_report`).
    pub fn city_buildings(&self, city: hecs::Entity) -> Vec<crate::rules::BuildingId> {
        if !self.is_my_city(city) {
            return Vec::new();
        }
        self.world.city_buildings(city)
    }

    /// Is the city the player's own? What a city makes, builds and costs is read of its own
    /// cities only; of another wizard's the player has the `city_report`.
    fn is_my_city(&self, city: hecs::Entity) -> bool {
        self.world.economy().city_owner(city) == Some(self.me)
    }

    /// What one of the player's cities is building (nothing for another's: see `city_report`).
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

    pub fn buy_cost(&self, city: hecs::Entity) -> Option<HalfInt> {
        if !self.is_my_city(city) {
            return None;
        }
        self.world.economy().buy_cost(city)
    }

    /// The figures of one of the player's cities (food, production, gold, ...); `None` for
    /// another's, of which the player has the citizens in `city_report`.
    pub fn city_economy(&self, city: hecs::Entity) -> Option<CityEconomy> {
        if !self.is_my_city(city) {
            return None;
        }
        self.world.kept_city_economy(city)
    }

    /// What one of the player's cities made as the round began (`world/tally.rs`); `None` for
    /// another's or a city founded since.
    pub fn my_city_output(&self, city: hecs::Entity) -> Option<crate::world::tally::CityOutput> {
        if !self.is_my_city(city) {
            return None;
        }
        let at = self.world.city_position(city)?;
        self.world.tally().city_at(at).copied()
    }

    /// How strong a player was as the round began: the all-seeing aggregate the diplomacy weighs
    /// a wizard by, the same whatever this player has explored (`world/tally.rs`).
    pub fn strength(&self, player: PlayerId) -> crate::world::tally::Strength {
        self.world.tally().strength(player)
    }

    /// The figures of one of the player's cities as they would be with `spell` cast by the player
    /// and lasting: on the city for a spell on a city, kept by the wizard for any other (a global
    /// enchantment). The same as [`PlayerView::city_economy`] for a spell that changes nothing
    /// there, or is on the city already; `None` for another's city (task 875).
    pub fn city_economy_with_spell(
        &self,
        city: hecs::Entity,
        spell: SpellId,
    ) -> Option<CityEconomy> {
        self.city_economy_under(city, spell, self.me)
    }

    /// The experience a unit built in one of the player's cities starts with, now and with `spell`
    /// cast on the city by the player; `None` for another's city.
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

    /// [`PlayerView::city_economy_with_spell`] with the spell cast by `caster`: what another
    /// wizard's curse on the city, or its global enchantment, would do to one of the player's own
    /// cities (what the player can see of a spell's harm; another's city has no figures to see).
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

    /// The figures of one of the player's cities as they would be without the lasting `spell`
    /// `caster` keeps on it or on the world (what a dispel would end, task 892); `None` for
    /// another's city.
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

    /// The food the player's cities would add if half of their workers went to the fields: what
    /// an army that eats more can still be fed with, at the cost of production (the balance of
    /// farmers puts people there as the food is needed).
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

    /// The units the player knows to stand in a city or on a square: nothing for a square it
    /// has not explored; its own units there; and another player's only when the square is in
    /// sight now and the unit can be made out (as `hostile_at`). Of another wizard's city it has
    /// explored but does not see, `city_report` lists the units, as the enemy city screen does.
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

    /// The game's difficulty: 0 intro, 1 easy, 2 normal, 3 hard, 4 extreme, 5 impossible.
    pub fn difficulty(&self) -> u8 {
        self.world.difficulty()
    }

    /// The settings the game was set up with.
    pub fn settings(&self) -> &'a crate::world::setting::GameSettings {
        self.world.settings()
    }

    /// The land the wizards share and the cities it allows each before it is crowded
    /// (`diplomacy`): figures of the map and the settings.
    pub fn land_size(&self) -> i32 {
        self.world.land_size()
    }

    /// See [`PlayerView::land_size`].
    pub fn city_allowance(&self) -> i32 {
        self.world.city_allowance()
    }

    /// The players whose units stand near the player's cities without a treaty (`trespass.rs`).
    pub fn trespassers(&self) -> Vec<PlayerId> {
        self.world.trespassers(self.me)
    }

    // ---- what it knows of the world ------------------------------------------------

    /// Does a diagonal step cost more than a straight one, in movement and in sight (the setting
    /// `diagonal_extra_cost`)?
    pub fn diagonal_extra_cost(&self) -> bool {
        self.world.settings.basic.diagonal_extra_cost
    }

    /// Has the player explored the square?
    pub fn explored(&self, at: Position) -> bool {
        self.world.is_explored(self.me, at)
    }

    /// How many squares within the sight `look` of `at` the player has not explored (moved from
    /// `f4x-ai`'s scouting, task 898: the movement helper asks it of a scout's target too).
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

    /// The share (0 to 1) of a plane's squares the player has explored.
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

    /// Does the player see the square now?
    pub fn sees(&self, at: Position) -> bool {
        if let Some(sees) = self.world.cached_sees(self.me, at) {
            return sees;
        }
        let seen = self.seen[at.plane.index()]
            .get_or_init(|| self.world.economy().visibility(self.me, at.plane));
        let width = self.world.map().map_or(0, |m| m.width());
        seen.get((at.y * width + at.x) as usize)
            .copied()
            .unwrap_or(false)
    }

    /// [`PlayerView::sees`] counted from the game as it is now, never from the vision a turn
    /// keeps: a command that is under way (a walk of several steps) plans over what its player
    /// sees at each step, and the kept vision is brought up to date only when the command ends.
    fn sees_now(&self, at: Position) -> bool {
        let seen = self.seen[at.plane.index()]
            .get_or_init(|| self.world.economy().visibility(self.me, at.plane));
        let width = self.world.map().map_or(0, |m| m.width());
        seen.get((at.y * width + at.x) as usize)
            .copied()
            .unwrap_or(false)
    }

    /// What a land spell cast by the player would do to an explored square
    /// ([`World::square_change`], task 888).
    pub fn square_change(
        &self,
        spell: SpellId,
        at: Position,
    ) -> Option<crate::map::ground::SquareChange> {
        self.explored(at)
            .then(|| self.world.square_change(self.me, spell, at))
            .flatten()
    }

    /// The player's fortress moved by `spell` to its `city` ([`World::fortress_change`], task 888).
    pub fn fortress_change(
        &self,
        spell: SpellId,
        city: hecs::Entity,
    ) -> Option<crate::city::economy::Supposed> {
        self.world.fortress_change(self.me, spell, city)
    }

    /// The figures of one of the player's cities with a supposed change (task 888: a square of
    /// land, the fortress moved); `None` for another's city.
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

    /// What a supposed change adds to the player's power outside its cities' mana
    /// ([`World::power_change`]).
    pub fn power_change(&self, supposed: crate::city::economy::Supposed) -> i32 {
        self.world.power_change(self.me, supposed)
    }

    /// The power an explored node would give its owner with a square changed: a warped node's.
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

    /// The road squares Enchant Road would enchant at an explored square
    /// ([`World::roads_to_enchant`]).
    pub fn roads_to_enchant(&self, at: Position) -> usize {
        if self.explored(at) {
            self.world.roads_to_enchant(at)
        } else {
            0
        }
    }

    /// What `spell` cast by the player at `target` is expected to cost those it hits
    /// ([`World::strike_preview`], task 886), of what the player can know: its own units and
    /// cities, the units of others it sees now, and the cities of others on squares it has
    /// explored.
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

    /// The cities of other players on squares the player has explored.
    pub fn known_cities(&self) -> Vec<(hecs::Entity, PlayerId, Position)> {
        self.world
            .economy()
            .city_places(|owner, p| owner != self.me && self.explored(p))
    }

    /// Is the city its owner's fortress city (the wizard's seat)? Asked of a city the player has
    /// explored.
    pub fn is_fortress_city(&self, city: hecs::Entity) -> bool {
        self.world.economy().is_fortress_city(city)
    }

    /// The city on a square the player has explored.
    pub fn city_at(&self, at: Position) -> Option<hecs::Entity> {
        self.explored(at)
            .then(|| self.world.economy().city_at(at))
            .flatten()
    }

    pub fn city_owner(&self, city: hecs::Entity) -> Option<PlayerId> {
        self.world.economy().city_owner(city)
    }

    /// What the enemy city screen shows of a city of another player on a square the player has
    /// explored (`CityReport`); `None` for its own city, a city on a square it has not explored
    /// (the screen says "No Report") and a handle that is no city. It is read live: what the
    /// player explored once it may look at, as the human may, seen now or not.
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
            .filter(|&u| !units.unit_has_ability(u, Ability::new(32 /* invisibility */)))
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

    /// The special tiles in the area of one of the player's cities; `None` for another's.
    pub fn city_specials(&self, city: hecs::Entity) -> Option<CitySpecials> {
        if !self.is_my_city(city) {
            return None;
        }
        let at = self.world.city_position(city)?;
        Some(self.site_specials(at))
    }

    /// The special tiles in the area a city founded at `at` would work, as far as the player has
    /// explored them (what is not explored counts for nothing).
    pub fn site_specials(&self, at: Position) -> CitySpecials {
        let mut out = CitySpecials::default();
        let Some(map) = self.world.map() else {
            return out;
        };
        let grid = map.plane(at.plane);
        let features = &self.world.content().features;
        let nightshade = features.id_numbered(16); // nightshade
        for (p, _) in self.world.economy().city_area(at) {
            if !self.explored(p) {
                continue;
            }
            if grid.has_river(p.x as i32, p.y as i32) {
                out.rivers += 1;
            }
            out.terrain_production +=
                self.world
                    .economy()
                    .square_production(grid, p.x as i32, p.y as i32, false) as f32;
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

    /// Width and height of a plane of the map.
    pub fn map_size(&self) -> Option<(u32, u32)> {
        self.world.map().map(|m| (m.width(), m.height()))
    }

    /// The least distance between two cities in this game (the `min_city_distance` setting).
    pub fn min_city_distance(&self) -> u32 {
        u32::from(self.world.settings().rules.min_city_distance)
    }

    /// The size at which a city stops growing in this game (the `max_city_size` setting).
    pub fn max_city_size(&self) -> u32 {
        u32::from(self.world.settings().rules.max_city_size)
    }

    /// How many units may stand on `at` when a stack walks in (`World::tile_limit`).
    pub fn tile_limit(&self, at: crate::map::Position) -> usize {
        self.world.tile_limit(at)
    }

    /// Most units that may stand on one square in this game.
    pub fn max_tile(&self) -> usize {
        self.world.max_tile()
    }

    /// Whether the unit keeps order in a city it stands in: only normal units and heroes do
    /// (half a rebel each; fantastic creatures defend but do not police).
    pub fn is_garrison(&self, unit: hecs::Entity) -> bool {
        self.world.units().is_garrison(unit)
    }

    /// Most units one side fights with in a battle in this game.
    pub fn max_battle_side(&self) -> usize {
        self.world.max_battle_side()
    }

    /// Hostile units or a hostile city on a square the player sees now (`None` if there is
    /// nothing, or the square is out of sight: the player does not know). The units are those
    /// it can make out.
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

    /// The units of wizards at war with the player on the squares within `radius` of `at` that
    /// it sees now (the units it can make out), as one stack per square.
    pub fn enemies_near(&self, at: Position, radius: i32) -> Vec<(Position, Vec<hecs::Entity>)> {
        self.units_of_near(&self.rivals_at_war(), at, radius)
    }

    /// [`PlayerView::enemies_near`] for every player at war with the player
    /// ([`PlayerView::foes_at_war`]).
    pub fn foes_near(&self, at: Position, radius: i32) -> Vec<(Position, Vec<hecs::Entity>)> {
        self.units_of_near(&self.foes_at_war(), at, radius)
    }

    /// The units of the players `at_war` on the squares within `radius` of `at` that the player
    /// sees now, as one stack per square.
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

    /// The class of terrain on an explored square.
    pub fn terrain_class(&self, at: Position) -> Option<TerrainClass> {
        self.explored(at)
            .then(|| self.world.economy().terrain_class_at(at))
            .flatten()
    }

    /// Is there a river on an explored square?
    pub fn has_river(&self, at: Position) -> bool {
        self.explored(at)
            && self
                .world
                .map()
                .is_some_and(|m| m.plane(at.plane).has_river(at.x as i32, at.y as i32))
    }

    /// The power an explored node gives its owner this turn ([`World::node_power`]: its size,
    /// the owner's retorts, a warp).
    pub fn node_power(&self, node: &crate::feature::entity::NodeInfo) -> i32 {
        if self.explored(node.pos) {
            self.world.node_power(node)
        } else {
            0
        }
    }

    /// Is an explored square corrupted?
    pub fn is_corrupted(&self, at: Position) -> bool {
        self.explored(at) && self.world.is_corrupted(at)
    }

    /// Who raised the volcano on an explored square, if a spell raised one there.
    pub fn volcano_owner(&self, at: Position) -> Option<PlayerId> {
        self.explored(at)
            .then(|| self.world.economy().volcano_at(at))
            .flatten()
    }

    /// What Change Terrain would turn an explored square into, `None` when it cannot be cast on
    /// the square.
    pub fn change_terrain_result(&self, at: Position) -> Option<TerrainClass> {
        self.explored(at)
            .then(|| self.world.change_terrain_result(at).ok())
            .flatten()
    }

    /// The mineral Transmute would make of the one on an explored square, `None` when there is
    /// none it can change.
    pub fn transmute_result(&self, at: Position) -> Option<crate::map::FeatureId> {
        self.explored(at)
            .then(|| self.world.transmute_result(at).ok())
            .flatten()
    }

    /// The weapons the ores and the alchemists guild of one of the player's cities give the units
    /// it trains (`economy::city_weapon_quality`): 0 where its cities work no ore at all. `None`
    /// for another's city.
    pub fn city_ore_weapons(&self, city: hecs::Entity) -> Option<u8> {
        self.is_my_city(city)
            .then(|| self.world.city_ore_weapons(city, self.me))
    }

    /// Is there an enchanted road on an explored square (every road on Myrror is one)?
    pub fn has_enchanted_road(&self, at: Position) -> bool {
        self.explored(at)
            && self.world.map().is_some_and(|m| {
                let grid = m.plane(at.plane);
                (at.plane == crate::map::Plane::Myrror && grid.has_road(at.x as i32, at.y as i32))
                    || grid.has_enchanted_road(at.x as i32, at.y as i32)
            })
    }

    /// Is an explored square under a magic node's influence?
    pub fn in_node(&self, at: Position) -> bool {
        self.explored(at) && self.world.economy().node_covering(at).is_some()
    }

    /// Is there a guarded site on an explored square?
    pub fn has_lair(&self, at: Position) -> bool {
        self.explored(at) && self.world.economy().lair_at(at).is_some()
    }

    /// The guarded sites the player has explored (a tower once, where it is kept; `towers` gives
    /// the squares of a tower on each plane).
    pub fn lair_sites(&self) -> Vec<Position> {
        self.world
            .economy()
            .lairs()
            .into_iter()
            .map(|l| l.pos)
            .filter(|&p| self.explored(p))
            .collect()
    }

    /// What the site on an explored square looked to be worth when its guards came
    /// (`feature::lair::apparent_strength`): all the player knows of guards it has not seen.
    pub fn lair_apparent(&self, at: Position) -> Option<u32> {
        if !self.explored(at) {
            return None;
        }
        self.world.economy().lair_at(at)?.apparent
    }

    /// The towers the player has seen, on the planes it has seen them on, and whether each still
    /// has its guards. A stack standing on a tower with none can change plane.
    pub fn towers(&self) -> Vec<(Position, bool)> {
        let economy = self.world.economy();
        let mut found = Vec::new();
        for lair in economy.lairs() {
            if !economy.is_tower(lair.pos) {
                continue;
            }
            for plane in crate::map::Plane::all() {
                let at = Position { plane, ..lair.pos };
                if self.explored(at) {
                    found.push((at, lair.intact));
                }
            }
        }
        found
    }

    /// Could the stack change plane where it stands?
    pub fn can_shift_plane(&self, units: &[hecs::Entity]) -> bool {
        // Off a tower the game refuses a crossing into a square held by an enemy or one without
        // room (planar travel, an Astral Gate), so this asks the same.
        let Ok(to) = self.world.economy().can_shift_plane(units) else {
            return false;
        };
        // In a tower the stack is on both planes already: nobody else can be there.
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

    /// The explored stands nobody holds: a lair without guards, or a cleared node or tower with
    /// no owner. Monsters settle in them.
    pub fn vacant_zones(&self) -> Vec<Position> {
        self.world
            .economy()
            .lairs()
            .into_iter()
            .map(|l| l.pos)
            .filter(|&p| self.explored(p) && self.world.vacant_zone(p).is_some())
            .collect()
    }

    /// What guards the site on a square, once the player has fought for it (otherwise the
    /// player does not know).
    pub fn lair_guards(&self, at: Position) -> Option<Vec<(UnitId, u32)>> {
        self.world.economy().lair_guards_known_to(at, self.me)
    }

    /// Could the player found a city on this explored square?
    pub fn can_found_city(&self, at: Position) -> bool {
        self.explored(at) && self.world.can_found_city(at).is_ok()
    }

    /// The square `dx`, `dy` away from `from`: the map wraps east and west and ends at the poles
    /// (`None` there).
    pub fn shift(&self, from: Position, dx: i32, dy: i32) -> Option<Position> {
        let grid = self.world.map()?.plane(from.plane);
        let y = from.y as i32 + dy;
        (0..grid.height() as i32).contains(&y).then(|| Position {
            plane: from.plane,
            x: grid.wrap_x(from.x as i32 + dx),
            y: y as u32,
        })
    }

    /// King-move distance with the east-west wrap; `None` across planes.
    pub fn distance(&self, a: Position, b: Position) -> Option<u32> {
        if a.plane != b.plane {
            return None;
        }
        let map = self.world.map()?;
        Some(map.plane(a.plane).chebyshev((a.x, a.y), (b.x, b.y)))
    }

    /// Is there a way for the stack to the square? (The game's own path check: the one an order
    /// to go there would use.)
    pub fn can_reach(&self, units: &[hecs::Entity], to: Position) -> bool {
        self.path(units, to).is_some()
    }

    /// Is there a way for the stack to the square as an order to go there is planned: the squares
    /// the player has not explored count as open ground, so a walk may be tried over them and
    /// stops at what it meets (task 953). `false` when the way is cut off by what the player
    /// knows (explored water around a scout), where the order would be refused.
    pub fn can_plan_to(&self, units: &[hecs::Entity], to: Position) -> bool {
        self.plan_path(units, to).is_some()
    }

    /// Every square the stack can walk to from where it stands (see `World::reachable_squares`):
    /// one search, for asking about many squares.
    pub fn reachable(&self, units: &[hecs::Entity]) -> crate::fast::FastSet<Position> {
        self.known(|k| self.world.reachable_squares_known(units, k))
    }

    /// [`PlayerView::reachable`] as if the stack stood on `from`, on either plane: where it could
    /// walk on after a door.
    pub fn reachable_from(
        &self,
        units: &[hecs::Entity],
        from: Position,
    ) -> crate::fast::FastSet<Position> {
        self.known(|k| self.world.reachable_squares_from_known(units, from, k))
    }

    /// Whether the stack can walk to any of the squares (one search that stops at the first).
    pub fn reaches_any(&self, units: &[hecs::Entity], targets: &[Position]) -> bool {
        self.known(|k| self.world.reaches_any_known(units, targets, k))
    }

    /// The squares the stack can walk to when it reaches none of `targets` (`None` when it
    /// reaches one): see `World::unreached_region`.
    pub fn unreached_region(
        &self,
        units: &[hecs::Entity],
        targets: &[Position],
    ) -> Option<crate::fast::FastSet<Position>> {
        self.known(|k| self.world.unreached_region_known(units, targets, k))
    }

    /// What decides the squares a stack can walk to: stacks with an equal signature reach the
    /// same squares, so a caller can search once for them all.
    pub fn reach_signature(
        &self,
        units: &[hecs::Entity],
    ) -> Option<crate::unit::pathing::ReachSignature> {
        self.world.reach_signature(units)
    }

    /// A spell's definition (the content is public).
    pub fn spell(&self, spell: SpellId) -> &'a SpellDef {
        self.world.content().rules.spells.get(spell)
    }
}
