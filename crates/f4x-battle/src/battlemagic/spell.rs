//! What a spell does to a battle: damage, resistance, and effects needing nothing outside it.

use crate::attack::DefenderState;
use f4x_def::id::PlayerId;
use f4x_def::rules::attack_nature::AttackNature;
use f4x_def::rules::damage_type::DamageType;
use f4x_def::rules::damage_type::DamageTypes;
use f4x_def::rules::defs::{Burial, SpellSave};
use f4x_def::rules::effects::DamageTraits;
use f4x_def::rules::immunity::{effective_resistance, Immunities};
use f4x_def::rules::realm::Realm;
use f4x_def::rules::stats::{ModOp, Modifier, Source, Stat};
use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::Ability;
use f4x_def::rules::{SpellDef, SpellId};
use rand::SeedableRng;
use rand_pcg::Pcg64Mcg;

use super::aim::save_types;
use super::caster::SpellAim;
use super::spell_type::{slay_allows, warp_mods, CityWall, DamageOdds, SpellType};
use crate::battle::{Battle, BattleEvent, WarpKind};
use crate::side::Side;
use crate::unit::{BattleUnit, Status};

pub struct Cast<'a> {
    pub spell: SpellId,
    pub def: &'a SpellDef,
    pub kind: SpellType,
    pub side: Side,
    pub player: PlayerId,
    pub aim: SpellAim,
    pub pool: i32,
}

impl Battle {
    pub fn extra_mods(&self, spell: SpellId, target: usize) -> Vec<Modifier> {
        self.extra_mods_over(spell, &self.units[target].enchantments, target)
    }

    pub fn extra_mods_over(
        &self,
        spell: SpellId,
        present: &[SpellId],
        target: usize,
    ) -> Vec<Modifier> {
        let spells = &self.content.rules.spells;
        let mut mods: Vec<Modifier> = present
            .iter()
            .flat_map(|&other| spells.get(other).bonuses_given_up_for(spell))
            .collect();
        if spells
            .get(spell)
            .has_hook(f4x_def::rules::hook_name::HEROISM)
        {
            mods.extend(self.units[target].heroism.iter().copied());
        }
        if UnitEffect::of(spells.get(spell)) == Some(UnitEffect::ShadowStrike) {
            let melee = self.units[target].own_melee;
            mods.push(Modifier::new(
                Stat::Thrown,
                ModOp::Add,
                1 + melee / 3,
                Source::Spell(spell),
            ));
        }
        mods
    }

    pub fn damage_of(&self, spell: SpellId) -> Option<(i32, DamageTypes, DamageTraits)> {
        match SpellType::of(spell, self.content.rules.spells.get(spell))? {
            SpellType::Damage {
                strength,
                types,
                traits,
                ..
            } => Some((strength, types, traits)),
            _ => None,
        }
    }

    pub fn preview_spell_damage(
        &self,
        spell: SpellId,
        target: usize,
        extra_mana: u32,
    ) -> Option<DamageOdds> {
        const TRIES: u32 = 24;
        let (strength, types, traits) = self.damage_of(spell)?;
        let unit = self.unit(target)?;
        if Immunities::of(&unit.abilities, &unit.enchantments, &self.content.rules).stops(types) {
            return None;
        }
        let extra = extra_mana
            .checked_div(traits.mana_per_point)
            .map_or(0, |points| points as i32);
        let strength = self.boosted(strength + extra);
        let nature = AttackNature {
            types,
            armor_piercing: false,
        };
        let (mut points, mut kills) = (0.0, 0);
        let start = unit.defender_state(&self.content.rules, self.field_bonus_for(unit));
        for seed in 0..TRIES {
            let mut state = start.clone();
            let mut rng = Pcg64Mcg::seed_from_u64(u64::from(seed) + 1);
            let dealt = super::casting::damage_state_with_spell(
                &self.content.rules,
                &mut state,
                strength,
                &traits,
                nature,
                &mut rng,
            )?;
            points += dealt.points as f32;
            kills += u32::from(state.figures == 0);
        }
        Some(DamageOdds {
            mean: points / TRIES as f32,
            kill_chance: kills as f32 / TRIES as f32,
        })
    }

    pub fn strike(
        &mut self,
        side: Side,
        targets: &[usize],
        strength: i32,
        types: DamageTypes,
        traits: &DamageTraits,
    ) -> Vec<BattleEvent> {
        let nature = AttackNature {
            types,
            armor_piercing: false,
        };
        let mut events = Vec::new();
        for &t in targets {
            let mut dmg = self.spell_damage(t, strength, traits, nature);
            if traits.destroys.is_some_and(|a| self.units[t].has(a)) {
                dmg = Some(self.destroy_unit(t));
            }
            let dmg = dmg.map(|d| self.amplified_damage(side, t, d));
            events.extend(self.spell_events_for_damage(t, dmg, nature.types));
            if traits.freeze_percent > 0
                && self.can_freeze(&self.units[t])
                && self.roll(100) <= traits.freeze_percent
            {
                let turns = self.rules().fields.freeze_turns;
                self.units[t].freeze(turns);
            }
        }
        events
    }

    /// Frost holds the unit: nothing keeps the cold off it, and it has a body that does not burn.
    pub fn can_freeze(&self, unit: &BattleUnit) -> bool {
        unit.is_active()
            && !unit.is_immune_to(&[DamageType::Cold], &self.content.rules)
            && !unit.flag(UnitFlag::NonCorporeal)
            && !unit.flag(UnitFlag::Immolates)
    }

    fn echo_percent(&self, side: Side) -> Option<u32> {
        let spells = &self.content.rules.spells;
        let known = &self.wizards[side.index()].known;
        known.iter().find_map(|&s| spells.get(s).physical_echo)
    }

    /// The blow without magic that comes with the spells of a wizard who knows how.
    fn physical_echo(
        &mut self,
        side: Side,
        targets: &[usize],
        strength: i32,
        types: DamageTypes,
        traits: &DamageTraits,
    ) -> Vec<BattleEvent> {
        match self.echo_percent(side) {
            Some(percent) if types.is_partly_mundane() => {
                let strength = strength * percent as i32 / 100;
                let traits = DamageTraits {
                    freeze_percent: 0,
                    ..*traits
                };
                self.strike(side, targets, strength, types.mundane(), &traits)
            }
            _ => Vec::new(),
        }
    }

    /// The part of its strength this spell strikes with again, by a global enchantment of its wizard.
    fn second_strike_percent(&self, side: Side, spell: SpellId) -> Option<u32> {
        let spells = &self.content.rules.spells;
        let kept = &self.wizards[side.index()].globals;
        kept.iter()
            .filter_map(|&s| spells.get(s).second_strike.as_ref())
            .find(|again| again.spells.contains(&spell))
            .map(|again| again.percent)
    }

    /// The units a spell aimed at `target` strikes: it, and the `chain` nearest others of its side.
    fn chained(&self, target: usize, chain: u8) -> Vec<usize> {
        let (side, cell) = (self.units[target].side, self.units[target].cell);
        let mut others: Vec<usize> = self
            .active_units(side)
            .filter(|u| u.id != target)
            .map(|u| u.id)
            .collect();
        others.sort_by_key(|&u| (crate::map::distance(self.units[u].cell, cell), u));
        others.truncate(chain as usize);
        others.insert(0, target);
        others
    }

    /// The second blow of a burst: on the unit and everything next to it, of either side.
    fn burst(
        &mut self,
        side: Side,
        cell: crate::map::Pos,
        strength: i32,
        types: DamageTypes,
        traits: &DamageTraits,
    ) -> Vec<BattleEvent> {
        let around: Vec<usize> = self
            .units
            .iter()
            .filter(|u| u.is_active() && crate::map::distance(u.cell, cell) <= 1)
            .map(|u| u.id)
            .collect();
        self.strike(
            side,
            &around,
            strength,
            types.without(DamageType::Magic),
            traits,
        )
    }

    pub fn amplified(&self, side: Side) -> bool {
        let rules = &self.content.rules;
        self.active_units(side)
            .flat_map(|u| u.abilities.iter())
            .filter_map(|&a| rules.abilities.try_get(a))
            .any(|a| a.amplifies_spells)
    }

    fn amplified_damage(
        &mut self,
        side: Side,
        target: usize,
        dealt: crate::attack::Damage,
    ) -> crate::attack::Damage {
        if dealt.points <= 0 || !self.units[target].is_active() || !self.amplified(side) {
            return dealt;
        }
        let u = &self.units[target];
        let mut state = u.defender_state(&self.content.rules, self.field_bonus_for(u));
        let more = crate::attack::unblockable(&mut state, 1);
        self.units[target].set_from(&state);
        self.units[target].record(more);
        crate::attack::Damage {
            points: dealt.points + more.points,
            kills: dealt.kills + more.kills,
            ..dealt
        }
    }

    pub fn side_of(&self, player: PlayerId) -> Option<Side> {
        [Side::Attacker, Side::Defender]
            .into_iter()
            .find(|&s| self.player_of(s) == player)
    }

    pub fn save_failure_chance(&self, spell: &SpellDef, target: usize) -> f32 {
        match &spell.save {
            Some(save) => self.failure_chance(target, Some(spell.realm), save.modifier),
            None => 1.0,
        }
    }

    pub fn failure_chance(&self, target: usize, realm: Option<Realm>, modifier: i32) -> f32 {
        let Some(unit) = self.units.get(target) else {
            return 1.0;
        };
        let state = unit.defender_state(&self.content.rules, self.field_bonus_for(unit));
        let resistance = effective_resistance(state.resistance, &state.immunities, realm);
        f4x_def::rules::resistance::failure_chance(
            &self.content.rules.battle,
            resistance,
            modifier - self.save_penalty,
        )
    }

    pub fn resist_fails(&mut self, target: usize, realm: Option<Realm>, modifier: i32) -> bool {
        let state = self.units[target].defender_state(
            &self.content.rules,
            self.field_bonus_for(&self.units[target]),
        );
        let rng: &mut dyn rand::Rng = &mut self.rng;
        let rules = &self.content.rules.battle;
        let rolls = 1 + self.units[target].save_rolls.max(0);
        (0..rolls)
            .any(|_| state.resistance_failure(rules, realm, modifier - self.save_penalty, rng) > 0)
    }

    fn boosted(&self, strength: i32) -> i32 {
        strength + strength * self.sky.damage_percent / 100
    }

    pub(crate) fn enemies_of(&self, side: Side) -> Vec<usize> {
        self.active_units(side.other()).map(|u| u.id).collect()
    }

    pub fn apply_spell(&mut self, cast: &Cast) -> Vec<BattleEvent> {
        let Cast {
            spell,
            def,
            side,
            player,
            aim,
            pool,
            ..
        } = *cast;
        let extra_mana = pool - def.cost as i32;
        match (&cast.kind, aim) {
            (
                SpellType::Damage {
                    strength,
                    types,
                    traits,
                    all,
                },
                aim,
            ) => {
                let extra = if traits.mana_per_point > 0 {
                    extra_mana / traits.mana_per_point as i32
                } else {
                    0
                };
                let targets = match (all, aim) {
                    (true, _) => self.enemies_of(side),
                    (false, SpellAim::Unit(t)) => self.chained(t, traits.chain),
                    _ => return Vec::new(),
                };
                let strength = self.boosted(strength + extra);
                let cell = targets.first().map(|&t| self.units[t].cell);
                let mut events = self.strike(side, &targets, strength, *types, traits);
                let primary = if *all {
                    &targets[..]
                } else {
                    &targets[..targets.len().min(1)]
                };
                if let Some(percent) = self.second_strike_percent(side, spell) {
                    let strength = strength * percent as i32 / 100;
                    events.extend(self.strike(side, primary, strength, *types, traits));
                }
                events.extend(self.physical_echo(side, primary, strength, *types, traits));
                if let Some(cell) = cell.filter(|_| traits.burst) {
                    events.extend(self.burst(side, cell, strength, *types, traits));
                }
                events
            }
            (
                SpellType::Heal {
                    points,
                    all,
                    except,
                    over,
                },
                aim,
            ) => {
                let targets: Vec<usize> = match (all, aim) {
                    (true, _) => self.active_units(side).map(|u| u.id).collect(),
                    (false, SpellAim::Unit(t)) => vec![t],
                    _ => return Vec::new(),
                };
                let mut events = Vec::new();
                for t in targets {
                    if except.is_some() && self.units[t].realm == *except {
                        continue;
                    }
                    let healed = if *over {
                        self.units[t].heal_points(*points, true)
                    } else {
                        self.spell_heal(t, *points)
                    };
                    events.push(BattleEvent::SpellHealed { unit: t, healed });
                }
                events
            }
            (
                SpellType::Dispel {
                    strength,
                    cost,
                    all,
                },
                aim,
            ) => {
                let strength = pool as u32 * strength / cost
                    * self.magic[side.index()].dispel_power_percent
                    / 100;
                match aim {
                    SpellAim::Unit(t) if !all => {
                        let mut events = self.dispel_unit(t, strength, player);
                        events.extend(self.dispel_fields(side, strength));
                        events
                    }
                    SpellAim::None if *all => {
                        let units: Vec<usize> = self
                            .units
                            .iter()
                            .filter(|u| u.is_active())
                            .map(|u| u.id)
                            .collect();
                        units
                            .into_iter()
                            .flat_map(|t| self.dispel_unit(t, strength, player))
                            .filter(|e| {
                                !matches!(e, BattleEvent::SpellDispelled { removed: 0, .. })
                            })
                            .collect()
                    }
                    _ => Vec::new(),
                }
            }
            (SpellType::CallChaos, _) => self.call_chaos(side, player),
            (SpellType::WaveOfDespair, _) => self.wave_of_despair(side),
            (SpellType::Apocalypse, _) => self.apocalypse(side, player),
            (SpellType::Rust, SpellAim::Unit(t)) => self.rust(spell, def, t, player),
            (SpellType::IceComet, SpellAim::Unit(t)) => self.ice_comet(side, t),
            (SpellType::AetherSurge, _) => self.aether_surge(side),
            (SpellType::WhisperingEcho, _) => self.whispering_echo(spell, side, cast.player),
            (SpellType::ConjuringPact, SpellAim::Unit(t)) => {
                self.conjuring_pact(spell, def, t, side, player)
            }
            (SpellType::Composite, _) => self.composite(cast),
            (SpellType::Channel, SpellAim::Unit(t)) => self.channel_event(spell, t),
            (SpellType::Raise, SpellAim::Unit(t)) => self.raise_dead(side, t),
            (SpellType::Stasis, SpellAim::Unit(t)) => self.stasis(spell, def, player, t),
            (SpellType::Animate, SpellAim::Unit(t)) => self.animate_dead(side, t),
            (SpellType::CounterMagic, _) => {
                let strength = self.rules().counter_magic_pool.unwrap_or(pool as u32);
                self.cast_counter_magic(side, strength);
                vec![BattleEvent::CounterMagicRaised { side, strength }]
            }
            (SpellType::Field(field), _) => {
                self.raise_field(side, *field, spell);
                if *field == crate::battlemagic::field::Field::Snowstorm {
                    self.freeze_in_snow(side);
                }
                vec![BattleEvent::FieldRaised { side, spell }]
            }
            (SpellType::Vortex, SpellAim::Tile(cell)) => vec![self.make_vortex(side, cell)],
            (SpellType::EarthToMud, SpellAim::Tile(cell)) => {
                self.spread_mud(cell);
                vec![BattleEvent::MudMade { cell }]
            }
            (SpellType::CityWall(wall), _) => {
                let mut events = vec![BattleEvent::WallRaised { side, spell }];
                match wall {
                    CityWall::Stone => {
                        let raised = self.map.raise_walls();
                        events.extend(self.clear_squares(&raised));
                    }
                    CityWall::Fire => self.wall_of_fire = true,
                    CityWall::Darkness => self.wall_of_darkness = true,
                }
                events
            }
            (SpellType::Disrupt, SpellAim::Tile(cell)) => {
                self.map.break_wall(cell);
                vec![BattleEvent::WallDestroyed { cell }]
            }
            (SpellType::TacticalRetreat, _) => match self.spell_caster {
                Some(unit) => {
                    self.units[unit].status = Status::Retreated;
                    vec![BattleEvent::Retreated { unit }]
                }
                None => Vec::new(),
            },
            (SpellType::TacticalRecall, SpellAim::Unit(unit)) => {
                self.units[unit].status = Status::Retreated;
                self.units[unit].mends = true;
                vec![BattleEvent::Retreated { unit }]
            }
            (SpellType::Rocks, SpellAim::Unit(unit)) => {
                self.map.raise_rocks(self.units[unit].cell);
                Vec::new()
            }
            (SpellType::Puddle, SpellAim::Unit(unit)) => {
                self.map.flood_around(self.units[unit].cell);
                Vec::new()
            }
            (SpellType::Shrapnel, SpellAim::Unit(unit)) => self.shrapnel(self.units[unit].cell),
            (SpellType::Teleport, SpellAim::Unit(unit)) => {
                self.units[unit].teleports_now = true;
                Vec::new()
            }
            (SpellType::BigRedButton, _) => match self.spell_caster {
                Some(unit) => self.self_destruct(unit),
                None => Vec::new(),
            },
            (SpellType::SappingWall, SpellAim::Tile(cell)) => self.sap_wall(side, cell),
            (SpellType::CracksCall, SpellAim::Tile(cell)) => self.open_fissure(spell, cell),
            (SpellType::Bud(kind), SpellAim::Tile(cell)) => match self.spell_caster {
                Some(host) => self.bud(host, *kind, cell),
                None => Vec::new(),
            },
            (SpellType::InstallTrap, _) => match self.spell_caster {
                Some(unit) => vec![self.set_trap(unit)],
                None => Vec::new(),
            },
            (SpellType::LifeDrain, SpellAim::Unit(target)) => {
                let per_penalty = self.rules().spells.life_drain_mana_per_penalty;
                let extra = extra_mana
                    .checked_div(per_penalty as i32)
                    .unwrap_or(0)
                    .max(0);
                let save = self.content.rules.spells.get(spell).save.as_ref();
                let modifier = save.map_or(0, |s| s.modifier);
                let dmg = self.drain_life(target, modifier - extra, spell);
                let mut events = self.spell_events_for_damage(
                    target,
                    dmg,
                    DamageTypes::of(&[DamageType::Death]),
                );
                if let Some(d) = dmg.filter(|d| d.points > 0) {
                    events.push(BattleEvent::LifeDrained {
                        unit: target,
                        points: d.points,
                    });
                    match self.spell_caster {
                        Some(c) => {
                            self.units[c].heal_points(d.points, true);
                        }
                        None => {
                            let per_point = self.rules().spells.life_drain_mana_per_point;
                            if let Some(caster) = self.casters[side.index()].as_mut() {
                                caster.mana += d.points * per_point;
                            }
                        }
                    }
                }
                events
            }
            (SpellType::Recall { .. }, SpellAim::Unit(target) | SpellAim::UnitTo(target, _)) => {
                self.units[target].status = Status::Recalled;
                if let SpellAim::UnitTo(_, circle) = aim {
                    self.units[target].recalled_to = Some(circle);
                }
                vec![BattleEvent::HeroRecalled { unit: target }]
            }
            (SpellType::WarpWood, SpellAim::Unit(target)) => {
                self.units[target].set_ammo(0);
                vec![BattleEvent::SpellEnchanted {
                    unit: target,
                    spell,
                }]
            }
            (SpellType::Turn { bind, save }, SpellAim::Unit(target)) => {
                if let Some(refused) = self.curse_refusal(def, save.as_ref(), target) {
                    return refused;
                }
                if *bind {
                    self.enchant_unit(target, spell, player, &[], &[]);
                }
                self.change_sides(target, side);
                vec![BattleEvent::SpellEnchanted {
                    unit: target,
                    spell,
                }]
            }
            (SpellType::Warp { save }, SpellAim::Unit(target)) => {
                self.warp_creature(spell, def, target, player, save.as_ref())
            }
            (SpellType::Enchant { mods, grants, save }, SpellAim::Unit(target)) => {
                let mut mods = mods.clone();
                mods.extend(self.extra_mods(spell, target));
                mods.extend(self.holy_armor_mod(spell, def, target));
                if let Some(refused) = self.curse_refusal(def, save.as_ref(), target) {
                    return refused;
                }
                let mut grants = grants.clone();
                self.draw_shot(spell, target, &mut mods, &mut grants);
                self.enchant_unit(target, spell, player, &mods, &grants);
                if def.caster_skill != 0 {
                    if let Some(c) = self.casters[cast.side.index()].as_mut() {
                        c.skill += def.caster_skill;
                        c.skill_left += def.caster_skill;
                    }
                }
                vec![BattleEvent::SpellEnchanted {
                    unit: target,
                    spell,
                }]
            }
            (
                SpellType::Slay {
                    realm,
                    modifier,
                    types,
                    only,
                    below,
                    mana_per_step,
                    undead_modifier,
                    fantastic_modifier,
                    all,
                },
                aim,
            ) => {
                let modifier = if *mana_per_step > 0 {
                    modifier - extra_mana / *mana_per_step as i32
                } else {
                    *modifier
                };
                let targets = match (all, aim) {
                    (true, _) => self.enemies_of(side),
                    (false, SpellAim::Unit(t)) => vec![t],
                    _ => return Vec::new(),
                };
                let immune_types = if def.death_immunity_exception && self.death_immunity_exceptions
                {
                    Vec::new()
                } else {
                    types.clone()
                };
                let mut events = Vec::new();
                for t in targets {
                    let locked = self.units[t]
                        .effects(&self.content.rules)
                        .contains(UnitEffect::SpellLock);
                    if !slay_allows(*only, &self.units[t]) || locked {
                        continue;
                    }
                    let mut modifier = modifier;
                    if self.units[t].undead {
                        modifier += undead_modifier;
                    }
                    if self.units[t].is_fantastic() {
                        modifier += fantastic_modifier;
                    }
                    match self.spell_slay(t, *realm, modifier, &immune_types, *below) {
                        None => events.push(BattleEvent::SpellImmune {
                            unit: t,
                            by: self.units[t].immune_type(&immune_types, &self.content.rules),
                        }),
                        Some(d) => {
                            events.push(BattleEvent::SpellSlew {
                                unit: t,
                                kills: d.kills,
                            });
                            if !self.units[t].is_active() {
                                events.push(BattleEvent::UnitDied { unit: t });
                            }
                        }
                    }
                }
                events
            }
            (SpellType::Summon(unit_id), SpellAim::Tile(cell)) => {
                let unit = BattleUnit::from_def(&self.content.rules, *unit_id, side);
                let sails = self.content.rules.units.get(*unit_id).movement
                    == f4x_def::rules::MovementType::Sailing;
                if sails {
                    self.map.flood(cell);
                }
                let id = self.add_summoned(side, unit, cell);
                self.summon_gifts(spell, id, side, cast.player);
                vec![BattleEvent::Summoned { unit: id }]
            }
            _ => Vec::new(),
        }
    }

    fn summon_gifts(&mut self, spell: SpellId, unit: usize, side: Side, player: PlayerId) {
        use f4x_def::rules::{MakerGive, MakerNeed};
        let content = self.content.arc();
        let gifts = &content.rules.spells.get(spell).summon_gifts;
        let ground = self.map.ground(self.units[unit].cell, self.site_terrain);
        for gift in gifts {
            let lucky = gift.needs.iter().all(|need| match *need {
                MakerNeed::Chance(percent) => self.rng.roll(100) <= percent,
                _ => true,
            });
            let wizard = &self.wizards[side.index()];
            let has = |s| wizard.known.contains(&s) || wizard.globals.contains(&s);
            let met = gift.needs.iter().all(|need| match *need {
                MakerNeed::Retort(r) => wizard.retorts.contains(&r),
                MakerNeed::Knows(s) => has(s),
                MakerNeed::Lacks(s) => !has(s),
                // What only a hero's maker asks.
                MakerNeed::Primary(_) | MakerNeed::Books(..) => false,
                MakerNeed::Global(s) => wizard.globals.contains(&s),
                MakerNeed::FortressBuilding(b) => wizard
                    .headquarters
                    .as_ref()
                    .is_some_and(|h| h.buildings.contains(&b)),
                MakerNeed::WorksBuilding(b) => wizard
                    .headquarters
                    .as_ref()
                    .is_some_and(|h| h.works.contains(&b)),
                MakerNeed::FortressSpell(s) => wizard
                    .headquarters
                    .as_ref()
                    .is_some_and(|h| h.spells.contains(&s)),
                MakerNeed::Chance(_) => true,
                MakerNeed::Ground(g) => g == ground,
                MakerNeed::SiteOre(o) => self.site_ore == Some(o),
                MakerNeed::FortressOre(o) => wizard
                    .headquarters
                    .as_ref()
                    .is_some_and(|h| h.ores.contains(&o)),
            });
            if !met || !lucky {
                continue;
            }
            match gift.give {
                MakerGive::Ability(a) => self.units[unit].confer(&content.rules, a),
                MakerGive::Stat(stat, n) => {
                    let u = &mut self.units[unit];
                    u.sheet_mut().modifiers.push(Modifier::new(
                        stat,
                        ModOp::Add,
                        n,
                        Source::Spell(spell),
                    ));
                }
                MakerGive::Enchant(s) => self.lay_enchantment(unit, s, player),
                MakerGive::Cast(_) | MakerGive::SkillMana(_) => {}
                MakerGive::Percent(stat, n) => {
                    let u = &mut self.units[unit];
                    u.sheet_mut().modifiers.push(Modifier::new(
                        stat,
                        ModOp::Percent,
                        n,
                        Source::Spell(spell),
                    ));
                }
                MakerGive::FortressArms => {
                    let Some(h) = &self.wizards[side.index()].headquarters else {
                        continue;
                    };
                    let (weapons, abilities) = (h.weapons, h.abilities.clone());
                    let u = &mut self.units[unit];
                    u.weapon_quality = u.weapon_quality.max(weapons);
                    for a in abilities {
                        u.confer(&content.rules, a);
                    }
                }
                MakerGive::Weapons(quality) => {
                    let u = &mut self.units[unit];
                    u.weapon_quality = u.weapon_quality.max(quality);
                }
                MakerGive::FortressTraining(path) => self.train(unit, side, path),
                MakerGive::Undead => {
                    let u = &mut self.units[unit];
                    u.undead = true;
                    for &a in &content.rules.config.abilities.undead_immunities {
                        u.confer(&content.rules, a);
                    }
                }
                MakerGive::Channel => {
                    let one = self.rng.roll(3) - 1;
                    self.channel(unit, spell, one);
                }
                MakerGive::ChannelAll => {
                    for one in 0..3 {
                        self.channel(unit, spell, one);
                    }
                }
            }
        }
        self.units[unit].refill_moves();
        self.note_invisibility();
    }

    fn train(
        &mut self,
        unit: usize,
        side: Side,
        path: f4x_def::rules::Id<f4x_def::rules::LevelPathDef>,
    ) {
        let content = self.content.arc();
        let Some(h) = &self.wizards[side.index()].headquarters else {
            return;
        };
        let level = content.rules.xp_level_on(Some(path), h.experience);
        let path = content.rules.level_paths.get(path);
        let u = &mut self.units[unit];
        if let Some(def) = u.unit_id.map(|id| content.rules.units.get(id)) {
            let gained = path.modifiers(def, 0..level + 1);
            u.sheet_mut().modifiers.extend(gained);
        }
    }

    /// Chaos Channels' armor (0), wings (1) or breath (2), for the battle; once each.
    fn channel(&mut self, unit: usize, spell: SpellId, which: u32) {
        let content = self.content.arc();
        let m = &content.rules.config.abilities.mutation;
        let (marker, ability, change) = match which {
            0 => (
                m.armor_marker,
                None,
                (Stat::Defense, ModOp::Add, m.armor_defense),
            ),
            1 => (
                m.wings_marker,
                Some(m.wings_ability),
                (Stat::Moves, ModOp::Min, m.wings_moves),
            ),
            _ => (
                m.breath_marker,
                Some(m.breath_ability),
                (Stat::Thrown, ModOp::Set, m.breath_strength),
            ),
        };
        let u = &mut self.units[unit];
        let marker = f4x_def::rules::Ability::new(marker.num());
        if u.has(marker) {
            return;
        }
        for a in [Some(m.mutated), ability].into_iter().flatten() {
            u.confer(&content.rules, f4x_def::rules::Ability::new(a.num()));
        }
        u.confer(&content.rules, marker);
        let (stat, op, value) = change;
        u.sheet_mut()
            .modifiers
            .push(Modifier::new(stat, op, value, Source::Spell(spell)));
    }

    fn open_fissure(&mut self, spell: SpellId, cell: crate::map::Pos) -> Vec<BattleEvent> {
        let mut events = vec![BattleEvent::FissureOpened { cell }];
        let over = self
            .unit_at(cell)
            .filter(|u| u.can_fall_in_fissure() && !self.spares(u, spell))
            .map(|u| u.id);
        if let (Some(id), Some(burial)) = (over, self.rules().changes.burial) {
            events.extend(self.bury(id, burial));
        } else if let Some(id) = over {
            let one_in = self.content.rules.battle.fissure_one_in;
            if self.roll(one_in) == 1 {
                let dmg = match self.content.rules.battle.changes.fissure_damage {
                    None => self.destroy_unit(id),
                    Some((total, a_figure)) => self.damage_for_good(id, total, a_figure),
                };
                events.extend(self.spell_events_for_damage(id, Some(dmg), DamageTypes::NONE));
            }
        }
        if self.map.has_wall(cell) {
            self.map.break_wall(cell);
            events.push(BattleEvent::WallDestroyed { cell });
        }
        events
    }

    /// The fissure may bury who stands over it, and wounds it for good.
    fn bury(&mut self, id: usize, burial: Burial) -> Vec<BattleEvent> {
        let mut events = Vec::new();
        let defense = self.now(id).map_or(0, |u| u.defense()).max(0) as u32;
        if !self.units[id].buried && self.roll(100) <= defense * burial.percent_per_defense {
            let u = &mut self.units[id];
            u.buried = true;
            u.attacked = true;
            u.end_moves();
            events.push(BattleEvent::Buried { unit: id });
        }
        let more = if self.units[id].buried {
            burial.buried_rolls
        } else {
            0
        };
        let hits = (0..burial.rolls + more)
            .filter(|_| self.roll(100) <= burial.roll_percent)
            .count() as i32;
        let side = self.units[id].side.other();
        let echo = self.echo_percent(side).unwrap_or(0);
        let points = hits * (burial.points + burial.points * echo as i32 / 100);
        if points > 0 {
            let dmg = self.take_for_good(id, |_| points);
            events.extend(self.spell_events_for_damage(id, Some(dmg), DamageTypes::NONE));
        }
        events
    }

    fn holy_armor_mod(&self, spell: SpellId, def: &SpellDef, target: usize) -> Option<Modifier> {
        let (low, bonus) = self.rules().changes.holy_armor?;
        (UnitEffect::HolyArmor.is_in(def) && self.units[target].own_base_defense() <= low)
            .then(|| Modifier::new(Stat::Defense, ModOp::Add, bonus, Source::Spell(spell)))
    }

    fn stasis(
        &mut self,
        spell: SpellId,
        def: &SpellDef,
        player: PlayerId,
        target: usize,
    ) -> Vec<BattleEvent> {
        let Some(modifier) = self.rules().changes.stasis_in_battle else {
            return Vec::new();
        };
        if !self.resist_fails(target, Some(def.realm), modifier) {
            return vec![BattleEvent::SpellResisted { unit: target }];
        }
        let for_good = self.lasts_for_good(spell, player);
        let u = &mut self.units[target];
        u.in_stasis = true;
        u.stasis_for_good |= for_good;
        u.attacked = true;
        u.end_moves();
        Vec::new()
    }

    /// Damage that cannot be healed or raised from.
    fn damage_for_good(&mut self, id: usize, total: i32, a_figure: u32) -> crate::attack::Damage {
        let dealt = |state: &DefenderState| total.max((state.figures * a_figure) as i32);
        self.take_for_good(id, dealt)
    }

    fn curse_refusal(
        &mut self,
        def: &SpellDef,
        save: Option<&SpellSave>,
        target: usize,
    ) -> Option<Vec<BattleEvent>> {
        let save = save?;
        let immune_types = save_types(save, self.illusion_immunity_protects);
        let unit = &self.units[target];
        if unit.is_immune_to(&immune_types, &self.content.rules) {
            return Some(vec![BattleEvent::SpellImmune {
                unit: target,
                by: unit.immune_type(&immune_types, &self.content.rules),
            }]);
        }
        let resist_percent = save
            .undead_resist_percent
            .filter(|_| unit.undead)
            .or(save.resist_percent);
        let harder = match def.save_per_fantastic {
            0 => 0,
            per => {
                let creatures = self
                    .active_units(unit.side.other())
                    .filter(|u| u.is_fantastic())
                    .count() as u32;
                (creatures / per) as i32
            }
        };
        let spared = resist_percent.map_or(0, |percent| {
            let resistance = self.now(target).map_or(0, |u| u.resistance());
            resistance - resistance * percent / 100
        });
        if !self.resist_fails(target, Some(def.realm), save.modifier - spared - harder) {
            return Some(vec![BattleEvent::SpellResisted { unit: target }]);
        }
        None
    }

    /// Rust: one save keeps the fine weapons, a second, harder one the edge; the thrown weapons
    /// and the large shield are gone either way.
    fn rust(
        &mut self,
        spell: SpellId,
        def: &SpellDef,
        target: usize,
        player: PlayerId,
    ) -> Vec<BattleEvent> {
        let rust = self.rules().fields.rust;
        if self.units[target].is_immune_to(&[DamageType::ChaosRealm], &self.content.rules) {
            return vec![BattleEvent::SpellImmune {
                unit: target,
                by: self.units[target].immune_type(&[DamageType::ChaosRealm], &self.content.rules),
            }];
        }
        if self.resist_fails(target, Some(def.realm), rust.first_modifier) {
            self.units[target].lose_fine_weapons();
            self.units[target].rusted = Some(spell);
        }
        for lost in [
            Ability::new(68 /* thrown */),
            Ability::new(33 /* large_shield */),
        ] {
            self.units[target].strip(lost);
        }
        let mut mods = Vec::new();
        if self.resist_fails(target, Some(def.realm), rust.second_modifier) {
            for stat in [Stat::Melee, Stat::Ranged] {
                mods.push(Modifier::new(
                    stat,
                    ModOp::Add,
                    -rust.attack,
                    Source::Spell(spell),
                ));
            }
        }
        self.enchant_unit(target, spell, player, &mods, &[]);
        Vec::new()
    }

    /// A comet of ice: cold, and frost that holds the unit struck and those beside it.
    fn ice_comet(&mut self, side: Side, target: usize) -> Vec<BattleEvent> {
        let (strength, turns) = {
            let fields = &self.rules().fields;
            (fields.comet_strength, fields.freeze_turns)
        };
        let at = self.units[target].cell;
        let held: Vec<usize> = self
            .units
            .iter()
            .filter(|u| crate::map::distance(at, u.cell) <= 1 && self.can_freeze(u))
            .map(|u| u.id)
            .collect();
        let events = self.strike(
            side,
            &[target],
            strength,
            DamageTypes::of(&[DamageType::Cold]),
            &DamageTraits::default(),
        );
        for id in held {
            self.units[id].freeze(turns);
        }
        events
    }

    fn confuse(&mut self, target: usize, player: PlayerId) {
        if let Some(confusion) = UnitEffect::Confusion.spell_in(&self.content.rules) {
            self.lay_enchantment(target, confusion, player);
        }
    }

    /// Great Unbinding: the other side's creatures are confused from the start unless they resist.
    pub(crate) fn unsettle(&mut self, side: Side, player: PlayerId, realm: Realm, modifier: i32) {
        for target in self.enemies_of(side) {
            let u = &self.units[target];
            if u.is_fantastic()
                && !u.is_immune_to(&[DamageType::Magic], &self.content.rules)
                && self.resist_fails(target, Some(realm), modifier)
            {
                self.confuse(target, player);
            }
        }
    }

    fn composite(&mut self, cast: &Cast) -> Vec<BattleEvent> {
        let mut events = Vec::new();
        for &part in &cast.def.casts {
            let def = self.content.rules.spells.get(part).clone();
            let on = self.laid_on(cast.side, cast.def, part);
            let own = def.target == f4x_def::rules::SpellTarget::OwnUnit;
            let aims = match (on, cast.aim) {
                (Some(_), SpellAim::Unit(target)) if own => {
                    self.lay_enchantment(target, part, cast.player);
                    continue;
                }
                (Some(targets), _) if own => {
                    for target in targets {
                        self.lay_enchantment(target, part, cast.player);
                    }
                    continue;
                }
                (Some(targets), SpellAim::None) => {
                    targets.into_iter().map(SpellAim::Unit).collect()
                }
                _ => vec![cast.aim],
            };
            let Some(kind) = SpellType::of(part, &def) else {
                continue;
            };
            for aim in aims {
                events.extend(self.apply_spell(&Cast {
                    spell: part,
                    def: &def,
                    kind: kind.clone(),
                    side: cast.side,
                    player: cast.player,
                    aim,
                    pool: def.cost as i32,
                }));
            }
        }
        if let (true, SpellAim::Unit(target)) = (cast.def.channels_all, &cast.aim) {
            for one in 0..3 {
                self.channel(*target, cast.spell, one);
            }
        }
        for rule in &cast.def.effects {
            if let f4x_def::rules::effects::Effect::RevokeAbility(lost) = rule.effect {
                for target in self.enemies_of(cast.side) {
                    self.units[target].strip(lost);
                }
            }
        }
        events
    }

    fn persuasion(&self, side: Side) -> i32 {
        let rules = &self.content.rules;
        match self.spell_caster {
            Some(unit) => {
                let sheet = self.units[unit].sheet();
                let mut has = sheet.abilities.clone();
                has.extend(sheet.hero.iter().flat_map(|h| h.abilities.ids()));
                has.sort_unstable();
                has.dedup();
                has.iter()
                    .filter_map(|&a| rules.abilities.try_get(a))
                    .map(|d| d.persuasion)
                    .sum()
            }
            None => self.wizards[side.index()]
                .retorts
                .iter()
                .filter_map(|&r| rules.retorts.try_get(r))
                .map(|d| d.persuasion)
                .sum(),
        }
    }

    /// Every unit of the other side that fails its save changes sides; one that keeps it saves again or is confused.
    /// Magic Immunity is no help (`COSpell.CAS` "NOTPERSUASIVE").
    fn whispering_echo(
        &mut self,
        spell: SpellId,
        side: Side,
        player: PlayerId,
    ) -> Vec<BattleEvent> {
        let mut events = Vec::new();
        let persuasion = self.persuasion(side);
        let (turn, confuse) = {
            let fields = &self.rules().fields;
            (
                fields.echo_modifier - persuasion,
                fields.echo_confusion_modifier - persuasion,
            )
        };
        for target in self.enemies_of(side) {
            if self.resist_fails(target, None, turn) {
                self.change_sides(target, side);
                events.push(BattleEvent::SpellEnchanted {
                    unit: target,
                    spell,
                });
            } else if self.resist_fails(target, None, confuse) {
                self.confuse(target, player);
            }
        }
        events
    }

    /// A creature that fails its save comes over; any other unit fights worse.
    fn conjuring_pact(
        &mut self,
        spell: SpellId,
        def: &SpellDef,
        target: usize,
        side: Side,
        player: PlayerId,
    ) -> Vec<BattleEvent> {
        if !self.resist_fails(target, Some(def.realm), 0) {
            return vec![BattleEvent::SpellResisted { unit: target }];
        }
        if self.units[target].is_fantastic() {
            self.change_sides(target, side);
            self.units[target].pacted = true;
        } else {
            let less = |stat, by| Modifier::new(stat, ModOp::Add, by, Source::Spell(spell));
            let plus = self.rules().combat_die.plus_percent;
            let mods = [less(Stat::ToHit, -plus), less(Stat::ToBlock, -plus)];
            self.enchant_unit(target, spell, player, &mods, &[]);
        }
        vec![BattleEvent::SpellEnchanted {
            unit: target,
            spell,
        }]
    }

    fn aether_surge(&mut self, side: Side) -> Vec<BattleEvent> {
        let (bonus, regain) = {
            let fields = &self.rules().fields;
            (fields.surge_mana, fields.surge_regain)
        };
        for unit in self.units.iter_mut().filter(|u| u.side == side) {
            if unit.is_active() {
                unit.surge_casting(bonus, regain);
            }
        }
        Vec::new()
    }

    pub fn warp_creature(
        &mut self,
        spell: SpellId,
        def: &SpellDef,
        target: usize,
        player: PlayerId,
        save: Option<&SpellSave>,
    ) -> Vec<BattleEvent> {
        if let Some(refused) = self.curse_refusal(def, save, target) {
            return refused;
        }
        let mut kinds = vec![WarpKind::Attack, WarpKind::Defense, WarpKind::Resistance];
        let mut mods = Vec::new();
        if self.rules().changes.warp_never_repeats {
            let had = self.units[target].warped.clone();
            for &kind in &had {
                mods.extend(warp_mods(kind, spell, self.rules()));
            }
            kinds.retain(|k| !had.contains(k));
        }
        if kinds.is_empty() {
            return vec![BattleEvent::SpellResisted { unit: target }];
        }
        let every = self
            .content
            .rules
            .config
            .abilities
            .mutation
            .every_change_under;
        let every = every.is_some_and(|s| self.caster_has_global(player, s));
        let picked = match every {
            true => kinds,
            false => vec![kinds[self.roll(kinds.len() as u32) as usize - 1]],
        };
        for &kind in &picked {
            mods.extend(warp_mods(kind, spell, self.rules()));
        }
        self.enchant_unit(target, spell, player, &mods, &[]);
        self.units[target].warp = picked.last().copied();
        self.units[target].warped.extend(picked);
        vec![BattleEvent::SpellEnchanted {
            unit: target,
            spell,
        }]
    }

    pub(crate) fn warp_in_one_way(
        &mut self,
        target: usize,
        spell: SpellId,
        player: PlayerId,
        kind: WarpKind,
    ) {
        let mods: Vec<Modifier> = warp_mods(kind, spell, self.rules()).into_iter().collect();
        self.enchant_unit(target, spell, player, &mods, &[]);
        self.units[target].warp = Some(kind);
        self.units[target].warped.push(kind);
    }
}

#[cfg(test)]
mod tests {
    use crate::testutil::{battle_of, content, reseeded};

    #[test]
    fn a_walker_over_a_fissure_falls_in_as_often_as_the_rules_say() {
        let content = content();
        let spell = content
            .rules
            .spells
            .id_numbered(10 /* cracks_call */)
            .expect("a spell of the content");
        let under = (10, 5);
        let battle = battle_of(
            &[(105 /* high_men_swordsmen */, (3, 5))],
            &[(104 /* high_men_spearmen */, under)],
            1,
        );
        let fights = 4_000;
        let fallen = (0..fights)
            .filter(|&seed| {
                let mut fight = reseeded(&battle, seed);
                fight.open_fissure(spell, under);
                !fight.units[1].is_active()
            })
            .count();
        let share = fallen as f32 / fights as f32;
        let odds = content.rules.battle.fissure_odds();
        assert!((share - odds).abs() < 0.03, "{share} against {odds}");
    }
}
