//! World-wide spells and strikes on cities from afar.

use crate::rules::damage_type::DamageType;
use crate::spell::global_enchantment::GlobalEffect;
use rand::Rng as _;
use rand::SeedableRng;

use crate::map::{Plane, Position};
use crate::player::PlayerId;
use crate::world::rng::GameRng;
use f4x_def::rules::attack_nature::AttackNature;
use f4x_def::rules::realm::Realm;

use crate::rules::effects::DamageTraits;
use crate::unit::Hurt;
use crate::world::{Event, World};

impl World {
    pub(crate) fn process_world_enchantments(&mut self, rng: &mut GameRng) -> Vec<Event> {
        self.raise_again();
        self.stir_riots(rng);
        let mut events = Vec::new();
        let players: Vec<PlayerId> = crate::player::ids(&self.ecs);
        for player in players {
            if self.has_global_effect(
                player,
                crate::spell::global_enchantment::GlobalEffect::GreatWasting,
            ) {
                events.extend(self.great_wasting(player, rng));
            }
            if self.has_global_effect(
                player,
                crate::spell::global_enchantment::GlobalEffect::Doomsday,
            ) {
                events.extend(self.doomsday(player, rng));
            }
            if self.has_global_effect(
                player,
                crate::spell::global_enchantment::GlobalEffect::RootsOfGenesis,
            ) {
                events.extend(self.roots_of_genesis(player, rng));
            }
            if self.has_global_effect(
                player,
                crate::spell::global_enchantment::GlobalEffect::Armageddon,
            ) {
                events.extend(self.armageddon(player, rng));
            }
            if self.has_global_effect(
                player,
                crate::spell::global_enchantment::GlobalEffect::MeteorStorm,
            ) {
                events.extend(self.meteor_storm(player, rng));
            }
        }
        events.extend(self.work_land(rng));
        events
    }

    fn work_land(&mut self, rng: &mut GameRng) -> Vec<Event> {
        let rules = &self.content.rules;
        let players: Vec<PlayerId> = crate::player::ids(&self.ecs);
        let mut spells: Vec<(crate::rules::SpellId, Vec<PlayerId>)> = Vec::new();
        for &player in &players {
            for spell in self.wizard(player).map(|w| w.global()).unwrap_or_default() {
                if rules.spells.get(spell).land_work.is_empty() {
                    continue;
                }
                match spells.iter_mut().find(|(s, _)| *s == spell) {
                    Some((_, keepers)) => keepers.push(player),
                    None => spells.push((spell, vec![player])),
                }
            }
        }
        let mut events = Vec::new();
        let content = self.content.clone();
        for (city, ..) in self.economy().cities() {
            let blessed: Vec<Position> = match self.ecs.get::<&Position>(city) {
                Ok(at) => (self.economy().city_area(*at).into_iter())
                    .map(|(at, _)| at)
                    .collect(),
                Err(_) => continue,
            };
            for (spell, _) in self.economy().city_spells(city) {
                for work in &content.rules.spells.get(spell).land_work {
                    events.extend(self.work_squares(work, &blessed, work.per_mille, rng));
                }
            }
        }
        for (spell, keepers) in spells {
            for work in &content.rules.spells.get(spell).land_work {
                let chance = work.per_mille
                    * if work.per_copy {
                        keepers.len() as u32
                    } else {
                        1
                    };
                let squares: Vec<Position> = {
                    let economy = self.economy();
                    economy
                        .cities()
                        .into_iter()
                        .filter(|(_, c, _)| keepers.contains(&c.owner) == work.own)
                        .filter(|(_, c, _)| players.contains(&c.owner))
                        .flat_map(|(_, _, at)| economy.city_area(at))
                        .map(|(at, _)| at)
                        .collect()
                };
                events.extend(self.work_squares(work, &squares, chance, rng));
            }
        }
        events
    }

    fn work_squares(
        &mut self,
        work: &crate::rules::LandWork,
        squares: &[Position],
        chance: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        use rand::RngExt as _;
        let content = self.content.clone();
        let mut events = Vec::new();
        for &at in squares {
            let (x, y) = (at.x as i32, at.y as i32);
            let Some(grid) = self.map.as_ref().map(|m| m.plane(at.plane)) else {
                return events;
            };
            let river = grid.has_river(x, y);
            let free = grid.mineral(x, y).is_none();
            let fits = if work.river {
                river
            } else {
                !river
                    && self
                        .economy()
                        .terrain_class_at(at)
                        .is_some_and(|c| work.on.contains(&c))
            };
            if !fits || (work.deposit.is_some() && !free) || rng.random_range(1..=1000) > chance {
                continue;
            }
            let terrain = work
                .becomes
                .and_then(|c| content.terrains.first_of_class(c, at.plane));
            if let Some(map) = self.map.as_mut() {
                let grid = map.plane_mut(at.plane);
                if let Some(id) = terrain {
                    grid.set(at.x, at.y, id);
                }
                if let Some(deposit) = work.deposit {
                    grid.set_mineral(at.x, at.y, Some(deposit));
                }
                events.push(Event::TerrainChanged { pos: at });
            }
        }
        events
    }

    /// What the land does by itself: corrupted ground decays, mountains break open and cool.
    pub(crate) fn change_land(&mut self, rng: &mut GameRng) -> Vec<Event> {
        use f4x_def::rules::LandResult;
        use rand::RngExt as _;
        let content = self.content.clone();
        let changes_on = |plane| -> Vec<&crate::rules::LandChange> {
            let climate = self.settings.climate_of(plane);
            (content.rules.config.land_changes.iter())
                .filter(|c| match (c.climates.is_empty(), c.or_spell) {
                    (true, None) => true,
                    (_, spell) => {
                        c.climates.contains(&climate)
                            || spell.is_some_and(|s| self.keeps_anywhere(s))
                    }
                })
                .collect()
        };
        let of_planes = [Plane::Arcanus, Plane::Myrror].map(|p| (p, changes_on(p)));
        let mut events = Vec::new();
        let Some((w, h)) = self.map.as_ref().map(|m| (m.width(), m.height())) else {
            return events;
        };
        for (plane, changes) in of_planes {
            if changes.is_empty() {
                continue;
            }
            for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
                let at = Position { plane, x, y };
                let Some(class) = self.economy().terrain_class_at(at) else {
                    continue;
                };
                if !changes.iter().any(|c| c.on.contains(&class)) {
                    continue;
                }
                let river = (self.map.as_ref())
                    .is_some_and(|m| m.plane(plane).has_river(x as i32, y as i32));
                let volcano = self.economy().volcano_at(at).is_some();
                let corrupted = self.is_corrupted(at);
                // One change a turn: what comes of a square is not looked at again.
                for change in &changes {
                    if river
                        || !change.on.contains(&class)
                        || change.volcano != volcano
                        || (change.corrupted && !corrupted)
                        || rng.random_range(1..=1000) > change.per_mille
                    {
                        continue;
                    }
                    match change.becomes {
                        LandResult::Land(class) => events.extend(self.set_class(at, class)),
                        LandResult::Cold => {
                            self.remove_volcano(at);
                            events.push(Event::TerrainChanged { pos: at });
                        }
                        LandResult::Volcano => events.extend(self.break_open(at)),
                    }
                    break;
                }
            }
        }
        events
    }

    fn keeps_anywhere(&self, spell: crate::rules::SpellId) -> bool {
        crate::player::ids(&self.ecs)
            .into_iter()
            .any(|p| self.wizard(p).is_some_and(|w| w.global().contains(&spell)))
    }

    /// A volcano that belongs to nobody, on a mountain with no city, site or volcano.
    fn break_open(&mut self, at: Position) -> Option<Event> {
        let economy = self.economy();
        if economy.feature_entity_at(at).is_some() || economy.city_at(at).is_some() {
            return None;
        }
        self.spawn_volcano(crate::player::MONSTERS, at)?;
        Some(Event::TerrainChanged { pos: at })
    }

    /// The volcanoes a new world of this climate has.
    pub fn raise_wild_volcanoes(&mut self, rng: &mut GameRng) {
        use rand::RngExt as _;
        let Some((w, h)) = self.map.as_ref().map(|m| (m.width(), m.height())) else {
            return;
        };
        for plane in Plane::all() {
            let percent = self.climate(plane).volcano_percent;
            if percent == 0 {
                continue;
            }
            for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
                let at = Position { plane, x, y };
                if self.economy().terrain_class_at(at)
                    == Some(crate::map::terrain::TerrainClass::Mountains)
                    && rng.random_range(1..=100) <= percent
                {
                    self.break_open(at);
                }
            }
        }
    }

    /// Droughts and the like, which a climate lays on wizards' cities and takes away again.
    pub(crate) fn climate_curses(&mut self, rng: &mut GameRng) {
        let turn = self.round();
        use rand::RngExt as _;
        let content = self.content.clone();
        for curse in &content.rules.config.climate_curses {
            if turn < curse.from_turn {
                continue;
            }
            for (city, c, at) in self.economy().cities() {
                if !curse.climates.contains(&self.settings.climate_of(at.plane)) {
                    continue;
                }
                let held = (self.economy().city_spells(city).into_iter())
                    .find(|&(s, _)| s == curse.spell)
                    .map(|(_, by)| by);
                let wizard = self.wizard(c.owner).is_some();
                match held {
                    Some(crate::player::MONSTERS) => {
                        if !wizard || rng.random_range(1..=100) <= curse.ends_percent {
                            let by = crate::player::MONSTERS;
                            self.remove_city_enchantment(city, curse.spell, by);
                        }
                    }
                    Some(_) => {}
                    None if wizard => {
                        let economy = self.economy();
                        let around = (economy.city_area(at).into_iter())
                            .filter(|&(p, _)| economy.terrain_class_at(p) == Some(curse.land))
                            .count() as u32;
                        if rng.random_range(0..100) < around / curse.squares.max(1) {
                            let by = crate::player::MONSTERS;
                            self.add_city_enchantment(city, curse.spell, by);
                        }
                    }
                    None => {}
                }
            }
        }
    }

    /// The building `spell` raises in the city it is cast on.
    pub(crate) fn raises(&self, spell: crate::rules::SpellId) -> Option<crate::rules::BuildingId> {
        let built = self.content.rules.spells.get(spell).builds?;
        Some(crate::rules::BuildingId::new(built.num()))
    }

    /// Where a spell may turn everybody in a city against its wizard, the riot of the last turn ends and one may begin.
    fn stir_riots(&mut self, rng: &mut GameRng) {
        use crate::rules::exec::Target;
        use f4x_def::rules::{ModOp, Modifier, Source, Stat};
        let content = self.shared_content();
        let riots = |s| content.rules.spells.get(s).riot_percent;
        if content
            .rules
            .spells
            .iter()
            .all(|(_, d)| d.riot_percent == 0)
        {
            return;
        }
        let cities: Vec<hecs::Entity> = self.economy().cities().into_iter().map(|c| c.0).collect();
        for city in cities {
            self.end_temp_modifiers(
                city,
                |from| matches!(from, Some(Source::Spell(s)) if riots(s) > 0),
            );
            for (spell, _) in self.economy().city_spells(city) {
                let chance = riots(spell);
                if chance > 0 && rng.roll(100) <= chance {
                    let all = self.economy().citizens(city) as i32;
                    self.add_temp_modifier(
                        Target::City(city),
                        Modifier::new(Stat::CityUnrest, ModOp::Add, all, Source::Spell(spell)),
                    );
                }
            }
        }
    }

    /// A building an enchantment raised stands again after others destroyed it.
    fn raise_again(&mut self) {
        let cities: Vec<hecs::Entity> = self.economy().cities().into_iter().map(|c| c.0).collect();
        for city in cities {
            for (spell, _) in self.economy().city_spells(city) {
                if let Some(building) = self.raises(spell) {
                    if !self.city_buildings(city).contains(&building) {
                        self.add_building(city, building);
                    }
                }
            }
        }
    }

    /// Every rune array but the caster's takes its part of an overland spell.
    pub(crate) fn store_runes(&mut self, caster: PlayerId, spell: crate::rules::SpellId) {
        let n = &self.content.rules.config.spell_effects;
        let cost = self.content.rules.spells.get(spell).cost as i32;
        let stored = (cost * n.rune_per_cost).min(n.rune_cost_cap - cost).max(0);
        let most = n.rune_most;
        for player in crate::player::ids(&self.ecs) {
            if player == caster
                || !self.has_global_effect(
                    player,
                    crate::spell::global_enchantment::GlobalEffect::RuneArray,
                )
            {
                continue;
            }
            if let Some((mut w, _)) = self.wizard_mut_with_rules(player) {
                let mut store = w.get_mut::<crate::wizard::sheet::PowerStores>();
                store.runes = (store.runes + stored).min(most);
            }
        }
    }

    /// The power a wizard's rune array gives this turn.
    pub(crate) fn rune_power(&self, player: PlayerId) -> i32 {
        let share = self.content.rules.config.spell_effects.rune_share;
        let kept = share > 0
            && self.has_global_effect(
                player,
                crate::spell::global_enchantment::GlobalEffect::RuneArray,
            );
        match self.wizard(player) {
            Some(w) if kept => w.rune_store() / share,
            _ => 0,
        }
    }

    fn near_city_of(&self, player: PlayerId, at: Position) -> bool {
        let Some(map) = self.map.as_ref() else {
            return false;
        };
        let width = map.width() as i32;
        self.economy()
            .cities()
            .into_iter()
            .filter(|(_, c, p)| c.owner == player && p.plane == at.plane)
            .any(|(_, _, p)| {
                let dx = (p.x as i32 - at.x as i32).abs();
                let dx = dx.min(width - dx);
                dx.max((p.y as i32 - at.y as i32).abs())
                    <= self.content.rules.config.spell_effects.safe_distance
            })
    }

    fn pick_squares(
        &mut self,
        player: PlayerId,
        spare_cities: bool,
        (per_land, min, spread): (u32, u32, u32),
        sea_percent: u32,
        fit: impl Fn(&World, Position) -> bool,
        rng: &mut GameRng,
    ) -> Vec<Position> {
        let Some((w, h)) = self.map.as_ref().map(|m| (m.width(), m.height())) else {
            return Vec::new();
        };
        let wanted = if per_land > 0 {
            per_land * (self.land_size() as u32 + 1)
        } else {
            min + rng.roll(spread) - 1
        };
        let mut found: Vec<Position> = Vec::new();
        for _ in 0..wanted {
            for _ in 0..self.content.rules.config.spell_effects.scatter_tries {
                let at = Position {
                    plane: if rng.roll(2) == 1 {
                        Plane::Arcanus
                    } else {
                        Plane::Myrror
                    },
                    x: rng.roll(w) - 1,
                    y: rng.roll(h) - 1,
                };
                if !found.contains(&at)
                    && (!spare_cities || !self.near_city_of(player, at))
                    && fit(self, at)
                {
                    let sea = self.economy().terrain_class_at(at)
                        == Some(crate::map::terrain::TerrainClass::Ocean);
                    if sea && rng.roll(100) > sea_percent {
                        continue;
                    }
                    found.push(at);
                    break;
                }
            }
        }
        found
    }

    fn great_wasting(&mut self, player: PlayerId, rng: &mut GameRng) -> Vec<Event> {
        let spells = &self.content.rules.config.spell_effects;
        let count = (0, spells.min_squares, spells.square_spread);
        let squares = self.pick_squares(
            player,
            false,
            count,
            100,
            |w, at| w.check_corrupt(at).is_ok(),
            rng,
        );
        squares
            .into_iter()
            .flat_map(|at| self.corrupt(at))
            .collect()
    }

    fn doomsday(&mut self, player: PlayerId, rng: &mut GameRng) -> Vec<Event> {
        let spells = &self.content.rules.config.spell_effects;
        let count = (
            spells.doomsday_per_land_size,
            spells.doomsday_min_squares,
            spells.doomsday_square_spread,
        );
        let squares = self.pick_squares(
            player,
            true,
            count,
            100,
            |w, at| w.check_corrupt(at).is_ok(),
            rng,
        );
        squares
            .into_iter()
            .flat_map(|at| self.corrupt(at))
            .collect()
    }

    /// Land turns to forest. The tundra, rivers and the caster's own volcanoes and grasslands stay.
    fn roots_of_genesis(&mut self, player: PlayerId, rng: &mut GameRng) -> Vec<Event> {
        use crate::map::terrain::TerrainClass;
        let spells = &self.content.rules.config.spell_effects;
        let width = self.map.as_ref().map_or(0, |m| m.width());
        let count = spells.roots_squares
            + (2 * width)
                .checked_div(spells.roots_width_divisor)
                .unwrap_or(0);
        let squares = self.pick_squares(
            player,
            false,
            (0, count, 1),
            0,
            |w, at| {
                let economy = w.economy();
                let river = w
                    .map
                    .as_ref()
                    .is_some_and(|m| m.plane(at.plane).has_river(at.x as i32, at.y as i32));
                !river
                    && economy.volcano_at(at) != Some(player)
                    && match economy.terrain_class_at(at) {
                        Some(TerrainClass::Grassland) => !w.near_city_of(player, at),
                        Some(
                            TerrainClass::Desert
                            | TerrainClass::Hills
                            | TerrainClass::Swamp
                            | TerrainClass::Mountains,
                        ) => true,
                        _ => false,
                    }
            },
            rng,
        );
        let mut events = Vec::new();
        for at in squares {
            let Some(id) = self
                .content
                .terrains
                .first_of_class(TerrainClass::Forest, at.plane)
            else {
                continue;
            };
            self.remove_volcano(at);
            if let Some(map) = self.map.as_mut() {
                map.plane_mut(at.plane).set(at.x, at.y, id);
                events.push(Event::TerrainChanged { pos: at });
            }
        }
        events
    }

    fn armageddon(&mut self, player: PlayerId, rng: &mut GameRng) -> Vec<Event> {
        let spells = &self.content.rules.config.spell_effects;
        let count = (
            spells.armageddon_per_land_size,
            spells.min_squares,
            spells.square_spread,
        );
        let squares = self.pick_squares(
            player,
            false,
            count,
            spells.sea_percent,
            |w, at| w.can_armageddon_volcano(at),
            rng,
        );
        let mut rng = rand_pcg::Pcg64Mcg::seed_from_u64(rng.next_u64() ^ 0xA2E6);
        squares
            .into_iter()
            .flat_map(|at| self.armageddon_volcano(player, at, &mut rng))
            .collect()
    }

    fn meteor_storm(&mut self, player: PlayerId, rng: &mut GameRng) -> Vec<Event> {
        let Some(spell) = GlobalEffect::MeteorStorm.spell_in(&self.content.rules) else {
            return Vec::new();
        };
        let mut local = rand_pcg::Pcg64Mcg::seed_from_u64(rng.next_u64() ^ 0x3E7E);
        let nature = AttackNature::magical(Realm::Chaos, &[DamageType::Fire]);
        let traits = DamageTraits::default();
        let mut units_lost = 0;
        for unit in self.units().all_units() {
            let Some(at) = self.units().unit_position(unit) else {
                continue;
            };
            if self.economy().city_at(at).is_some() {
                continue;
            }
            if self
                .content
                .rules
                .config
                .spell_effects
                .changes
                .meteor_spares_own
                && self.units().unit_owner(unit) == Some(player)
            {
                continue;
            }
            if self.spell_hit_overland_unit(
                unit,
                self.content.rules.config.spell_effects.meteor_strength,
                &traits,
                nature,
                &mut local,
            ) {
                units_lost += 1;
            }
        }
        let mut buildings_lost = 0;
        for (city, c, _) in self.economy().cities() {
            if c.owner == player {
                continue;
            }
            self.mark_struck_outpost(city);
            let built = self.buildings_of(city);
            for b in built {
                if rng.roll(100)
                    <= self
                        .content
                        .rules
                        .config
                        .spell_effects
                        .meteor_building_percent
                    && self.destroy_building(city, b).is_ok()
                {
                    buildings_lost += 1;
                }
            }
        }
        vec![Event::WorldSpellStruck {
            spell,
            victim: None,
            units_lost,
            buildings_lost,
            population_lost: 0,
        }]
    }

    pub(crate) fn call_the_void(
        &mut self,
        city: hecs::Entity,
        rng: &mut GameRng,
    ) -> (u32, u32, u32) {
        let Ok(at) = self.ecs.get::<&Position>(city).map(|p| *p) else {
            return (0, 0, 0);
        };
        let width = self.map.as_ref().map_or(1, |m| m.width()) as i32;
        let r = self.content.rules.config.spell_effects.void_radius;
        for dy in -r..=r {
            for dx in -r..=r {
                let y = at.y as i32 + dy;
                if y < 0 || y >= self.map.as_ref().map_or(0, |m| m.height()) as i32 {
                    continue;
                }
                let sq = Position {
                    plane: at.plane,
                    x: (at.x as i32 + dx).rem_euclid(width) as u32,
                    y: y as u32,
                };
                if rng.roll(100) <= self.content.rules.config.spell_effects.void_corrupt_percent {
                    self.corrupt(sq);
                }
            }
        }
        let mut units_lost = 0;
        for unit in self.units().units_at(at) {
            if self.hurt_directly(
                unit,
                self.content.rules.config.spell_effects.void_unit_damage,
            ) {
                units_lost += 1;
            }
        }
        self.mark_struck_outpost(city);
        let citizens = self.city_population(city).figures;
        let citizens_lost = (1..citizens)
            .filter(|_| {
                rng.roll(100) <= self.content.rules.config.spell_effects.void_citizen_percent
            })
            .count() as u32;
        let mut buildings_lost = 0;
        for b in self.buildings_of(city) {
            if rng.roll(100)
                <= self
                    .content
                    .rules
                    .config
                    .spell_effects
                    .void_building_percent
                && self.destroy_building(city, b).is_ok()
            {
                buildings_lost += 1;
            }
        }
        if citizens_lost > 0 {
            self.change_population(city, |p| p.figures -= citizens_lost);
        }
        (units_lost, buildings_lost, citizens_lost)
    }

    pub(crate) fn buildings_of(&self, city: hecs::Entity) -> Vec<crate::rules::BuildingId> {
        self.ecs
            .get::<&crate::city::economy::Buildings>(city)
            .map(|b| b.0.clone())
            .unwrap_or_default()
    }

    pub(crate) fn hurt_directly(&mut self, unit: hecs::Entity, amount: u32) -> bool {
        let (left, _) = self.units().unit_hits(unit);
        let hurt = self.ecs.get::<&Hurt>(unit).map_or(0, |h| h.0);
        let dealt = amount.min(left);
        self.put(unit, Hurt(hurt + dealt));
        if dealt >= left {
            self.remove_unit(unit, crate::hero::Fate::Slain);
            return true;
        }
        false
    }

    pub(crate) fn natures_wrath_strikes(
        &mut self,
        caster: PlayerId,
        spell: crate::rules::SpellId,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let realm = self.content.rules.spells.get(spell).realm;
        let shaking = &self.content.rules.config.spell_effects.natures_wrath_realms;
        if !shaking.contains(&realm) {
            return Vec::new();
        }
        if !self.player_ids().into_iter().any(|p| {
            p != caster
                && self.has_global_effect(
                    p,
                    crate::spell::global_enchantment::GlobalEffect::NaturesWrath,
                )
        }) {
            return Vec::new();
        }
        let Some(wrath) = GlobalEffect::NaturesWrath.spell_in(&self.content.rules) else {
            return Vec::new();
        };
        let cities: Vec<_> = self
            .economy()
            .cities()
            .into_iter()
            .filter(|(_, c, _)| c.owner == caster)
            .map(|(e, ..)| e)
            .collect();
        let (mut units_lost, mut buildings_lost) = (0, 0);
        for city in cities {
            if let Ok((u, b)) = self.shake_city(
                city,
                self.content.rules.config.spell_effects.wrath_unit_percent,
                self.content
                    .rules
                    .config
                    .spell_effects
                    .wrath_building_percent,
                rng,
            ) {
                units_lost += u;
                buildings_lost += b;
            }
        }
        vec![Event::WorldSpellStruck {
            spell: wrath,
            victim: Some(caster),
            units_lost,
            buildings_lost,
            population_lost: 0,
        }]
    }
}
