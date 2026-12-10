//! What a land spell or Move Fortress would change, without casting it (task 888,
//! `docs/overland-spell-ai.md`, "The land" and "Moving"). A land spell changes one square
//! ([`SquareChange`], from the spell's own rule); the economy reads the land through that change
//! (`economy::Supposed::Square`, `map::ground::Changed`), so a preview recomputes only the cities
//! that work the square, and no copy of the world is made. Move Fortress changes the capital race
//! (`Supposed::Fortress`). The power a change gives or takes (a volcano, a warped node, a
//! corrupted square under Great Wasting, the fortress on Myrror) is [`World::power_change`].
//!
//! Not previewed: Raise Volcano's new mineral (one time in `mineral_percent`; the preview counts
//! none) and the buildings of a city on the square that collapse.
//!
//! Tests: at the end of this file.

use crate::city::economy::Supposed;
use crate::map::ground::SquareChange;
use crate::map::terrain::TerrainClass;
use crate::map::Position;
use crate::player::PlayerId;
use crate::rules::exec::Target;
use crate::rules::SpellId;
use crate::spell::terraform::TerrainEffect;
use crate::world::World;

impl World {
    /// What `spell` cast by `caster` would do to the square `at`; `None` for a spell that changes
    /// no square or may not be cast there.
    pub fn square_change(
        &self,
        caster: PlayerId,
        spell: SpellId,
        at: Position,
    ) -> Option<SquareChange> {
        let def = self.content.rules.spells.get(spell);
        let effect = TerrainEffect::of(def)?;
        self.check_target(caster, spell, Some(Target::Tile(at)))
            .ok()?;
        let terrains = &self.content.terrains;
        let mut change = SquareChange::at(at);
        match effect {
            TerrainEffect::ChangeTerrain => {
                if self.economy().volcano_at(at).is_some() {
                    change.volcano = Some(None);
                } else {
                    let class = self.change_terrain_result(at).ok()?;
                    change.terrain = Some(terrains.first_of_class(class, at.plane)?);
                }
            }
            TerrainEffect::RaiseVolcano => {
                change.terrain = Some(terrains.first_of_class(TerrainClass::Mountains, at.plane)?);
                change.mineral = Some(None);
                change.volcano = Some(Some(caster));
            }
            TerrainEffect::Corruption => change.corrupted = true,
            TerrainEffect::Transmute => {
                change.mineral = Some(Some(self.transmute_result(at).ok()?))
            }
            TerrainEffect::WarpNode => change.warped = true,
            TerrainEffect::EnchantRoad
            | TerrainEffect::EarthLore
            | TerrainEffect::FloatingIsland => return None,
        }
        Some(change)
    }

    /// The fortress of `player` moved by `spell` to its `city`: the city's race (if it has one)
    /// becomes the capital race (`World::move_fortress`). `None` where the spell may not be cast
    /// at the city.
    pub fn fortress_change(
        &self,
        player: PlayerId,
        spell: SpellId,
        city: hecs::Entity,
    ) -> Option<Supposed> {
        self.check_target(player, spell, Some(Target::City(city)))
            .ok()?;
        let at = self.economy().own_city_pos(player, city).ok()?;
        Some(Supposed::Fortress {
            player,
            race: self.economy().city_race(city),
            plane: at.plane,
        })
    }

    /// The squares of enchanted road Enchant Road would add at `at` (`World::enchant_roads`): the
    /// roads within its radius not enchanted yet (none on Myrror, where every road is one).
    pub fn roads_to_enchant(&self, at: Position) -> usize {
        let Some(map) = self
            .map
            .as_ref()
            .filter(|_| at.plane != crate::map::Plane::Myrror)
        else {
            return 0;
        };
        let grid = map.plane(at.plane);
        self.roads_within(at, self.enchant_road_radius())
            .filter(|&(x, y)| !grid.has_enchanted_road(x as i32, y as i32))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::economy::CityEconomy;
    use crate::world::testutil::{fresh, Table};

    const P0: PlayerId = PlayerId(0);
    const P1: PlayerId = PlayerId(1);

    fn spell(w: &World, num: u16) -> Result<SpellId, String> {
        w.content()
            .rules
            .spells
            .id_numbered(num)
            .ok_or(format!("spell {num}"))
    }

    /// Every city of `P0`'s by its square, with what it makes as it is or with `supposed`.
    fn economies(w: &World, supposed: Option<Supposed>) -> Vec<(Position, Option<CityEconomy>)> {
        w.economy()
            .cities_of(P0)
            .into_iter()
            .map(|(c, at)| {
                let eco = match supposed {
                    Some(s) => w.city_economy_supposing(c, s),
                    None => w.economy().city_economy(c),
                };
                (at, eco)
            })
            .collect()
    }

    /// The power base of `P0`'s, outside what its cities make (the previews give that).
    fn outside_power(w: &World, cities: &[(Position, Option<CityEconomy>)]) -> i64 {
        let mana: i64 = cities
            .iter()
            .filter_map(|(_, e)| e.as_ref())
            .map(|e| e.mana.raw() as i64)
            .sum();
        w.income(P0).power_base.raw() as i64 - mana
    }

    /// The preview of `supposed` is the world once `num` is cast at `target`: every city of
    /// `P0`'s (those the change does not reach too) and the power outside them; the preview
    /// itself touches nothing. `settle` undoes what the preview leaves out on purpose (Raise
    /// Volcano's mineral).
    fn preview_holds(
        w: &mut Table,
        num: u16,
        target: Target,
        supposed: Supposed,
        settle: impl FnOnce(&mut World),
    ) -> Result<(), String> {
        let id = spell(w, num)?;
        let before = (economies(w, None), w.draws());
        let previewed = economies(w, Some(supposed));
        let power = w.power_change(P0, supposed) as i64 * 2;
        let outside = outside_power(w, &before.0);
        assert_eq!(
            (economies(w, None), w.draws()),
            before,
            "spell {num}: the world is touched"
        );
        let (world, rng) = w.world_and_rng();
        world.resolve_cast(P0, id, Some(target), rng);
        settle(world);
        let after = economies(w, None);
        assert_eq!(previewed, after, "spell {num}");
        // A city the change does not reach makes what it made.
        if let Supposed::Square(change) = supposed {
            let width = w.map().map_or(0, |m| m.width());
            for ((at, then), (_, now)) in after.iter().zip(&before.0) {
                if !change.reaches(width, *at) {
                    assert_eq!(then, now, "spell {num}: {at:?} not reached");
                }
            }
        }
        assert_ne!(after, before.0, "spell {num} changed nothing to compare");
        assert_eq!(
            outside_power(w, &after),
            outside + power,
            "spell {num}: power"
        );
        Ok(())
    }

    /// A grassland or forest square next to the city, not the city's own, that the spell may be
    /// cast on: the spells change what it yields.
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
            let change = w
                .square_change(P0, spell(&w, num)?, at)
                .ok_or(format!("no change of {num}"))?;
            // Raise Volcano's new mineral is not previewed: the test takes it away (only there: the
            // other spells keep the square's mineral, a forest's wild game say).
            let settle = move |world: &mut World| {
                if num == 98
                /* raise_volcano */
                {
                    if let Some(m) = world.map.as_mut() {
                        m.plane_mut(at.plane).set_mineral(at.x, at.y, None);
                    }
                }
            };
            preview_holds(
                &mut w,
                num,
                Target::Tile(at),
                Supposed::Square(change),
                settle,
            )?;
        }
        Ok(())
    }

    #[test]
    fn a_transmuted_mineral_is_previewed_as_it_will_be() -> Result<(), String> {
        let mut w = fresh(2, 7)?;
        let (_, home) = *w.economy().cities_of(P0).first().ok_or("a city")?;
        let at = worked_square(&w, 15 /* change_terrain */, home)?;
        let coal = w
            .content()
            .features
            .first_where(|f| f.transmute.is_some())
            .ok_or("a mineral that transmutes")?;
        let (world, _) = w.world_and_rng();
        world
            .map
            .as_mut()
            .ok_or("a map")?
            .plane_mut(at.plane)
            .set_mineral(at.x, at.y, Some(coal));
        let num = 18 /* transmute */;
        let change = w
            .square_change(P0, spell(&w, num)?, at)
            .ok_or("no change of transmute")?;
        preview_holds(
            &mut w,
            num,
            Target::Tile(at),
            Supposed::Square(change),
            |_| {},
        )
    }

    /// A warped node takes its owner's power (none of its cities' figures change).
    #[test]
    fn a_warped_node_is_previewed_as_it_will_be() -> Result<(), String> {
        let mut w = fresh(2, 7)?;
        let node = w
            .economy()
            .nodes()
            .into_iter()
            .find(|n| n.owner.is_none())
            .ok_or("a node")?;
        let owner = w.player_entity(P1).ok_or("player 1")?;
        let (world, _) = w.world_and_rng();
        world
            .ecs
            .insert_one(node.entity, crate::player::Owner(owner))
            .map_err(|e| e.to_string())?;
        let id = spell(&w, 186 /* warp_node */)?;
        let change = w
            .square_change(P0, id, node.pos)
            .ok_or("no change of warp node")?;
        let previewed = w.power_change(P1, Supposed::Square(change));
        let before = w.income(P1).power_base;
        let (world, rng) = w.world_and_rng();
        world.resolve_cast(P0, id, Some(Target::Tile(node.pos)), rng);
        let after = w.income(P1).power_base;
        assert!(previewed < 0, "{previewed}");
        assert_eq!(after.raw() - before.raw(), previewed * 2);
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
        let num = 28 /* move_fortress */;
        let supposed = w
            .fortress_change(P0, spell(&w, num)?, city)
            .ok_or("no fortress change")?;
        preview_holds(&mut w, num, Target::City(city), supposed, |_| {})
    }
}
