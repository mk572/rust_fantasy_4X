//! What a hero's abilities are, so the roster, the save, the data checks and `unit_abilities` read one
//! type, and what they do: one pure function per row of the table in `heroes-items-design.md` 2.3,
//! which the hero's own stats, the battlefield (Leadership, Prayermaster), fame and research call.

use serde::{Deserialize, Serialize};

use crate::half_int::HalfInt;
use crate::rules::stats::{ModOp, Modifier, Source, Stat};
use crate::rules::Ability;

/// How much of an ability a hero has: the plain one or the doubled ("super") one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum Tier {
    #[default]
    None,
    Normal,
    Super,
}

/// The abilities one hero type has in one wizard's game: rolled when the game starts and copied to
/// the unit when the hero is hired.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HeroAbilities {
    pub leadership: Tier,
    pub legendary: Tier,
    pub blademaster: Tier,
    pub armsmaster: Tier,
    pub constitution: Tier,
    pub might: Tier,
    pub arcane_power: Tier,
    pub prayermaster: Tier,
    pub agility: Tier,
    pub sage: Tier,
    /// The army abilities (Caster of Magic): ranged attacks, defence, fantastic creatures,
    /// movement and ammunition of the hero's side in battle.
    #[serde(default)]
    pub divine_barrier: Tier,
    #[serde(default)]
    pub soul_linker: Tier,
    #[serde(default)]
    pub guiding_beacon: Tier,
    #[serde(default)]
    pub logistics: Tier,
    #[serde(default)]
    pub supply_commander: Tier,
    /// More shots of its own, and mana regained by fighting in melee.
    #[serde(default)]
    pub capacity: Tier,
    #[serde(default)]
    pub battlemage: Tier,
    /// Power and casting skill the hero adds each turn.
    #[serde(default)]
    pub ritual_master: Tier,
    #[serde(default)]
    pub aether_master: Tier,
    /// Warlord's: missile ranged attack, Rampage, the Chosen of a realm, the masters of machines and
    /// elementals, cavalry charge, the Wards, Chaos Boon and Death Ascension (task 1045).
    #[serde(default)]
    pub powershot: Tier,
    #[serde(default)]
    pub rampage: Tier,
    #[serde(default)]
    pub chosen_of_gaia: Tier,
    #[serde(default)]
    pub chosen_of_aether: Tier,
    #[serde(default)]
    pub chosen_of_chaos: Tier,
    #[serde(default)]
    pub chosen_of_life: Tier,
    #[serde(default)]
    pub chosen_of_death: Tier,
    #[serde(default)]
    pub mechanical_master: Tier,
    #[serde(default)]
    pub elemental_master: Tier,
    #[serde(default)]
    pub irresistible_charge: Tier,
    #[serde(default)]
    pub righteous_ward: Tier,
    #[serde(default)]
    pub arcane_ward: Tier,
    #[serde(default)]
    pub chaos_boon: Tier,
    #[serde(default)]
    pub death_ascension: Tier,
    pub lucky: bool,
    pub charmed: bool,
    pub noble: bool,
    pub female: bool,
}

/// The ability names with a plain and a doubled form, as `heroes.ron` spells them.
const TIERED: &[&str] = &[
    "leadership",
    "legendary",
    "blademaster",
    "armsmaster",
    "constitution",
    "might",
    "arcane_power",
    "prayermaster",
    "agility",
    "sage",
    "divine_barrier",
    "soul_linker",
    "capacity",
    "battlemage",
    "ritual_master",
    "aether_master",
    "powershot",
    "rampage",
    "chosen_of_gaia",
    "chosen_of_aether",
    "chosen_of_chaos",
    "chosen_of_life",
    "chosen_of_death",
    "mechanical_master",
    "elemental_master",
    "irresistible_charge",
    "righteous_ward",
    "arcane_ward",
];

/// The ability names with a plain form only.
const SINGLE: &[&str] = &[
    "guiding_beacon",
    "logistics",
    "supply_commander",
    "chaos_boon",
    "death_ascension",
];

impl HeroAbilities {
    /// The abilities with these numbers (`abilities.ron`); a number that is not a hero
    /// ability is ignored (the data checks reject it, see [`Self::is_hero_ability`]).
    pub fn from_ids(ids: &[Ability]) -> Self {
        let mut out = Self::default();
        for id in ids {
            let n = id.num();
            for &name in TIERED.iter().chain(SINGLE) {
                let plain = tiered_number(name);
                if n == plain || (n == plain + 1 && !SINGLE.contains(&name)) {
                    if let Some(slot) = out.tier_mut(name) {
                        *slot = if n == plain {
                            Tier::Normal
                        } else {
                            Tier::Super
                        };
                    }
                }
            }
            match n {
                38 => out.lucky = true,
                94 => out.charmed = true,
                95 => out.noble = true,
                96 => out.female = true,
                _ => {}
            }
        }
        out
    }

    /// Gives the hero ability `id` once more: a new one, or the doubled form of one it has.
    /// False when it has all there is of it.
    pub fn grant(&mut self, id: Ability) -> bool {
        let n = id.num();
        for &name in TIERED.iter().chain(SINGLE) {
            if n != tiered_number(name) {
                continue;
            }
            let Some(tier) = self.tier_mut(name) else {
                continue;
            };
            let next = match *tier {
                Tier::None => Tier::Normal,
                Tier::Normal if !SINGLE.contains(&name) => Tier::Super,
                _ => return false,
            };
            *tier = next;
            return true;
        }
        let flag = match n {
            38 => &mut self.lucky,
            94 => &mut self.charmed,
            95 => &mut self.noble,
            _ => return false,
        };
        !std::mem::replace(flag, true)
    }

    /// Whether the number is one of the hero abilities [`Self::from_ids`] understands.
    pub fn is_hero_ability(id: Ability) -> bool {
        Self::from_ids(&[id]).ids() == [id]
    }

    /// The tier of one of the ten abilities that have one, by its plain name (`None` for a
    /// name that is not one of them).
    pub fn tier(&self, name: &str) -> Option<Tier> {
        let mut copy = *self;
        copy.tier_mut(name).map(|t| *t)
    }

    /// The same, to change.
    pub fn tier_mut(&mut self, name: &str) -> Option<&mut Tier> {
        Some(match name {
            "leadership" => &mut self.leadership,
            "legendary" => &mut self.legendary,
            "blademaster" => &mut self.blademaster,
            "armsmaster" => &mut self.armsmaster,
            "constitution" => &mut self.constitution,
            "might" => &mut self.might,
            "arcane_power" => &mut self.arcane_power,
            "prayermaster" => &mut self.prayermaster,
            "agility" => &mut self.agility,
            "sage" => &mut self.sage,
            "divine_barrier" => &mut self.divine_barrier,
            "soul_linker" => &mut self.soul_linker,
            "guiding_beacon" => &mut self.guiding_beacon,
            "logistics" => &mut self.logistics,
            "supply_commander" => &mut self.supply_commander,
            "capacity" => &mut self.capacity,
            "battlemage" => &mut self.battlemage,
            "ritual_master" => &mut self.ritual_master,
            "aether_master" => &mut self.aether_master,
            "powershot" => &mut self.powershot,
            "rampage" => &mut self.rampage,
            "chosen_of_gaia" => &mut self.chosen_of_gaia,
            "chosen_of_aether" => &mut self.chosen_of_aether,
            "chosen_of_chaos" => &mut self.chosen_of_chaos,
            "chosen_of_life" => &mut self.chosen_of_life,
            "chosen_of_death" => &mut self.chosen_of_death,
            "mechanical_master" => &mut self.mechanical_master,
            "elemental_master" => &mut self.elemental_master,
            "irresistible_charge" => &mut self.irresistible_charge,
            "righteous_ward" => &mut self.righteous_ward,
            "arcane_ward" => &mut self.arcane_ward,
            "chaos_boon" => &mut self.chaos_boon,
            "death_ascension" => &mut self.death_ascension,
            _ => return None,
        })
    }

    /// The abilities the unit has, as numbers (`abilities.ron`): what `unit_abilities` adds to
    /// the unit definition's own.
    pub fn ids(&self) -> Vec<Ability> {
        let mut out = Vec::new();
        for &name in TIERED.iter().chain(SINGLE) {
            let plain = tiered_number(name);
            match self.tier(name) {
                Some(Tier::Normal) => out.push(Ability::new(plain)),
                Some(Tier::Super) => out.push(Ability::new(plain + 1)),
                _ => {}
            }
        }
        for (on, number) in [
            (self.lucky, 38),
            (self.charmed, 94),
            (self.noble, 95),
            (self.female, 96),
        ] {
            if on {
                out.push(Ability::new(number));
            }
        }
        out
    }
}

/// The number of a tiered ability's plain form in `abilities.ron`; the doubled form is the next.
pub fn tiered_number(name: &str) -> u16 {
    match name {
        "leadership" => 74,
        "legendary" => 76,
        "blademaster" => 78,
        "armsmaster" => 80,
        "constitution" => 82,
        "might" => 84,
        "arcane_power" => 86,
        "sage" => 88,
        "prayermaster" => 90,
        "divine_barrier" => 108,
        "soul_linker" => 110,
        "guiding_beacon" => 112,
        "logistics" => 113,
        "supply_commander" => 114,
        "capacity" => 115,
        "battlemage" => 117,
        "ritual_master" => 124,
        "aether_master" => 126,
        "powershot" => 149,
        "rampage" => 151,
        "chosen_of_gaia" => 153,
        "chosen_of_aether" => 155,
        "chosen_of_chaos" => 157,
        "chosen_of_life" => 159,
        "chosen_of_death" => 161,
        "mechanical_master" => 163,
        "elemental_master" => 165,
        "irresistible_charge" => 167,
        "righteous_ward" => 169,
        "arcane_ward" => 171,
        "chaos_boon" => 173,
        "death_ascension" => 174,
        _ => 92, // agility
    }
}

impl crate::rules::Rules {
    /// What the ability `name` (one of the ten with a doubled form, by its plain name) gives a hero
    /// of `level` (0 for the first) at `tier`: its `per_level` in `abilities.ron`. 0 without the
    /// ability. Whole numbers, rounded down, as the original.
    ///
    /// `leadership`: the melee bonus of every normal unit on the battlefield (half of it, rounded
    /// down, for their ranged attack), only the best hero's counts. `blademaster`: pluses to hit.
    /// `constitution`: hit points. `might`: melee. `agility`: defence. `arcane_power`: magic
    /// ranged attack (only for a hero that has one). `prayermaster`: resistance of every unit on
    /// the battlefield (the best of this and Resistance to All). `armsmaster`: experience each
    /// turn for the other units on the hero's square. `legendary`: fame. `sage`: research.
    pub fn hero_value(&self, name: &str, tier: Tier, level: usize) -> i32 {
        let single = SINGLE.contains(&name);
        if !(single || TIERED.contains(&name)) || (single && tier == Tier::Super) {
            return 0;
        }
        let number = match tier {
            Tier::None => return 0,
            Tier::Normal => tiered_number(name),
            Tier::Super => tiered_number(name) + 1,
        };
        self.abilities
            .by_num(number)
            .and_then(|a| a.per_level)
            .map_or(0, |f| f.at(level))
    }
}

/// The problems of the hero abilities' `per_level`: each of the ten tiered abilities, plain and
/// doubled, has one with a denominator and no negative number; no other ability has one.
pub fn problems(rules: &crate::rules::Rules) -> Vec<crate::issue::ContentIssue> {
    const F: &str = "abilities.ron";
    let mut p = crate::issue::Issues::new();
    let tiered: Vec<u16> = TIERED
        .iter()
        .flat_map(|&n| [tiered_number(n), tiered_number(n) + 1])
        // Supply Commander gives a fixed number (`army_ammo`), not one per level.
        .chain(
            [
                "guiding_beacon",
                "logistics",
                "chaos_boon",
                "death_ascension",
            ]
            .map(tiered_number),
        )
        .collect();
    for a in rules.abilities.defs() {
        let at = format!("ability {:?}", a.id);
        for g in &a.grants_by_level {
            match (g.spell, g.ability) {
                (Some(spell), None) if rules.spells.try_get(spell).is_none() => {
                    p.dangling(F, &at, "grants_by_level", "spell", spell.num())
                }
                (None, Some(ability)) if rules.abilities.try_get(ability).is_none() => {
                    p.dangling(F, &at, "grants_by_level", "ability", ability.num())
                }
                (Some(_), None) | (None, Some(_)) => {}
                _ => p.conflict(F, &at, "a grant of a level gives one spell or one ability"),
            }
        }
        if let Some(mark) = a.hero_aura.and_then(|h| h.mark) {
            if rules.abilities.try_get(mark).is_none() {
                p.dangling(F, &at, "hero_aura", "ability", mark.num());
            }
        }
        match (tiered.contains(&a.num), a.per_level) {
            // Irresistible Charge does not grow with the level: its number is `charge`.
            (true, None) if a.charge > 0 => {}
            (true, None) => p.missing(F, &at, "per_level (a hero ability has one)"),
            (false, Some(_)) => p.conflict(F, &at, "it is no hero ability but has a per_level"),
            (true, Some(f))
                if f.denominator < 1 || f.numerator < 0 || !(0..=1).contains(&f.level_offset) =>
            {
                p.out_of_range(
                    F,
                    &at,
                    "per_level",
                    format!("{}/{} with offset {}", f.numerator, f.denominator, f.level_offset),
                    "a fraction with a denominator of at least 1, a numerator of 0 or more and an offset of 0 or 1",
                )
            }
            _ => {}
        }
    }
    p.into_vec()
}

impl HeroAbilities {
    /// The changes to the hero's own stats: Might, Agility, Blademaster, Constitution and (with
    /// a magic ranged attack) Arcane Power, (with a missile one) Powershot. Charmed is +30 resistance; Lucky acts in battle.
    pub fn modifiers(
        &self,
        f: &crate::rules::Rules,
        level: usize,
        ranged: crate::rules::damage_type::RangedKind,
    ) -> Vec<Modifier> {
        let add = |stat, value| Modifier::new(stat, ModOp::Add, value, Source::Hero);
        let mut out = vec![
            add(
                Stat::Resistance,
                if self.charmed {
                    f.config.renown.charmed_resistance
                } else {
                    0
                },
            ),
            add(Stat::Melee, f.hero_value("might", self.might, level)),
            add(Stat::Defense, f.hero_value("agility", self.agility, level)),
            add(
                Stat::ToHit,
                f.hero_value("blademaster", self.blademaster, level),
            ),
            add(
                Stat::MaxHp,
                f.hero_value("constitution", self.constitution, level),
            ),
        ];
        match ranged {
            crate::rules::damage_type::RangedKind::Magic => out.push(add(
                Stat::Ranged,
                f.hero_value("arcane_power", self.arcane_power, level),
            )),
            // Powershot (Warlord): the same for a missile attack.
            crate::rules::damage_type::RangedKind::Missile => out.push(add(
                Stat::Ranged,
                f.hero_value("powershot", self.powershot, level),
            )),
            _ => {}
        }
        out.retain(|m| m.value != HalfInt::ZERO);
        out
    }
}
