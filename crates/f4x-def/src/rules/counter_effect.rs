//! What a `counter_effect` spell does against other spells.

use super::SpellDef;

pub const COUNTER_EFFECT: &str = "counter_effect";

crate::effect_enum! {
    pub enum CounterEffect in COUNTER_EFFECT;
    Dispel = "dispel",
    Disjunction = "disjunction",
    SpellBinding = "spell_binding",
    CounterMagic = "counter_magic",
}

impl CounterEffect {
    pub fn of(def: &SpellDef) -> Option<(CounterEffect, u32)> {
        let args = def.hook_args(COUNTER_EFFECT)?;
        let effect = CounterEffect::named(args.first()?)?;
        let number = args.iter().find_map(|a| a.parse().ok()).unwrap_or(0);
        Some((effect, number))
    }

    pub fn takes_extra_mana(self) -> bool {
        !matches!(self, CounterEffect::CounterMagic)
    }
}
