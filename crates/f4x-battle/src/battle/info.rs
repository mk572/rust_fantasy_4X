//! The combat information window (`Combat_Information_Window` in ReMoM `Combat.c`). Divergence:
//! Evil Omens is listed too, and the per-side cells are all drawn (the original's loop stops short).

use f4x_def::rules::realm::Realm;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoItem {
    pub key: &'static str,
    pub help: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BattleInfo {
    pub common: Vec<InfoItem>,
    pub opponent: Vec<InfoItem>,
    pub opponent_name: Option<String>,
    pub viewer: Vec<InfoItem>,
    pub viewer_name: Option<String>,
}

impl BattleInfo {
    pub fn is_empty(&self) -> bool {
        self.common.is_empty() && self.opponent.is_empty() && self.viewer.is_empty()
    }

    pub fn side_rows(&self) -> usize {
        self.opponent.len().max(self.viewer.len())
    }
}

const fn item(key: &'static str, help: u16) -> InfoItem {
    InfoItem { key, help }
}

pub const CRUSADE: InfoItem = item("battle_info.crusade", 622);
pub const HOLY_ARMS: InfoItem = item("battle_info.holy_arms", 623);
pub const CHARM_OF_LIFE: InfoItem = item("battle_info.charm_of_life", 624);
pub const ZOMBIE_MASTERY: InfoItem = item("battle_info.zombie_mastery", 625);
pub const DISPELS_NON_SORCERY: InfoItem = item("battle_info.dispels_non_sorcery", 612);
pub const DISPELS_NON_CHAOS: InfoItem = item("battle_info.dispels_non_chaos", 613);
pub const DISPELS_NON_NATURE: InfoItem = item("battle_info.dispels_non_nature", 614);
pub const SORCERY_AURA: InfoItem = item("battle_info.sorcery_node_aura", 615);
pub const CHAOS_AURA: InfoItem = item("battle_info.chaos_node_aura", 616);
pub const NATURE_AURA: InfoItem = item("battle_info.nature_node_aura", 617);
pub const CLOUD_OF_DARKNESS: InfoItem = item("battle_info.cloud_of_darkness", 618);
pub const HOLY_LIGHT: InfoItem = item("battle_info.holy_light", 619);
pub const CHAOS_SURGE: InfoItem = item("battle_info.chaos_surge", 620);
pub const ETERNAL_NIGHT: InfoItem = item("battle_info.eternal_night", 621);
pub const EVIL_OMENS: InfoItem = item("battle_info.evil_omens", 198);

pub const ALL: &[InfoItem] = &[
    CRUSADE,
    HOLY_ARMS,
    CHARM_OF_LIFE,
    ZOMBIE_MASTERY,
    DISPELS_NON_SORCERY,
    DISPELS_NON_CHAOS,
    DISPELS_NON_NATURE,
    SORCERY_AURA,
    CHAOS_AURA,
    NATURE_AURA,
    CLOUD_OF_DARKNESS,
    HOLY_LIGHT,
    CHAOS_SURGE,
    ETERNAL_NIGHT,
    EVIL_OMENS,
];

#[derive(Debug, Clone, Copy, Default)]
pub struct WizardSpells {
    pub crusade: bool,
    pub holy_arms: bool,
    pub charm_of_life: bool,
    pub zombie_mastery: bool,
}

impl WizardSpells {
    fn items(self) -> Vec<InfoItem> {
        let mut out = Vec::new();
        for (on, i) in [
            (self.crusade, CRUSADE),
            (self.holy_arms, HOLY_ARMS),
            (self.charm_of_life, CHARM_OF_LIFE),
            (self.zombie_mastery, ZOMBIE_MASTERY),
        ] {
            if on {
                out.push(i);
            }
        }
        out
    }
}

#[derive(Debug, Clone, Default)]
pub struct InfoFacts {
    pub node_site: Option<Realm>,
    pub node_aura: Option<Realm>,
    pub cloud_of_shadow: bool,
    pub heavenly_light: bool,
    pub chaos_surge: bool,
    pub eternal_night: bool,
    pub evil_omens: bool,
    pub opponent: Option<(String, WizardSpells)>,
    pub viewer: Option<(String, WizardSpells)>,
}

pub fn build(facts: InfoFacts) -> BattleInfo {
    let mut common = Vec::new();
    match facts.node_site {
        Some(Realm::Sorcery) => common.push(DISPELS_NON_SORCERY),
        Some(Realm::Chaos) => common.push(DISPELS_NON_CHAOS),
        Some(Realm::Nature) => common.push(DISPELS_NON_NATURE),
        _ => {}
    }
    match facts.node_aura {
        Some(Realm::Sorcery) => common.push(SORCERY_AURA),
        Some(Realm::Nature) => common.push(NATURE_AURA),
        Some(Realm::Chaos) => common.push(CHAOS_AURA),
        _ => {}
    }
    for (on, i) in [
        (facts.cloud_of_shadow, CLOUD_OF_DARKNESS),
        (facts.heavenly_light, HOLY_LIGHT),
        (facts.chaos_surge, CHAOS_SURGE),
        (facts.eternal_night, ETERNAL_NIGHT),
        (facts.evil_omens, EVIL_OMENS),
    ] {
        if on {
            common.push(i);
        }
    }
    let (opponent_name, opponent) = split(facts.opponent);
    let (viewer_name, viewer) = split(facts.viewer);
    BattleInfo {
        common,
        opponent,
        opponent_name,
        viewer,
        viewer_name,
    }
}

fn split(side: Option<(String, WizardSpells)>) -> (Option<String>, Vec<InfoItem>) {
    match side {
        Some((name, spells)) => (Some(name), spells.items()),
        None => (None, Vec::new()),
    }
}
