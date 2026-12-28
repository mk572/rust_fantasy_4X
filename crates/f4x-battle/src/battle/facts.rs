//! What a battle starts from, as plain data, and the battle built from it; nothing here reads the
//! world.

use std::sync::Arc;

use f4x_def::content::Content;
use f4x_def::half_int::HalfInt;
use f4x_def::id::PlayerId;
use f4x_def::map::{Position, TerrainClass};
use f4x_def::rules::battle_ground::SiteLand;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::{MovementType, SpellId, UnitCast, UnitId};
use f4x_def::settings::RuleSettings;

use super::setup::{hull_cells, place_side, Placement};
use super::{Battle, BattleCaster, UnitCasting, WizardSheet};
use crate::battlemagic::field::Field;
use crate::map::{city_deployment, deployment, layout, BattleMap, Pos};
use crate::side::Side;
use crate::unit::{BattleUnit, Sheet};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UnitFacts {
    pub sheet: Sheet,
    pub unit_id: UnitId,
    pub figures: u32,
    pub lost: i32,
    pub weapon_quality: u8,
    #[serde(default)]
    pub race: Option<f4x_def::rules::RaceId>,
    pub hero_caster: bool,
    pub hero_name: String,
    pub casting: UnitCasting,
    pub in_stasis: bool,
    pub realm: Option<Realm>,
    pub undead: bool,
    pub carrier: Option<usize>,
    pub heroism: Vec<f4x_def::rules::stats::Modifier>,
    pub deck: Option<(i32, i32)>,
    pub wind_walking: bool,
    pub fights_at_sea: bool,
    pub landlocked_ship: bool,
    #[serde(default)]
    pub revival: Option<Box<Revival>>,
    #[serde(default)]
    pub overland: Option<Box<Overland>>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OverlandSpell {
    pub spell: SpellId,
    pub caster: PlayerId,
    pub difficulty: u32,
    pub lock_difficulty: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Overland {
    pub spells: Vec<OverlandSpell>,
    pub without: std::collections::BTreeMap<u32, Sheet>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Revival {
    pub raised: UnitFacts,
    pub animated: UnitFacts,
}

#[derive(Debug, Clone)]
pub struct SideFacts {
    pub player: PlayerId,
    pub units: Vec<UnitFacts>,
    pub wizard: WizardSheet,
    pub magic: crate::battlemagic::wizard_cast::WizardMagic,
    pub summon_circles: Vec<Position>,
    pub caster: Option<CasterFacts>,
    /// The battlefield spells the side's wizard brings to every battle.
    pub war_fields: Vec<SpellId>,
}

#[derive(Debug, Clone, Copy)]
pub struct CasterFacts {
    pub skill: i32,
    pub mana: HalfInt,
    pub range: i32,
    pub upkeep: HalfInt,
}

#[derive(Debug, Clone)]
pub struct CityFacts {
    pub population: u32,
    pub walled: bool,
    pub fortress: bool,
    pub flying_fortress: bool,
    pub house_type: u8,
    pub wall_of_fire: bool,
    pub wall_of_darkness: bool,
    pub warded_realms: Vec<Realm>,
    pub wards: Vec<Realm>,
    pub cloud_of_shadow: Option<SpellId>,
    pub heavenly_light: Option<SpellId>,
    pub counter_magic: u32,
    pub siege_fields: Vec<SpellId>,
    pub cover: Vec<f4x_def::rules::SiegeCover>,
    pub ground: Vec<f4x_def::rules::CityGround>,
    pub curses: Vec<f4x_def::rules::battle_ground::SiegeCurses>,
    /// The spell of each defender that has no charge of its own.
    pub defenders_cast: Option<UnitCast>,
}

#[derive(Debug, Clone)]
pub struct GroundFacts {
    pub terrain: Option<TerrainClass>,
    pub feature: Option<String>,
    pub roads: [bool; 9],
    pub rivers: [bool; 9],
    pub enchanted_roads: bool,
    pub city: Option<CityFacts>,
    pub node_aura: Option<Realm>,
    pub node_site: Option<Realm>,
    pub guarded_node: bool,
    pub ore: Option<f4x_def::map::FeatureId>,
    pub volcano: bool,
    pub corrupted: bool,
    pub frozen: bool,
    pub frozen_by_owner: bool,
    pub climate: u8,
}

impl GroundFacts {
    pub fn land(&self) -> SiteLand {
        SiteLand {
            class: self.terrain,
            volcano: self.volcano,
            // The middle one of the nine squares around the site.
            river: self.rivers[4],
            corrupted: self.corrupted,
            city: self.city.is_some(),
            frozen: self.frozen,
            frozen_by_owner: self.frozen_by_owner,
            climate: self.climate,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BattleFacts {
    pub content: Arc<Content>,
    pub settings: RuleSettings,
    pub site: Position,
    pub seed: u64,
    pub ground: GroundFacts,
    pub eternal_night: Option<SpellId>,
    pub evil_omens: bool,
    pub evil_omens_sides: [bool; 2],
    pub sky: f4x_def::rules::EventSky,
    pub attackers_flee_safely: bool,
    pub computer_difficulty: Option<u32>,
    pub computer_turns_percent: Option<u32>,
    pub attackers: SideFacts,
    pub defenders: SideFacts,
}

#[derive(Debug)]
pub struct Built {
    pub battle: Battle,
    pub fighters: Vec<(Side, usize)>,
    pub left_out: Vec<(Side, usize)>,
}

#[derive(Debug, Default)]
struct ShipDeckPlan {
    attackers: Vec<(usize, Vec<Pos>)>,
    defenders: Vec<(usize, Vec<Pos>)>,
}

impl ShipDeckPlan {
    fn of(&self, side: Side) -> &[(usize, Vec<Pos>)] {
        match side {
            Side::Attacker => &self.attackers,
            Side::Defender => &self.defenders,
        }
    }

    fn cells(&self) -> Vec<Pos> {
        self.attackers
            .iter()
            .chain(&self.defenders)
            .flat_map(|(_, c)| c.iter().copied())
            .collect()
    }

    fn hulls(&self) -> Vec<Pos> {
        self.attackers
            .iter()
            .chain(&self.defenders)
            .flat_map(|(_, c)| hull_cells(c))
            .collect()
    }
}

impl UnitFacts {
    pub fn build(&self, side: Side, content: &Arc<Content>) -> BattleUnit {
        let mut built = BattleUnit::from_sheet(side, self.sheet.clone(), self.figures);
        built.unit_id = Some(self.unit_id);
        built.set_lost(self.lost);
        built.weapon_quality = self.weapon_quality;
        built.trained_race = self.race;
        built.hero_caster = self.hero_caster;
        built.hero_name = self.hero_name.clone();
        built.casting = self.casting.clone();
        let movement = content.rules.units.get(self.unit_id).movement;
        built.sails = movement == MovementType::Sailing;
        built.swims = movement == MovementType::Swimming;
        built.in_stasis = self.in_stasis;
        built.attacked = built.in_stasis;
        built.heroism = self.heroism.clone();
        built.realm = self.realm;
        built.undead = self.undead;
        let curses = self.sheet.curses.clone();
        for c in &curses {
            built.warp = c.warps.last().copied().or(built.warp);
            built.warped.extend(c.warps.iter().copied());
        }
        built
            .lasting_mut()
            .extend(curses.into_iter().map(|c| c.curse));
        built.bind(content);
        built
    }
}

impl BattleFacts {
    fn side(&self, side: Side) -> &SideFacts {
        match side {
            Side::Attacker => &self.attackers,
            Side::Defender => &self.defenders,
        }
    }

    fn give_ground_gifts(&self, unit: &mut BattleUnit, ocean: bool) {
        use f4x_def::rules::effects::Effect;
        use f4x_def::rules::stats::{passive_modifiers, Source};
        let abilities = &self.content.rules.abilities;
        let kept = &self.side(unit.side).wizard.globals;
        let has = |a: &f4x_def::rules::Id<f4x_def::rules::AbilityDef>| {
            unit.has(f4x_def::rules::Ability::new(a.num()))
        };
        let (gifts, missed): (Vec<_>, Vec<_>) = unit
            .sheet()
            .abilities
            .iter()
            .filter_map(|&a| Some((a, abilities.try_get(a)?.on_ground.clone()?)))
            .partition(|(_, g)| {
                (g.sea && ocean)
                    || (g.node.is_some() && g.node == self.ground.node_site)
                    || g.with.iter().any(has)
                    || g.under.is_some_and(|s| kept.contains(&s))
            });
        for thrown in missed.iter().filter_map(|(_, g)| g.shots_need_it) {
            self.throw_the_shots(unit, f4x_def::rules::Ability::new(thrown.num()));
        }
        if gifts.is_empty() {
            return;
        }
        let sheet = unit.sheet_mut();
        for (a, gift) in gifts {
            sheet
                .modifiers
                .extend(passive_modifiers(&gift.effects, Source::Ability(a)));
            for rule in &gift.effects {
                if let Effect::GrantAbility(granted) = rule.effect {
                    let granted = f4x_def::rules::Ability::new(granted.num());
                    if !sheet.abilities.contains(&granted) {
                        sheet.abilities.push(granted);
                    }
                }
            }
        }
    }

    fn throw_the_shots(&self, unit: &mut BattleUnit, thrown: f4x_def::rules::Ability) {
        use f4x_def::rules::damage_type::{Delivery, RangedKind};
        use f4x_def::rules::stats::Stat;
        let abilities = &self.content.rules.abilities;
        let sheet = unit.sheet_mut();
        let Some(shot) = sheet.base.remove(&Stat::Ranged) else {
            return;
        };
        *sheet.base.entry(Stat::Thrown).or_insert(HalfInt::ZERO) += shot;
        sheet.base.remove(&Stat::Ammo);
        sheet.ranged_kind = RangedKind::None;
        sheet.abilities.retain(|&a| {
            let attack = abilities.try_get(a).and_then(|d| d.attack.as_ref());
            attack.is_none_or(|attack| attack.delivery != Delivery::Ranged)
        });
        if !sheet.abilities.contains(&thrown) {
            sheet.abilities.push(thrown);
        }
    }

    fn give_city_cover(&self, unit: &mut BattleUnit) {
        let Some(city) = &self.ground.city else {
            return;
        };
        for c in city.cover.iter().filter(|c| !c.inside) {
            if c.unless.is_some_and(|a| {
                let known = f4x_def::rules::Ability::new(a.num());
                unit.sheet().abilities.contains(&known)
            }) {
                continue;
            }
            let granted = f4x_def::rules::Ability::new(c.grant.num());
            if !unit.sheet().abilities.contains(&granted) {
                unit.sheet_mut().abilities.push(granted);
            }
        }
    }

    fn at_sea(&self) -> bool {
        self.ground.city.is_none() && self.ground.terrain == Some(TerrainClass::Ocean)
    }

    fn ship_deck_plan(&self) -> ShipDeckPlan {
        let ships = |side: &SideFacts| -> Vec<(usize, (i32, i32))> {
            let mut out: Vec<_> = side
                .units
                .iter()
                .enumerate()
                .filter_map(|(i, u)| Some((i, u.deck?)))
                .collect();
            out.sort_by_key(|&(_, (w, l))| std::cmp::Reverse(w * l));
            out
        };
        let (a, d) = (ships(&self.attackers), ships(&self.defenders));
        let sizes = |v: &[(usize, (i32, i32))]| v.iter().map(|s| s.1).collect::<Vec<_>>();
        let laid = layout::ship_decks(&sizes(&a), &sizes(&d));
        let pick = |v: &[(usize, (i32, i32))], cells: Vec<Option<Vec<Pos>>>| {
            v.iter()
                .zip(cells)
                .filter_map(|(s, c)| c.map(|c| (s.0, c)))
                .collect::<Vec<_>>()
        };
        ShipDeckPlan {
            attackers: pick(&a, laid.attackers),
            defenders: pick(&d, laid.defenders),
        }
    }

    /// `Build_Battlefield`.
    fn field(&self, ship_cells: &[Pos]) -> BattleMap {
        use layout::{Site, Spec};
        let rules = &self.content.rules.battle;
        let ground = &self.ground;
        let site = self.site;
        let mut spec = Spec::open(crate::map::set_of(ground.terrain), rules.movement);
        spec.ship_decks = ship_cells.iter().map(|&(x, y)| (20 - x, y)).collect();
        if let Some(city) = &ground.city {
            spec.site = if city.population == 0 {
                Site::Outpost
            } else {
                Site::City
            };
            spec.population = city.population;
            spec.walled = city.walled && spec.site == Site::City;
            spec.wall_ring = rules.city_wall.ring;
            if spec.site == Site::City && city.fortress {
                spec.structure = layout::Structure::Fortress;
            }
            spec.house_type_from(city.house_type);
        }
        if ground.city.is_none() && spec.set != layout::Set::Water {
            if let Some(structure) = ground
                .feature
                .as_deref()
                .and_then(layout::Structure::of_feature)
            {
                spec.site = Site::Outpost;
                spec.structure = structure;
            }
        }
        spec.roads = ground.roads;
        spec.rivers = ground.rivers;
        spec.enchanted_roads = ground.enchanted_roads;
        let place = i64::from(site.x) * i64::from(site.y) * (site.plane.index() as i64 + 5) + 10039;
        let mut rng = <rand_pcg::Pcg64Mcg as rand::SeedableRng>::seed_from_u64(place as u64);
        spec.scenery = rules.scenery;
        BattleMap::from_layout(layout::generate(&spec, &mut rng))
    }
}

impl Battle {
    pub fn from_facts(facts: &BattleFacts) -> Built {
        let ocean = facts.at_sea();
        let city = facts.ground.city.as_ref();
        let decks = if ocean {
            facts.ship_deck_plan()
        } else {
            ShipDeckPlan::default()
        };
        let rules = &facts.content.rules.battle.deployment;
        let mut units: Vec<BattleUnit> = Vec::new();
        let mut fighters: Vec<(Side, usize)> = Vec::new();
        let mut revival = std::collections::BTreeMap::new();
        let mut overland = std::collections::BTreeMap::new();
        let mut left_out: Vec<(Side, usize)> = Vec::new();
        for side in [Side::Attacker, Side::Defender] {
            let group = &facts.side(side).units;
            let ship_decks = decks.of(side);
            let carried = ocean && group.iter().any(|u| u.wind_walking);
            let kept: Vec<usize> = (0..group.len())
                .filter(|&i| {
                    let u = &group[i];
                    let aboard = !ship_decks.is_empty() && u.carrier.is_some();
                    let keep = if ocean {
                        carried || aboard || u.fights_at_sea
                    } else {
                        // A ship that cannot move on land is no fighter there (1.50 note 458).
                        !u.landlocked_ship
                    };
                    if !keep {
                        left_out.push((side, i));
                    }
                    keep
                })
                .collect();
            let cells = if city.is_some() {
                city_deployment(
                    rules,
                    &facts.content.rules.battle.city_wall,
                    side == Side::Attacker,
                    kept.len(),
                    city.is_some_and(|c| c.fortress),
                )
            } else {
                deployment(rules, side == Side::Attacker, kept.len())
            };
            let mut bus: Vec<BattleUnit> = kept
                .iter()
                .map(|&i| {
                    let mut bu = group[i].build(side, &facts.content);
                    facts.give_ground_gifts(&mut bu, ocean);
                    if side == Side::Defender {
                        facts.give_city_cover(&mut bu);
                    }
                    if carried {
                        bu.sheet_mut()
                            .flags
                            .insert(f4x_def::rules::unit_flag::UnitFlag::Flies);
                    }
                    bu
                })
                .collect();
            let decks_here: Vec<(usize, Vec<Pos>)> = ship_decks
                .iter()
                .filter_map(|(ship, cells)| {
                    Some((kept.iter().position(|k| k == ship)?, cells.clone()))
                })
                .collect();
            let carried_by: Vec<Option<usize>> = kept
                .iter()
                .map(|&i| {
                    let carrier = group[i].carrier?;
                    kept.iter().position(|&s| s == carrier)
                })
                .collect();
            let occupied: Vec<Pos> = units.iter().map(|u| u.cell).collect();
            let placed = place_side(
                &mut bus,
                Placement {
                    cells,
                    decks: &decks_here,
                    carried_by: &carried_by,
                    hull_cells: &decks.hulls(),
                    occupied: &occupied,
                    rules,
                },
            );
            for ((&i, mut bu), placed) in kept.iter().zip(bus).zip(placed) {
                if placed {
                    bu.source = Some(fighters.len());
                    if let Some(o) = &group[i].overland {
                        overland.insert(fighters.len(), (**o).clone());
                    }
                    if let Some(r) = &group[i].revival {
                        revival.insert(fighters.len(), (**r).clone());
                    }
                    fighters.push((side, i));
                    units.push(bu);
                }
            }
        }
        let mut map = facts.field(&decks.cells());
        if facts.settings.original_battlefield {
            map.shut_beyond_original();
        }
        if let Some(c) = city {
            map = map.with_city(c.walled, facts.content.rules.battle.city_wall);
            map.lay_city_ground(&c.ground);
            if c.flying_fortress {
                map = map.with_flying_fortress();
            }
        }
        let (attacker, defender) = (facts.attackers.player, facts.defenders.player);
        let mut battle = Battle::new(
            facts.content.clone(),
            attacker,
            defender,
            map,
            units,
            facts.seed,
        );
        battle.site = Some(facts.site);
        battle.apply_settings(&facts.settings);
        battle.evil_omens = facts.evil_omens_sides;
        battle.sky = facts.sky;
        battle.attackers_flee_safely = facts.attackers_flee_safely;
        battle.revival = revival;
        battle.overland = overland;
        battle.magic = [facts.attackers.magic.clone(), facts.defenders.magic.clone()];
        battle.summon_circles = [
            facts.attackers.summon_circles.clone(),
            facts.defenders.summon_circles.clone(),
        ];
        battle.node_aura = facts.ground.node_aura;
        battle.node_site = facts.ground.node_site;
        battle.site_terrain = facts.ground.terrain;
        battle.site_ore = facts.ground.ore;
        battle.land = facts.ground.land();
        battle.turn_the_land();
        battle.bless_the_ground(&facts.ground);
        for side in [Side::Attacker, Side::Defender] {
            battle.set_wizard(side, facts.side(side).wizard.clone());
        }
        battle.note_invisibility();
        if let Some(c) = city {
            if c.counter_magic > 0 {
                battle.cast_counter_magic(Side::Defender, c.counter_magic);
            }
            battle.wall_of_fire = c.wall_of_fire;
            battle.fortress = c.fortress;
            battle.computer_difficulty = facts.computer_difficulty;
            battle.computer_turns_percent = facts.computer_turns_percent;
            battle.wall_of_darkness = c.wall_of_darkness;
            battle.wall_of_fire_of_city = c.wall_of_fire;
            battle.wall_of_darkness_of_city = c.wall_of_darkness;
            battle.warded_realms = c.warded_realms.clone();
            if let Some(cloud) = c.cloud_of_shadow {
                battle.raise_field(Side::Defender, Field::Darkness, cloud);
                let fields = battle
                    .content
                    .rules
                    .battle
                    .changes
                    .cloud_of_shadow_fields
                    .clone();
                for field in fields.iter().filter_map(|f| Field::named(f)) {
                    battle.raise_field(Side::Defender, field, cloud);
                }
            }
            for &spell in &c.siege_fields {
                if let Some(field) = battle
                    .content
                    .rules
                    .spells
                    .try_get(spell)
                    .and_then(Field::of)
                {
                    battle.raise_field(Side::Defender, field, spell);
                }
            }
            if let Some(cast) = c.defenders_cast {
                for u in battle.units.iter_mut().filter(|u| u.side == Side::Defender) {
                    u.casting.lend(cast);
                }
            }
            battle.city_cover = c.cover.clone();
            if let Some(light) = c.heavenly_light {
                battle.raise_field(Side::Defender, Field::TrueLight, light);
            }
        }
        if let Some(night) = facts.eternal_night {
            if !city.is_some_and(|c| c.heavenly_light.is_some()) {
                battle.raise_field(Side::Defender, Field::Darkness, night);
            }
        }
        for side in [Side::Attacker, Side::Defender] {
            for &spell in &facts.side(side).war_fields {
                if let Some(field) = battle
                    .content
                    .rules
                    .spells
                    .try_get(spell)
                    .and_then(Field::of)
                {
                    battle.raise_field(side, field, spell);
                }
            }
        }
        for side in [Side::Attacker, Side::Defender] {
            let player = facts.side(side).player;
            for &spell in &facts.side(side).war_fields {
                let content = battle.content.clone();
                let Some(def) = content.rules.spells.try_get(spell) else {
                    continue;
                };
                if let Some(modifier) = def.confuses_fantastic {
                    battle.unsettle(side, player, def.realm, modifier);
                }
            }
        }
        for side in [Side::Attacker, Side::Defender] {
            battle.ready_side(side);
        }
        battle.break_storms();
        battle.play_options(facts.site, facts.ground.node_site);
        battle.stop_defenders();
        if let Some(c) = city {
            for curses in &c.curses {
                battle.curse_attackers(curses);
            }
        }
        battle.surprised = battle.is_surprise(&facts.ground);
        battle.note_invisibility();
        for side in [Side::Attacker, Side::Defender] {
            if let Some(c) = facts.side(side).caster {
                let mut caster = BattleCaster::with_mana(c.skill, c.mana, c.range);
                caster.upkeep = c.upkeep;
                battle.set_caster(side, caster);
            }
        }
        Built {
            battle,
            fighters,
            left_out,
        }
    }
}
