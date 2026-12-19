//! What a strike is expected to cost those it hits (task 886, `docs/overland-spell-ai.md`,
//! "Strikes"): each unit's chance to die and the wounds it is expected to take, each building's
//! chance to fall, the citizens and the land lost, by the numbers the spell itself uses. A lasting
//! strike (Chaos Rift, Meteor Storm, Great Wasting, Armageddon) for one turn of it. Nothing is
//! rolled on the game's stream: the resistance checks are counted as odds, and a damage roll is
//! drawn on copies of the unit from a stream of its own.
//!
//! The preview follows the code of each spell (`spell/wizard.rs`, `spell/world.rs`,
//! `spell/city.rs`, the area damage of `spell/cast.rs`); a change there changes it here, and the
//! tests hold each against the mean of many casts.
//!
//! Tests: at the end of this file.

use f4x_def::rules::attack_nature::AttackNature;
use f4x_def::rules::damage_type::DamageType;
use f4x_def::rules::effects::{DamageTraits, Effect, TargetSel};
use f4x_def::rules::global_effect::GlobalEffect;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::resistance::failure_chance;
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::{BuildingId, SpellId};

use crate::map::terrain::TerrainClass;
use crate::map::Position;
use crate::player::PlayerId;
use crate::rules::exec::Target;
use crate::spell::city::CityEffect;
use crate::spell::unit_effect::UnitEffect;
use crate::spell::wizard::{CityStrike, WorldKill};
use crate::world::World;

/// The damage rolls drawn for each unit a damage strike hits.
const SAMPLES: u32 = 64;

/// What one unit is expected to lose.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitLoss {
    pub unit: hecs::Entity,
    pub owner: PlayerId,
    /// The chance that it dies.
    pub death: f32,
    /// The share of its full hit points it is expected to lose where it lives (counted as none
    /// where it dies).
    pub wound: f32,
}

/// A building's chance to fall.
#[derive(Debug, Clone, PartialEq)]
pub struct BuildingLoss {
    pub city: hecs::Entity,
    pub owner: PlayerId,
    pub building: BuildingId,
    pub chance: f32,
}

/// What a city is expected to lose of its people and its land.
#[derive(Debug, Clone, PartialEq)]
pub struct CityLoss {
    pub city: hecs::Entity,
    pub owner: PlayerId,
    /// Citizens expected to die.
    pub citizens: f32,
    /// Squares of the land it works expected to be corrupted or turned to a volcano.
    pub squares: f32,
}

/// The losses a strike is expected to cause, per unit, building and city: empty for a spell
/// that is no strike or a target it does not take.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StrikePreview {
    pub units: Vec<UnitLoss>,
    pub buildings: Vec<BuildingLoss>,
    pub cities: Vec<CityLoss>,
}

impl World {
    /// The losses `spell` cast by `caster` at `target` is expected to cause, as they are now (a
    /// lasting strike: one turn of it). Every unit and city of every player is in it, the
    /// caster's too; [`crate::player::view::PlayerView::strike_preview`] keeps what a player
    /// sees.
    pub fn strike_preview(
        &self,
        caster: PlayerId,
        spell: SpellId,
        target: Option<Target>,
    ) -> StrikePreview {
        let def = self.content.rules.spells.get(spell);
        let city = match target {
            Some(Target::City(c)) => Some(c),
            _ => None,
        };
        let square = match target {
            Some(Target::Tile(p)) => Some(p),
            Some(Target::City(c)) | Some(Target::Unit(c)) => {
                self.ecs.get::<&Position>(c).ok().map(|p| *p)
            }
            _ => None,
        };
        let mut out = StrikePreview::default();
        if let (Some(c), true) = (city, CityStrike::Earthquake.is_in(def)) {
            self.preview_earthquake(c, &mut out);
        } else if let (Some(c), true) = (city, CityStrike::CallTheVoid.is_in(def)) {
            self.preview_call_the_void(c, &mut out);
        } else if let (Some(c), true) = (city, CityEffect::ChaosRift.is_in(def)) {
            self.preview_chaos_rift(c, &mut out);
        } else if WorldKill::GreatUnsummoning.is_in(def) {
            let modifier = self.content.rules.config.spell_effects.unsummoning_modifier;
            let own = self
                .content
                .rules
                .config
                .spell_effects
                .unsummoning_strikes_own;
            self.preview_slaying(spell, Realm::Sorcery, modifier, &mut out, |w, u, owner| {
                (own || owner != caster) && w.units().unit_realm(u).is_some()
            });
        } else if WorldKill::DeathWish.is_in(def) {
            self.preview_slaying(spell, Realm::Death, 0, &mut out, |w, u, owner| {
                owner != caster
                    && w.units().unit_realm(u).is_none()
                    && w.units().unit_def(u).is_some_and(|d| d.kind.is_normal())
            });
        } else if GlobalEffect::MeteorStorm.is_in(def) {
            self.preview_meteor_storm(caster, &mut out);
        } else if GlobalEffect::GreatWasting.is_in(def) {
            self.preview_scatter(100, 0, &mut out, |w, at| w.check_corrupt(at).is_ok());
        } else if GlobalEffect::Armageddon.is_in(def) {
            let sea = self.content.rules.config.spell_effects.sea_percent;
            let per_land = self
                .content
                .rules
                .config
                .spell_effects
                .armageddon_per_land_size;
            self.preview_scatter(sea, per_land, &mut out, |w, at| {
                w.can_armageddon_volcano(at)
            });
        } else if let Some(at) = square {
            if UnitEffect::BlackWind.is_in(def) {
                self.preview_black_wind(spell, at, &mut out);
            } else {
                self.preview_area_damage(spell, at, &mut out);
            }
        }
        out
    }

    fn unit_loss(&self, unit: hecs::Entity, death: f32, wound: f32) -> Option<UnitLoss> {
        let owner = self.units().unit_owner(unit)?;
        (death > 0.0 || wound > 0.0).then_some(UnitLoss {
            unit,
            owner,
            death,
            wound,
        })
    }

    /// The chance that a unit fails one resistance check against `realm` at `modifier`, as
    /// `resistance_failure` rolls it.
    fn fail_chance(&self, unit: hecs::Entity, realm: Realm, modifier: i32) -> f32 {
        let resistance = self.units().unit_resistance_against(unit, Some(realm));
        failure_chance(&self.content.rules.battle, resistance, modifier)
    }

    /// Each built building falls with `chance`, in the order the strike rolls them, unless a
    /// building that needs it still stands (`destroy_building`): one that needs it later in the
    /// order keeps it, one earlier lets it fall only where that one fell first.
    fn preview_buildings(&self, city: hecs::Entity, chance: f32, out: &mut StrikePreview) {
        let Some(owner) = self.economy().city_owner(city) else {
            return;
        };
        let built = self.buildings_of(city);
        let rules = &self.content.rules;
        let mut fell: Vec<f32> = Vec::with_capacity(built.len());
        for (i, &b) in built.iter().enumerate() {
            let needed_by = |d: BuildingId| needs(rules, d, b);
            let mut odds = chance;
            for (j, &d) in built.iter().enumerate() {
                if d == b || !needed_by(d) {
                    continue;
                }
                odds *= if j < i { fell[j] } else { 0.0 };
            }
            fell.push(odds);
            if odds > 0.0 {
                out.buildings.push(BuildingLoss {
                    city,
                    owner,
                    building: b,
                    chance: odds,
                });
            }
        }
    }

    /// Earthquake (`shake_city`): each unit that neither flies nor lacks a body dies with
    /// `earthquake_unit_percent`, each building falls with `earthquake_building_percent`.
    fn preview_earthquake(&self, city: hecs::Entity, out: &mut StrikePreview) {
        let Ok(at) = self.ecs.get::<&Position>(city).map(|p| *p) else {
            return;
        };
        let effects = &self.content.rules.config.spell_effects;
        let death = effects.earthquake_unit_percent.min(100) as f32 / 100.0;
        for unit in self.units().units_at(at) {
            let units = self.units();
            let flies = units
                .unit_def(unit)
                .is_some_and(|d| d.movement == crate::rules::MovementType::Flying);
            if flies
                || units.unit_has_flag(unit, UnitFlag::Flies)
                || units.unit_has_flag(unit, UnitFlag::NonCorporeal)
            {
                continue;
            }
            out.units.extend(self.unit_loss(unit, death, 0.0));
        }
        let building = effects.earthquake_building_percent.min(100) as f32 / 100.0;
        self.preview_buildings(city, building, out);
    }

    /// Call the Void (`call_the_void`): `void_unit_damage` to every unit inside whatever its
    /// defence, each citizen but the first and each building lost with its percent, and each
    /// corruptible square within two of the city corrupted with `void_corrupt_percent`: counted
    /// in the land of each city that works it.
    fn preview_call_the_void(&self, city: hecs::Entity, out: &mut StrikePreview) {
        let (Ok(at), Some(owner)) = (
            self.ecs.get::<&Position>(city).map(|p| *p),
            self.economy().city_owner(city),
        ) else {
            return;
        };
        let effects = &self.content.rules.config.spell_effects;
        for unit in self.units().units_at(at) {
            let (left, full) = self.units().unit_hits(unit);
            let (death, wound) = if effects.void_unit_damage >= left {
                (1.0, 0.0)
            } else {
                (0.0, effects.void_unit_damage as f32 / full.max(1) as f32)
            };
            out.units.extend(self.unit_loss(unit, death, wound));
        }
        let percent = |p: u32| p.min(100) as f32 / 100.0;
        self.preview_buildings(city, percent(effects.void_building_percent), out);
        let citizens = self.city_population(city).figures.saturating_sub(1) as f32
            * percent(effects.void_citizen_percent);
        out.cities.push(CityLoss {
            city,
            owner,
            citizens,
            squares: 0.0,
        });
        let struck: Vec<Position> = self
            .square_around(at, 2)
            .into_iter()
            .filter(|&sq| self.check_corrupt(sq).is_ok())
            .collect();
        for (other, c, there) in self.economy().cities() {
            let worked = self
                .economy()
                .city_area(there)
                .into_iter()
                .filter(|(sq, _)| struck.contains(sq))
                .count() as f32;
            if worked == 0.0 {
                continue;
            }
            let squares = worked * percent(effects.void_corrupt_percent);
            match out.cities.iter_mut().find(|l| l.city == other) {
                Some(loss) => loss.squares += squares,
                None => out.cities.push(CityLoss {
                    city: other,
                    owner: c.owner,
                    citizens: 0.0,
                    squares,
                }),
            }
        }
    }

    /// One turn of Chaos Rift (`process_chaos_rifts`): `chaos_rift_bolts` lightning bolts of
    /// `chaos_rift_strength` on each unit inside until it dies, and one building that no other
    /// needs falls with `chaos_rift_building_percent`.
    fn preview_chaos_rift(&self, city: hecs::Entity, out: &mut StrikePreview) {
        let (Ok(at), Some(owner)) = (
            self.ecs.get::<&Position>(city).map(|p| *p),
            self.economy().city_owner(city),
        ) else {
            return;
        };
        let effects = &self.content.rules.config.spell_effects;
        let traits = DamageTraits {
            armor_piercing: true,
            ..Default::default()
        };
        let nature = AttackNature::magical(Realm::Chaos, &[DamageType::Lightning]);
        for unit in self.units().units_at(at) {
            if let Some((death, wound)) = self.overland_hit_odds(
                unit,
                effects.chaos_rift_strength,
                &traits,
                nature,
                effects.chaos_rift_bolts,
                SAMPLES,
            ) {
                out.units.extend(self.unit_loss(unit, death, wound));
            }
        }
        let free: Vec<BuildingId> = self
            .buildings_of(city)
            .into_iter()
            .filter(|&b| self.economy().first_dependant(city, b).is_none())
            .collect();
        let chance = effects.chaos_rift_building_percent.min(100) as f32 / 100.0;
        for &building in &free {
            out.buildings.push(BuildingLoss {
                city,
                owner,
                building,
                chance: chance / free.len() as f32,
            });
        }
    }

    /// Great Unsummoning and Death Wish (`slay_units`): every unit `chosen` picks that is not
    /// protected from `realm` nor spared by the spell dies if it fails a resistance check.
    fn preview_slaying(
        &self,
        spell: SpellId,
        realm: Realm,
        modifier: i32,
        out: &mut StrikePreview,
        chosen: impl Fn(&World, hecs::Entity, PlayerId) -> bool,
    ) {
        for (unit, owner) in self.all_units_with_owner() {
            if !chosen(self, unit, owner)
                || self.units().unit_protected_from(unit, Some(realm))
                || self.spell_spares_unit(unit, spell)
            {
                continue;
            }
            let death = self.fail_chance(unit, realm, modifier);
            out.units.extend(self.unit_loss(unit, death, 0.0));
        }
    }

    /// One turn of Meteor Storm (`meteor_storm`): a strike of `meteor_strength` on every unit
    /// outside a city, the caster's too, and each building of another's city falls with
    /// `meteor_building_percent`.
    fn preview_meteor_storm(&self, caster: PlayerId, out: &mut StrikePreview) {
        let effects = &self.content.rules.config.spell_effects;
        let nature = AttackNature::magical(Realm::Chaos, &[DamageType::Fire]);
        let traits = DamageTraits::default();
        for unit in self.units().all_units() {
            let Some(at) = self.units().unit_position(unit) else {
                continue;
            };
            if self.economy().city_at(at).is_some() {
                continue;
            }
            if let Some((death, wound)) =
                self.overland_hit_odds(unit, effects.meteor_strength, &traits, nature, 1, SAMPLES)
            {
                out.units.extend(self.unit_loss(unit, death, wound));
            }
        }
        let chance = effects.meteor_building_percent.min(100) as f32 / 100.0;
        for (city, c, _) in self.economy().cities() {
            if c.owner != caster {
                self.preview_buildings(city, chance, out);
            }
        }
    }

    /// One turn of Great Wasting or Armageddon (`pick_squares`; `per_land` times the land size's
    /// step when it is set, else) `min_squares` to
    /// `min_squares + square_spread - 1` picks, each of up to `scatter_tries` random squares on
    /// either plane until one passes `fit` (a sea square kept with `sea_percent`). The share of
    /// them each city's land is expected to take, by the fit squares it works (a square two
    /// cities work counts for each).
    fn preview_scatter(
        &self,
        sea_percent: u32,
        per_land: u32,
        out: &mut StrikePreview,
        fit: impl Fn(&World, Position) -> bool,
    ) {
        let Some((w, h)) = self.map.as_ref().map(|m| (m.width(), m.height())) else {
            return;
        };
        let effects = &self.content.rules.config.spell_effects;
        let wanted = if per_land > 0 {
            (per_land * (self.land_size() as u32 + 1)) as f32
        } else {
            effects.min_squares as f32 + (effects.square_spread as f32 + 1.0) / 2.0 - 1.0
        };
        let weight = |at: Position| {
            if !fit(self, at) {
                0.0
            } else if self.economy().terrain_class_at(at) == Some(TerrainClass::Ocean) {
                sea_percent.min(100) as f32 / 100.0
            } else {
                1.0
            }
        };
        let mut total = 0.0;
        for plane in [crate::map::Plane::Arcanus, crate::map::Plane::Myrror] {
            for y in 0..h {
                for x in 0..w {
                    total += weight(Position { plane, x, y });
                }
            }
        }
        if total <= 0.0 {
            return;
        }
        let hit = total / (2 * w * h) as f32;
        let picks = wanted * (1.0 - (1.0 - hit).powi(effects.scatter_tries as i32));
        for (city, c, at) in self.economy().cities() {
            let land: f32 = self
                .economy()
                .city_area(at)
                .into_iter()
                .map(|(sq, _)| weight(sq))
                .sum();
            if land > 0.0 {
                out.cities.push(CityLoss {
                    city,
                    owner: c.owner,
                    citizens: 0.0,
                    squares: picks * land / total,
                });
            }
        }
    }

    /// Black Wind on each unit of the square (`black_wind_unit`): one resistance check against
    /// death at `black_wind_modifier` for each figure, a figure's hit points for each failed; it
    /// dies when they reach what it has left.
    fn preview_black_wind(&self, spell: SpellId, at: Position, out: &mut StrikePreview) {
        let effects = &self.content.rules.config.spell_effects;
        for unit in self.units().units_at(at) {
            let units = self.units();
            if units.unit_protected_from(unit, Some(Realm::Death))
                || self.spell_spares_unit(unit, spell)
            {
                continue;
            }
            let figures = units.unit_stat(unit, crate::rules::Stat::Figures).max(1) as u32;
            let each = units.unit_stat(unit, crate::rules::Stat::MaxHp).max(0) as u32;
            let (left, full) = units.unit_hits(unit);
            let p = self.fail_chance(unit, Realm::Death, effects.black_wind_modifier);
            let (mut death, mut wound) = (0.0, 0.0);
            for failed in 0..=figures {
                let odds = binomial(figures, failed, p);
                let damage = failed * each;
                if damage >= left {
                    death += odds;
                } else {
                    wound += odds * damage as f32 / full.max(1) as f32;
                }
            }
            out.units.extend(self.unit_loss(unit, death, wound));
        }
    }

    /// Ice Storm, Fire Storm: each area `Damage` effect of the spell on the units of the square,
    /// unless a unit is immune to its types or protected from its realm (`run_effect`), rolled
    /// as `spell_hit_overland_unit` rolls it.
    fn preview_area_damage(&self, spell: SpellId, at: Position, out: &mut StrikePreview) {
        let def = self.content.rules.spells.get(spell);
        for rule in &def.effects {
            let (
                TargetSel::UnitsOnChosenSquare,
                Effect::Damage {
                    amount,
                    types,
                    traits,
                    ..
                },
            ) = (&rule.target, &rule.effect)
            else {
                continue;
            };
            if !traits.area {
                continue;
            }
            let types = crate::rules::damage_type::DamageTypes::of(types);
            let realm = types.realm_num().and_then(Realm::from_num);
            let nature = AttackNature {
                types,
                armor_piercing: traits.armor_piercing,
            };
            for unit in self.units().units_at(at) {
                let units = self.units();
                let immune = f4x_def::rules::immunity::Immunities::of(
                    &units.unit_abilities(unit),
                    &units.unit_enchantment_ids(unit),
                    &self.content.rules,
                )
                .stops(types);
                if immune || units.unit_protected_from(unit, realm) {
                    continue;
                }
                if let Some((death, wound)) =
                    self.overland_hit_odds(unit, *amount, traits, nature, 1, SAMPLES)
                {
                    out.units.extend(self.unit_loss(unit, death, wound));
                }
            }
        }
    }

    /// The squares within `radius` of `at` on the map (the columns wrap, the rows do not).
    fn square_around(&self, at: Position, radius: i32) -> Vec<Position> {
        let Some((w, h)) = self
            .map
            .as_ref()
            .map(|m| (m.width() as i32, m.height() as i32))
        else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let y = at.y as i32 + dy;
                if y < 0 || y >= h {
                    continue;
                }
                out.push(Position {
                    plane: at.plane,
                    x: (at.x as i32 + dx).rem_euclid(w) as u32,
                    y: y as u32,
                });
            }
        }
        out
    }
}

/// Whether building `by` needs `building`, directly or down a chain of requirements
/// (`first_dependant`).
fn needs(rules: &crate::rules::Rules, by: BuildingId, building: BuildingId) -> bool {
    let mut open = vec![by];
    let mut seen = Vec::new();
    while let Some(b) = open.pop() {
        for &need in &rules.buildings.get(b).requires {
            if need == building {
                return true;
            }
            if !seen.contains(&need) {
                seen.push(need);
                open.push(need);
            }
        }
    }
    false
}

/// The chance of exactly `k` successes in `n` tries of chance `p`.
fn binomial(n: u32, k: u32, p: f32) -> f32 {
    let mut ways = 1.0f64;
    for i in 0..k {
        ways = ways * f64::from(n - i) / f64::from(i + 1);
    }
    (ways * f64::from(p).powi(k as i32) * f64::from(1.0 - p).powi((n - k) as i32)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::Plane;
    use crate::world::rng::GameRng;
    use crate::world::testutil::{fresh, Table};

    /// The casts each preview is held against: a hundred in a normal run, 400 in the deep one. The tolerance of
    /// the comparison follows the count (four standard errors of the casts).
    fn casts() -> u32 {
        u32::try_from(f4x_def::testdir::sample(400, 100)).expect("a count of casts")
    }

    const P0: PlayerId = PlayerId(0);
    const P1: PlayerId = PlayerId(1);

    /// A new game, with a stack of `P1`'s by its capital: spearmen, a fantastic creature of
    /// each of two realms, and the same in the capital. Returns the capital and the square.
    fn victims() -> Result<(Table, hecs::Entity, Position), String> {
        let mut w = fresh(2, 7)?;
        let (city, at) = w
            .economy()
            .cities_of(P1)
            .first()
            .copied()
            .ok_or("player 1 has a city")?;
        let rules = w.shared_content();
        let unit = |n: u16| rules.rules.units.id_numbered(n).ok_or(format!("unit {n}"));
        let stack = [
            104, /* high_men_spearmen */
            104, 179, /* war_bears */
            155, /* hell_hounds */
        ];
        let outside = w
            .square_around(at, 1)
            .into_iter()
            .find(|&p| {
                p != at
                    && w.economy().city_at(p).is_none()
                    && w.economy()
                        .terrain_class_at(p)
                        .is_some_and(|c| c != TerrainClass::Ocean)
            })
            .ok_or("land by the capital")?;
        for n in stack {
            w.spawn_unit(P1, at, unit(n)?);
            w.spawn_unit(P1, outside, unit(n)?);
        }
        Ok((w, city, outside))
    }

    /// What one cast took: the units that died, the share of full hit points the others lost,
    /// the buildings, the citizens and the squares of city land changed (each city's own).
    #[derive(Default)]
    struct Took {
        dead: f32,
        wound: f32,
        buildings: f32,
        citizens: f32,
        squares: f32,
    }

    fn took(before: &World, after: &World) -> Took {
        let mut t = Took::default();
        let (was, now) = (before.units(), after.units());
        let left: std::collections::HashMap<_, _> = now
            .all_units()
            .into_iter()
            .map(|u| (now.serial_of(u), now.unit_hits(u).0))
            .collect();
        for u in was.all_units() {
            let (hits, full) = was.unit_hits(u);
            match left.get(&was.serial_of(u)) {
                None => t.dead += 1.0,
                Some(&l) => t.wound += hits.saturating_sub(l) as f32 / full.max(1) as f32,
            }
        }
        for (city, _, at) in before.economy().cities() {
            let Some(then) = after.economy().city_at(at) else {
                continue;
            };
            t.buildings +=
                (before.buildings_of(city).len() - after.buildings_of(then).len()) as f32;
            t.citizens += before.city_population(city).figures as f32
                - after.city_population(then).figures as f32;
            for (sq, _) in before.economy().city_area(at) {
                let changed = (!before.is_corrupted(sq) && after.is_corrupted(sq))
                    || (before.economy().volcano_at(sq).is_none()
                        && after.economy().volcano_at(sq).is_some());
                t.squares += f32::from(u8::from(changed));
            }
        }
        t
    }

    /// The preview's sums, in the measures of [`Took`].
    fn expected(p: &StrikePreview) -> Took {
        Took {
            dead: p.units.iter().map(|l| l.death).sum(),
            wound: p.units.iter().map(|l| l.wound).sum(),
            buildings: p.buildings.iter().map(|l| l.chance).sum(),
            citizens: p.cities.iter().map(|l| l.citizens).sum(),
            squares: p.cities.iter().map(|l| l.squares).sum(),
        }
    }

    /// `strike` cast [`casts`] times on copies of `w`: the preview of `spell` from `P0` at
    /// `target` is each mean, within four standard errors of the casts, and of the preview's own
    /// samples where it draws damage rolls (`sampled`).
    fn holds(
        w: &World,
        spell: u16,
        target: Option<Target>,
        sampled: bool,
        strike: impl Fn(&mut World, SpellId, &mut GameRng),
    ) -> Result<(), String> {
        let id = w
            .content()
            .rules
            .spells
            .id_numbered(spell)
            .ok_or("the spell")?;
        let want = expected(&w.strike_preview(P0, id, target));
        let snap = w.snapshot();
        let mut runs = Vec::new();
        let casts = casts();
        for i in 0..casts {
            let mut copy = snap
                .clone()
                .restore(w.shared_content())
                .map_err(|e| e.to_string())?;
            strike(&mut copy, id, &mut GameRng::new(7_000 + u64::from(i)));
            runs.push(took(w, &copy));
        }
        type Part = (&'static str, f32, fn(&Took) -> f32);
        let parts: [Part; 5] = [
            ("dead", want.dead, |t| t.dead),
            ("wound", want.wound, |t| t.wound),
            ("buildings", want.buildings, |t| t.buildings),
            ("citizens", want.citizens, |t| t.citizens),
            ("squares", want.squares, |t| t.squares),
        ];
        let n = casts as f32;
        for (what, preview, of) in parts {
            let mean = runs.iter().map(of).sum::<f32>() / n;
            let var = runs.iter().map(|t| (of(t) - mean).powi(2)).sum::<f32>() / n;
            let drawn = if sampled { var / SAMPLES as f32 } else { 0.0 };
            let tolerance = 4.0 * (var / n + drawn).sqrt() + 0.02;
            if (preview - mean).abs() > tolerance {
                return Err(format!(
                    "spell {spell}, {what}: preview {preview}, mean of {casts} casts {mean} (± {tolerance})"
                ));
            }
        }
        Ok(())
    }

    fn cast(w: &mut World, spell: SpellId, target: Option<Target>, rng: &mut GameRng) {
        w.resolve_cast(P0, spell, target, rng);
    }

    #[test]
    fn a_strike_on_a_city_costs_what_its_preview_says() -> Result<(), String> {
        let (mut w, city, _) = victims()?;
        let at = w.city_position(city).ok_or("the city's square")?;
        // A chain of buildings, each needed by the next: one falls only after those that need it.
        for n in [
            0, /* barracks */
            5, /* smithy */
            1, /* armory */
            2, /* fighters_guild */
        ] {
            let b = w
                .content()
                .rules
                .buildings
                .id_numbered(n)
                .ok_or("a building")?;
            w.scenario_set_building(city, b, true);
        }
        // A copy of the world has handles of its own: the city is found by its square.
        let there = |w: &World| w.economy().city_at(at).map(Target::City);
        for spell in [25 /* earthquake */, 118 /* call_the_void */] {
            holds(&w, spell, Some(Target::City(city)), false, |w, s, rng| {
                let target = there(w);
                cast(w, s, target, rng)
            })?;
        }
        // One turn of a Chaos Rift on the city.
        holds(
            &w,
            109, /* chaos_rift */
            Some(Target::City(city)),
            true,
            |w, s, rng| {
                if let Some(Target::City(c)) = there(w) {
                    w.scenario_enchant_city(c, s, P0);
                }
                w.process_chaos_rifts(P1, rng);
            },
        )
    }

    #[test]
    fn a_strike_on_a_square_costs_what_its_preview_says() -> Result<(), String> {
        let (w, _, outside) = victims()?;
        let at = Some(Target::Tile(outside));
        for (spell, sampled) in [
            (24 /* ice_storm */, true),
            (106 /* fire_storm */, true),
            (186 /* black_wind */, false),
        ] {
            holds(&w, spell, at, sampled, |w, s, rng| cast(w, s, at, rng))?;
        }
        Ok(())
    }

    #[test]
    fn a_strike_on_the_world_costs_what_its_preview_says() -> Result<(), String> {
        let (w, _, _) = victims()?;
        for spell in [74 /* great_unsummoning */, 198 /* death_wish */] {
            holds(&w, spell, None, false, |w, s, rng| cast(w, s, None, rng))?;
        }
        // One turn of each world spell kept by the caster.
        for (spell, sampled) in [
            (112 /* meteor_storm */, true),
            (119 /* armageddon */, false),
        ] {
            holds(&w, spell, None, sampled, |w, s, rng| {
                w.scenario_add_global(P0, s);
                w.process_world_enchantments(rng);
            })?;
        }
        Ok(())
    }

    /// Great Wasting with only one city's land left to corrupt: most picks miss, and the
    /// preview counts that.
    #[test]
    fn a_wasting_of_the_cities_land_costs_what_its_preview_says() -> Result<(), String> {
        let (mut w, city, _) = victims()?;
        let at = w.city_position(city).ok_or("the city's square")?;
        let land: Vec<Position> = w
            .economy()
            .city_area(at)
            .into_iter()
            .map(|(sq, _)| sq)
            .collect();
        let (width, height) = w.map().map(|m| (m.width(), m.height())).ok_or("a map")?;
        for plane in Plane::all() {
            for y in 0..height {
                for x in 0..width {
                    let at = Position { plane, x, y };
                    if !land.contains(&at) {
                        w.corrupt(at);
                    }
                }
            }
        }
        holds(&w, 113 /* great_wasting */, None, false, |w, s, rng| {
            w.scenario_add_global(P0, s);
            w.process_world_enchantments(rng);
        })
    }

    /// A unit the strike cannot touch is not in the preview, and a player sees only what it
    /// can see of another's.
    #[test]
    fn the_preview_leaves_out_who_is_spared_and_what_the_player_cannot_see() -> Result<(), String> {
        let (w, city, _) = victims()?;
        let rules = &w.content().rules;
        let wish = rules
            .spells
            .id_numbered(198 /* death_wish */)
            .ok_or("death wish")?;
        let preview = w.strike_preview(P0, wish, None);
        assert!(
            preview.units.iter().all(|l| l.owner != P0),
            "Death Wish spares the caster"
        );
        assert!(!preview.units.is_empty());
        let quake = rules
            .spells
            .id_numbered(25 /* earthquake */)
            .ok_or("earthquake")?;
        let target = Some(Target::City(city));
        let all = w.strike_preview(P0, quake, target);
        let seen = crate::player::view::PlayerView::new(&w, P0).strike_preview(quake, target);
        let owner = crate::player::view::PlayerView::new(&w, P1).strike_preview(quake, target);
        assert_eq!(owner, all, "the owner sees all of its own city");
        assert!(seen.units.len() <= all.units.len());
        Ok(())
    }
}
