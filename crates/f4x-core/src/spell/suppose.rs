//! A cast supposed on a copy of the world (task 888, `docs/overland-spell-ai.md`, "The land" and
//! "Moving"): what the cities would make with a square of their land changed (Change Terrain,
//! Transmute, Raise Volcano, Corruption, Warp Node) or with the fortress in another city (Move
//! Fortress: the capital race sets every city's racial unrest). The spell is cast on a copy of the
//! world with dice of the copy's own, so the preview is the game's own rule and the game's stream
//! is not touched; the player reads the copy through a [`PlayerView`] of its own, so it learns
//! no more than it would once the spell is cast.
//!
//! Tests: at the end of this file.

use crate::player::view::PlayerView;
use crate::player::PlayerId;
use crate::rules::exec::Target;
use crate::rules::SpellId;
use crate::world::rng::GameRng;
use crate::world::World;

/// The dice of a supposed cast: a spell that rolls (Raise Volcano's mineral) rolls the same in
/// every preview.
const SEED: u64 = 0x0509_905E;

/// The world as it would be with a spell cast, read by the player who would cast it.
pub struct SupposedWorld {
    world: World,
    me: PlayerId,
}

impl SupposedWorld {
    /// What the player would know of the world once the spell is cast.
    pub fn view(&self) -> PlayerView<'_> {
        PlayerView::new(&self.world, self.me)
    }
}

impl World {
    /// A copy of the world with `spell` cast by `caster` at `target` (a handle of this world;
    /// the copy's own is found by the city's square, the unit's serial). `None` when the copy
    /// cannot be made, the target has no counterpart, or the spell may not be cast at it.
    pub fn supposing_cast(
        &self,
        caster: PlayerId,
        spell: SpellId,
        target: Option<Target>,
    ) -> Option<SupposedWorld> {
        let mut copy = self.snapshot().restore(self.content_arc()).ok()?;
        let target = match target {
            None => None,
            Some(t) => Some(self.same_target_in(&copy, t)?),
        };
        copy.check_target(caster, spell, target).ok()?;
        copy.resolve_cast(caster, spell, target, &mut GameRng::new(SEED));
        Some(SupposedWorld {
            world: copy,
            me: caster,
        })
    }

    /// `target` of this world as it stands in `copy`.
    fn same_target_in(&self, copy: &World, target: Target) -> Option<Target> {
        let city = |c: hecs::Entity| copy.economy().city_at(self.city_position(c)?);
        let unit = |u: hecs::Entity| copy.units().entity_of_serial(self.units().serial_of(u));
        Some(match target {
            Target::City(c) => Target::City(city(c)?),
            Target::CityRealm(c, realm) => Target::CityRealm(city(c)?, realm),
            Target::Unit(u) => Target::Unit(unit(u)?),
            Target::Tile(_) | Target::Player(_) => target,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::economy::CityEconomy;
    use crate::map::terrain::TerrainClass;
    use crate::map::Position;
    use crate::world::testutil::{fresh, Table};

    const P0: PlayerId = PlayerId(0);

    fn spell(w: &World, num: u16) -> Result<SpellId, String> {
        w.content()
            .rules
            .spells
            .id_numbered(num)
            .ok_or(format!("spell {num}"))
    }

    /// Every city of `P0`'s by its square, with what it makes.
    fn economies(w: &World) -> Vec<(Position, Option<CityEconomy>)> {
        w.economy()
            .cities_of(P0)
            .into_iter()
            .map(|(c, at)| (at, w.economy().city_economy(c)))
            .collect()
    }

    /// The preview of `num` at `target` is the world once the spell is cast, and the world is
    /// as it was.
    fn preview_holds(w: &mut Table, num: u16, target: Option<Target>) -> Result<(), String> {
        let id = spell(w, num)?;
        let before = (economies(w), w.draws());
        let after = PlayerView::new(w, P0)
            .after_cast(id, target)
            .ok_or(format!("no preview of {num}"))?;
        assert_eq!(
            (economies(w), w.draws()),
            before,
            "spell {num}: the world is touched"
        );
        let (world, rng) = w.world_and_rng();
        world.resolve_cast(P0, id, target, rng);
        assert_eq!(economies(&after.world), economies(w), "spell {num}");
        assert_ne!(
            economies(w),
            before.0,
            "spell {num} changed nothing to compare"
        );
        Ok(())
    }

    /// A grassland or forest square the city works that the spell may be cast on: the spells
    /// change what it yields.
    fn worked_square(w: &World, num: u16, city: Position) -> Result<Position, String> {
        let id = spell(w, num)?;
        w.economy()
            .city_area(city)
            .into_iter()
            .map(|(sq, _)| sq)
            .find(|&sq| {
                sq != city
                    && matches!(
                        w.economy().terrain_class_at(sq),
                        Some(TerrainClass::Grassland | TerrainClass::Forest)
                    )
                    && w.check_target(P0, id, Some(Target::Tile(sq))).is_ok()
            })
            .ok_or(format!("a square for spell {num}"))
    }

    #[test]
    fn a_changed_square_is_previewed_as_it_will_be() -> Result<(), String> {
        for num in [
            15, /* change_terrain */
            85, /* corruption */
            98, /* raise_volcano */
        ] {
            let mut w = fresh(2, 7)?;
            let (_, home) = *w.economy().cities_of(P0).first().ok_or("a city")?;
            let at = worked_square(&w, num, home)?;
            preview_holds(&mut w, num, Some(Target::Tile(at)))?;
        }
        Ok(())
    }

    #[test]
    fn a_moved_fortress_is_previewed_as_it_will_be() -> Result<(), String> {
        let mut w = fresh(2, 7)?;
        let (_, home) = *w.economy().cities_of(P0).first().ok_or("a city")?;
        // A second city, far from the others, of the race that is most restless under the
        // capital race: the fortress moved there calms it.
        let capital = w
            .wizard(P0)
            .and_then(|m| m.capital_race())
            .ok_or("a capital race")?;
        let unrest = &w.content().rules.config.racial_unrest;
        let race = w
            .content()
            .rules
            .races
            .iter()
            .map(|(id, _)| id)
            .max_by_key(|r| {
                unrest
                    .get(capital.num() as usize)
                    .and_then(|row| row.get(r.num() as usize))
                    .copied()
                    .unwrap_or(0)
            })
            .ok_or("a race")?;
        let towns: Vec<Position> = w
            .economy()
            .cities()
            .into_iter()
            .map(|(_, _, p)| p)
            .collect();
        let (width, height) = w.map().map(|m| (m.width(), m.height())).ok_or("a map")?;
        let far = (0..height)
            .flat_map(|y| {
                (0..width).map(move |x| Position {
                    plane: home.plane,
                    x,
                    y,
                })
            })
            .find(|&p| {
                w.economy()
                    .terrain_class_at(p)
                    .is_some_and(|c| c == TerrainClass::Grassland)
                    && towns
                        .iter()
                        .all(|t| t.x.abs_diff(p.x).max(t.y.abs_diff(p.y)) > 5)
            })
            .ok_or("grassland away from the cities")?;
        let city = w.scenario_found_city(P0, far, "Far", Some(race), 6);
        preview_holds(
            &mut w,
            28, /* move_fortress */
            Some(Target::City(city)),
        )
    }

    /// The target is found in the copy: a city by its square, a unit by its serial.
    #[test]
    fn a_target_is_the_same_city_or_unit_in_the_copy() -> Result<(), String> {
        let w = fresh(2, 7)?;
        let (city, at) = *w.economy().cities_of(P0).first().ok_or("a city")?;
        let unit = *w.units().player_units(P0).first().ok_or("a unit")?;
        let copy = w
            .snapshot()
            .restore(w.content_arc())
            .map_err(|e| e.to_string())?;
        let Some(Target::City(c)) = w.same_target_in(&copy, Target::City(city)) else {
            return Err("no city".into());
        };
        assert_eq!(copy.city_position(c), Some(at));
        let Some(Target::Unit(u)) = w.same_target_in(&copy, Target::Unit(unit)) else {
            return Err("no unit".into());
        };
        assert_eq!(copy.units().serial_of(u), w.units().serial_of(unit));
        Ok(())
    }
}
