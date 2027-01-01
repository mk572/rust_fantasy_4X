//! What the score options of a game do to its new world (`docs/game-settings.md` 5.4).

use f4x_def::settings::score_option::{FortressGift, FortressOf, MasterRetort, MasterWizard};

use crate::map::terrain::TerrainClass;
use crate::map::Position;
use crate::player::PlayerId;
use crate::world::rng::GameRng;
use crate::world::World;

/// The squares around a place, in the order the original looks for one.
const AROUND: [(i32, i32); 8] = [
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, -1),
    (0, 1),
    (1, -1),
    (1, 0),
    (1, 1),
];

impl World {
    /// What the options of the game do to the new world, once everything stands on it.
    pub fn start_with_options(&mut self, rng: &mut GameRng) {
        for player in self.wizards() {
            self.give_to_fortress(player, false, rng);
        }
        let options = self.option_rules();
        if options.corrupted_percent_per_level > 0 {
            self.scar_the_land(options.corrupted_percent_per_level, rng);
        }
        for player in self.wizards() {
            for (realm, spells) in &options.bookless_spells {
                self.open_bookless_spell(player, *realm, spells, rng);
            }
        }
        for human in self.humans() {
            self.start_with_hero(human, &options.human_start_hero);
        }
        if let Some(master) = &options.master_wizard {
            self.make_master(master, rng);
        }
        for human in self.humans() {
            // An Outlander got its spells as it became one.
            let outlander = self.content.rules.config.wizard.outlander;
            let is_one = |w: crate::wizard::entity::Wizard| outlander.is_some_and(|r| w.has(r));
            if !options.human_knows_spells || self.wizard(human).is_some_and(is_one) {
                continue;
            }
            let content = self.shared_content();
            if let Some(mut w) = self.wizard_mut(human) {
                w.know_the_library(&content);
            }
            self.refill_research(human, rng);
        }
    }

    fn start_with_hero(
        &mut self,
        human: PlayerId,
        heroes: &[(crate::rules::RaceId, crate::rules::UnitId)],
    ) {
        let Some(at) = self.wizard(human).and_then(|w| w.fortress()) else {
            return;
        };
        let race = (self.economy().city_at(at)).and_then(|c| self.economy().city_race(c));
        let hero = heroes.iter().find(|(r, _)| Some(*r) == race);
        let kind =
            hero.and_then(|&(_, unit)| crate::hero::kind::kind_of(&self.content.rules, unit));
        // A hero the game has switched off stays away.
        let _started = kind.map(|kind| self.spawn_hero(human, at, kind));
    }

    fn scar_the_land(&mut self, per_level: u32, rng: &mut GameRng) {
        let percent = per_level * (u32::from(self.settings.basic.difficulty) + 1);
        let Some((width, height)) = self.map.as_ref().map(|m| (m.width(), m.height())) else {
            return;
        };
        for plane in crate::map::Plane::all() {
            for y in 0..height {
                for x in 0..width {
                    let at = Position { plane, x, y };
                    if self.check_corrupt(at).is_ok() && rng.roll(100) <= percent {
                        self.corrupt(at);
                    }
                }
            }
        }
    }

    fn open_bookless_spell(
        &mut self,
        player: PlayerId,
        realm: crate::rules::Realm,
        spells: &[crate::rules::SpellId],
        rng: &mut GameRng,
    ) {
        let outlander = self.content.rules.config.wizard.outlander;
        let content = self.shared_content();
        let library = &content.settings.spell_library;
        let Some(mut w) = self.wizard_mut(player) else {
            return;
        };
        let barred = w.view().books_in(realm) > 0
            || outlander.is_some_and(|r| w.view().retorts().contains(&r));
        let open: Vec<_> = (spells.iter().copied())
            .filter(|&s| !w.view().knows(s))
            .filter(|&s| library.is_open(content.rules.spells.get(s)))
            .collect();
        if !barred && !open.is_empty() {
            let pick = rng.roll(open.len() as u32) as usize - 1;
            w.open_spell(open[pick]);
        }
    }

    /// What the options give a wizard's fortress, at the start or when the wizard has come back.
    pub(crate) fn give_to_fortress(&mut self, player: PlayerId, returned: bool, rng: &mut GameRng) {
        let human = self.is_human(player);
        let gifts: Vec<FortressGift> = (self.content.rules.config.city.fortress_gifts.iter())
            .filter(|g| g.is_for(human) && (g.after_return || !returned))
            .cloned()
            .collect();
        let Some(at) = self.wizard(player).and_then(|w| w.fortress()) else {
            return;
        };
        let Some(city) = self.economy().city_at(at) else {
            return;
        };
        // The ground first: a volcano comes with a mineral of its own.
        for gift in &gifts {
            self.lay_fortress_ground(player, at, gift, rng);
        }
        for gift in gifts {
            let race = self.economy().city_race(city);
            let of_race = (gift.race_buildings.iter())
                .filter(|(r, _)| race == Some(*r))
                .map(|(_, b)| b);
            let once = gift.buildings.iter().chain(of_race);
            let built: Vec<_> = (gift.free_buildings.iter())
                .chain(once.filter(|_| !returned))
                .copied()
                .collect();
            for b in built {
                self.scenario_set_building(city, b, true);
            }
            if returned {
                continue;
            }
            if let Some(ore) = gift.ore {
                self.lay_fortress_ore(at, ore, human);
            }
            if gift.weapons > 0 || !gift.armor.is_empty() {
                for unit in self.units().player_units(player) {
                    if self
                        .units()
                        .unit_def(unit)
                        .is_some_and(|d| d.kind.is_normal())
                    {
                        self.arm_unit(unit, gift.weapons, &gift.armor);
                    }
                }
            }
        }
    }

    fn has_river(&self, at: Position) -> bool {
        self.map
            .as_ref()
            .is_some_and(|m| m.plane(at.plane).has_river(at.x as i32, at.y as i32))
    }

    fn squares_around(&self, at: Position) -> Vec<Position> {
        let Some(map) = self.map.as_ref() else {
            return Vec::new();
        };
        let grid = map.plane(at.plane);
        let rows = 0..grid.height() as i32;
        AROUND
            .iter()
            .map(|(dx, dy)| (at.x as i32 + dx, at.y as i32 + dy))
            .filter(|(_, y)| rows.contains(y))
            .map(|(x, y)| Position {
                plane: at.plane,
                x: grid.wrap_x(x),
                y: y as u32,
            })
            .collect()
    }

    /// Land that is neither water nor a node.
    fn is_plain_land(&self, at: Position) -> bool {
        self.economy()
            .terrain_class_at(at)
            .is_some_and(|c| c != TerrainClass::Ocean && !c.is_node())
    }

    fn lay_fortress_ground(
        &mut self,
        player: PlayerId,
        at: Position,
        gift: &FortressGift,
        rng: &mut GameRng,
    ) {
        if gift.ground.is_none() && !gift.volcano {
            return;
        }
        let places = if !self.has_river(at) {
            vec![at]
        } else if gift.of == FortressOf::Human {
            self.squares_around(at)
        } else {
            Vec::new()
        };
        for place in places {
            if !self.is_plain_land(place) || self.has_river(place) {
                continue;
            }
            if gift.volcano {
                self.fortress_volcano(player, place, rng);
                continue;
            }
            let terrain = gift
                .ground
                .and_then(|class| self.content.terrains.first_of_class(class, place.plane));
            if let Some(terrain) = terrain {
                self.scenario_set_terrain(place, terrain);
            }
        }
    }

    /// Below the fortress, or on the first square around it with nothing in the ground.
    fn lay_fortress_ore(&mut self, at: Position, ore: f4x_def::map::FeatureId, human: bool) {
        let mut places = vec![at];
        places.extend(self.squares_around(at));
        let mineral = |w: &World, p: Position| {
            let map = w.map.as_ref()?;
            map.plane(p.plane).mineral(p.x as i32, p.y as i32)
        };
        // A computer wizard with such a vein beside its fortress gets no second one.
        if !human && places.iter().any(|&p| mineral(self, p) == Some(ore)) {
            return;
        }
        let place = places
            .into_iter()
            .find(|&p| self.is_plain_land(p) && mineral(self, p).is_none());
        if let Some((p, map)) = place.zip(self.map.as_mut()) {
            map.plane_mut(p.plane).set_mineral(p.x, p.y, Some(ore));
        }
    }

    /// One computer wizard gets books of every realm and all their spells.
    fn make_master(&mut self, master: &MasterWizard, rng: &mut GameRng) {
        let content = self.shared_content();
        let rules = &content.rules;
        let outlander = rules.config.wizard.outlander;
        let computers: Vec<PlayerId> = (self.wizards().into_iter())
            .filter(|&p| !self.is_human(p))
            .collect();
        let bookish = |&p: &PlayerId| {
            let w = self.wizard(p);
            w.is_some_and(|w| !outlander.is_some_and(|r| w.has(r)))
        };
        let mut open: Vec<PlayerId> = computers.iter().copied().filter(bookish).collect();
        if open.is_empty() {
            open = computers;
        }
        if open.is_empty() {
            return;
        }
        let player = open[rng.roll(open.len() as u32) as usize - 1];
        let Some(mut w) = self.wizard_mut(player) else {
            return;
        };
        let mut personality = w.view().personality();
        if master.never.contains(&personality) && !master.instead.is_empty() {
            let at = rng.roll(master.instead.len() as u32) as usize - 1;
            personality = master.instead[at];
            w.put(Some(personality));
        }
        let objective = w.view().objective();
        let mut retorts = w.view().retorts();
        retorts.retain(|r| !master.drops.contains(r));
        for (when, retort) in &master.retorts {
            let fits = match when {
                MasterRetort::Personality(p) => personality == *p,
                MasterRetort::Objective(o) => objective == Some(*o),
                MasterRetort::Any => true,
            };
            if fits && retorts.len() < master.retorts_up_to {
                retorts.insert(*retort);
            }
        }
        let books = crate::rules::BOOK_REALMS.iter().map(|&r| (r, master.books));
        w.set_sheet(rules, books.collect(), retorts);
        w.know_all_realms(&content);
        self.refill_research(player, rng);
    }
}
