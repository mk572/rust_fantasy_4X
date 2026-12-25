//! Conditions, targets and effects, run through an [`EffectHost`].

use crate::rules::{Ability, UnitId};
use rand::Rng;

use super::damage_type::DamageTypes;
use super::effects::{Effect, EffectRule, TargetSel, Trigger};
use super::stats::{Modifier, Source, Stat};
use crate::map::Position;
use crate::player::PlayerId;
pub use f4x_def::rules::facts::{eval, Facts};
use f4x_def::rules::realm::Realm;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Target {
    Unit(#[serde(with = "crate::world::stable_ref::one")] hecs::Entity),
    City(#[serde(with = "crate::world::stable_ref::one")] hecs::Entity),
    CityRealm(
        #[serde(with = "crate::world::stable_ref::one")] hecs::Entity,
        crate::rules::Realm,
    ),
    Tile(Position),
    Player(PlayerId),
    Hero(usize),
    UnitAt(
        #[serde(with = "crate::world::stable_ref::one")] hecs::Entity,
        Position,
    ),
    HeroAt(usize, Position),
    Spell(#[serde(with = "crate::world::stable_ref::one")] hecs::Entity),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Context {
    pub this: Target,
    pub owner: PlayerId,
    pub chosen: Option<Target>,
    pub source: Source,
}

pub trait EffectHost {
    fn facts(&self, who: Target) -> Facts;
    fn position(&self, who: Target) -> Option<Position>;
    fn owner_of(&self, who: Target) -> Option<PlayerId>;
    fn units(&self) -> Vec<hecs::Entity>;
    fn units_at(&self, pos: Position) -> Vec<hecs::Entity> {
        self.units()
            .into_iter()
            .filter(|&u| self.position(Target::Unit(u)) == Some(pos))
            .collect()
    }
    fn city_at(&self, pos: Position) -> Option<hecs::Entity>;
    fn stat(&self, who: Target, stat: Stat) -> i32;
    fn resistance_against(&self, who: Target, _realm: Option<Realm>) -> i32 {
        self.stat(who, Stat::Resistance)
    }
    fn protected_from(&self, _who: Target, _realm: Option<Realm>) -> bool {
        false
    }
    fn immune_to(&self, _who: Target, _types: DamageTypes) -> bool {
        false
    }

    fn add_modifier(&mut self, who: Target, modifier: Modifier);
    fn grant_ability(&mut self, who: Target, ability: Ability);
    fn damage(&mut self, who: Target, amount: i32, types: DamageTypes) -> i32;
    fn strike(
        &mut self,
        who: Target,
        strength: i32,
        types: DamageTypes,
        _realm: Option<Realm>,
        _traits: &crate::rules::effects::DamageTraits,
    ) -> i32 {
        self.damage(who, strength, types)
    }
    fn heal(&mut self, who: Target, amount: i32) -> i32;
    fn summon(&mut self, owner: PlayerId, at: Position, unit: UnitId, count: u8);
    fn custom(&mut self, hook: &str, args: &[String], who: Target, ctx: &Context);
    fn resistance_failure(&mut self, resistance: i32, modifier: i32) -> i32;
    fn rng(&mut self) -> &mut dyn Rng;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Modified {
        who: Target,
        stat: Stat,
    },
    AbilityGranted {
        who: Target,
        ability: Ability,
    },
    Damaged {
        who: Target,
        amount: i32,
        types: DamageTypes,
    },
    Resisted {
        who: Target,
    },
    Immune {
        who: Target,
    },
    Healed {
        who: Target,
        amount: i32,
    },
    Summoned {
        unit: UnitId,
        count: u8,
    },
    Custom {
        hook: String,
    },
}

pub fn resolve_targets(sel: TargetSel, ctx: &Context, host: &dyn EffectHost) -> Vec<Target> {
    let here = host.position(ctx.this);
    let units = || host.units().into_iter();
    match sel {
        TargetSel::This => vec![ctx.this],
        TargetSel::Owner => vec![Target::Player(ctx.owner)],
        TargetSel::AllOwnUnits => units()
            .map(Target::Unit)
            .filter(|t| host.owner_of(*t) == Some(ctx.owner))
            .collect(),
        TargetSel::AllEnemyUnits | TargetSel::AllOtherUnits => units()
            .map(Target::Unit)
            .filter(|t| host.owner_of(*t).is_some_and(|o| o != ctx.owner))
            .collect(),
        TargetSel::Tile => here.map(Target::Tile).into_iter().collect(),
        TargetSel::Chosen => ctx.chosen.into_iter().collect(),
        TargetSel::UnitsOnChosenSquare => match ctx.chosen.and_then(|t| tile_of(t, host)) {
            Some(p) => host.units_at(p).into_iter().map(Target::Unit).collect(),
            None => Vec::new(),
        },
        // Standing effects alone (`Economy::city_modifiers`); nothing is cast on them.
        TargetSel::AllOwnCities | TargetSel::AllEnemyCities => Vec::new(),
    }
}

fn tile_of(who: Target, host: &dyn EffectHost) -> Option<Position> {
    match who {
        Target::Tile(p) => Some(p),
        _ => host.position(who),
    }
}

fn run_effect(
    effect: &Effect,
    who: Target,
    ctx: &Context,
    host: &mut dyn EffectHost,
    out: &mut Vec<Outcome>,
) {
    match effect {
        Effect::Modify {
            stat,
            op,
            value,
            types,
        } => {
            host.add_modifier(
                who,
                Modifier::amount(*stat, *op, *value, ctx.source).of_types(*types),
            );
            out.push(Outcome::Modified { who, stat: *stat });
        }
        // A battle enchantment's alone; nothing outside a battle takes an ability away.
        Effect::RevokeAbility(_) => {}
        Effect::GrantAbility(ability) => {
            let ability = *ability;
            host.grant_ability(who, ability);
            out.push(Outcome::AbilityGranted { who, ability });
        }
        Effect::Damage {
            amount,
            types,
            resistible,
            resist_modifier,
            traits,
        } => {
            let types = DamageTypes::of(types);
            let realm = types.realm_num().and_then(Realm::from_num);
            if host.immune_to(who, types) || host.protected_from(who, realm) {
                out.push(Outcome::Immune { who });
            } else if *resistible && {
                let resistance = host.resistance_against(who, realm);
                host.resistance_failure(resistance, *resist_modifier) == 0
            } {
                out.push(Outcome::Resisted { who });
            } else {
                let dealt = host.strike(who, *amount, types, realm, traits);
                out.push(Outcome::Damaged {
                    who,
                    amount: dealt,
                    types,
                });
            }
        }
        Effect::Heal(n) => {
            let healed = host.heal(who, *n);
            out.push(Outcome::Healed {
                who,
                amount: healed,
            });
        }
        Effect::Slay { .. } | Effect::Exalt(_) => {}
        Effect::Summon { unit, count } => {
            if let Some(at) = tile_of(who, host) {
                host.summon(ctx.owner, at, *unit, *count);
                out.push(Outcome::Summoned {
                    unit: *unit,
                    count: *count,
                });
            }
        }
        Effect::Custom { name: hook, args } => {
            host.custom(hook, args, who, ctx);
            out.push(Outcome::Custom { hook: hook.clone() });
        }
    }
}

pub fn run_rules(
    rules: &[EffectRule],
    when: Trigger,
    ctx: &Context,
    host: &mut dyn EffectHost,
) -> Vec<Outcome> {
    let mut out = Vec::new();
    for rule in rules.iter().filter(|r| r.when == when) {
        for who in resolve_targets(rule.target, ctx, host) {
            if eval(&rule.condition, &host.facts(who)) {
                run_effect(&rule.effect, who, ctx, host, &mut out);
            }
        }
    }
    out
}
