//! The effects of global enchantments (`global_effect` hook).

pub const GLOBAL_EFFECT: &str = "global_effect";

pub fn charm_of_life_hits(hits: i32, percent: i32) -> i32 {
    hits + (hits.saturating_mul(percent) / 100).max(1)
}

crate::effect_enum! {
    pub enum GlobalEffect in GLOBAL_EFFECT;
    NatureAwareness = "nature_awareness",
    HerbMastery = "herb_mastery",
    NaturesWrath = "natures_wrath",
    WindMastery = "wind_mastery",
    AuraOfMajesty = "aura_of_majesty",
    SuppressMagic = "suppress_magic",
    TimeStop = "time_stop",
    MeteorStorm = "meteor_storm",
    GreatWasting = "great_wasting",
    ChaosSurge = "chaos_surge",
    DoomMastery = "doom_mastery",
    Armageddon = "armageddon",
    JustCause = "just_cause",
    PlanarSeal = "planar_seal",
    HolyArms = "holy_arms",
    LifeForce = "life_force",
    Tranquility = "tranquility",
    Crusade = "crusade",
    CharmOfLife = "charm_of_life",
    ZombieMastery = "zombie_mastery",
    EternalNight = "eternal_night",
    EvilOmens = "evil_omens",
    DetectMagic = "detect_magic",
    Awareness = "awareness",
    Enlightenment = "enlightenment",
    Doomsday = "doomsday",
    RootsOfGenesis = "roots_of_genesis",
    RuneArray = "rune_array",
    AetherBinding = "aether_binding",
    SeismicMastery = "seismic_mastery",
    FairyRing = "fairy_ring",
    PowerLink = "power_link",
    DivineOrder = "divine_order",
    BuildingTree = "building_tree",
    Clairvoyance = "clairvoyance",
}
