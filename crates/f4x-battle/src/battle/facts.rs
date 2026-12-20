//! What a battle starts from, as plain data, and the battle built from it (task 938).
//!
//! The world gathers the facts (`f4x-core`, `battle/facts.rs`: read only) and the battle does the
//! rest by itself: who may fight where, the decks of the ships, the squares each unit stands on,
//! the ground of the field, the wizards and the enchantments the ground puts up. Nothing here
//! reads the world, so a battle can be built from handmade facts.
//!
//! Tests: `tests/it/c14_facts.rs`; `f4x-core`'s `c9_battle.rs`, on real sea and land battles.

use std::sync::Arc;

use f4x_def::content::Content;
use f4x_def::half_int::HalfInt;
use f4x_def::id::PlayerId;
use f4x_def::map::{Position, TerrainClass};
use f4x_def::rules::realm::Realm;
use f4x_def::rules::{MovementType, SpellId, UnitId};
use f4x_def::settings::RuleSettings;

use super::setup::{hull_cells, place_side, Placement};
use super::{Battle, BattleCaster, UnitCasting, WizardSheet};
use crate::battlemagic::field::Field;
use crate::map::{city_deployment, deployment, layout, BattleMap, Pos};
use crate::side::Side;
use crate::unit::{BattleUnit, Sheet};

/// One unit that fights: what it is, with what its owner's wizard gives it worked out by the
/// battle itself (`Sheet`), and what the sea battle needs to know of it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UnitFacts {
    /// What the unit is made of.
    pub sheet: Sheet,
    /// The number of its kind in the content.
    pub unit_id: UnitId,
    /// The figures it starts with, and the hit points it has lost.
    pub figures: u32,
    pub lost: i32,
    pub weapon_quality: u8,
    pub hero_caster: bool,
    pub hero_name: String,
    pub casting: UnitCasting,
    pub in_stasis: bool,
    pub realm: Option<Realm>,
    pub undead: bool,
    /// The index (in its side's list) of the ship that carries it, if one does.
    pub carrier: Option<usize>,
    /// What a Heroism cast in the battle adds to it (`BattleUnit::heroism`).
    pub heroism: Vec<f4x_def::rules::stats::Modifier>,
    /// For a ship: the width and length of its deck.
    pub deck: Option<(i32, i32)>,
    /// It has Wind Walking, which carries the whole side through the air on the sea.
    pub wind_walking: bool,
    /// It may fight on the sea: a ship, a flier, a swimmer, a water walker, a non-corporeal unit.
    pub fights_at_sea: bool,
    /// A ship that cannot move on land: it is no fighter in a city or on land.
    pub landlocked_ship: bool,
    /// What the unit is when a spell of the battle brings it back (only when a wizard in the
    /// fight can cast one).
    #[serde(default)]
    pub revival: Option<Box<Revival>>,
    /// The lasting spells on the overland unit that a Dispel can take off, and the unit without
    /// each set of them (only when a wizard in the fight can cast a dispel).
    #[serde(default)]
    pub overland: Option<Box<Overland>>,
}

/// A lasting spell on an overland unit, as a dispel meets it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OverlandSpell {
    pub spell: SpellId,
    /// The wizard who cast it.
    pub caster: PlayerId,
    /// How hard it is to dispel (its cost and the retorts of its caster).
    pub difficulty: u32,
    /// For a Spell Lock: the difficulty of the lock itself, which guards the other spells.
    pub lock_difficulty: u32,
}

/// What the overland unit's lasting spells are, and the unit's sheet without each set of them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Overland {
    /// The spells on the unit, oldest first.
    pub spells: Vec<OverlandSpell>,
    /// The sheet of the unit without the spells whose bits are set (bit `i` is `spells[i]`), for
    /// every set but the empty one.
    pub without: std::collections::BTreeMap<u32, Sheet>,
}

/// The unit as Raise Dead and Animate Dead make it: with no wounds and none of its lasting
/// spells (the figures and the rest the spell sets itself).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Revival {
    pub raised: UnitFacts,
    pub animated: UnitFacts,
}

/// One side: the player, the units (at most nine) and the wizard.
#[derive(Debug, Clone)]
pub struct SideFacts {
    pub player: PlayerId,
    pub units: Vec<UnitFacts>,
    /// The wizard's global enchantments and retorts.
    pub wizard: WizardSheet,
    /// The spells the wizard knows with their prices, and how hard its spells are to dispel.
    pub magic: crate::battlemagic::wizard_cast::WizardMagic,
    /// Every summoning circle of the wizard (several with `multiple_summoning_circles`).
    pub summon_circles: Vec<Position>,
    /// The wizard's casting, if there is one: skill left, reserve and the range multiplier.
    pub caster: Option<CasterFacts>,
}

/// What a wizard casts with in this battle.
#[derive(Debug, Clone, Copy)]
pub struct CasterFacts {
    pub skill: i32,
    pub mana: HalfInt,
    /// What each point of skill costs from the reserve, in tenths (the distance to the fortress).
    pub range: i32,
    /// What the wizard owes in mana each turn overland: the battle AI keeps that much in the
    /// reserve.
    pub upkeep: HalfInt,
}

/// The city a fight is at.
#[derive(Debug, Clone)]
pub struct CityFacts {
    /// Its citizens (none: an outpost).
    pub population: u32,
    pub walled: bool,
    pub fortress: bool,
    pub flying_fortress: bool,
    /// The house style of its race (`0` standard, `1` tree, `2` mound).
    pub house_type: u8,
    pub wall_of_fire: bool,
    pub wall_of_darkness: bool,
    /// The realms a Spell Ward guards it against.
    pub warded_realms: Vec<Realm>,
    /// The realms of the Spell Ward alone.
    pub wards: Vec<Realm>,
    /// The spell of a Cloud of Shadow over it, which puts Darkness over every fight there.
    pub cloud_of_shadow: Option<SpellId>,
    /// The spell of a Heavenly Light over it, which gives the defender True Light.
    pub heavenly_light: Option<SpellId>,
    /// The strength of the Counter Magic the defender starts with (Uranus' Blessing).
    pub counter_magic: u32,
    /// The battlefield enchantments its buildings put up for the defender (`BuildingDef::siege_spells`).
    pub siege_fields: Vec<SpellId>,
    /// What its buildings give the defenders (`BuildingDef::cover`).
    pub cover: Vec<f4x_def::rules::SiegeCover>,
    /// What its buildings make of the ground (`BuildingDef::ground`).
    pub ground: Vec<f4x_def::rules::CityGround>,
}

/// The ground of a fight.
#[derive(Debug, Clone)]
pub struct GroundFacts {
    pub terrain: Option<TerrainClass>,
    /// The id of the tower, node or encounter site on the square (not at a city).
    pub feature: Option<String>,
    /// Whether a road lies on the square and on its eight neighbours, row by row from the north
    /// west; the rivers in the same order.
    pub roads: [bool; 9],
    pub rivers: [bool; 9],
    pub enchanted_roads: bool,
    pub city: Option<CityFacts>,
    /// The realm of the node whose aura covers the square, and of the node it stands on.
    pub node_aura: Option<Realm>,
    pub node_site: Option<Realm>,
    /// A Guardian Spirit holds the node the fight is on.
    pub guarded_node: bool,
}

/// Everything a battle starts from.
#[derive(Debug, Clone)]
pub struct BattleFacts {
    pub content: Arc<Content>,
    pub settings: RuleSettings,
    /// The overland square it is fought on.
    pub site: Position,
    pub seed: u64,
    pub ground: GroundFacts,
    /// The spell of an Eternal Night over the world: Darkness over every fight but one at a city
    /// with Heavenly Light.
    pub eternal_night: Option<SpellId>,
    /// Evil Omens is in force in the game (the window's note), and what each side pays more for
    /// it (indexed by `Side::index`).
    pub evil_omens: bool,
    pub evil_omens_sides: [bool; 2],
    pub sky: f4x_def::rules::EventSky,
    /// The attackers lose nobody by fleeing (the safe fleeing setting, for who attacks here).
    pub attackers_flee_safely: bool,
    /// The game's difficulty when the defender is a computer wizard: its fortress' bolt is scaled by it
    /// (`FortressLightningRules::computer_scale`).
    pub computer_difficulty: Option<u32>,
    /// How long its fortress throws bolts, as a percent of a human's, when the defender is a computer
    /// wizard (`FortressLightningRules::turns_for`).
    pub computer_turns_percent: Option<u32>,
    /// The attackers and the defenders.
    pub attackers: SideFacts,
    pub defenders: SideFacts,
}

/// A battle built from facts, and what became of the units the facts named.
#[derive(Debug)]
pub struct Built {
    pub battle: Battle,
    /// For each unit of the battle (in order) the side it fights for and its index in that side's
    /// `units` of the facts.
    pub fighters: Vec<(Side, usize)>,
    /// The units that stayed out of the fight (land units aboard a ship on the sea), by side and
    /// index.
    pub left_out: Vec<(Side, usize)>,
}

/// The ships of a sea battle that got a deck, with its squares (the rules' frame): the index of
/// the ship in its side's list.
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

    /// Every deck square of both sides.
    fn cells(&self) -> Vec<Pos> {
        self.attackers
            .iter()
            .chain(&self.defenders)
            .flat_map(|(_, c)| c.iter().copied())
            .collect()
    }

    /// The squares the ships of both sides cover (`hull_cells`).
    fn hulls(&self) -> Vec<Pos> {
        self.attackers
            .iter()
            .chain(&self.defenders)
            .flat_map(|(_, c)| hull_cells(c))
            .collect()
    }
}

impl UnitFacts {
    /// The unit in battle form, on no square yet.
    pub fn build(&self, side: Side, content: &Arc<Content>) -> BattleUnit {
        let mut built = BattleUnit::from_sheet(side, self.sheet.clone(), self.figures);
        built.unit_id = Some(self.unit_id);
        built.set_lost(self.lost);
        built.weapon_quality = self.weapon_quality;
        built.hero_caster = self.hero_caster;
        built.hero_name = self.hero_name.clone();
        built.casting = self.casting.clone();
        let movement = content.rules.units.get(self.unit_id).movement;
        built.sails = movement == MovementType::Sailing;
        built.swims = movement == MovementType::Swimming;
        built.in_stasis = self.in_stasis;
        // A unit held in Stasis cannot act: it is as if asleep.
        built.attacked = built.in_stasis;
        built.heroism = self.heroism.clone();
        built.realm = self.realm;
        built.undead = self.undead;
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

    /// What the abilities of a unit give it on this ground (`AbilityDef::on_ground`): on the sea
    /// (`ocean`) or on the site of a node of the realm they name.
    fn give_ground_gifts(&self, unit: &mut BattleUnit, ocean: bool) {
        use f4x_def::rules::effects::Effect;
        use f4x_def::rules::stats::{passive_modifiers, Source};
        let abilities = &self.content.rules.abilities;
        let gifts: Vec<_> = unit
            .sheet()
            .abilities
            .iter()
            .filter_map(|&a| Some((a, abilities.try_get(a)?.on_ground.clone()?)))
            .filter(|(_, g)| {
                (g.sea && ocean) || (g.node.is_some() && g.node == self.ground.node_site)
            })
            .collect();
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

    /// What the buildings of the city give every one of its defenders, wherever it stands.
    fn give_city_cover(&self, unit: &mut BattleUnit) {
        let Some(city) = &self.ground.city else {
            return;
        };
        for c in city.cover.iter().filter(|c| !c.inside) {
            let granted = f4x_def::rules::Ability::new(c.grant.num());
            if !unit.sheet().abilities.contains(&granted) {
                unit.sheet_mut().abilities.push(granted);
            }
        }
    }

    /// Whether a fight is on the sea: no city, and the square's terrain is the ocean.
    fn at_sea(&self) -> bool {
        self.ground.city.is_none() && self.ground.terrain == Some(TerrainClass::Ocean)
    }

    /// The decks of the ships of both sides in a sea battle: each ship with a deck square set that
    /// fits, largest first; a ship that does not fit sails as a unit, and its passengers sit the
    /// fight out. Nothing is laid out unless the first ship of each side can face the other.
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

    /// The ground of the fight: the original's field for the square's terrain, roads, city and
    /// walls (`Build_Battlefield`).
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
            // The wizard's capital has the fortress on its structure square.
            if spec.site == Site::City && city.fortress {
                spec.structure = layout::Structure::Fortress;
            }
            spec.house_type_from(city.house_type);
        }
        // A tower, node or encounter site on the square puts its building in the middle of the
        // field (`Build_Battlefield`), which nobody can enter.
        // (A node's own square is a forest, mountain or plains by its terrain: `set_of`.)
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
    /// Build the battle the facts describe, set up and ready for [`Battle::start`].
    pub fn from_facts(facts: &BattleFacts) -> Built {
        let ocean = facts.at_sea();
        let city = facts.ground.city.as_ref();
        // Ships fight as decks on the sea, and a Floating Island is a ship here: the land units
        // aboard stand on its deck.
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
                    // Aboard a ship of the side: on its deck, or on another where it has
                    // none (`place_side`).
                    let aboard = !ship_decks.is_empty() && u.carrier.is_some();
                    let keep = if ocean {
                        carried || aboard || u.fights_at_sea
                    } else {
                        // A ship that cannot move on land (Flight, Wraith Form) is no fighter
                        // in a city or on land (1.50 note 458).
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
                    // Wind Walking carries the whole stack through the air.
                    if carried {
                        bu.sheet_mut()
                            .flags
                            .insert(f4x_def::rules::unit_flag::UnitFlag::Flies);
                    }
                    bu
                })
                .collect();
            // Where the units stand is the battle's rule; the facts say who is on which ship.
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
        // The field is built from the square alone, so a fight on the same square is fought on the
        // same ground.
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
            // A Cloud of Shadow treats every fight at the city as if its owner had cast Darkness.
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
            // The buildings of the city put up their enchantments for the defender.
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
            battle.city_cover = c.cover.clone();
            // Heavenly Light gives the defender True Light in every fight at the city.
            if let Some(light) = c.heavenly_light {
                battle.raise_field(Side::Defender, Field::TrueLight, light);
            }
        }
        // Eternal Night covers every fight in Darkness, except at a city with Heavenly Light.
        if let Some(night) = facts.eternal_night {
            if !city.is_some_and(|c| c.heavenly_light.is_some()) {
                battle.raise_field(Side::Defender, Field::Darkness, night);
            }
        }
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
