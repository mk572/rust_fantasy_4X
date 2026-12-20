//! Gathering the facts a battle starts from (task 938): read only, `&World` and nothing kept. The
//! battle is built from them inside `f4x-battle` (`Battle::from_facts`).
//!
//! Tests: `tests/it/c9_battle.rs` (real battles on land and sea), `c9_facts.rs` (the facts a world
//! gives).

use crate::map::Position;
use crate::player::PlayerId;
use crate::rules::unit_flag::{UnitFlag, UnitFlags};
use crate::rules::Ability;
use crate::rules::{ModOp, Modifier, MovementType, Source, Stat, UnitDef, UnitId, UnitKind};
use crate::unit::Hurt;
use crate::world::World;
use f4x_battle::battle::facts::{
    BattleFacts, CasterFacts, CityFacts, GroundFacts, Overland, OverlandSpell, Revival, SideFacts,
    UnitFacts,
};
use f4x_battle::battlemagic::spell_type::SpellType;
use f4x_battle::battlemagic::wizard_cast::{KnownSpell, WizardMagic};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::RetortUnits;
use f4x_def::rules::SpellId;

use super::world::BattleStartError;
use super::{HeroSheet, Sheet, Side, WizardSheet};

/// The facts of a battle with the entities they were read from: `attackers[i]` is the unit of
/// `facts.attackers.units[i]`, and the same for the defenders.
pub(super) struct Gathered {
    pub facts: BattleFacts,
    pub attackers: Vec<hecs::Entity>,
    pub defenders: Vec<hecs::Entity>,
    /// Defenders on the square that are not among the nine who fight.
    pub benched: Vec<hecs::Entity>,
}

impl World {
    /// The facts a battle between two stacks starts from, or why they cannot fight: read only. The
    /// seed is not the game's to give (the battle draws it from the game's stream) and is 0.
    pub fn battle_facts(
        &self,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
    ) -> Result<BattleFacts, BattleStartError> {
        self.gather_battle(attackers, defenders).map(|g| g.facts)
    }

    /// The facts of a battle and the entities they were read from.
    pub(super) fn gather_battle(
        &self,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
    ) -> Result<Gathered, BattleStartError> {
        let (a_owner, d_owner, site) = self.battle_sides(attackers, defenders)?;
        // An army and a battle side are at most nine; a defended square may hold more, and the
        // strongest nine fight (`World::fighter_preset`).
        let attackers = self.pick_fighters(attackers).0;
        let (defenders, benched) = self.pick_defenders(defenders, d_owner, site);
        let side = |owner: PlayerId, side: Side, group: &[hecs::Entity]| {
            let units = group
                .iter()
                .map(|&u| self.unit_facts(u, side, group))
                .collect::<Option<Vec<_>>>()
                .ok_or(BattleStartError::BadSides)?;
            Ok(SideFacts {
                player: owner,
                units,
                wizard: self.wizard_sheet(owner),
                magic: self.wizard_magic(owner),
                summon_circles: self.summon_circles(owner),
                caster: self.caster_facts(owner, site),
            })
        };
        let mut facts = BattleFacts {
            content: self.content.clone(),
            settings: self.settings.rules,
            site,
            seed: 0,
            ground: self.ground_facts(site),
            evil_omens: self.evil_omens_active(),
            evil_omens_sides: [
                self.evil_omens_against(a_owner),
                self.evil_omens_against(d_owner),
            ],
            sky: self.events.sky(&self.content.rules.config.events),
            attackers_flee_safely: false,
            computer_difficulty: (!self.human().is_some_and(|h| h == d_owner))
                .then(|| u32::from(self.difficulty())),
            computer_turns_percent: (!self.human().is_some_and(|h| h == d_owner))
                .then(|| u32::from(self.settings.ai.lightning_turns_percent)),
            eternal_night: self
                .held_global_effect(crate::spell::global_enchantment::GlobalEffect::EternalNight),
            attackers: side(a_owner, Side::Attacker, &attackers)?,
            defenders: side(d_owner, Side::Defender, &defenders)?,
        };
        facts.defenders.wizard.at_home = self
            .economy()
            .city_at(site)
            .is_some_and(|c| self.economy().city_owner(c) == Some(d_owner));
        // The race of the city the fight is at, for the rules that ask whose people it holds.
        let site_race = self
            .economy()
            .city_at(site)
            .and_then(|c| self.economy().city_race(c));
        facts.attackers.wizard.site_race = site_race;
        facts.defenders.wizard.site_race = site_race;
        let human = self.human() == Some(a_owner);
        facts.attackers_flee_safely = self.settings.rules.safe_flee.of(human);
        self.gather_revivals(&mut facts, &attackers, &defenders);
        Ok(Gathered {
            facts,
            attackers,
            defenders,
            benched,
        })
    }

    /// The ground of a fight on `site`: its terrain, roads and rivers, the city with its walls
    /// and spells, the node it lies under.
    fn ground_facts(&self, site: Position) -> GroundFacts {
        use crate::spell::city::CityEffect;
        let economy = self.economy();
        let city_entity = economy.city_at(site);
        let city = city_entity.map(|c| {
            // The spells its buildings cast for the defender: a wall is the city's own, a
            // battlefield enchantment the battle's.
            let rules = &self.content.rules;
            let built: Vec<_> = self
                .city_buildings(c)
                .into_iter()
                .map(|b| rules.buildings.get(b))
                .collect();
            let siege: Vec<_> = built
                .iter()
                .flat_map(|d| d.siege_spells.iter())
                .filter_map(|&s| Some((s, rules.spells.try_get(s)?)))
                .collect();
            let builds_wall = |kind: &str| {
                siege.iter().any(|(_, d)| {
                    d.hook_args(crate::hook::WALL)
                        .is_some_and(|a| a.iter().any(|x| x == kind))
                })
            };
            let has_wall = |kind: &str| economy.city_has_wall(c, kind) || builds_wall(kind);
            CityFacts {
                population: self.city_population(c).figures,
                walled: economy
                    .city_has_building(c, crate::rules::BuildingId::new(32 /* city_walls */)),
                fortress: economy.is_fortress_city(c),
                flying_fortress: economy.city_has_effect(c, CityEffect::FlyingFortress),
                house_type: self
                    .city_race(c)
                    .map_or(0, |r| self.content.rules.races.get(r).house_type),
                wall_of_fire: has_wall("fire"),
                wall_of_darkness: has_wall("darkness"),
                warded_realms: economy.city_shielded_realms(c),
                wards: economy.city_wards(c),
                cloud_of_shadow: economy.held_city_effect(city_entity, CityEffect::CloudOfShadow),
                heavenly_light: economy.held_city_effect(city_entity, CityEffect::HeavenlyLight),
                siege_fields: siege
                    .iter()
                    .filter(|(_, d)| {
                        d.hook_args(f4x_def::rules::hook_name::BATTLEFIELD)
                            .is_some()
                    })
                    .map(|&(s, _)| SpellId::new(s.num()))
                    .collect(),
                cover: built.iter().flat_map(|d| d.cover.clone()).collect(),
                ground: built.iter().flat_map(|d| d.ground.clone()).collect(),
                counter_magic: if economy.city_has_effect(c, CityEffect::UranusBlessing) {
                    self.content.rules.config.spell_effects.uranus.counter_magic
                } else {
                    0
                },
            }
        });
        let mut ground = GroundFacts {
            terrain: economy.terrain_class_at(site),
            feature: city_entity
                .is_none()
                .then(|| economy.feature_at(site))
                .flatten()
                .map(|d| d.id.clone()),
            roads: [false; 9],
            rivers: [false; 9],
            enchanted_roads: false,
            city,
            node_aura: None,
            node_site: None,
            guarded_node: city_entity.is_none()
                && economy.node_at(site).is_some_and(|n| n.guardian),
        };
        (ground.node_aura, ground.node_site) = self.node_realms_at(site, city_entity.is_none());
        if let Some(map) = self.map() {
            let grid = map.plane(site.plane);
            for (i, (dx, dy)) in [
                (-1, -1),
                (0, -1),
                (1, -1),
                (-1, 0),
                (0, 0),
                (1, 0),
                (-1, 1),
                (0, 1),
                (1, 1),
            ]
            .into_iter()
            .enumerate()
            {
                let (x, y) = (site.x as i32 + dx, site.y as i32 + dy);
                ground.roads[i] = y >= 0 && grid.has_road(x, y);
                ground.rivers[i] = y >= 0 && grid.has_river(x, y);
            }
            ground.enchanted_roads = grid.has_enchanted_road(site.x as i32, site.y as i32);
        }
        ground
    }

    /// The realms of the node a fight on `site` is under: the one whose aura covers the square,
    /// and (when `open_ground`, no city) the one that stands on it (`Combat_Node_Type` and the
    /// centre structure of `Build_Battlefield`).
    fn node_realms_at(&self, site: Position, open_ground: bool) -> (Option<Realm>, Option<Realm>) {
        let aura = self.economy().node_covering(site).map(|n| n.realm);
        let on = open_ground
            .then(|| self.economy().node_at(site))
            .flatten()
            .map(|n| n.realm);
        (aura, on)
    }

    /// What a wizard casts with in a battle on `site`: their casting skill, reserve and the
    /// multiplier for the battle's distance from their fortress. None for a player with no wizard.
    fn caster_facts(&self, player: PlayerId, site: Position) -> Option<CasterFacts> {
        if !self.is_wizard(player) {
            return None;
        }
        let magic = self.wizard(player)?;
        // A wizard on the way home from banishment has nothing to cast with, unless the rules
        // let one cast in battles at a price.
        let banished = self
            .casting_return(player)
            .then_some(self.content.rules.config.casting_range.banished)
            .flatten();
        let skill = if self.casting_return(player) && banished.is_none() {
            0
        } else {
            self.combat_casting_skill(player)
        };
        let distance = magic
            .fortress()
            .filter(|f| f.plane == site.plane)
            .and_then(|f| {
                let map = self.map.as_ref()?;
                Some(map.plane(f.plane).chebyshev((f.x, f.y), (site.x, site.y)))
            });
        let setting = &self.content.rules.config.casting_range;
        let mut range = f4x_battle::battlemagic::caster::range_percent(setting, distance, |d| {
            magic.stat(&self.content.rules, crate::rules::Stat::CastingDistance, d)
        });
        // On corrupted ground a wizard who keeps Great Wasting going pays no range penalty.
        if self.is_corrupted(site)
            && self.has_global_effect(
                player,
                crate::spell::global_enchantment::GlobalEffect::GreatWasting,
            )
        {
            range = range.min(setting.base);
        }
        if let Some((plain, fixed)) = banished {
            let far = i32::MAX;
            let kept = magic.stat(
                &self.content.rules,
                crate::rules::Stat::CastingDistance,
                far,
            );
            range = if kept < far { fixed } else { plain };
        }
        Some(CasterFacts {
            skill,
            mana: self
                .player(player)
                .map_or(HalfInt::default(), |p| p.treasury().mana),
            range,
            upkeep: self.mana_upkeep(player),
        })
    }

    /// What the spells of the battle that change an overland unit need to know of it, if anyone in
    /// the fight can cast them: for Raise Dead and Animate Dead (task 944) the unit without its
    /// wounds and lasting spells, and undead for Animate Dead; for a Dispel (task 946) the lasting
    /// spells on it with how hard each is to dispel, and the unit without each set of them.
    fn gather_revivals(
        &self,
        facts: &mut BattleFacts,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
    ) {
        let rules = &self.content.rules;
        let casts = |wanted: fn(&SpellType) -> bool| {
            let can = |spell: SpellId| {
                SpellType::of(spell, rules.spells.get(spell)).is_some_and(|k| wanted(&k))
            };
            [&facts.attackers, &facts.defenders].iter().any(|s| {
                s.magic.spells.iter().any(|k| can(k.spell))
                    || s.units.iter().any(|u| {
                        u.casting.innate.iter().any(|&sp| can(sp))
                            || u.casting.item_charges.iter().any(|c| can(c.spell))
                    })
            })
        };
        let revive = casts(|k| matches!(k, SpellType::Raise | SpellType::Animate));
        let dispel = casts(|k| matches!(k, SpellType::Dispel { .. }));
        if !revive && !dispel {
            return;
        }
        let lock = rules.spells.id_numbered(53) /* spell_lock */;
        for (side, group, units) in [
            (Side::Attacker, attackers, &mut facts.attackers.units),
            (Side::Defender, defenders, &mut facts.defenders.units),
        ] {
            for (&entity, unit) in group.iter().zip(units.iter_mut()) {
                let _kept = crate::unit::kept::pause();
                if revive {
                    let bare = |undead: bool| {
                        let _lens = crate::unit::bare::see_bare(entity, undead);
                        self.unit_facts(entity, side, group).map(|mut f| {
                            f.lost = 0;
                            f
                        })
                    };
                    if let (Some(raised), Some(animated)) = (bare(false), bare(true)) {
                        unit.revival = Some(Box::new(Revival { raised, animated }));
                    }
                }
                if dispel {
                    unit.overland = self.overland_facts(entity, side, group, lock);
                }
            }
        }
    }

    /// The lasting spells on an overland unit as a dispel meets them, and the unit without each set
    /// of them (at most four spells: a unit with more is not given to a dispel).
    fn overland_facts(
        &self,
        entity: hecs::Entity,
        side: Side,
        group: &[hecs::Entity],
        lock: Option<SpellId>,
    ) -> Option<Box<Overland>> {
        let list = self
            .spells()
            .dispellable_on(crate::spell::instance::SpellTarget::Unit(entity));
        if list.is_empty() || list.len() > 4 {
            return None;
        }
        let lock_base = self
            .content
            .rules
            .config
            .spell_effects
            .spell_lock_difficulty;
        let spells: Vec<OverlandSpell> = list
            .iter()
            .map(|&(spell, caster)| OverlandSpell {
                spell,
                caster,
                difficulty: self.dispel_difficulty(spell, Some(caster)),
                lock_difficulty: if Some(spell) == lock {
                    lock_base
                        * self.dispel_percent(Some(crate::rules::Realm::Sorcery), Some(caster))
                        / 100
                } else {
                    0
                },
            })
            .collect();
        let mut without = std::collections::BTreeMap::new();
        for mask in 1..(1u32 << spells.len()) {
            let hidden: Vec<SpellId> = spells
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, s)| s.spell)
                .collect();
            let _lens = crate::unit::bare::see_without(entity, hidden);
            let facts = self.unit_facts(entity, side, group)?;
            without.insert(mask, facts.sheet);
        }
        Some(Box::new(Overland { spells, without }))
    }

    /// What a wizard brings to the casting of a battle: the spells it knows with their prices
    /// here, how hard its spells are to dispel, Node Mastery.
    fn wizard_magic(&self, player: PlayerId) -> WizardMagic {
        let Some(magic) = self.wizard(player) else {
            return WizardMagic::default();
        };
        let rules = &self.content.rules;
        let mut dispel_percent = [100; 6];
        for realm in Realm::ALL {
            dispel_percent[realm.index()] = self.dispel_percent(Some(realm), Some(player));
        }
        WizardMagic {
            spells: magic
                .known()
                .iter()
                .map(|&spell| KnownSpell {
                    spell,
                    cost: self.casting_cost(player, spell, true),
                    cut: magic.cost_reduction(rules, rules.spells.get(spell), true),
                })
                .collect(),
            dispel_percent,
            dispel_power: self.dispel_power(player),
            node_mastery: magic.stat(rules, Stat::NodeImmunity, 0) > 0,
            researched_mastery: magic
                .known()
                .iter()
                .any(|&s| rules.spells.get(s).id == crate::spell::special::SPELL_OF_MASTERY),
        }
    }

    /// What a battle knows of a player's wizard: its global enchantments and retorts, by id.
    pub(super) fn wizard_sheet(&self, player: PlayerId) -> WizardSheet {
        self.wizard(player)
            .map(|m| WizardSheet {
                globals: m.global(),
                retorts: m.retorts().into_iter().collect(),
                known: m.known().into_iter().collect(),
                at_home: false,
                home_race: m.capital_race(),
                races: {
                    let economy = self.economy();
                    let mut races: Vec<_> = economy
                        .cities_of(player)
                        .into_iter()
                        .filter_map(|(c, _)| economy.city_race(c))
                        .collect();
                    races.sort();
                    races.dedup();
                    races
                },
                site_race: None,
            })
            .unwrap_or_default()
    }

    /// What the retorts of the unit's wizard add to it in a battle (Tactician, Guardian).
    fn retort_battle_modifiers(
        &self,
        unit: hecs::Entity,
        side: Side,
        def: &UnitDef,
    ) -> Vec<Modifier> {
        let view = self.units();
        let Some(owner) = view.unit_owner(unit) else {
            return Vec::new();
        };
        let Some(m) = self.wizard(owner) else {
            return Vec::new();
        };
        let economy = self.economy();
        let at_home = side == Side::Defender
            && view
                .unit_position(unit)
                .and_then(|p| economy.city_at(p))
                .is_some_and(|c| economy.city_owner(c) == Some(owner));
        let hero = def.kind == UnitKind::Hero;
        let has = |s: Stat| def.has_attack(s);
        let mut mods = Vec::new();
        for r in m.retorts() {
            let Some(row) = self.content.rules.retorts.try_get(r) else {
                continue;
            };
            for bonus in &row.battle {
                let meant = match bonus.units {
                    RetortUnits::All => true,
                    RetortUnits::Heroes => hero,
                    RetortUnits::NotHeroes => !hero,
                };
                if !meant || (bonus.at_home && !at_home) {
                    continue;
                }
                for (stat, value) in [
                    (Stat::Melee, bonus.melee),
                    (Stat::Ranged, bonus.ranged),
                    (Stat::Defense, bonus.defense),
                    (Stat::Resistance, bonus.resistance),
                    (Stat::ToHit, bonus.to_hit),
                ] {
                    let attack = matches!(stat, Stat::Melee | Stat::Ranged);
                    if value != 0 && (!attack || has(stat)) {
                        mods.push(Modifier::new(stat, ModOp::Add, value, Source::Retort(r)));
                    }
                }
            }
        }
        mods
    }

    /// The facts of one unit; `group` is the side it fights with, to name the ship that carries it.
    fn unit_facts(
        &self,
        unit: hecs::Entity,
        side: Side,
        group: &[hecs::Entity],
    ) -> Option<UnitFacts> {
        let view = self.units();
        let def = view.unit_def(unit)?;
        let rules = &self.content().rules;
        let abilities = view.unit_abilities(unit);
        let mut flags = UnitFlags::NONE;
        if def.movement == MovementType::Flying {
            flags.insert(UnitFlag::Flies);
        }
        if view.unit_has_innate_magical_weapon(unit) {
            flags.insert(UnitFlag::MagicalWeapon);
        }
        let hero = self.ecs.get::<&crate::hero::Hero>(unit).ok();
        let mut sheet = Sheet::plain(side, def.stats.clone());
        sheet.modifiers = view.own_modifiers(unit);
        sheet
            .modifiers
            .extend(self.retort_battle_modifiers(unit, side, def));
        sheet.granted = view.unit_granted_abilities(unit);
        sheet.weapon_bound = view.unit_weapon_abilities(unit);
        sheet.enchantments = view.unit_enchantment_ids(unit);
        sheet.items = view.items().carried(unit).len() as u32;
        sheet.ranged_kind = super::world::ranged_kind_of(&abilities, rules);
        sheet.abilities = abilities;
        sheet.flags = flags;
        sheet.xp = view.unit_experience(unit);
        sheet.overland_moves = view.unit_max_moves(unit).floor();
        sheet.hero = hero.as_ref().map(|h| HeroSheet {
            abilities: h.abilities,
            casting_skill: h.casting_skill,
            mana_base: self
                .content
                .rules
                .hero_templates
                .get(h.kind)
                .map_or(0, |t| t.mana_base as i32),
            item_spell_skill: view
                .items()
                .carried(unit)
                .iter()
                .map(|(_, i)| i.bonus.spell_skill)
                .sum(),
        });
        // What the unit is made of overland, with all that its owner's wizard gives it: the figures
        // it starts with, and the wounds it has, which cannot be all of its hit points.
        let hits = view.unit_stat(unit, Stat::MaxHp).max(1);
        let figures = view.unit_stat(unit, Stat::Figures).max(1) as u32;
        let hurt = self
            .ecs
            .get::<&Hurt>(unit)
            .map_or(0, |h| h.0 as i32)
            .min(hits * figures as i32 - 1);
        let casting = self.unit_casting(unit, &sheet.abilities);
        Some(UnitFacts {
            sheet,
            unit_id: UnitId::new(def.num),
            figures,
            lost: hurt,
            weapon_quality: view.unit_weapon_quality(unit),
            hero_caster: hero.as_ref().is_some_and(|h| h.casting_skill > 0),
            hero_name: hero.as_ref().map(|h| h.name.clone()).unwrap_or_default(),
            casting,
            in_stasis: self.unit_in_stasis(unit),
            realm: view.unit_realm(unit),
            undead: view.unit_counts_as_undead(unit),
            heroism: view.heroism_modifiers(unit),
            carrier: self
                .economy()
                .carrier_of(unit)
                .and_then(|c| group.iter().position(|&g| g == c)),
            deck: self.economy().is_ship(unit).then(|| {
                def.deck
                    .map_or((3, 7), |(w, l)| (i32::from(w), i32::from(l)))
            }),
            wind_walking: view.unit_has_flag(unit, UnitFlag::WindWalking),
            fights_at_sea: self.can_fight_at_sea(unit),
            landlocked_ship: self.is_landlocked_ship(unit),
            revival: None,
            overland: None,
        })
    }

    /// Whether the unit is a ship that cannot move on land: only Flight or Wraith Form
    /// (non-corporeal) lets a ship stand and fight there.
    fn is_landlocked_ship(&self, unit: hecs::Entity) -> bool {
        self.units()
            .unit_def(unit)
            .is_some_and(|d| d.movement == MovementType::Sailing)
            && !self.units().unit_has_flag(unit, UnitFlag::Flies)
            && !self.units().unit_has_flag(unit, UnitFlag::NonCorporeal)
    }

    /// Whether a unit may fight on the sea: a ship (it carries others or sails), a flier, a
    /// swimmer, a water walker or a non-corporeal unit.
    fn can_fight_at_sea(&self, unit: hecs::Entity) -> bool {
        self.units().unit_def(unit).is_some_and(|d| {
            matches!(
                d.movement,
                MovementType::Flying | MovementType::Sailing | MovementType::Swimming
            )
        }) || [
            UnitFlag::Flies,
            UnitFlag::WaterWalking,
            UnitFlag::NonCorporeal,
        ]
        .iter()
        .any(|&f| self.units().unit_has_flag(unit, f))
            || self.units().unit_stat(unit, Stat::Transport) > 0
    }

    /// What a unit can cast in a battle on its own: a hero's innate spells, the charges of its
    /// items' spells and its spell save, and the spells its abilities cast (once a battle).
    fn unit_casting(&self, unit: hecs::Entity, abilities: &[Ability]) -> super::UnitCasting {
        let mut casting = super::UnitCasting::of_abilities(abilities, &self.content().rules)
            .with_cast(self.units().unit_cast(unit));
        if let Ok(hero) = self.ecs.get::<&crate::hero::Hero>(unit) {
            if hero.casting_skill > 0 {
                casting.innate = hero.spells.clone();
            }
        }
        for (entity, item) in self.items().carried_entities(unit) {
            casting.spell_save += item.bonus.spell_save;
            if let Some((spell, charges)) = &item.charges {
                if let (id, true) = (*spell, *charges > 0) {
                    casting.item_charges.push(super::ItemCharge {
                        item: entity,
                        serial: self.units().serial_of(entity),
                        spell: id,
                        charges: *charges,
                    });
                }
            }
        }
        // A hero's item spell takes the place of the spell its definition casts (Warlord: one
        // spell ability a unit, `docs/warlord.md`, "Spell charges").
        if !casting.item_charges.is_empty() {
            if let Some(cast) = self.units().unit_def(unit).and_then(|d| d.cast) {
                casting.abilities.retain(|a| a.spell != cast.spell);
            }
        }
        casting
    }
}
