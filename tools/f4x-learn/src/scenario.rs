//! A battle scenario as a plain RON value, and a random generator (`docs/learning-ai.md` 7.5).

use f4x_def::content::Content;

use crate::obs::MAX_SPELLS;
use f4x_def::rules::UnitKind;
use f4x_def::rules::{RealmId, Stat};
use rand::{Rng, SeedableRng};
use rand_pcg::Pcg64Mcg;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Odds {
    Even,
    Overwhelming,
    Overwhelmed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ground {
    Field,
    City { walls: bool },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitPick {
    pub unit: u16,
    pub xp: u32,
    pub hurt: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WizardSpec {
    pub spells: Vec<u16>,
    pub mana: i32,
    pub skill_points: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleScenario {
    pub seed: u64,
    pub odds: Odds,
    pub ground: Ground,
    pub attackers: Vec<UnitPick>,
    pub defenders: Vec<UnitPick>,
    pub attacker_wizard: Option<WizardSpec>,
    pub defender_wizard: Option<WizardSpec>,
}

impl BattleScenario {
    pub fn to_text(&self) -> String {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()).unwrap_or_default()
    }

    pub fn from_text(text: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(text)
    }
}

fn rough_strength(content: &Content, unit: u16) -> f32 {
    let rules = &content.rules;
    let Some(id) = rules.units.id_numbered(unit) else {
        return 0.0;
    };
    let d = rules.units.get(id);
    let s = |stat| d.stats.get(&stat).map_or(0, |v| v.floor()).max(0) as f32;
    let figures = s(Stat::Figures).max(1.0);
    let attack = s(Stat::Melee) + 0.7 * s(Stat::Ranged);
    figures * (attack + 1.0) * (s(Stat::MaxHp).max(1.0) + s(Stat::Defense) * 0.6) / 4.0
}

fn fighters(content: &Content) -> Vec<u16> {
    use f4x_def::rules::MovementType;
    content
        .rules
        .units
        .iter()
        .filter(|(_, d)| d.kind != UnitKind::Hero)
        .filter(|(_, d)| !matches!(d.movement, MovementType::Sailing))
        .filter(|(_, d)| {
            d.stats.get(&Stat::Melee).map_or(0, |v| v.floor()) > 0
                || d.stats.get(&Stat::Ranged).map_or(0, |v| v.floor()) > 0
        })
        .map(|(_, d)| d.num)
        .collect()
}

fn pick_army(content: &Content, pool: &[u16], count: usize, rng: &mut Pcg64Mcg) -> Vec<UnitPick> {
    (0..count)
        .map(|_| {
            let unit = pool[rng.gen_range(0..pool.len())];
            let xp = if rng.gen_bool(0.3) {
                rng.gen_range(0..120)
            } else {
                0
            };
            let hurt = if rng.gen_bool(0.15) {
                rng.gen_range(1..4)
            } else {
                0
            };
            let _ = content;
            UnitPick { unit, xp, hurt }
        })
        .collect()
}

fn power(content: &Content, army: &[UnitPick]) -> f32 {
    army.iter().map(|u| rough_strength(content, u.unit)).sum()
}

/// Spells left out of generated wizards so the learned brains keep their shape.
const NOT_TRAINED: [u16; 7] = [
    92,  // chaos_channels
    0,   // earth_to_mud
    10,  // cracks_call
    81,  // disrupt
    166, // life_drain
    46,  // word_of_recall
    104, // magic_vortex
];

pub fn battle_spell(d: &f4x_def::rules::defs::SpellDef) -> bool {
    use f4x_def::rules::defs::CastContext;
    use f4x_def::rules::effects::Effect;
    d.contexts.contains(&CastContext::Battle)
        && !NOT_TRAINED.contains(&d.num)
        && !d
            .effects
            .iter()
            .any(|r| matches!(&r.effect, Effect::Custom { name, .. } if name == "unimplemented"))
}

const REALMS: &[RealmId] = f4x_def::rules::BOOK_REALMS;

fn realm_count(rng: &mut Pcg64Mcg) -> usize {
    match rng.gen_range(0..100) {
        0..=39 => 1,
        40..=89 => 2,
        _ => rng.gen_range(3..=REALMS.len()),
    }
}

fn wizard(content: &Content, rng: &mut Pcg64Mcg) -> Option<WizardSpec> {
    use rand::seq::SliceRandom;
    if rng.gen_bool(0.3) {
        return None;
    }
    let mut realms = REALMS.to_vec();
    realms.shuffle(rng);
    realms.truncate(realm_count(rng));
    let share = rng.gen_range(0.1..0.9);
    let mut spells: Vec<u16> = content
        .rules
        .spells
        .iter()
        .filter(|(_, d)| battle_spell(d))
        .filter(|(_, d)| {
            d.realm.num() == 5 /* arcane */ || realms.contains(&d.realm)
        })
        .filter(|_| rng.gen_bool(share))
        .map(|(_, d)| d.num)
        .collect();
    if spells.len() > MAX_SPELLS {
        spells.shuffle(rng);
        spells.truncate(MAX_SPELLS);
    }
    let mana = [0, 15, 40, 120, 400, 1500, 5000][rng.gen_range(0..7)];
    let skill_points = [0, 300, 1200, 4000, 12000, 30000][rng.gen_range(0..6)];
    Some(WizardSpec {
        spells,
        mana,
        skill_points,
    })
}

pub fn generate(content: &Content, seed: u64) -> BattleScenario {
    let mut rng = Pcg64Mcg::seed_from_u64(seed ^ 0x5eed_ba77_1e00);
    let pool = fighters(content);
    let odds = match rng.gen_range(0..4) {
        0 => Odds::Overwhelming,
        1 => Odds::Overwhelmed,
        _ => Odds::Even,
    };
    let ground = if rng.gen_bool(0.5) {
        Ground::Field
    } else {
        Ground::City {
            walls: rng.gen_bool(0.6),
        }
    };
    let max = [2usize, 4, 6, 9][rng.gen_range(0..4)];
    let defenders = pick_army(content, &pool, rng.gen_range(1..=max), &mut rng);
    let want = |ratio: f32, p: f32| ratio * p;
    let target_ratio = match odds {
        Odds::Even => rng.gen_range(0.8..1.25),
        Odds::Overwhelming => rng.gen_range(2.0..4.0),
        Odds::Overwhelmed => rng.gen_range(0.15..0.5),
    };
    let goal = want(target_ratio, power(content, &defenders));
    let mut attackers: Vec<UnitPick> = Vec::new();
    while attackers.len() < 9 && power(content, &attackers) < goal {
        attackers.extend(pick_army(content, &pool, 1, &mut rng));
    }
    if attackers.is_empty() {
        attackers = pick_army(content, &pool, 1, &mut rng);
    }
    BattleScenario {
        seed,
        odds,
        ground,
        attackers,
        defenders,
        attacker_wizard: wizard(content, &mut rng),
        defender_wizard: wizard(content, &mut rng),
    }
}

pub fn generate_raw(content: &Content, seed: u64) -> BattleScenario {
    let mut rng = Pcg64Mcg::seed_from_u64(seed ^ 0x7a77_b4e1_5ce2);
    let pool = fighters(content);
    let ground = if rng.gen_bool(0.5) {
        Ground::Field
    } else {
        Ground::City {
            walls: rng.gen_bool(0.6),
        }
    };
    let max = [2usize, 4, 6, 9][rng.gen_range(0..4)];
    let attackers = pick_army(content, &pool, rng.gen_range(1..=max), &mut rng);
    let defenders = pick_army(content, &pool, rng.gen_range(1..=max), &mut rng);
    BattleScenario {
        seed,
        odds: Odds::Even,
        ground,
        attackers,
        defenders,
        attacker_wizard: wizard(content, &mut rng),
        defender_wizard: wizard(content, &mut rng),
    }
}
