//! What a spell does in a battle, read from its definition.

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CityWall {
    Stone,
    Fire,
    Darkness,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SpellType {
    Composite,
    AetherSurge,
    WhisperingEcho,
    ConjuringPact,
    Rust,
    IceComet,
    Damage {
        strength: i32,
        types: DamageTypes,
        traits: DamageTraits,
        all: bool,
    },
    Heal {
        points: i32,
        over: bool,
        all: bool,
        except: Option<Realm>,
    },
    Summon(UnitId),
    Enchant {
        mods: Vec<Modifier>,
        grants: Vec<Ability>,
        save: Option<SpellSave>,
    },
    Dispel {
        strength: u32,
        cost: u32,
        all: bool,
    },
    CounterMagic,
    Slay {
        realm: Realm,
        modifier: i32,
        types: Vec<DamageType>,
        only: SlayOnly,
        below: Option<i32>,
        mana_per_step: u32,
        undead_modifier: i32,
        fantastic_modifier: i32,
        all: bool,
    },
    Field(Field),
    CallChaos,
    WaveOfDespair,
    Apocalypse,
    Animate,
    Raise,
    WarpWood,
    Recall {
        anyone: bool,
    },
    Vortex,
    EarthToMud,
    CracksCall,
    InstallTrap,
    Bud(UnitId),
    /// Rocks where a unit of the caster stands; it steps aside.
    Rocks,
    /// Water under the target and around it.
    Puddle,
    /// Random damage that nothing blocks to the target and every unit next to it.
    Shrapnel,
    /// The unit moves at once to any square until its turn ends.
    Teleport,
    Stasis,
    Disrupt,
    TacticalRetreat,
    /// A unit the wizard takes out of the battle, whole again if it is won.
    TacticalRecall,
    BigRedButton,
    SappingWall,
    CityWall(CityWall),
    LifeDrain,
    Turn {
        bind: bool,
        save: Option<SpellSave>,
    },
    Channel,
    Warp {
        save: Option<SpellSave>,
    },
}

impl SpellType {
    pub fn of(spell: SpellId, def: &SpellDef) -> Option<SpellType> {
        if !def.contexts.contains(&CastContext::Battle) {
            return None;
        }
        if !def.casts.is_empty() {
            return Some(SpellType::Composite);
        }
        if UnitEffect::Stasis.is_in(def) {
            return Some(SpellType::Stasis);
        }
        if let [r] = def.effects.as_slice() {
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
        if matches!(def.target, SpellTarget::OwnUnit | SpellTarget::EnemyUnit)
            && def.duration != Duration::Instant
        {
            let mut mods = Vec::new();
            let mut grants = Vec::new();
            for r in &def.effects {
                if r.condition.is_of_cast() || matches!(r.condition, Condition::KindIs(_)) {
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
                    // Read from the row as the numbers are worked out (`Stats::enchanted`).
                    Effect::RevokeAbility(_) => {}
                    Effect::Custom { name, .. } if name == HEROISM => {}
                    Effect::Custom { name, .. } if name == UNIT_EFFECT => {}
                    _ => return None,
                }
            }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BattleSpell {
    pub spell: SpellId,
    pub cost: i32,
    pub takes_extra_mana: bool,
    pub target: SpellTarget,
    pub castable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageOdds {
    pub mean: f32,
    pub kill_chance: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegalCast {
    pub spell: SpellId,
    pub aims: Vec<SpellAim>,
    pub least_mana: u32,
    pub most_mana: u32,
}

pub const BATTLE_EFFECT: &str = "battle_effect";

f4x_def::effect_enum! {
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
    TacticalRecall = "tactical_recall",
    Vortex = "vortex",
    Disrupt = "disrupt",
    LifeDrain = "life_drain",
    WaveOfDespair = "wave_of_despair",
    Apocalypse = "apocalypse",
    Rust = "rust",
    IceComet = "ice_comet",
    AetherSurge = "aether_surge",
    WhisperingEcho = "whispering_echo",
    ConjuringPact = "conjuring_pact",
    Rocks = "rocks",
    Puddle = "puddle",
    Shrapnel = "shrapnel",
    Teleport = "teleport",
}

impl BattleEffect {
    pub fn of(def: &SpellDef) -> Option<BattleEffect> {
        BattleEffect::named(def.hook_args(BATTLE_EFFECT)?.first()?)
    }

    pub fn kind(self, def: &SpellDef) -> Option<SpellType> {
        Some(match self {
            BattleEffect::Bud => {
                let num = def.hook_args(BATTLE_EFFECT)?.get(1)?.parse().ok()?;
                SpellType::Bud(UnitId::new(num))
            }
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
            BattleEffect::TacticalRecall => SpellType::TacticalRecall,
            BattleEffect::LifeDrain => SpellType::LifeDrain,
            BattleEffect::WaveOfDespair => SpellType::WaveOfDespair,
            BattleEffect::Apocalypse => SpellType::Apocalypse,
            BattleEffect::Rust => SpellType::Rust,
            BattleEffect::IceComet => SpellType::IceComet,
            BattleEffect::AetherSurge => SpellType::AetherSurge,
            BattleEffect::WhisperingEcho => SpellType::WhisperingEcho,
            BattleEffect::ConjuringPact => SpellType::ConjuringPact,
            BattleEffect::Rocks => SpellType::Rocks,
            BattleEffect::Puddle => SpellType::Puddle,
            BattleEffect::Shrapnel => SpellType::Shrapnel,
            BattleEffect::Teleport => SpellType::Teleport,
        })
    }
}

pub fn may_be_thrown_at(def: &SpellDef, unit: &crate::unit::BattleUnit) -> bool {
    def.only_against.is_empty() || unit.realm.is_some_and(|r| def.only_against.contains(&r))
}

pub fn slay_allows(only: SlayOnly, unit: &crate::unit::BattleUnit) -> bool {
    match only {
        SlayOnly::Any => true,
        SlayOnly::Fantastic => unit.is_fantastic(),
        SlayOnly::ChaosOrDeath => matches!(unit.realm, Some(Realm::Chaos | Realm::Death)),
    }
}
