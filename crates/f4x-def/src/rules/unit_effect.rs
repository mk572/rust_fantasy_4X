//! The effects of unit spells (`unit_effect` hook).

use super::SpellDef;

pub const UNIT_EFFECT: &str = "unit_effect";

crate::effect_enum! {
    pub enum UnitEffect in UNIT_EFFECT;
    SpellLock = "spell_lock",
    BlackChannels = "black_channels",
    Berserk = "berserk",
    Invulnerability = "invulnerability",
    BlackSleep = "black_sleep",
    Holds = "holds",
    Web = "web",
    NaturesCures = "natures_cures",
    Lycanthropy = "lycanthropy",
    ChaosChannels = "chaos_channels",
    BlackWind = "black_wind",
    Stasis = "stasis",
    WarpCreature = "warp_creature",
    Possession = "possession",
    CreatureBinding = "creature_binding",
    Sanctify = "sanctify",
    LandLinking = "land_linking",
    FocusMagic = "focus_magic",
    BloodLust = "blood_lust",
    MysticSurge = "mystic_surge",
    HolyArmor = "holy_armor",
    ShadowStrike = "shadow_strike",
    BlazeOfGlory = "blaze_of_glory",
    LuckyStar = "lucky_star",
    Jinx = "jinx",
    Confusion = "confusion",
    // Strikes as with Blood Lust, at heroes too, and stays alive.
    Frenzy = "frenzy",
}

impl UnitEffect {
    pub fn of(def: &SpellDef) -> Option<UnitEffect> {
        def.hook_args(UNIT_EFFECT)?
            .iter()
            .find_map(|a| UnitEffect::named(a))
    }

    fn bit(self) -> u32 {
        1 << (self as u32)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct UnitEffects(u32);

impl UnitEffects {
    pub const NONE: UnitEffects = UnitEffects(0);

    pub fn of(def: &SpellDef) -> UnitEffects {
        let mut set = UnitEffects::NONE;
        for name in def.hook_args(UNIT_EFFECT).unwrap_or_default() {
            if let Some(e) = UnitEffect::named(name) {
                set.insert(e);
            }
        }
        set
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn covers(self, other: UnitEffects) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn insert(&mut self, effect: UnitEffect) {
        self.0 |= effect.bit();
    }

    pub fn union(&mut self, other: UnitEffects) {
        self.0 |= other.0;
    }

    pub fn contains(self, effect: UnitEffect) -> bool {
        self.0 & effect.bit() != 0
    }
}
