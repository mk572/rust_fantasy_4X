//! The levers of the strategic AI (`content/ai_strategy.ron`): tuning, not rules.

use f4x_def::issue::Issues;
use f4x_def::map::TerrainClass;
use f4x_def::rules::focus::Focus;
use f4x_def::rules::{BuildingId, Id, RaceDef, Realm, RetortDef, Rules, SpellDef};
use serde::{Deserialize, Serialize};

use super::lever::{allows, levers, Lever, OverrideError};

levers!(SharedLevers {
    near_city_radius: i32,
    city_defence_factor: f32,
    rival_range: u32,
    river_worth: f32,
    mana_reserve: i32,
    fiercer_above_difficulty: u8,
});

levers!(AttackLevers {
    attack_force: f32,
    guess: f32,
    memory_turns: u32,
    march_turns: u32,
    unreachable_turns: u32,
    threat_ratio: f32,
    monster_edge: f32,
    strike_share: f32,
    min_march: usize,
    most_fronts: usize,
    front_soldiers: usize,
    min_crossing: usize,
    perimeter_site_range: i32,
    perimeter_reach: u32,
    march_margin: f32,
    no_fighter_strength: f32,
});

levers!(TargetLevers {
    route_slack: u32,
    route_bonus: f32,
    defence_squares: f32,
    fortress_bonus: f32,
    fortress_worth: f32,
    size_worth: f32,
    building_worth: f32,
    war_worth: f32,
    neutral_share: f32,
    goal_distance: f32,
    goal_across: f32,
    next_distance: f32,
    next_foothold: f32,
    next_worth: f32,
    goal_hold: f32,
    next_hold: f32,
    recon_radius: i32,
    recon_towns: usize,
    recon_bonus: f32,
    recon_near: u32,
    max_force: usize,
    unknown_walk: u32,
});

levers!(GarrisonLevers {
    garrison_fortress: usize,
    garrison_city: usize,
    garrison_front_fortress: usize,
    garrison_front_city: usize,
    garrison_war_fortress: usize,
    build_garrison: f32,
    neighbour_fortress: f32,
    neighbour_city: f32,
    late_spare: usize,
    fast_moves: i32,
});

levers!(ScoutingLevers {
    scouts: u32,
    walk_cost: f32,
    stuck_turns: u32,
    keep_apart: u32,
    sea_party: usize,
    blind_share: f32,
    few_cities: usize,
    few_scouts: usize,
    builder_scouts: usize,
    many_scouts: usize,
    walk_weight: f32,
    flier_moves: i32,
    across_sight_halves: i32,
});

levers!(SiteHuntLevers {
    range: u32,
    immune_discount: f32,
    retry_edge: f32,
    site_party: usize,
    muster_turns: u32,
});

levers!(
    CitySiteLevers {
        shared_share: f32,
        production: f32,
        mana: f32,
        gold: f32,
        food: f32,
        unit_cost: f32,
        near_own: f32,
        near_own_step: f32,
        enemy_range: u32,
        enemy_peace: f32,
        enemy_war: f32,
        sea_cost: f32,
        crossing_sites_counted: usize,
        refresh_turns: u32,
        refresh_squares: usize,
        sea_limit: usize,
        land_limit: usize,
    }
    lists {
        land_values: Vec<(TerrainClass, f32)>,
    }
);

levers!(
    EconomyLevers {
    max_tax_rate: u8,
    net: i32,
    ships: usize,
    max_ships: usize,
    idle_surplus: usize,
    most_idle: usize,
    rich_gold: i32,
    tall_below: f32,
    wide_above: f32,
    gold_reserve_base: i32,
    gold_reserve_income: i32,
    fighters_per_ship: usize,
    settlers_wide: usize,
    settlers_middle: usize,
    settler_size: u32,
    settler_origin_share: f32,
    gold_spread_turns: i32,
    poor_gold: i32,
    cities_per_strike_fighter: usize,
    army_maniacal: i32,
    army_fierce: i32,
    army_peaceful: i32,
}
lists {
    sell_order: Vec<BuildingId>,
});

levers!(BuildingLevers {
    gold_floor: i32,
    large_city: u32,
    rival_guards: u32,
    defense_guards: u32,
    defense_second_guards: u32,
    horizon: f32,
    spare_production: f32,
    first_gain: f32,
    arms_reform: f32,
});

levers!(ForgeLevers {
    forge_turn: u32,
    cities_per_forge: usize,
    most_forges: usize,
    forge_rich_gold: i32,
    most_forges_rich: usize,
    low_tier_percent: u32,
    least_forges: usize,
    rich_cities_per_forge: usize,
});

levers!(MagicLevers {
    rate_affinity: f32,
    hero_prospect: f32,
    mana_per_soldier: f32,
    most_soldiers: f32,
    sample_side: usize,
    battle_casts: f32,
    more_battle_spells: f32,
    least_battle_share: f32,
    mana_wanted_percent: i32,
    most_paying_turns: i32,
    dear_spell: i32,
    max_casting_turns: i32,
    saving_turns: i32,
    explore_floor: u32,
    cure_percent: u32,
    recall_distance: u32,
    recall_percent: u32,
    lycanthropy_edge: f32,
    min_shift: usize,
    shift_squares: usize,
    gate_far: u32,
    gates_max: usize,
    circle_gain: u32,
    rituals_power: i32,
    rituals_room: u32,
    rituals_rebels_percent: u32,
    lock_enchantments: usize,
    lock_edge: f32,
    fortress_calm: i32,
    fortress_range_gain: i32,
    fortress_size: u32,
    fortress_front: u32,
    gold_kept: i32,
    race_lead: f32,
    usable_skill: f32,
    dispel_margin: u32,
    buff_army: usize,
    most_mana_share: u8,
    reserve_turns: i32,
    lean_share_pct: i32,
});

levers!(SplitLevers {
    base_mana: i32,
    base_research: i32,
    base_skill: i32,
    split_step: i32,
    least_mana: i32,
    least_research: i32,
    least_skill: i32,
    mana_horizon: i32,
    rich_reserve: i32,
    mastery_mana: u8,
    mastery_research: u8,
    mastery_skill: u8,
    done_mana: u8,
    done_research: u8,
    done_skill: u8,
    racing_mana: u8,
    racing_research: u8,
    racing_skill: u8,
    build_shift: i32,
    win_mana_shift: i32,
    win_skill_shift: i32,
    rich_shift: i32,
});

levers!(ItemLevers {
    hero_gold_percent: i32,
    item_gold_percent: i32,
    mercenary_turn: u32,
    mercenary_gold_percent: i32,
    craft_max_value: i32,
    craft_powers: usize,
    use_suits_percent: i32,
    use_misfit_percent: i32,
    better_percent: i32,
    keep_unusable: usize,
    worth_percent: i32,
});

levers!(BattleSpendLevers {
    hold_turns: i32,
    no_limit: f32,
    sure_ratio: f32,
    even_ratio: f32,
    least_need: f32,
    home_range: u32,
    stake_city: f32,
    stake_lair: f32,
    stake_home: f32,
    stake_open: f32,
    stake_hero: f32,
});

levers!(EngineerLevers {
    linked_cities: usize,
    link_range: u32,
    cities_per_engineer: usize,
    road_stretch: usize,
    engineer_escort_range: u32,
    bridge_keep_turns: u32,
});

levers!(TransportLevers {
    min_load: usize,
    merge_range: u32,
});

levers!(CareLevers {
    rest_percent: u32,
    healer_range: u32,
    rest_city_range: u32,
    escort_enemy_near: i32,
    rest_enemy_near: i32,
    weak_hero: f32,
    meld_patience: u32,
});

levers!(PlanningLevers {
    early_turn: u32,
    late_turn: u32,
    plan_timeout_turns: u32,
    scout_timeout_turns: u32,
    forgive_plans: u32,
    win_cities_times: usize,
    late_force_cut: f32,
    late_garrison_cut: f32,
    late_declare_cut: i32,
});

levers!(DiplomacyLevers {
    on_factors: bool,
    on_arms: bool,
    on_trade: bool,
    dominant_military: i32,
    dominant_min_cities: usize,
    leader_margin: i32,
    mastery_margin: i32,
    mastery_near: u32,
    coalition_bonus: i32,
    fame_per_point: i32,
    fame_cap: i32,
    charismatic: i32,
    same_race: i32,
    shared_realm: i32,
    shared_cap: i32,
    opposed_realm: i32,
    broken_memory: i32,
    interest_target: i32,
    interest_leader: i32,
    audience_refused_below: i32,
    gift_gold: i32,
    gift_least_gold: i32,
    friend_gift_least_gold: i32,
    shared_books: u8,
});

levers!(TradeLevers {
    margin_none: i32,
    margin_pact: i32,
    margin_alliance: i32,
    margin_per_relation: i32,
    margin_per_goodwill: i32,
    margin_least: i32,
    margin_most: i32,
    least_price: i32,
    unit_spare: usize,
});

levers!(DiplomacyBLevers {
    offer: i32,
    accept: i32,
    cool: u32,
    battle_lost: i32,
    battle_won: i32,
    city_lost: i32,
    city_taken: i32,
    drift_per_ten: i32,
    gap: i32,
    fear_pct: i32,
    friend_pct: i32,
    prey_pct: i32,
    prey_distance: u32,
    prey: i32,
    two_fronts: i32,
    young_age: u32,
    young: i32,
    mood_div: i32,
    near_per_square: i32,
    ruth_raze: i32,
    ruth_war: i32,
    ruth_broken: i32,
    ruth_fortress: i32,
    ruth_destroyed: i32,
    ruth_half: u32,
    ruth_cap: i32,
    mastery: i32,
    leader: i32,
    review: u32,
    hold: u32,
    keep: i32,
    enemy_min: i32,
    declare: i32,
    busy_army_x: i32,
    war_damp: i32,
    prey_value: i32,
    at_war: i32,
    leader_enemy: i32,
    mastery_enemy: i32,
    hostile_pct: i32,
    strike_fear: i32,
    from_turn: u32,
    too_strong_pct: i32,
    stance_friend_pct: i32,
    common_enemy: i32,
    grovel_pct: i32,
    league: i32,
    pact_min: i32,
    ally_min: i32,
    gift_min: i32,
    court_cool: u32,
    pact_accept: i32,
    ally_accept: i32,
    war_accept: i32,
    break_accept: i32,
    warn_below: i32,
    break_below: i32,
    war_below: i32,
    warn_cool: u32,
    demand_cool: u32,
    gift_cool: u32,
    trade_cool: u32,
    gift_friend: i32,
    yield_fear: i32,
    ally_war: i32,
    pact_growth: i32,
    alliance_growth: i32,
    trespass_break_below: i32,
    trespass_war_below: i32,
    counter_reach: i32,
    gold_per_point: i32,
    call_cool: u32,
    call_enemy_pct: i32,
    call_price_penalty: i32,
    map_refuse_pct: i32,
    map_least_news: usize,
    map_cool: u32,
    pact_cool: u32,
    might_floor: i32,
    strong_fear_divisor: i32,
    equal_pct: i32,
    strike_fear_divisor: i32,
    pact_penalty: i32,
    alliance_penalty: i32,
    gold_step: i32,
    tribute_least_steps: i32,
    tribute_fear_per_step: i32,
    far_stronger_pct: i32,
    demand_least_gold: i32,
    demand_share_divisor: i32,
    demand_most: i32,
    spell_gift_every: u32,
});

levers!(RazeLevers {
    maniacal: i32,
    ruthless: i32,
    chaotic: i32,
    aggressive: i32,
    race_step: i32,
    land_fair: i32,
    land_pct: i32,
    land_cap: i32,
    citizen: i32,
    built_per_point: i32,
    size_cap: i32,
    alone: i32,
    exposed: i32,
    exposed_cap: i32,
    walls: i32,
    unheld: i32,
    threshold: i32,
    reach: u32,
});

levers!(ObjectiveLevers {
    cities_wanted: usize,
    strike_base: usize,
    split_shift: usize,
    like_share: f32,
    variety_every: u64,
    boost_summon: i32,
    boost_unit_buff: i32,
    boost_city_buff: i32,
    boost_global_buff: i32,
    boost_curse: i32,
});

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ObjectiveTable {
    pub pragmatist: ObjectiveLevers,
    pub militarist: ObjectiveLevers,
    pub theurgist: ObjectiveLevers,
    pub perfectionist: ObjectiveLevers,
    pub expansionist: ObjectiveLevers,
}

/// A kind of spells a wizard may like more than others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Like {
    Summon,
    UnitBuff,
    CityBuff,
    GlobalBuff,
    Explore,
    Holy,
    Curse,
}

/// What a city is built up for, first and second.
pub type Focuses = (Focus, Option<Focus>);

/// What a wizard of an objective leans to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Leaning {
    /// While it settles.
    pub expanding: Focuses,
    /// Afterwards.
    pub settled: Focuses,
    /// Of every `variety_every`-th city then.
    pub other: Option<Focuses>,
    pub lean_mana: bool,
    pub likes: Vec<Like>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct LeaningTable {
    pub pragmatist: Leaning,
    pub militarist: Leaning,
    pub theurgist: Leaning,
    pub perfectionist: Leaning,
    pub expansionist: Leaning,
}

levers!(
    SpellValueLevers {
        harm_weight: f32,
        calm_defence: f32,
        military_share: f32,
        resources_per_rating: f32,
        output_time_value: f32,
        wound_share: f32,
        road_square: f32,
        explored_square: f32,
        zombies_at_war: f32,
        detect_magic: f32,
        awareness: f32,
        aura_of_majesty: f32,
        majesty_maniacal: f32,
        majesty_ruthless: f32,
        majesty_aggressive: f32,
        majesty_chaotic: f32,
        majesty_lawful: f32,
        majesty_peaceful: f32,
        subversion_per_wizard: f32,
        planar_seal: f32,
        summoning_circle: f32,
        building_tree: f32,
        counter_spell: f32,
        stasis_share: f32,
        spell_lock_share: f32,
        move_share: f32,
        time_stop_turns: u32,
        need_multiplier: f32,
        boost_step: f32,
    }
    lists {
        army_spells: Vec<ArmySpell>,
        defence_spells: Vec<DefenceSpell>,
    }
);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefenceSpell {
    pub spell: Id<SpellDef>,
    pub share: f32,
    #[serde(default)]
    pub threatened_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArmySpell {
    pub spell: Id<SpellDef>,
    pub units: ArmyScope,
    pub share: f32,
    #[serde(default)]
    pub rivals: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArmyScope {
    All,
    Normal,
    Realm(Realm),
    ShipsAndFliers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeelingScale {
    pub from: i32,
    pub step: i32,
    /// Taken off `from` for each wizard still in the game.
    #[serde(default)]
    pub per_wizard: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnchantmentFeeling {
    pub spell: Id<SpellDef>,
    pub value: i32,
    #[serde(default)]
    pub by_feeling: Option<FeelingScale>,
    #[serde(default)]
    pub ongoing_divisor: Option<i32>,
    #[serde(default)]
    pub with_books: Vec<Realm>,
    #[serde(default)]
    pub without_books: Vec<Realm>,
    /// A wizard who keeps the same enchantment does not mind it.
    #[serde(default)]
    pub unless_kept: bool,
}

levers!(
    WidthLevers {
        start: f32,
        race: f32,
        retort: f32,
        temper_fierce: f32,
        temper_aggressive: f32,
        temper_lawful: f32,
        temper_peaceful: f32,
        objective: f32,
        wide_book: f32,
        tall_book: f32,
        phase_build: f32,
        phase_win: f32,
        phase_mastery: f32,
        room: f32,
        neighbour_ratio: f32,
        neighbour: f32,
    }
    lists {
        wide_races: Vec<Id<RaceDef>>,
        tall_races: Vec<Id<RaceDef>>,
        wide_retorts: Vec<Id<RetortDef>>,
        tall_retorts: Vec<Id<RetortDef>>,
        wide_realms: Vec<Realm>,
        tall_realms: Vec<Realm>,
    }
);

levers!(
    /// The choice of research.
    ResearchLevers {
        mastery_turns: f32,
        reform: f32,
        late_turn: u32,
    }
    lists {
        late: Vec<Id<SpellDef>>,
    }
);

levers!(
    OpinionLevers {
        wheel_kin: i32,
        wheel_next: i32,
        wheel_opposed: i32,
        start_floor: i32,
        life_death_clash: i32,
        life_book: i32,
        death_book: i32,
        chaos_book: i32,
        shared_book: i32,
        start_alignment_weight: i32,
        start_alignment_free: i32,
        war_hostility: i32,
        no_alliance_most: i32,
        contrast_factor: i32,
        good_low_ceiling: i32,
        diminish_step: i32,
        good_diminish_step: i32,
        lawful_bad_pct: i32,
        maniacal_bad_pct: i32,
        maniacal_good_pct: i32,
        city_taken: i32,
        trespass_first: i32,
        trespass_last: i32,
        broken_pact: i32,
        broken_alliance: i32,
        lawful_breaker_times: i32,
        broken_victim: i32,
        broken_bystander: i32,
        gift_steps: i32,
        gift_per_step: i32,
        gift_no_army: i32,
        gift_divisor: i32,
        spell_low: i32,
        spell_divisor: i32,
        spell_pct: i32,
        spell_regard: i32,
        spell_regard_most: i32,
        demand_refused: i32,
        threatened: i32,
        trade_agreed: i32,
        loss_hero: u32,
        loss_unit_halves: u32,
        loss_settler_halves: u32,
        assault_fortress: i32,
        assault_city: i32,
        fortress_taken: i32,
        wizard_destroyed: i32,
        ongoing_divisor: i32,
        mastery_ongoing_divisor: i32,
        overcrowd_every: u32,
        overcrowd_base: i32,
        overcrowd_per: i32,
        overcrowd_least: i32,
        overcrowd_hundredths: i32,
        intruder_hundredths: i32,
        drift_wait: u32,
        drift_range: i32,
        drift_most: i32,
        drift_down_every: u32,
        war_start: i32,
        war_default_penalty: i32,
        peace_gain: i32,
        threat_book_divisor: i32,
        threat_divisor: i32,
        threat_favor_divisor: i32,
        threat_others_divisor: i32,
    }
    lists {
        threats: Vec<(Id<SpellDef>, i32)>,
        threat_favors: Vec<(Id<SpellDef>, Realm)>,
        enchantments: Vec<EnchantmentFeeling>,
        city_spells: Vec<(Id<SpellDef>, i32)>,
    }
);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct StrategyAiRules {
    pub shared: SharedLevers,
    pub attack: AttackLevers,
    pub target: TargetLevers,
    pub garrison: GarrisonLevers,
    pub scouting: ScoutingLevers,
    pub sites: SiteHuntLevers,
    pub city_site: CitySiteLevers,
    pub economy: EconomyLevers,
    pub building: BuildingLevers,
    pub forge: ForgeLevers,
    pub magic: MagicLevers,
    pub spell_value: SpellValueLevers,
    pub split: SplitLevers,
    pub items: ItemLevers,
    pub battle_spend: BattleSpendLevers,
    pub engineers: EngineerLevers,
    pub transport: TransportLevers,
    pub care: CareLevers,
    pub planning: PlanningLevers,
    pub diplomacy: DiplomacyLevers,
    pub trade: TradeLevers,
    pub diplomacy_b: DiplomacyBLevers,
    pub raze: RazeLevers,
    pub objectives: ObjectiveTable,
    pub leanings: LeaningTable,
    /// The realms around the colour wheel, each next to the two it is akin to.
    pub color_wheel: Vec<Realm>,
    pub width: WidthLevers,
    pub research: ResearchLevers,
    pub opinion: OpinionLevers,
}

impl StrategyAiRules {
    pub fn each(&mut self, f: &mut dyn FnMut(&'static str, &'static str, &'static str, Lever<'_>)) {
        self.shared.each(&mut |n, l| f("shared", "", n, l));
        self.attack.each(&mut |n, l| f("attack", "", n, l));
        self.target.each(&mut |n, l| f("target", "", n, l));
        self.garrison.each(&mut |n, l| f("garrison", "", n, l));
        self.scouting.each(&mut |n, l| f("scouting", "", n, l));
        self.sites.each(&mut |n, l| f("sites", "", n, l));
        self.city_site
            .each(&mut |n, l| f("city_site", "CITY_SITE_", n, l));
        self.economy.each(&mut |n, l| f("economy", "", n, l));
        self.building.each(&mut |n, l| f("building", "", n, l));
        self.forge.each(&mut |n, l| f("forge", "", n, l));
        self.magic.each(&mut |n, l| f("magic", "", n, l));
        self.spell_value
            .each(&mut |n, l| f("spell_value", "SPELL_VALUE_", n, l));
        self.split.each(&mut |n, l| f("split", "", n, l));
        self.items.each(&mut |n, l| f("items", "", n, l));
        self.battle_spend
            .each(&mut |n, l| f("battle_spend", "", n, l));
        self.engineers.each(&mut |n, l| f("engineers", "", n, l));
        self.transport.each(&mut |n, l| f("transport", "", n, l));
        self.care.each(&mut |n, l| f("care", "", n, l));
        self.planning.each(&mut |n, l| f("planning", "", n, l));
        self.diplomacy
            .each(&mut |n, l| f("diplomacy", "DIPLO_", n, l));
        self.trade
            .each(&mut |n, l| f("trade", "DIPLO_TRADE_", n, l));
        self.diplomacy_b
            .each(&mut |n, l| f("diplomacy_b", "DIPLO_B_", n, l));
        self.raze.each(&mut |n, l| f("raze", "RAZE_", n, l));
        self.width.each(&mut |n, l| f("width", "WIDTH_", n, l));
        self.research
            .each(&mut |n, l| f("research", "RESEARCH_", n, l));
        self.opinion
            .each(&mut |n, l| f("opinion", "OPINION_", n, l));
        self.objectives
            .pragmatist
            .each(&mut |n, l| f("pragmatist", "PRAGMATIST_", n, l));
        self.objectives
            .militarist
            .each(&mut |n, l| f("militarist", "MILITARIST_", n, l));
        self.objectives
            .theurgist
            .each(&mut |n, l| f("theurgist", "THEURGIST_", n, l));
        self.objectives
            .perfectionist
            .each(&mut |n, l| f("perfectionist", "PERFECTIONIST_", n, l));
        self.objectives
            .expansionist
            .each(&mut |n, l| f("expansionist", "EXPANSIONIST_", n, l));
    }

    /// Leaves out what is said of a spell that is switched off.
    pub(super) fn forget_spells(&mut self, off: impl Fn(u16) -> bool) {
        let v = &mut self.spell_value;
        v.army_spells.retain(|s| !off(s.spell.num()));
        v.defence_spells.retain(|s| !off(s.spell.num()));
        self.research.late.retain(|s| !off(s.num()));
        let o = &mut self.opinion;
        o.enchantments.retain(|s| !off(s.spell.num()));
        o.city_spells.retain(|(s, _)| !off(s.num()));
        o.threats.retain(|(s, _)| !off(s.num()));
        o.threat_favors.retain(|(s, _)| !off(s.num()));
    }

    /// Leaves out the buildings that are switched off.
    pub(super) fn forget_buildings(&mut self, off: impl Fn(u16) -> bool) {
        self.economy.sell_order.retain(|b| !off(b.num()));
    }

    /// Tells of each race, retort, building and spell it names that the content does not have.
    pub(super) fn check_names(&self, r: &Rules, p: &mut Issues) {
        const F: &str = super::STRATEGY;
        let w = &self.width;
        for (what, list) in [("wide_races", &w.wide_races), ("tall_races", &w.tall_races)] {
            for &n in list.iter().filter(|&&n| r.races.try_get(n).is_none()) {
                p.dangling(F, "width", what, "race", n);
            }
        }
        for (what, list) in [
            ("wide_retorts", &w.wide_retorts),
            ("tall_retorts", &w.tall_retorts),
        ] {
            for &n in list.iter().filter(|&&n| r.retorts.try_get(n).is_none()) {
                p.dangling(F, "width", what, "retort", n);
            }
        }
        let o = &self.opinion;
        let spells = o
            .enchantments
            .iter()
            .map(|e| ("enchantments", e.spell))
            .chain(o.city_spells.iter().map(|&(n, _)| ("city_spells", n)))
            .chain(o.threats.iter().map(|&(n, _)| ("threats", n)))
            .chain(o.threat_favors.iter().map(|&(n, _)| ("threat_favors", n)));
        for (what, n) in spells {
            if r.spells.try_get(n).is_none() {
                p.dangling(F, "opinion", what, "spell", n);
            }
        }
        for &n in self.research.late.iter() {
            if r.spells.try_get(n).is_none() {
                p.dangling(F, "research", "late", "spell", n);
            }
        }
        for &n in self.economy.sell_order.iter() {
            if r.buildings.try_get(n).is_none() {
                p.dangling(F, "economy", "sell_order", "building", n);
            }
        }
        let v = &self.spell_value;
        let spells = v
            .army_spells
            .iter()
            .map(|a| ("army_spells", a.spell))
            .chain(v.defence_spells.iter().map(|d| ("defence_spells", d.spell)));
        for (what, n) in spells {
            if r.spells.try_get(n).is_none() {
                p.dangling(F, "spell_value", what, "spell", n);
            }
        }
    }

    pub fn set(&mut self, name: &str, text: &str) -> Result<(), OverrideError> {
        let every_objective = [("CITIES", "cities_wanted"), ("STRIKE", "strike_base")]
            .into_iter()
            .find(|(short, _)| short.eq_ignore_ascii_case(name))
            .map(|(_, lever)| lever);
        let mut next = self.clone();
        let mut result = Err(OverrideError::UnknownLever);
        next.each(&mut |group, prefix, lever_name, lever| {
            let named = match every_objective {
                Some(wanted) => lever_name == wanted,
                None => {
                    name.get(..prefix.len())
                        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
                        && name[prefix.len()..].eq_ignore_ascii_case(lever_name)
                }
            };
            if !named || result == Err(OverrideError::BadValue) {
                return;
            }
            result = lever.take(text, |v| allows(super::STRATEGY, group, lever_name, v));
        });
        result?;
        *self = next;
        Ok(())
    }
}

impl CitySiteLevers {
    pub fn land_value(&self, class: Option<TerrainClass>) -> f32 {
        class
            .and_then(|c| self.land_values.iter().find(|(k, _)| *k == c))
            .map_or(0.0, |&(_, v)| v)
    }
}
