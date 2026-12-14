//! Class 9, the neutral cities of Caster of Magic and Warlord: how many citizens, which buildings,
//! and their garrison. The numbers are read from the mods.

use f4x_battle::battle::RangedKind;
use f4x_core::battle::world::weapon_shot_of;
use f4x_core::city::production::{ProductionError, ProductionItem};
use f4x_core::map::{Plane, Position};
use f4x_core::rules::{MovementType, RaceId, Stat, UnitId};
use f4x_def::rules::NeutralGarrison;

use crate::support::{with_mod, worlds};

#[test]
fn a_mods_neutral_city_has_the_races_buildings_and_the_mods_garrison() {
    for mod_name in ["caster_of_magic", "warlord"] {
        let content = std::sync::Arc::new(with_mod(mod_name));
        let rules = &content.rules;
        let size = rules.config.city.neutral;
        for (name, mut w) in worlds() {
            w.set_content(content.clone());
            // A mod's races have no neutral player in a game made without it.
            w.add_race_players();
            let map = w.map().expect("a map");
            let (width, height) = (map.width(), map.height());
            let sites: Vec<Position> = Plane::all()
                .flat_map(|plane| {
                    (0..height).flat_map(move |y| (0..width).map(move |x| Position { plane, x, y }))
                })
                .collect();
            let races: Vec<RaceId> = rules.races.iter().map(|(r, _)| r).collect();
            let difficulty = u32::from(w.difficulty());
            let bonus = u32::from(w.settings().world.neutral_city_size_bonus);
            let extra = if difficulty >= size.big_from_difficulty {
                size.big_level_bonus
            } else {
                0
            };
            let mut founded = 0;
            let mut full = 0;
            for pos in sites {
                if founded == races.len() {
                    break;
                }
                if w.can_found_city(pos).is_err() {
                    continue;
                }
                let race = races[founded];
                founded += 1;
                let who = format!("{mod_name} {name} {race:?}");
                let held = w.economy().site_max_size(pos).max(1);
                let (world, rng) = w.world_and_rng();
                let city = world.found_neutral_city(pos, race, rng);
                let figures = w.economy().city_economy(city).expect("a city").figures;
                let big = size.big_base + size.big_die + size.big_bonus;
                let most = bonus + extra + size.die.max(big);
                assert!((1..=held.min(most)).contains(&figures), "{who}: {figures}");

                let eco = w.economy();
                let built = w.city_buildings(city);
                let own = &rules.races.get(race).neutral_buildings;
                if !own.is_empty() {
                    for b in &built {
                        let listed = own.iter().any(|&(from, id)| id == *b && from <= figures);
                        assert!(listed, "{who}: {b:?} at {figures}");
                    }
                }

                let garrison: Vec<UnitId> = eco
                    .garrison(pos)
                    .into_iter()
                    .filter_map(|u| w.units().unit_def(u).map(|d| UnitId::new(d.num)))
                    .collect();
                // A founding keeps only the soldiers its player can feed and pay, so a small
                // city may have fewer, or none.
                let count = match size.garrison {
                    NeutralGarrison::OneKind { min, max } => figures.clamp(min, max),
                    NeutralGarrison::Halves { max } => figures.min(max),
                    NeutralGarrison::PerCitizens => panic!("{mod_name} has its own garrison"),
                } as usize;
                assert!(garrison.len() <= count, "{who}: {garrison:?}");
                full += usize::from(garrison.len() == count);

                // Each unit is the dearest of its kind, shooting or not, that the city can build.
                let shoots = |id: UnitId| {
                    let def = rules.units.get(id);
                    let ranged = def.stats.get(&Stat::Ranged).map_or(0, |v| v.floor());
                    let shot = weapon_shot_of(&def.abilities, rules);
                    ranged > 0 && shot != Some(RangedKind::Short)
                };
                let cans: Vec<UnitId> = (rules.races.get(race).units.iter().copied())
                    .filter(|&u| {
                        let def = rules.units.get(u);
                        // Ships are left out: whether a city can build one hangs on its coast.
                        def.is_fighter()
                            && def.requires.iter().all(|b| built.contains(b))
                            && def.movement != MovementType::Sailing
                            // Some units also need citizens, or land the city may not have.
                            && figures >= def.min_citizens
                            && eco.can_build(city, ProductionItem::Unit(u))
                                != Err(ProductionError::WrongTerrain)
                    })
                    .collect();
                for &kind in &garrison {
                    for &other in cans.iter().filter(|&&u| shoots(u) == shoots(kind)) {
                        let (had, could) = (rules.units.get(kind), rules.units.get(other));
                        assert!(had.cost >= could.cost, "{who}: {}", could.id);
                    }
                }
                let mut kinds = garrison.clone();
                kinds.sort_unstable();
                kinds.dedup();
                let most_kinds = match size.garrison {
                    NeutralGarrison::OneKind { .. } => {
                        assert!(
                            garrison.iter().all(|&u| shoots(u)) || !cans.iter().any(|&u| shoots(u)),
                            "{who}: ranged comes first"
                        );
                        1
                    }
                    _ => 2,
                };
                assert!(kinds.len() <= most_kinds, "{who}: {garrison:?}");
            }
            assert!(
                full > 0,
                "{mod_name} {name}: no city has its whole garrison"
            );
        }
    }
}

#[test]
fn caster_of_magic_has_its_own_number_of_neutral_cities_by_the_area_of_the_map() {
    let settings = with_mod("caster_of_magic").settings;
    let base = &f4x_def::testdir::shipped().settings;
    assert!(settings.neutral_cities_per_plane < base.neutral_cities_per_plane);
    for size in &settings.map_sizes {
        let scaled = f4x_def::settings::scaled_count(
            settings.neutral_cities_per_plane,
            size.width.into(),
            size.height.into(),
        );
        assert_eq!(u32::from(size.neutral_cities), scaled, "{}", size.id);
    }
}
