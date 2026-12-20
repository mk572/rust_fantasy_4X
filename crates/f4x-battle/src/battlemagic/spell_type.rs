//! What a spell does in a battle, read from its definition: the type of a spell, the hook of the
//! battle effects, the menu and legality records. Casting itself is in `f4x-core`'s `battle/spell.rs`.
//!
//! Tests: `tests/it/c10_magic.rs` (every battle spell by its kind), `c8_coupling.rs`.

use f4x_def::rules::counter_effect::{CounterEffect, COUNTER_EFFECT};
use f4x_def::rules::damage_type::{DamageType, DamageTypes};
use f4x_def::rules::defs::{CastContext, Duration, SpellDef, SpellSave, SpellTarget};
use f4x_def::rules::effects::{Condition, DamageTraits, Effect, SlayOnly, TargetSel, Trigger};
use f4x_def::rules::hook_name::{HEROISM, RECALL, RECALL_ANYONE, RECALL_HERO, WALL};
use f4x_def::rules::realm::Realm;
use f4x_def::rules::stats::{ModOp, Modifier, Source, Stat};
use f4x_def::rules::unit_effect::{UnitEffect, UNIT_EFFECT};
use f4x_def::rules::{Ability, BattleRules, SpellId, UnitId};

use super::caster::SpellAim;
use super::field::{Field, BATTLEFIELD};
use crate::unit::WarpKind;

/// The changes of one of Warp Creature's three results.
pub fn warp_mods(kind: WarpKind, spell: SpellId, rules: &BattleRules) -> Vec<Modifier> {
    let warp = rules.spells.warp_creature;
    let source = Source::Spell(spell);
    match kind {
        WarpKind::Attack => vec![
            Modifier::new(Stat::Melee, ModOp::Percent, warp.attack_percent, source),
            Modifier::new(Stat::Ranged, ModOp::Percent, warp.attack_percent, source),
        ],
        WarpKind::Defense => vec![Modifier::new(
            Stat::Defense,
            ModOp::Percent,
            warp.defense_percent,
            source,
        )],
        WarpKind::Resistance => vec![Modifier::new(
            Stat::Resistance,
            ModOp::Set,
            warp.resistance,
            source,
        )],
    }
}

/// The walls a defender can raise at its city in a battle (`Wall_Rise`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CityWall {
    Stone,
    Fire,
    Darkness,
}

/// What a spell does in a battle, from its effects.
#[derive(Debug, Clone, PartialEq)]
pub enum SpellType {
    Damage {
        strength: i32,
        types: DamageTypes,
        traits: DamageTraits,
        /// Every enemy unit, not one chosen.
        all: bool,
    },
    Heal {
        points: i32,
        /// What the figures cannot take is added as extra hit points (Exaltation).
        over: bool,
        /// Every unit of the caster's, not one chosen.
        all: bool,
        /// Creatures of this realm are not healed (Mass Healing does not help the dead).
        except: Option<Realm>,
    },
    Summon(UnitId),
    /// A lasting spell on one unit; a curse has a save.
    Enchant {
        mods: Vec<Modifier>,
        grants: Vec<Ability>,
        save: Option<SpellSave>,
    },
    /// A dispel of this strength for each mana put in.
    Dispel {
        /// The strength the spell has for `cost` mana: each mana put in gives its share.
        strength: u32,
        cost: u32,
        /// Every unit of the battle, not one picked.
        all: bool,
    },
    CounterMagic,
    /// Figures that fail a resistance check are destroyed.
    Slay {
        realm: Realm,
        modifier: i32,
        types: Vec<DamageType>,
        only: SlayOnly,
        below: Option<i32>,
        mana_per_step: u32,
        /// Added to the modifier against the undead.
        undead_modifier: i32,
        fantastic_modifier: i32,
        all: bool,
    },
    /// A battlefield enchantment.
    Field(Field),
    CallChaos,
    WaveOfDespair,
    Apocalypse,
    /// Raise one of the wizard's own dead units as undead (Animate Dead).
    Animate,
    /// Bring a fallen normal unit of the wizard's back with half its figures (Raise Dead).
    Raise,
    /// Destroy a missile unit's ammunition (Warp Wood).
    WarpWood,
    /// Take one of the wizard's units off the field to the summoning circle: only a hero for
    /// Recall Hero, any unit for Word of Recall.
    Recall {
        anyone: bool,
    },
    /// A Magic Vortex on a free square.
    Vortex,
    /// Mud on a 5 by 5 area (Earth to Mud).
    EarthToMud,
    /// A fissure on a square (Cracks Call).
    CracksCall,
    /// A trap on the square under the unit (Install Trap, `trap.rs`).
    InstallTrap,
    /// The casting unit buds a copy of itself, a unit of this kind, on a free square (Warlord's
    /// Budding, `bud.rs`).
    Bud(UnitId),
    /// After a resistance check the target sleeps through the rest of the battle
    /// (`changes.stasis_in_battle`).
    Stasis,
    /// A section of the city wall is destroyed (Disrupt).
    Disrupt,
    /// The casting unit leaves the field for the rest of the battle and returns after a victory (Warlord's Tactical Retreat).
    TacticalRetreat,
    /// The casting unit blows itself up, hurting every unit next to it (Warlord's Big Red Button, `self_destruct.rs`).
    BigRedButton,
    /// Disrupt of a unit (Warlord's Sapping Wall): the units on the section take a blow too.
    SappingWall,
    /// The defender raises a wall at its city for the battle: stone, fire or darkness.
    CityWall(CityWall),
    /// Life from the target to the caster (Life Drain); extra mana makes it harder to resist.
    LifeDrain,
    /// A unit changes sides after a resistance check: for good until a dispel (Creature
    /// Binding, fantastic creatures) or just for the battle (Possession, normal units).
    Turn {
        bind: bool,
        save: Option<SpellSave>,
    },
    /// A normal unit becomes a creature of chaos with a random mutation, for good (Chaos
    /// Channels): the same change as overland.
    Channel,
    /// After a resistance check, one of three lasting harms to a normal unit (Warp Creature).
    Warp {
        save: Option<SpellSave>,
    },
}

impl SpellType {
    /// What the spell does in a battle, or `None` if it cannot be cast there (yet).
    pub fn of(spell: SpellId, def: &SpellDef) -> Option<SpellType> {
        if !def.contexts.contains(&CastContext::Battle) {
            return None;
        }
        if UnitEffect::Stasis.is_in(def) {
            return Some(SpellType::Stasis);
        }
        if let [r] = def.effects.as_slice() {
            // Creature Binding or Possession.
            let own = UnitEffect::of(def).filter(
                |_| matches!(&r.effect, Effect::Custom { name, .. } if name == UNIT_EFFECT),
            );
            let bind = own == Some(UnitEffect::CreatureBinding);
            if bind || own == Some(UnitEffect::Possession) {
                return Some(SpellType::Turn {
                    bind,
                    save: def.save.clone(),
                });
            }
        }
        // A lasting spell on one unit: every rule is a plain modifier or granted ability.
        if matches!(def.target, SpellTarget::OwnUnit | SpellTarget::EnemyUnit)
            && def.duration != Duration::Instant
        {
            let mut mods = Vec::new();
            let mut grants = Vec::new();
            for r in &def.effects {
                // What a unit's level gives is read where its stats are worked out.
                if matches!(r.condition, Condition::LevelAtLeast(_)) {
                    continue;
                }
                if r.when != Trigger::Passive || r.condition != Condition::Always {
                    return None;
                }
                match &r.effect {
                    Effect::Modify {
                        stat,
                        op,
                        value,
                        types,
                    } => {
                        mods.push(
                            Modifier::amount(*stat, *op, *value, Source::Spell(spell))
                                .of_types(*types),
                        );
                    }
                    Effect::GrantAbility(a) => {
                        grants.push(*a);
                    }
                    // Heroism's tag: the level it gives is read where the unit's level is.
                    Effect::Custom { name, .. } if name == HEROISM => {}
                    // What the engine reads from the spell by its effect.
                    Effect::Custom { name, .. } if name == UNIT_EFFECT => {}
                    _ => return None,
                }
            }
            // A spell with no rules is read by its name where it matters (Bless, Righteousness,
            // the resistance spells, Spell Lock, Heroism): the unit just carries it.
            return Some(SpellType::Enchant {
                mods,
                grants,
                save: def.save.clone(),
            });
        }
        let [rule] = def.effects.as_slice() else {
            return None;
        };
        if rule.when != Trigger::OnCast {
            return None;
        }
        let all_enemies = rule.target == TargetSel::AllEnemyUnits;
        match &rule.effect {
            Effect::Damage {
                amount,
                types,
                traits,
                ..
            } => Some(SpellType::Damage {
                strength: *amount,
                types: DamageTypes::of(types),
                traits: *traits,
                all: all_enemies,
            }),
            Effect::Heal(n) | Effect::Exalt(n) => Some(SpellType::Heal {
                over: matches!(rule.effect, Effect::Exalt(_)),
                points: *n,
                all: rule.target == TargetSel::AllOwnUnits,
                except: match &rule.condition {
                    Condition::Not(c) => match &**c {
                        Condition::RealmIs(r) => Some(*r),
                        _ => None,
                    },
                    _ => None,
                },
            }),
            Effect::Summon { unit, .. } => Some(SpellType::Summon(*unit)),
            Effect::Custom { name, .. } if name == COUNTER_EFFECT => match CounterEffect::of(def) {
                Some((CounterEffect::Dispel, strength)) => Some(SpellType::Dispel {
                    strength,
                    cost: def.cost.max(1),
                    all: def.battle_target() != def.target,
                }),
                Some((CounterEffect::CounterMagic, _)) => Some(SpellType::CounterMagic),
                _ => None,
            },
            Effect::Slay {
                realm,
                modifier,
                types,
                only,
                below,
                mana_per_step,
                undead_modifier,
                fantastic_modifier,
            } => Some(SpellType::Slay {
                realm: *realm,
                modifier: *modifier,
                types: types.clone(),
                only: *only,
                below: *below,
                mana_per_step: *mana_per_step,
                undead_modifier: *undead_modifier,
                fantastic_modifier: *fantastic_modifier,
                all: all_enemies,
            }),
            Effect::Custom { name, .. } if name == BATTLEFIELD => {
                Field::of(def).map(SpellType::Field)
            }
            Effect::Custom { name, .. } if name == BATTLE_EFFECT => {
                BattleEffect::of(def).and_then(|e| e.kind(def))
            }
            Effect::Custom { name, .. } if name == UNIT_EFFECT => match UnitEffect::of(def) {
                Some(UnitEffect::ChaosChannels) => Some(SpellType::Channel),
                Some(UnitEffect::WarpCreature) => Some(SpellType::Warp {
                    save: def.save.clone(),
                }),
                _ => None,
            },
            Effect::Custom { name, args } if name == RECALL => {
                match args.first().map(String::as_str) {
                    Some(RECALL_ANYONE) => Some(SpellType::Recall { anyone: true }),
                    Some(RECALL_HERO) => Some(SpellType::Recall { anyone: false }),
                    _ => None,
                }
            }
            Effect::Custom { name, args } if name == WALL => {
                match args.first().map(String::as_str) {
                    Some("stone") => Some(SpellType::CityWall(CityWall::Stone)),
                    Some("fire") => Some(SpellType::CityWall(CityWall::Fire)),
                    Some("darkness") => Some(SpellType::CityWall(CityWall::Darkness)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// A spell only a unit casts, by an ability or a charge: no wizard knows or casts it (Install Trap).
    pub fn unit_only(&self) -> bool {
        matches!(
            self,
            SpellType::InstallTrap
                | SpellType::Bud(_)
                | SpellType::SappingWall
                | SpellType::BigRedButton
                | SpellType::TacticalRetreat
        )
    }

    /// Whether extra mana makes the spell stronger.
    pub fn takes_extra_mana(&self, rules: &f4x_def::rules::BattleRules) -> bool {
        match self {
            SpellType::Damage { traits, .. } => traits.mana_per_point > 0,
            SpellType::Slay { mana_per_step, .. } => *mana_per_step > 0,
            SpellType::Dispel { .. } => true,
            SpellType::CounterMagic => rules.counter_magic_pool.is_none(),
            SpellType::LifeDrain => rules.spells.life_drain_mana_per_penalty > 0,
            _ => false,
        }
    }
}

/// A spell the wizard could cast in the battle, for a menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BattleSpell {
    pub spell: SpellId,
    /// Casting skill it costs at least.
    pub cost: i32,
    /// More mana can be put in to make it stronger.
    pub takes_extra_mana: bool,
    /// What it must be aimed at.
    pub target: SpellTarget,
    /// Whether the wizard can cast it now (skill, reserve, and the one spell a turn).
    pub castable: bool,
}

/// What a damage spell would do to a unit (see `World::preview_spell_damage`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageOdds {
    /// Hit points taken on average.
    pub mean: f32,
    /// The share of tries in which the unit is destroyed.
    pub kill_chance: f32,
}

/// A spell the wizard may cast now, with where it may be aimed and how much mana may go in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegalCast {
    pub spell: SpellId,
    /// Every aim the spell accepts: `None` for a spell with no target, a unit, or a square.
    pub aims: Vec<SpellAim>,
    /// The mana the spell takes at least (its cost) and at most (what the wizard can afford).
    /// They are equal for a spell that takes no extra mana. Any amount between is legal; `0`
    /// asks for the least.
    pub least_mana: u32,
    pub most_mana: u32,
}

/// The hook of the battle spells that act in a way of their own.
pub const BATTLE_EFFECT: &str = "battle_effect";

f4x_def::effect_enum! {
    /// What a spell with the `battle_effect` hook does in a battle: the argument of the hook
    /// (`Custom(name: "battle_effect", args: ["earth_to_mud"])`).
    pub enum BattleEffect in BATTLE_EFFECT;
    CallChaos = "call_chaos",
    Animate = "animate",
    Raise = "raise",
    WarpWood = "warp_wood",
    EarthToMud = "earth_to_mud",
    CracksCall = "cracks_call",
    InstallTrap = "install_trap",
    Bud = "bud",
    SappingWall = "sapping_wall",
    BigRedButton = "big_red_button",
    TacticalRetreat = "tactical_retreat",
    Vortex = "vortex",
    Disrupt = "disrupt",
    LifeDrain = "life_drain",
    WaveOfDespair = "wave_of_despair",
    Apocalypse = "apocalypse",
}

impl BattleEffect {
    /// The effect a spell's definition gives, if it has the hook.
    pub fn of(def: &SpellDef) -> Option<BattleEffect> {
        BattleEffect::named(def.hook_args(BATTLE_EFFECT)?.first()?)
    }

    /// What the effect does; a bud names the unit it makes in the second argument of the hook.
    pub fn kind(self, def: &SpellDef) -> Option<SpellType> {
        Some(match self {
            BattleEffect::Bud => {
                let num = def.hook_args(BATTLE_EFFECT)?.get(1)?.parse().ok()?;
                SpellType::Bud(UnitId::new(num))
            }
            other => other.plain_kind(),
        })
    }

    fn plain_kind(self) -> SpellType {
        match self {
            BattleEffect::CallChaos => SpellType::CallChaos,
            BattleEffect::Animate => SpellType::Animate,
            BattleEffect::Raise => SpellType::Raise,
            BattleEffect::WarpWood => SpellType::WarpWood,
            BattleEffect::EarthToMud => SpellType::EarthToMud,
            BattleEffect::CracksCall => SpellType::CracksCall,
            BattleEffect::InstallTrap => SpellType::InstallTrap,
            BattleEffect::Vortex => SpellType::Vortex,
            BattleEffect::Disrupt => SpellType::Disrupt,
            BattleEffect::SappingWall => SpellType::SappingWall,
            BattleEffect::BigRedButton => SpellType::BigRedButton,
            BattleEffect::TacticalRetreat => SpellType::TacticalRetreat,
            BattleEffect::LifeDrain => SpellType::LifeDrain,
            BattleEffect::WaveOfDespair => SpellType::WaveOfDespair,
            BattleEffect::Apocalypse => SpellType::Apocalypse,
            BattleEffect::Bud => unreachable!("a bud names its unit"),
        }
    }
}

/// Whether the spell may be thrown at the unit: `only_against` of its definition names the realms
/// of the creatures it may, none for any unit.
pub fn may_be_thrown_at(def: &SpellDef, unit: &crate::unit::BattleUnit) -> bool {
    def.only_against.is_empty() || unit.realm.is_some_and(|r| def.only_against.contains(&r))
}

/// Whether a slaying spell of this kind can destroy the unit.
pub fn slay_allows(only: SlayOnly, unit: &crate::unit::BattleUnit) -> bool {
    match only {
        SlayOnly::Any => true,
        SlayOnly::Fantastic => unit.is_fantastic(),
        SlayOnly::ChaosOrDeath => matches!(unit.realm, Some(Realm::Chaos | Realm::Death)),
    }
}
