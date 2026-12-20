//! What a spell does to a battle: the damage it deals, what it would do to a unit, the chance a unit
//! resists it, and the effect of a cast that needs nothing outside the battle
//! ([`Battle::apply_spell`]). Casting a spell (the wizard, the mana, the events) and the effects that
//! reach the overland units (Animate and Raise Dead, Chaos Channels, Dispel) are in `f4x-core`'s
//! `battle/spell.rs`.
//!
//! Tests: at the end of this file (the fissure), `tests/it/c10_magic.rs`; `f4x-core`'s
//! `c9_battle.rs` on a whole battle.

use f4x_def::id::PlayerId;
use f4x_def::rules::attack_nature::AttackNature;
use f4x_def::rules::damage_type::DamageType;
use f4x_def::rules::damage_type::DamageTypes;
use f4x_def::rules::defs::SpellSave;
use f4x_def::rules::effects::DamageTraits;
use f4x_def::rules::immunity::{effective_resistance, Immunities};
use f4x_def::rules::realm::Realm;
use f4x_def::rules::stats::{ModOp, Modifier, Source, Stat};
use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::{SpellDef, SpellId};
use rand::SeedableRng;
use rand_pcg::Pcg64Mcg;

use super::aim::save_types;
use super::caster::SpellAim;
use super::spell_type::{slay_allows, warp_mods, CityWall, DamageOdds, SpellType};
use crate::battle::{Battle, BattleEvent, WarpKind};
use crate::side::Side;
use crate::unit::{BattleUnit, Status};

/// One cast, as the battle needs it: what is cast, by whom, at what, with how much mana.
pub struct Cast<'a> {
    pub spell: SpellId,
    pub def: &'a SpellDef,
    pub kind: SpellType,
    pub side: Side,
    pub player: PlayerId,
    pub aim: SpellAim,
    /// The mana put in (the strength a dispel or Counter Magic works with).
    pub pool: i32,
}

impl Battle {
    /// For an Enchant on a unit: what its overland state adds to the spell's bonuses. The spells
    /// it already has give way to the new one (Iron Skin cast on a unit with Stone Skin leaves +5,
    /// not +6; only added bonuses are taken back), and Heroism raises it to the level the spell
    /// gives (the unit was made without it).
    pub fn extra_mods(&self, spell: SpellId, target: usize) -> Vec<Modifier> {
        self.extra_mods_over(spell, &self.units[target].enchantments, target)
    }

    /// [`Battle::extra_mods`] as if the unit `target` had the spells `present` on it.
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
            // A thrown attack of 1 and a third of the melee (`World::spell_modifiers` overland).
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

    /// The damage a spell does, by its id: strength, its types and traits.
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

    /// What a damage spell would do to one unit of the battle, tried on copies of the unit with
    /// the game's own damage code (defence, immunities, realm, area or chain): the average hit
    /// points taken and the share of the tries that destroy the unit. `extra_mana` is mana beyond
    /// the cost, for a spell that turns it into strength. `None` if the spell does not damage, or
    /// the unit is immune to it.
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

    /// Hit units with a damage spell; each gets its own events.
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
            let dmg = self.spell_damage(t, strength, traits, nature);
            let dmg = dmg.map(|d| self.amplified_damage(side, t, d));
            events.extend(self.spell_events_for_damage(t, dmg, nature.types));
        }
        events
    }

    /// Whether a unit of `side` that is standing bears the Amplifier.
    pub fn amplified(&self, side: Side) -> bool {
        let rules = &self.content.rules;
        self.active_units(side)
            .flat_map(|u| u.abilities.iter())
            .filter_map(|&a| rules.abilities.try_get(a))
            .any(|a| a.amplifies_spells)
    }

    /// What a damage spell of `side` did to `target`, and one hit point more when it did any and the side is amplified.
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

    /// The side `player` fights on.
    pub fn side_of(&self, player: PlayerId) -> Option<Side> {
        [Side::Attacker, Side::Defender]
            .into_iter()
            .find(|&s| self.player_of(s) == player)
    }

    /// The chance that a unit of the battle fails the resistance check of a spell with a save
    /// (a curse, Possession, a banishment): 1 for a spell with no save or no such unit. The
    /// check is the one `resist_fails` rolls, the resistance die over the resistance.
    pub fn save_failure_chance(&self, spell: &SpellDef, target: usize) -> f32 {
        match &spell.save {
            Some(save) => self.failure_chance(target, Some(spell.realm), save.modifier),
            None => 1.0,
        }
    }

    /// The chance that a unit of the battle fails a resistance check of `realm` with `modifier`
    /// (negative for a spell that is hard to resist); 1 for a unit that is not there.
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

    /// A resistance check of one unit against a realm: whether it *fails*.
    pub fn resist_fails(&mut self, target: usize, realm: Option<Realm>, modifier: i32) -> bool {
        let state = self.units[target].defender_state(
            &self.content.rules,
            self.field_bonus_for(&self.units[target]),
        );
        let rng: &mut dyn rand::Rng = &mut self.rng;
        let rules = &self.content.rules.battle;
        state.resistance_failure(rules, realm, modifier - self.save_penalty, rng) > 0
    }

    /// The strength of a direct damage spell under the Chaos Conjunction.
    fn boosted(&self, strength: i32) -> i32 {
        strength + strength * self.sky.damage_percent / 100
    }

    /// The active units of the side that is not `side`, by id.
    pub(super) fn enemies_of(&self, side: Side) -> Vec<usize> {
        self.active_units(side.other()).map(|u| u.id).collect()
    }

    /// What a cast does to the battle, for every spell whose effect needs nothing but the battle
    /// and the rules. The effect that reaches the overland units (Dispel) is the game's and give no events here. The events come in
    /// the order the effect made them; the random rolls are the battle's own stream.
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
                    (false, SpellAim::Unit(t)) => vec![t],
                    _ => return Vec::new(),
                };
                let strength = self.boosted(strength + extra);
                self.strike(side, &targets, strength, *types, traits)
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
                let strength =
                    pool as u32 * strength / cost * self.magic[side.index()].dispel_power;
                match aim {
                    SpellAim::Unit(t) if !all => {
                        let mut events = self.dispel_unit(t, strength, player);
                        events.extend(self.dispel_fields(side, strength));
                        events
                    }
                    // Every unit's spells; the battlefield's enchantments stay.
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
            (SpellType::Channel, SpellAim::Unit(t)) => self.channel_event(spell, t),
            (SpellType::Raise, SpellAim::Unit(t)) => self.raise_dead(side, t),
            (SpellType::Stasis, SpellAim::Unit(t)) => self.stasis(def.realm, t),
            (SpellType::Animate, SpellAim::Unit(t)) => self.animate_dead(side, t),
            (SpellType::CounterMagic, _) => {
                let strength = self.rules().counter_magic_pool.unwrap_or(pool as u32);
                self.cast_counter_magic(side, strength);
                vec![BattleEvent::CounterMagicRaised { side, strength }]
            }
            (SpellType::Field(field), _) => {
                self.raise_field(side, *field, spell);
                vec![BattleEvent::FieldRaised { side, spell }]
            }
            (SpellType::Vortex, SpellAim::Tile(cell)) => vec![self.make_vortex(side, cell)],
            (SpellType::EarthToMud, SpellAim::Tile(cell)) => {
                self.spread_mud(cell);
                vec![BattleEvent::MudMade { cell }]
            }
            (SpellType::CityWall(wall), _) => {
                match wall {
                    CityWall::Stone => {
                        self.map.raise_walls();
                    }
                    CityWall::Fire => self.wall_of_fire = true,
                    CityWall::Darkness => self.wall_of_darkness = true,
                }
                vec![BattleEvent::WallRaised { side, spell }]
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
                        // A hero or creature that cast it takes the life as hit points.
                        Some(c) => {
                            self.units[c].heal_points(d.points, true);
                        }
                        // A wizard turns it into mana.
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
                self.enchant_unit(target, spell, player, &mods, grants);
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
                // Word of Death has `death_immunity_exception`: with the rule on, nothing stops it.
                let immune_types = if def.death_immunity_exception && self.death_immunity_exceptions
                {
                    Vec::new()
                } else {
                    types.clone()
                };
                let mut events = Vec::new();
                for t in targets {
                    // Spell Lock keeps a unit from the spells that sever or burn it.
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
                // The creature exists only in this battle: it is made from its definition.
                let unit = BattleUnit::from_def(&self.content.rules, *unit_id, side);
                let id = self.add_summoned(side, unit, cell);
                vec![BattleEvent::Summoned { unit: id }]
            }
            _ => Vec::new(),
        }
    }

    /// The fissure a Cracks Call opens at `cell`: a walker or crawler over it falls in one time in
    /// `fissure_one_in`, whatever its defence; fliers, the bodiless and merging units (which pass through the
    /// ground) stand clear. A wall on the square breaks.
    fn open_fissure(&mut self, spell: SpellId, cell: crate::map::Pos) -> Vec<BattleEvent> {
        let mut events = vec![BattleEvent::FissureOpened { cell }];
        let over = self
            .unit_at(cell)
            .filter(|u| u.can_fall_in_fissure() && !self.spares(u, spell))
            .map(|u| u.id);
        if let Some(id) = over {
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

    /// The defence Holy Armor gives a unit of little defence (`changes.holy_armor`).
    fn holy_armor_mod(&self, spell: SpellId, def: &SpellDef, target: usize) -> Option<Modifier> {
        let (low, bonus) = self.rules().changes.holy_armor?;
        (UnitEffect::HolyArmor.is_in(def) && self.units[target].own_base_defense() <= low)
            .then(|| Modifier::new(Stat::Defense, ModOp::Add, bonus, Source::Spell(spell)))
    }

    /// Stasis cast in battle on a unit: one that fails to resist sleeps through the rest.
    fn stasis(&mut self, realm: Realm, target: usize) -> Vec<BattleEvent> {
        let Some(modifier) = self.rules().changes.stasis_in_battle else {
            return Vec::new();
        };
        if !self.resist_fails(target, Some(realm), modifier) {
            return vec![BattleEvent::SpellResisted { unit: target }];
        }
        let u = &mut self.units[target];
        u.in_stasis = true;
        u.attacked = true;
        u.end_moves();
        Vec::new()
    }

    /// The greater of `total` and `a_figure` for each figure, taken from the unit for good.
    fn damage_for_good(&mut self, id: usize, total: i32, a_figure: u32) -> crate::attack::Damage {
        let u = &self.units[id];
        let mut state = u.defender_state(&self.content.rules, self.field_bonus_for(u));
        let amount = total.max((state.figures * a_figure) as i32);
        let dmg = crate::attack::unblockable(&mut state, amount).all_gone();
        self.units[id].set_from(&state);
        self.units[id].record(dmg);
        dmg
    }

    /// The resistance check of a spell with a `save` (a curse): the events of a refusal when the
    /// target is immune or resists, `None` when the spell goes on to work (or has no save).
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
        if !self.resist_fails(target, Some(def.realm), save.modifier) {
            return Some(vec![BattleEvent::SpellResisted { unit: target }]);
        }
        None
    }

    /// Warp Creature on a unit: after its resistance check (`save`), one of three lasting harms.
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
            // What it has already stays, and is not drawn again.
            let had = self.units[target].warped.clone();
            for &kind in &had {
                mods.extend(warp_mods(kind, spell, self.rules()));
            }
            kinds.retain(|k| !had.contains(k));
        }
        if kinds.is_empty() {
            return vec![BattleEvent::SpellResisted { unit: target }];
        }
        let kind = kinds[self.roll(kinds.len() as u32) as usize - 1];
        mods.extend(warp_mods(kind, spell, self.rules()));
        self.enchant_unit(target, spell, player, &mods, &[]);
        self.units[target].warp = Some(kind);
        self.units[target].warped.push(kind);
        vec![BattleEvent::SpellEnchanted {
            unit: target,
            spell,
        }]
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
