//! A case of the battle matrix (`docs/f4x-battle-test-design.md`, "The battle matrix"): the units of
//! each side, the field, the magic, the settings and the seed, built into a battle the way the game
//! builds one (`f4x-core`'s `battle/world.rs`: the generated field, the city and its walls, the
//! deployment, the settings, the wizards, then the first turn).

use f4x_def::rules::defs::MovementType;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::settings::{GameSettings, RuleSettings};
use rand::SeedableRng;
use rand_pcg::Pcg64Mcg;

use super::{content, rich_caster, unit_as, A, D};
use crate::battle::setup::{hull_cells, place_side, Placement};
use crate::battle::{Battle, BattleEvent};
use crate::battlemagic::field::Field;
use crate::map::layout::{self, Set, Site, Spec, Structure};
use crate::map::{city_deployment, deployment, BattleMap, Pos};
use crate::side::Side;

/// The ground a case is fought on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    /// A field with nothing on it, every square open.
    Open,
    /// The field the generator makes for an overland terrain set.
    Terrain(Set),
    /// A city on plains: walled or not, the wizard's fortress or not, a Flying Fortress or not.
    City {
        walled: bool,
        fortress: bool,
        flying: bool,
    },
    /// The node of a realm: its structure in the middle, its aura on the fight and its counter on
    /// spells of other realms.
    Node(Realm),
    /// Open sea with the side's ships laid out as decks; the other units of a side stand aboard
    /// its first ship.
    Sea,
    /// Open sea with a Floating Island under each side.
    Islands,
}

impl Ground {
    /// Every kind of ground of the matrix.
    pub fn all() -> Vec<Ground> {
        let mut all = vec![Ground::Open];
        for set in [
            Set::Plains,
            Set::Hills,
            Set::Mountains,
            Set::Desert,
            Set::Tundra,
            Set::Forest,
            Set::Water,
        ] {
            all.push(Ground::Terrain(set));
        }
        for (walled, fortress, flying) in [
            (false, false, false),
            (true, false, false),
            (true, true, false),
            (true, false, true),
        ] {
            all.push(Ground::City {
                walled,
                fortress,
                flying,
            });
        }
        for realm in [Realm::Nature, Realm::Sorcery, Realm::Chaos] {
            all.push(Ground::Node(realm));
        }
        all.push(Ground::Sea);
        all.push(Ground::Islands);
        all
    }

    pub fn is_city(self) -> bool {
        matches!(self, Ground::City { .. })
    }
}

/// One case: build it with [`Case::build`].
#[derive(Debug, Clone)]
pub struct Case {
    /// Unit numbers of the content, each side in order.
    pub attackers: Vec<u16>,
    pub defenders: Vec<u16>,
    pub ground: Ground,
    /// A Wall of Fire and a Wall of Darkness at the city (only a city has them).
    pub wall_of_fire: bool,
    pub wall_of_darkness: bool,
    /// The wall sections broken before the fight begins (a breached city), by count.
    pub breaches: usize,
    /// Whether each side has a wizard ([`super::rich_caster`]).
    pub wizards: [bool; 2],
    /// A field spell up for a side before the fight (as a city's or a global enchantment raises it).
    pub fields: Vec<(Side, Field)>,
    /// Each unit starts wounded: a figure fewer and a hit point off the front one, where it has them.
    pub wounded: bool,
    pub settings: RuleSettings,
    pub seed: u64,
}

impl Case {
    /// A case of the default settings on open ground, with a wizard on each side.
    pub fn new(attackers: &[u16], defenders: &[u16], seed: u64) -> Case {
        Case {
            attackers: attackers.to_vec(),
            defenders: defenders.to_vec(),
            ground: Ground::Open,
            wall_of_fire: false,
            wall_of_darkness: false,
            breaches: 0,
            wizards: [true, true],
            fields: Vec::new(),
            wounded: false,
            settings: GameSettings::default().rules,
            seed,
        }
    }

    pub fn on(mut self, ground: Ground) -> Case {
        self.ground = ground;
        self
    }

    /// What to type to build this case again (the failure message of a random case).
    pub fn describe(&self) -> String {
        format!(
            "Case {{ attackers: {:?}, defenders: {:?}, ground: {:?}, fire: {}, darkness: {}, \
             breaches: {}, wizards: {:?}, fields: {:?}, wounded: {}, seed: {} }}",
            self.attackers,
            self.defenders,
            self.ground,
            self.wall_of_fire,
            self.wall_of_darkness,
            self.breaches,
            self.wizards,
            self.fields,
            self.wounded,
            self.seed
        )
    }

    /// The battle, set up and with its first turn begun, and the events of that beginning.
    pub fn build(&self) -> (Battle, Vec<BattleEvent>) {
        let content = content();
        let rules = &content.rules.battle;
        let ships_of = |numbers: &[u16]| -> Vec<(usize, (i32, i32))> {
            numbers
                .iter()
                .enumerate()
                .filter_map(|(i, &n)| {
                    let def = content.rules.units.get(super::unit_id(n));
                    (def.movement == MovementType::Sailing).then(|| {
                        let (w, l) = def.deck.unwrap_or((3, 7));
                        (i, (i32::from(w), i32::from(l)))
                    })
                })
                .collect()
        };
        // The decks of a sea fight, in the rules' frame.
        let mut decks: [Vec<(usize, Vec<Pos>)>; 2] = [Vec::new(), Vec::new()];
        if self.ground == Ground::Sea {
            let (a, d) = (ships_of(&self.attackers), ships_of(&self.defenders));
            let sizes = |v: &[(usize, (i32, i32))]| v.iter().map(|s| s.1).collect::<Vec<_>>();
            let laid = layout::ship_decks(&sizes(&a), &sizes(&d));
            for (k, (ships, cells)) in [(a, laid.attackers), (d, laid.defenders)]
                .into_iter()
                .enumerate()
            {
                decks[k] = ships
                    .iter()
                    .zip(cells)
                    .filter_map(|(s, c)| c.map(|c| (s.0, c)))
                    .collect();
            }
        }
        let deck_cells: Vec<Pos> = decks.iter().flatten().flat_map(|d| d.1.clone()).collect();
        let hulls: Vec<Pos> = decks
            .iter()
            .flatten()
            .flat_map(|d| hull_cells(&d.1))
            .collect();

        // The field.
        let set = match self.ground {
            Ground::Open | Ground::City { .. } => Set::Plains,
            Ground::Terrain(set) => set,
            Ground::Node(Realm::Nature) => Set::Forest,
            Ground::Node(Realm::Chaos) => Set::Mountains,
            Ground::Node(_) => Set::Plains,
            Ground::Sea | Ground::Islands => Set::Water,
        };
        let mut spec = Spec::open(set, rules.movement);
        spec.scenery = rules.scenery;
        spec.ship_decks = deck_cells.iter().map(|&(x, y)| (20 - x, y)).collect();
        if let Ground::City {
            walled, fortress, ..
        } = self.ground
        {
            spec.site = Site::City;
            spec.population = 6;
            spec.walled = walled;
            if fortress {
                spec.structure = Structure::Fortress;
            }
        }
        if let Ground::Node(realm) = self.ground {
            spec.site = Site::Outpost;
            spec.structure = match realm {
                Realm::Nature => Structure::NatureNode,
                Realm::Chaos => Structure::ChaosNode,
                _ => Structure::SorceryNode,
            };
        }
        if self.ground == Ground::Islands {
            spec.attacker_island = true;
            spec.defender_island = true;
        }
        spec.wall_ring = rules.city_wall.ring;
        let mut map = if self.ground == Ground::Open {
            BattleMap::open(rules.movement)
        } else {
            let mut rng = Pcg64Mcg::seed_from_u64(self.seed);
            BattleMap::from_layout(layout::generate(&spec, &mut rng))
        };
        if self.settings.original_battlefield && self.ground != Ground::Open {
            map.shut_beyond_original();
        }
        if let Ground::City { walled, flying, .. } = self.ground {
            map = map.with_city(walled, rules.city_wall);
            if flying {
                map = map.with_flying_fortress();
            }
            for cell in map.standing_walls().into_iter().take(self.breaches) {
                map.break_wall(cell);
            }
        }

        // The units on their squares.
        let fortress = matches!(self.ground, Ground::City { fortress: true, .. });
        let mut units = Vec::new();
        for (k, (side, numbers)) in [
            (Side::Attacker, &self.attackers),
            (Side::Defender, &self.defenders),
        ]
        .into_iter()
        .enumerate()
        {
            let attacker = side == Side::Attacker;
            let cells = if self.ground.is_city() {
                city_deployment(
                    &rules.deployment,
                    &rules.city_wall,
                    attacker,
                    numbers.len(),
                    fortress,
                )
            } else {
                deployment(&rules.deployment, attacker, numbers.len())
            };
            // A ship fights only at sea (unless it flies or passes through things), and at sea
            // only what can fight there or stands aboard (`f4x-core`'s `start_battle`).
            let sea = matches!(
                self.ground,
                Ground::Sea | Ground::Islands | Ground::Terrain(Set::Water)
            );
            let mut side_units: Vec<_> = numbers
                .iter()
                .map(|&n| unit_as(n, side))
                .filter(|u| {
                    let def = content
                        .rules
                        .units
                        .get(u.unit_id.expect("a unit of the content"));
                    let ship = def.movement == MovementType::Sailing;
                    let passes = u.flag(UnitFlag::Flies) || u.flag(UnitFlag::NonCorporeal);
                    let at_sea = ship
                        || passes
                        || u.flag(UnitFlag::WaterWalking)
                        || matches!(def.movement, MovementType::Flying | MovementType::Swimming);
                    if sea {
                        at_sea || self.ground == Ground::Sea
                    } else {
                        !ship || passes
                    }
                })
                .collect();
            if self.wounded {
                for u in &mut side_units {
                    if u.figures > 1 {
                        u.set_figures(u.figures - 1);
                    }
                    if u.hits > 1 {
                        u.set_front_damage(1);
                    }
                }
            }
            let first_ship = decks[k].first().map(|d| d.0);
            let carried_by: Vec<Option<usize>> = (0..side_units.len())
                .map(|i| first_ship.filter(|&s| s != i && !decks[k].iter().any(|d| d.0 == i)))
                .collect();
            let occupied: Vec<Pos> = units
                .iter()
                .map(|u: &crate::unit::BattleUnit| u.cell)
                .collect();
            let placed = place_side(
                &mut side_units,
                Placement {
                    cells,
                    decks: &decks[k],
                    carried_by: &carried_by,
                    hull_cells: &hulls,
                    occupied: &occupied,
                    rules: &rules.deployment,
                },
            );
            units.extend(
                side_units
                    .into_iter()
                    .zip(placed)
                    .filter(|(_, p)| *p)
                    .map(|(u, _)| u),
            );
        }

        let mut battle = Battle::new(content.clone(), A, D, map, units, self.seed);
        battle.apply_settings(&self.settings);
        if let Ground::Node(realm) = self.ground {
            battle.node_aura = Some(realm);
            battle.node_site = Some(realm);
        }
        battle.note_invisibility();
        if self.ground.is_city() {
            battle.wall_of_fire = self.wall_of_fire;
            battle.wall_of_darkness = self.wall_of_darkness;
        }
        for &(side, field) in &self.fields {
            battle.raise_field(side, field, super::drive::spell_for(field));
        }
        for side in [Side::Attacker, Side::Defender] {
            if self.wizards[side.index()] {
                battle.set_caster(side, rich_caster());
            }
        }
        let events = battle.start();
        (battle, events)
    }
}
