//! The number groups of `battle.ron`.

use serde::{Deserialize, Serialize};

use crate::half_int::HalfInt;
use crate::rules::mutation::Mutation;
use crate::rules::{Ability, SpellId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ToHitRules {
    pub range_penalty_squares: u32,
    /// What each such stretch of the distance takes.
    pub range_penalty: i32,
    pub long_range_most_penalty: i32,
    pub invisibility_penalty_per_square: i32,
    pub blur_penalty: i32,
    pub blur_miss_percent: i32,
    pub blur_invisible_miss_percent: i32,
    pub magic_weapon_bonus: i32,
    pub eldritch_block_penalty: i32,
    /// The penalty of distance as one step and a growth, in place of `range_penalty_squares`.
    #[serde(default)]
    pub far: Option<FarShot>,
    /// Heroes shoot without a penalty for the distance.
    #[serde(default)]
    pub heroes_ignore_distance: bool,
}

/// From so many squares on a shot loses `first`, and `more` for each further square.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FarShot {
    pub from: u32,
    pub first: i32,
    pub more: i32,
}

impl ToHitRules {
    pub fn range_penalty(&self, distance: u32, long_range: bool) -> i32 {
        let p = match self.far {
            Some(far) => distance
                .checked_sub(far.from)
                .map_or(0, |beyond| far.first + beyond as i32 * far.more),
            None => {
                distance
                    .checked_div(self.range_penalty_squares)
                    .unwrap_or(0) as i32
                    * self.range_penalty
            }
        };
        if long_range {
            p.min(self.long_range_most_penalty)
        } else {
            p
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct LuckyRules {
    pub to_hit: i32,
    pub to_block: i32,
    pub resistance: i32,
    pub attacker_to_hit: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub struct StatBonus {
    pub melee: i32,
    pub ranged: i32,
    pub defense: i32,
    pub resistance: i32,
    pub to_hit: i32,
    pub to_block: i32,
    /// To the thrown weapon of a unit that draws no bow.
    pub thrown: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct LightningRules {
    pub least_bolts: u32,
    pub most_bolts: u32,
    pub one_in: u32,
    pub tries: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FortressLightningRules {
    pub base: i32,
    pub skill_divisor: i32,
    pub divide: i32,
    pub most: i32,
    pub turns_base: u32,
    pub turns_skill_divisor: u32,
    /// What a computer wizard's bolt has of it, by the rank of the level; a higher rank has the last one's.
    #[serde(default)]
    pub computer_percent: Vec<i32>,
}

impl FortressLightningRules {
    pub fn strength(&self, skill: i32, computer: Option<u32>) -> i32 {
        let percent = computer
            .and_then(|rank| {
                self.computer_percent
                    .get(rank as usize)
                    .or(self.computer_percent.last())
            })
            .copied()
            .unwrap_or(100);
        let plain = self.base + skill / self.skill_divisor.max(1);
        (plain * percent / 100 / self.divide.max(1)).min(self.most)
    }

    pub fn turns_for(&self, skill: i32, percent: Option<u32>) -> u32 {
        let turns = self.turns(skill);
        percent.map_or(turns, |p| turns * p / 100)
    }

    pub fn turns(&self, skill: i32) -> u32 {
        self.turns_base + skill.max(0) as u32 / self.turns_skill_divisor.max(1)
    }
}

/// What Death Reckoning does to the other side each turn: damage to the units that are not proof
/// against death, from which they rise as the dead, and a chance of a curse for those not proof
/// against magic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReckoningRules {
    pub least_damage: i32,
    pub most_damage: i32,
    pub curse_percent: i32,
    /// The curse of a hero or a regular unit, and that of a fantastic creature.
    pub unit_curse: crate::rules::SpellId,
    pub creature_curse: crate::rules::SpellId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct FieldRules {
    pub light_and_darkness: i32,
    pub warp_reality: StatBonus,
    pub black_prayer: StatBonus,
    pub prayer: StatBonus,
    pub high_prayer: StatBonus,
    /// What a Prayer adds on a side that has a High Prayer as well.
    #[serde(default)]
    pub prayer_with_high_prayer: StatBonus,
    /// What Darkness adds to a creature of death while a wizard keeps Eternal Night.
    #[serde(default)]
    pub eternal_darkness: StatBonus,
    /// A creature born of death that was made one of another realm still gains from Darkness.
    #[serde(default)]
    pub darkness_knows_its_own: bool,
    /// What Just Cause gives the regular units of its wizard's side while a hero of it stands.
    #[serde(default)]
    pub just_cause: StatBonus,
    pub metal_fires: StatBonus,
    pub blazing_march: StatBonus,
    pub leadership_ranged_percent: i32,
    pub call_lightning: LightningRules,
    pub lightning_storm: LightningRules,
    pub lightning_storm_strength: i32,
    pub rally_resistance: i32,
    /// To the melee of normal units; bodiless and summoned ones get it for each of the two, and to the defense.
    pub breakthrough_melee: i32,
    pub swiftness: SwiftnessRules,
    pub temporal_twist: TwistRules,
    pub hurricane: HurricaneRules,
    pub freezing_rain: RainRules,
    #[serde(default)]
    pub snowstorm: SnowstormRules,
    #[serde(default)]
    pub fortress_lightning: Option<FortressLightningRules>,
    #[serde(default)]
    pub death_reckoning: Option<ReckoningRules>,
    pub wrack_modifier: i32,
    pub gate_of_hades_modifier: i32,
    pub gate_of_hades_damage: i32,
    pub supreme_light: SupremeLight,
    pub wrack_damage: i32,
    pub terror_modifier: i32,
    pub terror_to_hit: i32,
    pub entangle_moves: HalfInt,
    pub entangle_fliers: bool,
    /// What Lucky Star gives every unit of its side, once.
    #[serde(default)]
    pub lucky_star: StatBonus,
    /// What a jinxed unit takes from the normal units of its side, once.
    #[serde(default)]
    pub jinx: StatBonus,
    #[serde(default)]
    pub plague: StatBonus,
    /// Gloom: percent points to block for the other side.
    #[serde(default)]
    pub gloom_block_percent: i32,
    #[serde(default)]
    pub rust: RustRules,
    /// Turns the frost of a spell holds the units it reaches.
    #[serde(default)]
    pub freeze_turns: u32,
    #[serde(default)]
    pub echo_modifier: i32,
    pub echo_confusion_modifier: i32,
    pub comet_strength: i32,
    #[serde(default)]
    pub tabula_rasa_percent: u32,
    #[serde(default)]
    pub surge_mana: i32,
    #[serde(default)]
    pub surge_regain: i32,
    #[serde(default)]
    pub surge_recharge: Option<SurgeRecharge>,
}

/// An aether surge also gives a surged caster back a charge of one spell that takes long to come back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurgeRecharge {
    /// Only a spell that recharges in more turns than this.
    pub slower_than: u32,
    pub every: u32,
}

/// Beat of Swiftness: the moves its side gains (more for a unit with no ranged attack) and the defense
/// every unit loses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SwiftnessRules {
    pub moves: HalfInt,
    pub melee_moves: HalfInt,
    pub defense_percent: i32,
}

/// Temporal Twist: the moves the other side loses each turn, a creature more, never below `least_moves`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct TwistRules {
    pub moves: HalfInt,
    pub creature_moves: HalfInt,
    pub least_moves: HalfInt,
}

/// Hurricane: the to-hit of shots and breath, and the part of their moves ships keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct HurricaneRules {
    pub shot_to_hit: i32,
    pub breath_to_hit: i32,
    pub sailing_moves_percent: i32,
    /// Two of them, one of each side; without it the second adds nothing.
    #[serde(default)]
    pub both: Option<TwoHurricanes>,
}

/// What the second hurricane adds, in percent points of to-hit, and the part of their moves ships keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TwoHurricanes {
    pub shot_percent: i32,
    pub breath_percent: i32,
    pub sailing_moves_percent: i32,
}

/// Snowstorm, which both sides suffer: the to-hit of shots, thrown weapons and breath, and the turns the other side's
/// units freeze as it begins. Fliers with a body come down and can freeze, but for these units.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SnowstormRules {
    pub shot_to_hit: i32,
    pub breath_to_hit: i32,
    pub freeze_turns: u32,
    #[serde(default)]
    pub spares: Vec<crate::rules::UnitId>,
}

/// Freezing Rain: the cold blow on each unit of the other side and the chance it is frozen for its turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct RainRules {
    pub strength: i32,
    pub to_hit: i32,
    pub freeze_percent: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct TouchRules {
    pub dispel_evil_modifier: i32,
    pub dispel_evil_undead_modifier: i32,
    pub given_stoning_touch_penalty: i32,
    pub given_death_touch_penalty: i32,
    /// A life steal given by an item is at least this hard to resist.
    #[serde(default)]
    pub given_life_steal_penalty: i32,
    pub given_doom_percent: i32,
    pub exorcise_modifier: i32,
    pub exorcise_undead_modifier: i32,
    #[serde(default)]
    pub exorcise_by_level: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct WarpCreatureRules {
    pub attack_percent: i32,
    pub defense_percent: i32,
    pub resistance: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct CallChaosRules {
    pub healing: i32,
    pub fire_bolt_strength: i32,
    pub disintegrate_below: i32,
    pub warp: SpellId,
    /// Cast at `fire_bolt_strength`.
    pub fire_bolt: SpellId,
    pub strikes: [SpellId; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupremeLight {
    pub melee: i32,
    pub ranged: i32,
    pub resistance_per_defense: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Apocalypse {
    pub exaltation: i32,
    pub warp_modifier: i32,
    pub disintegrate_modifier: i32,
    pub warp: SpellId,
    pub strikes: [SpellId; 3],
    pub confusion: SpellId,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MysticSurge {
    pub to_block: i32,
    pub again_percent: u32,
    pub outcomes: u32,
    pub pool: Vec<SpellId>,
    /// Drawn like the spells of `pool`, by the numbers after theirs.
    #[serde(default)]
    pub gifts: Vec<SurgeGift>,
    #[serde(default)]
    pub arms_become: Option<ArmsBecome>,
    /// The unit can still be healed in the battle.
    #[serde(default)]
    pub healable: bool,
}

impl MysticSurge {
    /// Every spell it can lay on a unit.
    pub fn spells(&self) -> Vec<SpellId> {
        let kept = self.gifts.iter().filter_map(|gift| match gift {
            SurgeGift::Enchant { spell, .. } => Some(*spell),
            _ => None,
        });
        let arms = self.arms_become.map(|a| a.spell);
        self.pool.iter().copied().chain(kept).chain(arms).collect()
    }
}

/// What a surge can give beside the enchantments of its battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum SurgeGift {
    /// Weapons of this quality, for good.
    Weapons(u8),
    /// The ability of a fine armor, for good.
    Armor(Ability),
    /// A change of Chaos Channels, for good.
    Change(Mutation),
    /// An enchantment that stays after the battle.
    Enchant { spell: SpellId, heroes: bool },
    /// Less resistance in this battle, this often.
    WarpResistance { percent: u32 },
    /// What Animate Dead gives those it raises, in this battle.
    Animated,
}

/// Weapons of this quality and this armor together are the work of a spell, which the unit then bears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArmsBecome {
    pub weapons: u8,
    pub armor: Ability,
    pub spell: SpellId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaveOfDespair {
    pub pool: i32,
    pub crowd: i32,
    pub less: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct BattleSpellRules {
    pub life_drain_mana_per_penalty: u32,
    pub wave_of_despair: WaveOfDespair,
    pub apocalypse: Apocalypse,
    pub mystic_surge: MysticSurge,
    pub life_drain_mana_per_point: i32,
    pub mud_radius: i32,
    pub raise_dead_figures_percent: u32,
    pub warp_creature: WarpCreatureRules,
    pub call_chaos: CallChaosRules,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct FleeRules {
    pub loss_percent: u32,
    pub hero_loss_percent: u32,
    #[serde(default)]
    pub by_speed: Option<[u32; 4]>,
}

impl FleeRules {
    pub fn percent(&self, hero: bool) -> u32 {
        if hero {
            self.hero_loss_percent
        } else {
            self.loss_percent
        }
    }

    pub fn loss(&self, hero: bool, moves: i32, fastest: i32) -> u32 {
        match self.by_speed {
            Some(table) => Self::by_difference(table, moves - fastest),
            None => self.percent(hero),
        }
    }

    pub fn by_difference(table: [u32; 4], difference: i32) -> u32 {
        match difference {
            ..=-2 => 100,
            -1..=2 => table[(difference + 1) as usize],
            _ => 100 / (2 + difference as u32),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct MovementRules {
    pub open: HalfInt,
    pub rough: HalfInt,
    pub road: HalfInt,
    pub scenery_extra: HalfInt,
    pub sail: HalfInt,
    pub flying: HalfInt,
    pub teleport: HalfInt,
    pub mud: HalfInt,
    pub jump: HalfInt,
    pub diagonal_extra: HalfInt,
    /// What a step into such ground takes a unit that does not know it (a forester knows woods, a mountaineer
    /// rocks, one that walks on water the rest); `rough` and `scenery_extra` where none is set.
    #[serde(default)]
    pub woods: Option<HalfInt>,
    #[serde(default)]
    pub rocks: Option<HalfInt>,
    #[serde(default)]
    pub swamp: Option<HalfInt>,
    #[serde(default)]
    pub river: Option<HalfInt>,
}

/// The two saves against rust: the first costs the fine weapons, the second the edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RustRules {
    pub first_modifier: i32,
    pub second_modifier: i32,
    pub attack: i32,
}
