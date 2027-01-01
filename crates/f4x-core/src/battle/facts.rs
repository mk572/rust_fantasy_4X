//! Gathers the facts a battle starts from; read only.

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
use f4x_battle::battlemagic::wizard_cast::{KnownSpell, TimeStopped, WizardMagic};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::RetortUnits;
use f4x_def::rules::SpellId;

use super::world::BattleStartError;
use super::{Headquarters, HeroSheet, Sheet, Side, WizardSheet};

pub(super) struct Gathered {
    pub facts: BattleFacts,
    pub attackers: Vec<hecs::Entity>,
    pub defenders: Vec<hecs::Entity>,
    pub benched: Vec<hecs::Entity>,
}

impl World {
    pub fn battle_facts(
        &self,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
    ) -> Result<BattleFacts, BattleStartError> {
        self.gather_battle(attackers, defenders).map(|g| g.facts)
    }

    pub(super) fn gather_battle(
        &self,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
    ) -> Result<Gathered, BattleStartError> {
        let (a_owner, d_owner, site) = self.battle_sides(attackers, defenders)?;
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
                war_fields: self.war_fields(owner, group),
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
            taken_units_die: self.settings.rules.taken_units_die,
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
        let site_race = self
            .economy()
            .city_at(site)
            .and_then(|c| self.economy().city_race(c));
        facts.attackers.wizard.site_race = site_race;
        facts.defenders.wizard.site_race = site_race;
        let mut abroad: Vec<_> = (self.wizards().into_iter())
            .filter(|&p| p != a_owner && p != d_owner)
            .filter_map(|p| self.wizard(p))
            .flat_map(|w| w.global())
            .collect();
        abroad.sort();
        abroad.dedup();
        facts.attackers.wizard.globals_of_bystanders = abroad.clone();
        facts.defenders.wizard.globals_of_bystanders = abroad;
        let human = self.human() == Some(a_owner);
        facts.attackers_flee_safely = self.settings.rules.safe_flee.of(human);
        self.gather_missions(&mut facts, a_owner, site);
        self.gather_revivals(&mut facts, &attackers, &defenders);
        Ok(Gathered {
            facts,
            attackers,
            defenders,
            benched,
        })
    }

    /// The defenders of a city with a mission of the attacker's in it fight worse for each unhappy citizen.
    fn gather_missions(&self, facts: &mut BattleFacts, attacker: PlayerId, site: Position) {
        use f4x_def::rules::stats::Modifier;
        let economy = self.economy();
        let Some(city) = economy.city_at(site) else {
            return;
        };
        let missions: Vec<_> = economy
            .city_spells(city)
            .into_iter()
            .filter(|&(_, by)| by == attacker)
            .filter_map(|(s, _)| Some((s, self.content.rules.spells.get(s).mission?)))
            .collect();
        if missions.is_empty() {
            return;
        }
        let rebels = economy
            .city_economy(city)
            .map_or(0, |e| i32::try_from(e.rebels).unwrap_or(i32::MAX));
        for (spell, mission) in missions {
            let hit = HalfInt::from_int(rebels * mission.hit_percent);
            let resist = HalfInt::from_int(rebels * mission.resist_tenths / 10);
            for unit in &mut facts.defenders.units {
                for (stat, value) in [
                    (Stat::ToHit, HalfInt::from_raw(-hit.raw())),
                    (Stat::Resistance, HalfInt::from_raw(-resist.raw())),
                ] {
                    if value != HalfInt::from_raw(0) {
                        unit.sheet.modifiers.push(Modifier::amount(
                            stat,
                            ModOp::Add,
                            value,
                            f4x_def::rules::Source::Spell(spell),
                        ));
                    }
                }
            }
        }
    }

    /// What the enchantments of the city the unit stands in do to it as its defender.
    fn garrison_effects(&self, unit: hecs::Entity, kind: UnitKind, sheet: &mut Sheet) {
        use f4x_def::rules::effects::Effect;
        let economy = self.economy();
        let Some(city) = self
            .ecs
            .get::<&Position>(unit)
            .ok()
            .and_then(|at| economy.city_at(*at))
        else {
            return;
        };
        if economy.city_owner(city) != self.units().unit_owner(unit) {
            return;
        }
        for (spell, _) in economy.city_spells(city) {
            let def = self.content.rules.spells.get(spell);
            if let Some(turns) = def.garrison_mana_turns {
                sheet.modifiers.push(f4x_def::rules::stats::Modifier::new(
                    Stat::CasterMana,
                    ModOp::Add,
                    (self.round.get() / turns.max(1)) as i32,
                    f4x_def::rules::Source::Spell(spell),
                ));
            }
            for rule in &def.garrison {
                let facts = f4x_def::rules::facts::Facts {
                    abilities: sheet.abilities.clone(),
                    kind: Some(kind),
                    ..Default::default()
                };
                if !f4x_def::rules::facts::eval(&rule.condition, &facts) {
                    continue;
                }
                match &rule.effect {
                    Effect::Modify {
                        stat, op, value, ..
                    } => sheet
                        .modifiers
                        .push(f4x_def::rules::stats::Modifier::amount(
                            *stat,
                            *op,
                            *value,
                            f4x_def::rules::Source::Spell(spell),
                        )),
                    Effect::GrantAbility(a) => {
                        let ability = crate::rules::Ability::new(a.num());
                        if !sheet.abilities.contains(&ability) {
                            sheet.abilities.push(ability);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn war_fields(&self, owner: PlayerId, group: &[hecs::Entity]) -> Vec<SpellId> {
        let rules = &self.content.rules;
        let of_wizard = self
            .wizard(owner)
            .into_iter()
            .flat_map(|w| w.global())
            .flat_map(|s| rules.spells.get(s).war_spells.clone());
        let of_units = group.iter().flat_map(|&u| {
            self.units()
                .unit_abilities(u)
                .into_iter()
                .filter_map(|a| rules.abilities.try_get(a))
                .flat_map(|d| d.war_spells.clone())
        });
        let mut fields: Vec<SpellId> = of_wizard
            .chain(of_units)
            .map(|s| SpellId::new(s.num()))
            .collect();
        fields.sort();
        fields.dedup();
        fields
    }

    fn ground_facts(&self, site: Position) -> GroundFacts {
        use crate::spell::city::CityEffect;
        let economy = self.economy();
        let city_entity = economy.city_at(site);
        let city = city_entity.map(|c| {
            let rules = &self.content.rules;
            let built: Vec<_> = self
                .city_buildings(c)
                .into_iter()
                .map(|b| rules.buildings.get(b))
                .collect();
            let siege: Vec<_> = built
                .iter()
                .flat_map(|d| d.siege_spells.iter())
                .copied()
                .chain(
                    economy
                        .city_spells(c)
                        .into_iter()
                        .flat_map(|(s, _)| rules.spells.get(s).siege_spells.clone()),
                )
                .chain(rules.config.events.plague_siege_spell.filter(|_| {
                    self.events.on_city(
                        crate::world_event::EventKind::Plague,
                        self.units().serial_of(c),
                    )
                }))
                .filter_map(|s| Some((s, rules.spells.try_get(s)?)))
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
                walled: economy.city_has_building(c, rules.config.spell_effects.city_walls),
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
                curses: built
                    .iter()
                    .filter_map(|d| d.siege_curses.clone())
                    .collect(),
                defenders_cast: built.iter().find_map(|d| d.defenders_cast),
                counter_magic: {
                    let kept = f4x_def::rules::stats::compute(
                        crate::rules::Stat::CityCounterMagic,
                        0,
                        &economy.city_modifiers(c),
                    );
                    let blessed = if economy.city_has_effect(c, CityEffect::UranusBlessing) {
                        self.content.rules.config.spell_effects.uranus.counter_magic
                    } else {
                        0
                    };
                    blessed.max(u32::try_from(kept).unwrap_or(0))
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
            ore: self
                .map
                .as_ref()
                .and_then(|m| m.plane(site.plane).mineral(site.x as i32, site.y as i32)),
            guarded_node: city_entity.is_none()
                && economy.node_at(site).is_some_and(|n| n.guardian),
            volcano: economy.volcano_at(site).is_some(),
            corrupted: self.is_corrupted(site),
            frozen: self.is_land_frozen(site.plane),
            frozen_by_owner: city_entity
                .and_then(|c| economy.city_owner(c))
                .is_some_and(|p| self.freezes_land(p)),
            climate: self.settings.climate_of(site.plane),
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

    fn node_realms_at(&self, site: Position, open_ground: bool) -> (Option<Realm>, Option<Realm>) {
        let aura = self.economy().node_covering(site).map(|n| n.realm);
        let on = open_ground
            .then(|| self.economy().node_at(site))
            .flatten()
            .map(|n| n.realm);
        (aura, on)
    }

    fn caster_facts(&self, player: PlayerId, site: Position) -> Option<CasterFacts> {
        if !self.is_wizard(player) {
            return None;
        }
        let magic = self.wizard(player)?;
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
        let lock = UnitEffect::SpellLock.spell_in(rules);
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

    fn overland_facts(
        &self,
        entity: hecs::Entity,
        side: Side,
        group: &[hecs::Entity],
        lock: Option<SpellId>,
    ) -> Option<Box<Overland>> {
        let mut list = self
            .spells()
            .dispellable_on(crate::spell::instance::SpellTarget::Unit(entity));
        list.retain(|&(s, _)| !self.content.rules.spells.get(s).undispellable);
        if list.is_empty() || list.len() > 4 {
            return None;
        }
        let spells: Vec<OverlandSpell> = list
            .iter()
            .map(|&(spell, caster)| OverlandSpell {
                spell,
                caster,
                difficulty: self.dispel_difficulty(spell, Some(caster)),
                lock_difficulty: if Some(spell) == lock {
                    self.lock_difficulty(spell, caster)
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
            dispel_power_percent: self.dispel_power_percent(player),
            node_mastery: magic.stat(rules, Stat::NodeImmunity, 0) > 0
                || self.has_global_effect(
                    player,
                    crate::spell::global_enchantment::GlobalEffect::Clairvoyance,
                ),
            researched_mastery: magic
                .known()
                .iter()
                .any(|&s| rules.spells.get(s).id == crate::spell::special::SPELL_OF_MASTERY),
            time_stopped: self.time_stopper().map(|_| TimeStopped {
                casts: self.extras.time_stop_casts,
                costs: magic
                    .known()
                    .iter()
                    .map(|&s| (s, self.cost_but_for_time_stop(player, s, true)))
                    .collect(),
            }),
        }
    }

    pub(super) fn wizard_sheet(&self, player: PlayerId) -> WizardSheet {
        self.wizard(player)
            .map(|m| WizardSheet {
                is_wizard: true,
                is_human: self.human() == Some(player),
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
                globals_of_bystanders: Vec::new(),
                headquarters: self.headquarters(player),
            })
            .unwrap_or_else(|| WizardSheet {
                retorts: self.content.rules.battle.options.neutral_retorts.clone(),
                ..WizardSheet::default()
            })
    }

    /// Read only for a wizard who has a spell whose units are fitted out from there. A wizard
    /// who is banished, or whose fortress city lies under an evil presence, has none.
    fn headquarters(&self, player: PlayerId) -> Option<Headquarters> {
        let wizard = self.wizard(player)?;
        let rules = &self.content.rules;
        let fitted = wizard
            .known()
            .into_iter()
            .any(|s| !rules.spells.get(s).summon_gifts.is_empty());
        if !fitted || wizard.is_banished() {
            return None;
        }
        let economy = self.economy();
        let city = economy.fortress_city(player)?;
        if economy.evil_presence_active(city) {
            return None;
        }
        let shares = wizard.stat(rules, Stat::SharesMinerals, 0) > 0;
        let sharing = if shares {
            economy.cities_of(player).into_iter().map(|c| c.0).collect()
        } else {
            vec![city]
        };
        let buildings = self.city_buildings(city);
        let mut works = Vec::new();
        for &c in &sharing {
            works.extend(self.city_buildings(c));
        }
        works.sort();
        works.dedup();
        let ores = self
            .content
            .features
            .iter()
            .map(|(id, _)| id)
            .filter(|&o| sharing.iter().any(|&c| economy.city_ore_veins(c, o) > 0))
            .collect();
        let adamant = self.settings.rules.adamant_alchemy;
        let (weapons, abilities) = economy.city_arms(city, player, adamant);
        Some(Headquarters {
            buildings,
            works,
            spells: economy.city_spells(city).into_iter().map(|s| s.0).collect(),
            ores,
            weapons,
            abilities,
            experience: economy.city_starting_xp(city),
        })
    }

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
        let retorts = match self.wizard(owner) {
            Some(m) => m.retorts().into_iter().collect(),
            None => self.content.rules.battle.options.neutral_retorts.clone(),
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
        for r in retorts {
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
                    (Stat::ToBlock, bonus.to_block),
                    (Stat::MaxHp, bonus.max_hp),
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

    /// What the events that last just now give a unit of this kind; an attack only where it has one.
    fn event_modifiers(&self, def: &UnitDef) -> Vec<Modifier> {
        let rules = &self.content.rules.config.events;
        self.events
            .unit_gifts(rules, def.kind == UnitKind::Summoned)
            .into_iter()
            .filter(|&(stat, _)| {
                !matches!(stat, Stat::Melee | Stat::Ranged) || def.has_attack(stat)
            })
            .map(|(stat, more)| Modifier::new(stat, ModOp::Add, more, Source::Other))
            .collect()
    }

    fn unit_facts(
        &self,
        unit: hecs::Entity,
        side: Side,
        group: &[hecs::Entity],
    ) -> Option<UnitFacts> {
        let view = self.units();
        let def = view.unit_def(unit)?;
        let rules = &self.content().rules;
        let abilities = view.own_abilities(unit);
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
        sheet.modifiers.extend(self.event_modifiers(def));
        sheet.granted = view.unit_granted_abilities(unit);
        sheet.granted.extend(view.neutral_healing(unit));
        sheet.granted.extend(view.option_gifts(unit));
        sheet.weapon_bound = view.unit_weapon_abilities(unit);
        sheet.enchantments = view.unit_enchantment_ids(unit);
        sheet.curses = self
            .ecs
            .get::<&crate::unit::Cursed>(unit)
            .map(|c| c.0.clone())
            .unwrap_or_default();
        sheet.items = view.items().carried(unit).len() as u32;
        sheet.ranged_kind = super::world::ranged_kind_of(&abilities, rules);
        sheet.abilities = abilities;
        if side == Side::Defender {
            self.garrison_effects(unit, def.kind, &mut sheet);
        }
        self.sanctified_clergy(unit, &mut sheet);
        let of_life = rules.config.spell_effects.sanctified_are_of_life;
        let sanctified = (of_life && view.unit_is_sanctified(unit)).then_some(Realm::Life);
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
                .map_or(0, |t| t.mana_base)
                + h.shape.mana,
            item_spell_skill: view
                .items()
                .carried(unit)
                .iter()
                .map(|(_, i)| i.bonus.spell_skill)
                .sum(),
        });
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
            race: view.unit_race(unit),
            hero_caster: hero.as_ref().is_some_and(|h| h.casting_skill > 0),
            hero_name: hero.as_ref().map(|h| h.name.clone()).unwrap_or_default(),
            casting,
            in_stasis: self.unit_in_stasis(unit),
            realm: view.unit_realm(unit).or(sanctified),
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

    /// Sanctified clergy cast spells, with mana by their resistance.
    fn sanctified_clergy(&self, unit: hecs::Entity, sheet: &mut Sheet) {
        let units = self.units();
        let effects = &self.content().rules.config.spell_effects;
        let Some((ability, each)) = effects.sanctified_clergy else {
            return;
        };
        if self.ecs.get::<&crate::hero::Hero>(unit).is_ok()
            || !units.unit_is_sanctified(unit)
            || !units.unit_has_flag(unit, UnitFlag::Purifies)
        {
            return;
        }
        let Some(def) = units.unit_def(unit) else {
            return;
        };
        let resistance = def.stats.get(&Stat::Resistance).map_or(0, |v| v.floor());
        sheet.modifiers.push(Modifier::new(
            Stat::CasterMana,
            ModOp::Add,
            each * resistance,
            Source::Other,
        ));
        if !sheet.abilities.contains(&ability) {
            sheet.abilities.push(ability);
        }
    }

    fn is_landlocked_ship(&self, unit: hecs::Entity) -> bool {
        self.units()
            .unit_def(unit)
            .is_some_and(|d| d.movement == MovementType::Sailing)
            && !self.units().unit_has_flag(unit, UnitFlag::Flies)
            && !self.units().unit_has_flag(unit, UnitFlag::NonCorporeal)
    }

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
        if !casting.item_charges.is_empty() {
            if let Some(cast) = self.units().unit_def(unit).and_then(|d| d.cast) {
                casting.abilities.retain(|a| a.spell != cast.spell);
            }
        }
        casting
    }
}
