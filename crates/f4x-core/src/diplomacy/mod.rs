//! Diplomacy between wizards (`docs/diplomacy.md`): facts and results; it never decides for a wizard.

#[cfg(test)]
mod pact_tests;
pub mod trade;
mod trespass;
pub use trade::Goods;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::map::Position;
use crate::player::PlayerId;
use crate::rules::SpellId;
use crate::wizard::objective::Personality;
use crate::world::rng::GameRng;
use crate::world::{Event, World};

/// The words for how one player feels about another, from worst to best.
pub const RELATION_KEYS: &[&str] = &[
    "relation.hate",
    "relation.troubled",
    "relation.tense",
    "relation.restless",
    "relation.unease",
    "relation.neutral",
    "relation.relaxed",
    "relation.calm",
    "relation.peaceful",
    "relation.friendly",
    "relation.harmony",
];

pub fn relation_level(relation: i32) -> usize {
    ((100 + relation.clamp(-100, 100)) / 20) as usize
}

pub fn relation_key(relation: i32) -> &'static str {
    RELATION_KEYS[relation_level(relation)]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Treaty {
    #[default]
    None,
    Pact,
    Alliance,
    War,
}

impl Treaty {
    pub fn key(self) -> &'static str {
        match self {
            Treaty::None => "treaty.none",
            Treaty::Pact => "treaty.pact",
            Treaty::Alliance => "treaty.alliance",
            Treaty::War => "treaty.war",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    Unmet,
    Greeted,
    Established,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair {
    pub contacted: bool,
    pub status: Treaty,
    #[serde(default)]
    pub war_age: Option<u32>,
    #[serde(default)]
    pub war_cities: [u16; 2],
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub trade_pact: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub research_pact: bool,
}

impl Pair {
    fn end_economic_pacts(&mut self) {
        self.trade_pact = false;
        self.research_pact = false;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Stance {
    pub peace_duration: u32,
    pub stage: Stage,
    #[serde(default)]
    pub trespass: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ProposalKind {
    Pact,
    Alliance,
    Peace,
    WarOn(PlayerId),
    BreakAllianceWith(PlayerId),
    Trade { give: Goods, get: Goods },
    Threat,
    Demand { gold: i32 },
    Priced { deal: Deal, give: Goods, get: Goods },
    WarPrice { third: PlayerId, price: Goods },
    MapExchange,
    TradePact,
    ResearchPact,
}

impl ProposalKind {
    pub fn part(self, proposer: bool) -> Goods {
        match (self, proposer) {
            (ProposalKind::Trade { give, .. } | ProposalKind::Priced { give, .. }, true) => give,
            (ProposalKind::Trade { get, .. } | ProposalKind::Priced { get, .. }, false) => get,
            (ProposalKind::WarPrice { price, .. }, false) => price,
            (ProposalKind::Demand { gold }, false) => Goods::gold(gold),
            _ => Goods::NONE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Deal {
    Pact,
    Alliance,
    Peace,
}

impl Deal {
    pub fn of(kind: ProposalKind) -> Option<Deal> {
        match kind {
            ProposalKind::Pact => Some(Deal::Pact),
            ProposalKind::Alliance => Some(Deal::Alliance),
            ProposalKind::Peace => Some(Deal::Peace),
            ProposalKind::Priced { deal, .. } => Some(deal),
            _ => None,
        }
    }

    pub fn kind(self) -> ProposalKind {
        match self {
            Deal::Pact => ProposalKind::Pact,
            Deal::Alliance => ProposalKind::Alliance,
            Deal::Peace => ProposalKind::Peace,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Proposal {
    pub from: PlayerId,
    pub to: PlayerId,
    pub kind: ProposalKind,
    pub round: u8,
}

impl Proposal {
    fn concerns(&self, player: PlayerId) -> bool {
        self.from == player
            || self.to == player
            || matches!(self.kind,
                ProposalKind::WarOn(p)
                | ProposalKind::BreakAllianceWith(p)
                | ProposalKind::WarPrice { third: p, .. } if p == player)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiplomacyError {
    NotWizards,
    SameWizard,
    NotContacted,
    NotAllowed,
    AlreadyPending,
    NothingPending,
    NotEnoughGold,
    SpellUnavailable,
    Banished,
    NoDiplomacy,
}

impl DiplomacyError {
    pub fn key(self) -> &'static str {
        match self {
            Self::NoDiplomacy => "refuse_wizard.diplomacy_error_no_diplomacy",
            Self::NotWizards => "refuse_wizard.diplomacy_error_not_wizards",
            Self::SameWizard => "refuse_wizard.diplomacy_error_same_wizard",
            Self::NotContacted => "refuse_wizard.diplomacy_error_not_contacted",
            Self::NotAllowed => "refuse_wizard.diplomacy_error_not_allowed",
            Self::AlreadyPending => "refuse_wizard.diplomacy_error_already_pending",
            Self::NothingPending => "refuse_wizard.diplomacy_error_nothing_pending",
            Self::NotEnoughGold => "refuse_wizard.diplomacy_error_not_enough_gold",
            Self::SpellUnavailable => "refuse_wizard.diplomacy_error_spell_unavailable",
            Self::Banished => "refuse_wizard.diplomacy_error_banished",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiplomacyEvent {
    ContactMade {
        a: PlayerId,
        b: PlayerId,
    },
    TreatyChanged {
        a: PlayerId,
        b: PlayerId,
        treaty: Treaty,
    },
    WarDeclared {
        attacker: PlayerId,
        defender: PlayerId,
    },
    TreatyBroken {
        breaker: PlayerId,
        victim: PlayerId,
        treaty: Treaty,
    },
    ProposalMade(Proposal),
    ProposalCountered {
        old: Proposal,
        new: Proposal,
    },
    ProposalAnswered {
        proposal: Proposal,
        accepted: bool,
        lapsed: bool,
    },
    GoldGiven {
        from: PlayerId,
        to: PlayerId,
        gold: i32,
    },
    SpellGiven {
        from: PlayerId,
        to: PlayerId,
        spell: SpellId,
    },
    Warned {
        from: PlayerId,
        to: PlayerId,
    },
    Remarked {
        from: PlayerId,
        to: PlayerId,
        why: Remark,
    },
    Trespassing {
        owner: PlayerId,
        intruder: PlayerId,
        warning: u8,
    },
    BattleLosses {
        attacker: PlayerId,
        defender: PlayerId,
        heroes: u32,
        others: u32,
        settlers: u32,
    },
    AssaultFailed {
        attacker: PlayerId,
        defender: PlayerId,
        fortress: bool,
    },
    FortressTaken {
        winner: PlayerId,
        loser: PlayerId,
    },
    WizardDestroyed {
        winner: PlayerId,
        loser: PlayerId,
    },
    IndependenceLost {
        player: PlayerId,
    },
    EnchantmentCast {
        caster: PlayerId,
        spell: SpellId,
    },
    CitySpellCast {
        caster: PlayerId,
        owner: PlayerId,
        spell: SpellId,
    },
    Subverted {
        caster: PlayerId,
        target: PlayerId,
        /// What it takes off the target's relations, where it is not the usual.
        penalty: Option<i32>,
        /// What it takes off the lasting regard for the target.
        reputation: Option<i32>,
    },
    /// The wizard is made a fool of: all others but the caster think less of it.
    Mocked {
        caster: PlayerId,
        target: PlayerId,
        penalty: i32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DiplomacyCommand {
    Greeted {
        player: PlayerId,
        with: PlayerId,
    },
    Propose {
        from: PlayerId,
        to: PlayerId,
        kind: ProposalKind,
    },
    Answer {
        player: PlayerId,
        from: PlayerId,
        accept: bool,
    },
    Counter {
        player: PlayerId,
        from: PlayerId,
        kind: ProposalKind,
    },
    PickUnit {
        player: PlayerId,
        to: PlayerId,
        unit: crate::world::serial::Serial,
    },
    BreakTreaty {
        player: PlayerId,
        with: PlayerId,
    },
    DeclareWar {
        player: PlayerId,
        on: PlayerId,
    },
    GiveGold {
        from: PlayerId,
        to: PlayerId,
        amount: i32,
    },
    GiveSpell {
        from: PlayerId,
        to: PlayerId,
        spell: SpellId,
    },
    Warn {
        from: PlayerId,
        to: PlayerId,
    },
    Overlook {
        player: PlayerId,
        with: PlayerId,
    },
    Remark {
        from: PlayerId,
        to: PlayerId,
        why: Remark,
    },
}

impl DiplomacyCommand {
    pub fn speaker(&self) -> PlayerId {
        self.parties()[0]
    }

    fn parties(&self) -> [PlayerId; 2] {
        match *self {
            DiplomacyCommand::Greeted { player, with }
            | DiplomacyCommand::BreakTreaty { player, with }
            | DiplomacyCommand::Overlook { player, with } => [player, with],
            DiplomacyCommand::PickUnit { player, to, .. } => [player, to],
            DiplomacyCommand::DeclareWar { player, on } => [player, on],
            DiplomacyCommand::Answer { player, from, .. }
            | DiplomacyCommand::Counter { player, from, .. } => [player, from],
            DiplomacyCommand::Propose { from, to, .. }
            | DiplomacyCommand::GiveGold { from, to, .. }
            | DiplomacyCommand::GiveSpell { from, to, .. }
            | DiplomacyCommand::Warn { from, to }
            | DiplomacyCommand::Remark { from, to, .. } => [from, to],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Remark {
    DominantWar,
    Appeasing,
    WarWeary,
}

impl Remark {
    pub fn key(self) -> &'static str {
        match self {
            Remark::DominantWar => "diplomacy.remark_dominant_war",
            Remark::Appeasing => "diplomacy.remark_appeasing",
            Remark::WarWeary => "diplomacy.remark_war_weary",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diplomacy {
    pairs: BTreeMap<(u8, u8), Pair>,
    stances: BTreeMap<(u8, u8), Stance>,
    proposals: Vec<Proposal>,
    picks: Vec<(PlayerId, PlayerId, crate::world::serial::Serial)>,
    queue: Vec<DiplomacyEvent>,
    /// The computer wizards are allied against the humans for good (an option of the game).
    fixed: bool,
}

fn key(a: PlayerId, b: PlayerId) -> (u8, u8) {
    (a.0.min(b.0), a.0.max(b.0))
}

fn land_size(view: &World) -> i32 {
    let land = view.settings.basic.land_percent;
    let from = &view.content.rules.config.diplomacy.land_size_from;
    from.iter().filter(|&&f| land >= f).count() as i32
}

fn city_allowance(view: &World) -> i32 {
    let basic = &view.settings.basic;
    let per_land = view.content.rules.config.diplomacy.cities_per_land;
    let squares = i32::from(basic.map_width) * i32::from(basic.map_height);
    let reference = (basic.counts.squares as i32).max(1);
    ((land_size(view) + 1) * per_land * squares / reference).max(per_land)
}

/// Whether the options of the game let these goods be traded.
fn trades_allowed(view: &World, goods: &[Goods]) -> bool {
    goods.iter().all(|g| g.spell.is_none()) || !view.option_rules().no_spell_trade
}

impl Diplomacy {
    pub fn pair(&self, a: PlayerId, b: PlayerId) -> Option<&Pair> {
        self.pairs.get(&key(a, b))
    }

    pub fn stance(&self, from: PlayerId, to: PlayerId) -> Option<&Stance> {
        self.stances.get(&(from.0, to.0))
    }

    fn stance_mut(&mut self, from: PlayerId, to: PlayerId) -> &mut Stance {
        self.stances.entry((from.0, to.0)).or_default()
    }

    pub fn proposals(&self) -> &[Proposal] {
        &self.proposals
    }

    pub(crate) fn is_fixed(&self) -> bool {
        self.fixed
    }

    pub(crate) fn fix(&mut self) {
        self.fixed = true;
        self.lapse_proposals();
    }
}

pub fn met_in_sight(view: &World, player: PlayerId) -> Vec<PlayerId> {
    owners(view.foreign_sightings(player))
}

fn owners(sightings: Vec<crate::world::view::Sighting>) -> Vec<PlayerId> {
    let mut met: Vec<PlayerId> = sightings.into_iter().map(|s| s.owner).collect();
    met.sort();
    met.dedup();
    met
}

pub fn army_strength(view: &World, player: PlayerId) -> f32 {
    let units = view.units();
    units
        .player_units(player)
        .into_iter()
        .filter(|&u| units.unit_position(u).is_some())
        .map(|u| units.unit_power(u))
        .sum()
}

pub struct DiplomacyCtx<'a> {
    pub view: &'a World,
    pub out: Vec<Outcome>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Item {
        from: PlayerId,
        to: PlayerId,
        item: crate::world::serial::Serial,
    },
    Maps {
        a: PlayerId,
        b: PlayerId,
    },
    Unit {
        from: PlayerId,
        to: PlayerId,
        lot: trade::UnitLot,
        pick: Option<crate::world::serial::Serial>,
    },
    Hero {
        to: PlayerId,
        hero: crate::world::serial::Serial,
    },
    Gold {
        from: PlayerId,
        to: PlayerId,
        amount: i32,
    },
    Spell {
        player: PlayerId,
        spell: SpellId,
    },
    DropCityCurses {
        a: PlayerId,
        b: PlayerId,
    },
}

pub fn wizards(view: &World) -> Vec<PlayerId> {
    let mut out = view.living_wizards();
    out.sort();
    out
}

impl Diplomacy {
    fn pair_mut(&mut self, _view: &World, a: PlayerId, b: PlayerId) -> &mut Pair {
        self.pairs.entry(key(a, b)).or_insert_with(|| Pair {
            contacted: false,
            status: Treaty::None,
            war_age: None,
            war_cities: [0, 0],
            trade_pact: false,
            research_pact: false,
        })
    }

    pub fn have_met(&self, a: PlayerId, b: PlayerId) -> bool {
        self.pair(a, b).is_some_and(|p| p.contacted)
    }

    pub fn treaty(&self, a: PlayerId, b: PlayerId) -> Treaty {
        self.pair(a, b).map_or(Treaty::None, |p| p.status)
    }

    pub fn has_trade_pact(&self, a: PlayerId, b: PlayerId) -> bool {
        self.pair(a, b).is_some_and(|p| p.trade_pact)
    }

    pub fn has_research_pact(&self, a: PlayerId, b: PlayerId) -> bool {
        self.pair(a, b).is_some_and(|p| p.research_pact)
    }

    pub fn trade_partners(&self, player: PlayerId) -> impl Iterator<Item = PlayerId> + '_ {
        self.partners(player, |p| p.trade_pact)
    }

    pub fn research_partners(&self, player: PlayerId) -> impl Iterator<Item = PlayerId> + '_ {
        self.partners(player, |p| p.research_pact)
    }

    fn partners(
        &self,
        player: PlayerId,
        has: fn(&Pair) -> bool,
    ) -> impl Iterator<Item = PlayerId> + '_ {
        self.pairs.iter().filter_map(move |(&(a, b), pair)| {
            let other = match player.0 {
                p if p == a => b,
                p if p == b => a,
                _ => return None,
            };
            has(pair).then_some(PlayerId(other))
        })
    }

    pub fn war_age(&self, a: PlayerId, b: PlayerId) -> Option<u32> {
        self.pair(a, b).and_then(|p| p.war_age)
    }

    pub(crate) fn age_wars(&mut self, rounds: i64) {
        for age in self.pairs.values_mut().filter_map(|p| p.war_age.as_mut()) {
            let older = i64::from(*age).saturating_add(rounds);
            *age = older.clamp(0, i64::from(u32::MAX)) as u32;
        }
    }

    pub fn war_gain(&self, view: &World, a: PlayerId, b: PlayerId) -> Option<i32> {
        let pair = self.pair(a, b)?;
        pair.war_age?;
        let at_start = pair.war_cities[usize::from(a.0 > b.0)];
        Some(view.economy().city_count(a) as i32 - i32::from(at_start))
    }

    pub fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.queue)
            .into_iter()
            .map(Event::Diplomacy)
            .collect()
    }

    pub fn make_contact(&mut self, ctx: &mut DiplomacyCtx<'_>, a: PlayerId, b: PlayerId) -> bool {
        if a == b || !ctx.view.takes_part_in_diplomacy(a) || !ctx.view.takes_part_in_diplomacy(b) {
            return false;
        }
        let pair = self.pair_mut(ctx.view, a, b);
        if pair.contacted {
            return false;
        }
        pair.contacted = true;
        for (from, to) in [(a, b), (b, a)] {
            let stance = self.stance_mut(from, to);
            if stance.stage == Stage::Unmet {
                stance.stage = Stage::Greeted;
            }
        }
        self.queue.push(DiplomacyEvent::ContactMade { a, b });
        true
    }

    pub(crate) fn contact_near(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        player: PlayerId,
        at: crate::map::Position,
        radius: u32,
    ) {
        if !ctx.view.takes_part_in_diplomacy(player) {
            return;
        }
        for other in ctx.view.foreign_owners_near(player, at, radius) {
            self.make_contact(ctx, player, other);
        }
    }

    fn contact_sweep(&mut self, ctx: &mut DiplomacyCtx<'_>) {
        let wizards = wizards(ctx.view);
        for &player in &wizards {
            if ctx.view.sees_all(player) {
                for &other in &wizards {
                    self.make_contact(ctx, player, other);
                }
                continue;
            }
            for other in met_in_sight(ctx.view, player) {
                self.make_contact(ctx, player, other);
            }
        }
    }

    fn set_status(&mut self, ctx: &mut DiplomacyCtx<'_>, a: PlayerId, b: PlayerId, treaty: Treaty) {
        let count =
            |p: PlayerId| ctx.view.economy().city_count(p).min(usize::from(u16::MAX)) as u16;
        let cities = if a.0 <= b.0 {
            [count(a), count(b)]
        } else {
            [count(b), count(a)]
        };
        for (from, to) in [(a, b), (b, a)] {
            self.stance_mut(from, to).trespass = 0;
        }
        let pair = self.pair_mut(ctx.view, a, b);
        pair.status = treaty;
        if !matches!(treaty, Treaty::Pact | Treaty::Alliance) {
            pair.end_economic_pacts();
        }
        if treaty == Treaty::War && pair.war_age.is_none() {
            pair.war_cities = cities;
        }
        pair.war_age = (treaty == Treaty::War).then(|| pair.war_age.unwrap_or(0));
        self.queue
            .push(DiplomacyEvent::TreatyChanged { a, b, treaty });
    }

    pub fn start_treaty(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        a: PlayerId,
        b: PlayerId,
        treaty: Treaty,
    ) {
        self.set_status(ctx, a, b, treaty);
    }

    /// Unlike the original (a sign error improves the breaker's record), the oath-breaker pays.
    pub fn break_treaties(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        breaker: PlayerId,
        victim: PlayerId,
    ) {
        if !ctx.view.takes_part_in_diplomacy(breaker) || !ctx.view.takes_part_in_diplomacy(victim) {
            return;
        }
        let treaty = self.treaty(breaker, victim);
        if treaty == Treaty::War {
            return;
        }
        let broke_a_treaty = matches!(treaty, Treaty::Pact | Treaty::Alliance);
        self.set_status(ctx, breaker, victim, Treaty::None);
        if broke_a_treaty {
            self.queue.push(DiplomacyEvent::TreatyBroken {
                breaker,
                victim,
                treaty,
            });
        }
    }

    pub fn declare_war(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        attacker: PlayerId,
        defender: PlayerId,
    ) {
        if attacker == defender
            || !ctx.view.takes_part_in_diplomacy(attacker)
            || !ctx.view.takes_part_in_diplomacy(defender)
        {
            return;
        }
        self.make_contact(ctx, attacker, defender);
        if self.treaty(attacker, defender) == Treaty::War {
            return;
        }
        self.break_treaties(ctx, attacker, defender);
        self.set_status(ctx, attacker, defender, Treaty::War);
        self.queue
            .push(DiplomacyEvent::WarDeclared { attacker, defender });
    }

    /// The original does this for the human only.
    pub fn declare_peace(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        a: PlayerId,
        b: PlayerId,
        rng: &mut GameRng,
    ) {
        self.start_treaty(ctx, a, b, Treaty::None);
        let (base, dice) = ctx.view.content().rules.config.diplomacy.peace_turns;
        for (kept, other) in [(a, b), (b, a)] {
            let turns = base + rng.roll(dice);
            self.stance_mut(other, kept).peace_duration = turns;
        }
        ctx.out.push(Outcome::DropCityCurses { a, b });
    }

    pub fn check_proposal(
        &self,
        view: &World,
        from: PlayerId,
        to: PlayerId,
        kind: ProposalKind,
    ) -> Result<(), DiplomacyError> {
        if !view.takes_part_in_diplomacy(from) || !view.takes_part_in_diplomacy(to) {
            return Err(DiplomacyError::NotWizards);
        }
        if from == to {
            return Err(DiplomacyError::SameWizard);
        }
        if !self.have_met(from, to) {
            return Err(DiplomacyError::NotContacted);
        }
        let status = self.treaty(from, to);
        let known_third = |third: PlayerId| {
            third != from
                && third != to
                && view.takes_part_in_diplomacy(third)
                && !view.out_of_diplomacy(third)
                && self.have_met(from, third)
                && self.have_met(to, third)
        };
        let spared = |who: PlayerId, third: PlayerId| {
            view.option_rules().ai_spares_human && view.is_human(third) && !view.is_human(who)
        };
        let ok = match kind {
            ProposalKind::Pact => status == Treaty::None,
            ProposalKind::Alliance => matches!(status, Treaty::None | Treaty::Pact),
            ProposalKind::Peace => status == Treaty::War,
            ProposalKind::Threat => status != Treaty::War,
            ProposalKind::MapExchange => {
                view.settings().rules.expanded_diplomacy
                    && matches!(status, Treaty::Pact | Treaty::Alliance)
            }
            ProposalKind::TradePact => {
                view.settings().rules.expanded_diplomacy
                    && matches!(status, Treaty::Pact | Treaty::Alliance)
                    && !self.has_trade_pact(from, to)
            }
            ProposalKind::ResearchPact => {
                view.settings().rules.expanded_diplomacy
                    && matches!(status, Treaty::Pact | Treaty::Alliance)
                    && !self.has_research_pact(from, to)
                    && view.wizard(from).is_some()
                    && view.wizard(to).is_some()
            }
            ProposalKind::Demand { gold } => status != Treaty::War && gold > 0,
            // 1.50 note 058.
            ProposalKind::WarOn(third) => {
                status != Treaty::War
                    && known_third(third)
                    && !spared(to, third)
                    && !matches!(self.treaty(to, third), Treaty::War | Treaty::Alliance)
            }
            ProposalKind::BreakAllianceWith(third) => {
                status != Treaty::War
                    && known_third(third)
                    && self.treaty(to, third) == Treaty::Alliance
            }
            ProposalKind::Trade { give, get } => {
                status != Treaty::War
                    && trades_allowed(view, &[give, get])
                    && !(give.is_empty() && get.is_empty())
                    && !(give.is_only_gold() && get.is_only_gold())
                    && trade::can_hand_over(view, from, to, give)
                    && trade::can_hand_over(view, to, from, get)
            }
            ProposalKind::WarPrice { third, price } => {
                status == Treaty::Alliance
                    && known_third(third)
                    && !spared(from, third)
                    && self.treaty(to, third) == Treaty::War
                    && !matches!(self.treaty(from, third), Treaty::War | Treaty::Alliance)
                    && !price.is_empty()
                    && trades_allowed(view, &[price])
                    && trade::can_hand_over(view, to, from, price)
            }
            ProposalKind::Priced { deal, give, get } => {
                self.check_proposal(view, from, to, deal.kind()).is_ok()
                    && trades_allowed(view, &[give, get])
                    && !(give.is_empty() && get.is_empty())
                    && trade::can_hand_over(view, from, to, give)
                    && trade::can_hand_over(view, to, from, get)
            }
        };
        if ok {
            Ok(())
        } else {
            Err(DiplomacyError::NotAllowed)
        }
    }

    fn propose(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        from: PlayerId,
        to: PlayerId,
        kind: ProposalKind,
    ) -> Result<(), DiplomacyError> {
        if matches!(kind, ProposalKind::WarPrice { .. }) {
            return Err(DiplomacyError::NotAllowed);
        }
        self.check_proposal(ctx.view, from, to, kind)?;
        if self.proposals.iter().any(|p| p.from == from && p.to == to) {
            return Err(DiplomacyError::AlreadyPending);
        }
        let proposal = Proposal {
            from,
            to,
            kind,
            round: 0,
        };
        self.proposals.push(proposal);
        self.queue.push(DiplomacyEvent::ProposalMade(proposal));
        Ok(())
    }

    fn counter(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        player: PlayerId,
        from: PlayerId,
        kind: ProposalKind,
    ) -> Result<(), DiplomacyError> {
        let at = self
            .proposals
            .iter()
            .position(|p| p.from == from && p.to == player)
            .ok_or(DiplomacyError::NothingPending)?;
        let old = self.proposals[at];
        let answers_it = match kind {
            ProposalKind::Trade { .. } => matches!(old.kind, ProposalKind::Trade { .. }),
            ProposalKind::Priced { deal, .. } => Deal::of(old.kind) == Some(deal),
            ProposalKind::WarPrice { third, .. } => {
                old.kind == ProposalKind::WarOn(third)
                    && old.round == 0
                    && self.is_call_to_arms(old)
            }
            _ => false,
        };
        if !answers_it || old.round + 1 >= ctx.view.content().rules.config.diplomacy.max_rounds {
            return Err(DiplomacyError::NotAllowed);
        }
        self.check_proposal(ctx.view, player, from, kind)?;
        if self
            .proposals
            .iter()
            .any(|p| p.from == player && p.to == from)
        {
            return Err(DiplomacyError::AlreadyPending);
        }
        self.proposals.remove(at);
        let new = Proposal {
            from: player,
            to: from,
            kind,
            round: old.round + 1,
        };
        self.proposals.push(new);
        self.queue
            .push(DiplomacyEvent::ProposalCountered { old, new });
        Ok(())
    }

    pub fn is_call_to_arms(&self, proposal: Proposal) -> bool {
        matches!(proposal.kind, ProposalKind::WarOn(third)
            if self.treaty(proposal.from, proposal.to) == Treaty::Alliance
                && self.treaty(proposal.from, third) == Treaty::War)
    }

    fn call_again(&mut self, ctx: &mut DiplomacyCtx<'_>, price: Proposal, third: PlayerId) {
        let call = Proposal {
            from: price.to,
            to: price.from,
            kind: ProposalKind::WarOn(third),
            round: price.round + 1,
        };
        if !self.is_call_to_arms(call)
            || self
                .check_proposal(ctx.view, call.from, call.to, call.kind)
                .is_err()
        {
            return;
        }
        let (replaced, open): (Vec<Proposal>, Vec<Proposal>) = std::mem::take(&mut self.proposals)
            .into_iter()
            .partition(|p| p.from == call.from && p.to == call.to);
        self.proposals = open;
        for proposal in replaced {
            self.queue.push(DiplomacyEvent::ProposalAnswered {
                proposal,
                accepted: false,
                lapsed: true,
            });
        }
        self.proposals.push(call);
        self.queue.push(DiplomacyEvent::ProposalMade(call));
    }

    fn answer(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        player: PlayerId,
        from: PlayerId,
        accept: bool,
        rng: &mut GameRng,
    ) -> Result<(), DiplomacyError> {
        let at = self
            .proposals
            .iter()
            .position(|p| p.from == from && p.to == player)
            .ok_or(DiplomacyError::NothingPending)?;
        if accept
            && matches!(self.proposals[at].kind, ProposalKind::Trade { give, get }
                if give.is_empty() || get.is_empty())
        {
            return Err(DiplomacyError::NotAllowed);
        }
        let proposal = self.proposals.remove(at);
        let can_pay = match proposal.kind {
            ProposalKind::Demand { gold } => ctx
                .view
                .player(player)
                .is_some_and(|p| p.treasury().gold >= gold),
            _ => true,
        };
        let accepted = accept
            && can_pay
            && self
                .check_proposal(ctx.view, from, player, proposal.kind)
                .is_ok();
        if accepted {
            self.carry_out(ctx, proposal, rng);
        }
        self.drop_picks(|g, r| (g, r) == (from, player) || (g, r) == (player, from));
        self.queue.push(DiplomacyEvent::ProposalAnswered {
            proposal,
            accepted,
            lapsed: false,
        });
        if !accepted {
            match proposal.kind {
                ProposalKind::WarOn(_)
                    if !accept
                        && self.is_call_to_arms(proposal)
                        && self
                            .check_proposal(ctx.view, from, player, proposal.kind)
                            .is_ok() =>
                {
                    self.break_treaties(ctx, player, from);
                }
                ProposalKind::WarPrice { third, .. } => self.call_again(ctx, proposal, third),
                _ => {}
            }
        }
        Ok(())
    }

    fn carry_out(&mut self, ctx: &mut DiplomacyCtx<'_>, p: Proposal, rng: &mut GameRng) {
        match p.kind {
            ProposalKind::Pact => self.start_treaty(ctx, p.from, p.to, Treaty::Pact),
            ProposalKind::Alliance => self.start_treaty(ctx, p.from, p.to, Treaty::Alliance),
            ProposalKind::Peace => {
                self.declare_peace(ctx, p.from, p.to, rng);
            }
            ProposalKind::Threat => {
                let (base, dice) = ctx.view.content().rules.config.diplomacy.threat_peace_turns;
                let turns = base + rng.roll(dice);
                self.stance_mut(p.to, p.from).peace_duration = turns;
            }
            ProposalKind::Demand { gold } => ctx.out.push(Outcome::Gold {
                from: p.to,
                to: p.from,
                amount: gold,
            }),
            ProposalKind::WarOn(third) => self.declare_war(ctx, p.to, third),
            ProposalKind::BreakAllianceWith(third) => self.break_treaties(ctx, p.to, third),
            ProposalKind::Trade { give, get } => {
                self.hand_over(ctx, p.from, p.to, give);
                self.hand_over(ctx, p.to, p.from, get);
            }
            ProposalKind::MapExchange => ctx.out.push(Outcome::Maps { a: p.from, b: p.to }),
            ProposalKind::TradePact => self.pair_mut(ctx.view, p.from, p.to).trade_pact = true,
            ProposalKind::ResearchPact => {
                self.pair_mut(ctx.view, p.from, p.to).research_pact = true;
            }
            ProposalKind::WarPrice { third, price } => {
                self.hand_over(ctx, p.to, p.from, price);
                self.declare_war(ctx, p.from, third);
            }
            ProposalKind::Priced { deal, give, get } => {
                let kind = deal.kind();
                self.carry_out(ctx, Proposal { kind, ..p }, rng);
                self.hand_over(ctx, p.from, p.to, give);
                self.hand_over(ctx, p.to, p.from, get);
            }
        }
    }

    fn hand_over(&self, ctx: &mut DiplomacyCtx<'_>, from: PlayerId, to: PlayerId, goods: Goods) {
        if goods.gold > 0 {
            ctx.out.push(Outcome::Gold {
                from,
                to,
                amount: goods.gold,
            });
        }
        if let Some(spell) = goods.spell {
            ctx.out.push(Outcome::Spell { player: to, spell });
        }
        if let Some(item) = goods.item {
            ctx.out.push(Outcome::Item { from, to, item });
        }
        if let Some(lot) = goods.lot {
            let pick = self
                .picks
                .iter()
                .find(|&&(g, r, _)| (g, r) == (from, to))
                .map(|&(_, _, u)| u);
            ctx.out.push(Outcome::Unit {
                from,
                to,
                lot,
                pick,
            });
        }
        if let Some(hero) = goods.hero {
            ctx.out.push(Outcome::Hero { to, hero });
        }
    }

    fn give_gold(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        from: PlayerId,
        to: PlayerId,
        amount: i32,
    ) -> Result<(), DiplomacyError> {
        self.check_gift(ctx.view, from, to)?;
        if amount <= 0
            || ctx
                .view
                .player(from)
                .is_none_or(|p| p.treasury().gold < amount)
        {
            return Err(DiplomacyError::NotEnoughGold);
        }
        ctx.out.push(Outcome::Gold { from, to, amount });
        self.buy_peace(ctx.view, from, to, |view, rules| {
            view.peace_for_gold(rules, to, amount)
        });
        self.queue.push(DiplomacyEvent::GoldGiven {
            from,
            to,
            gold: amount,
        });
        Ok(())
    }

    fn give_spell_as_gift(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        from: PlayerId,
        to: PlayerId,
        spell: SpellId,
    ) -> Result<(), DiplomacyError> {
        self.check_gift(ctx.view, from, to)?;
        if !trade::can_hand_over(ctx.view, from, to, trade::Goods::spell(spell)) {
            return Err(DiplomacyError::SpellUnavailable);
        }
        ctx.out.push(Outcome::Spell { player: to, spell });
        self.buy_peace(ctx.view, from, to, |view, rules| {
            let rarity = view.content().rules.spells.get(spell).rarity as u32;
            rules.turns_per_rarity * (rarity + 1)
        });
        self.queue
            .push(DiplomacyEvent::SpellGiven { from, to, spell });
        Ok(())
    }

    /// Where the options of the game say so, a gift out of war binds the computer wizard who takes it to peace.
    fn buy_peace(
        &mut self,
        view: &World,
        from: PlayerId,
        to: PlayerId,
        turns: impl FnOnce(&World, f4x_def::settings::score_option::TributePeace) -> u32,
    ) {
        let rules = view.option_rules().tribute_peace;
        if let Some(rules) = rules.filter(|_| {
            !view.is_human(to) && view.is_wizard(to) && self.treaty(from, to) != Treaty::War
        }) {
            let turns = turns(view, rules);
            self.stance_mut(to, from).peace_duration += turns;
        }
    }

    fn check_gift(&self, view: &World, from: PlayerId, to: PlayerId) -> Result<(), DiplomacyError> {
        if !view.takes_part_in_diplomacy(from) || !view.takes_part_in_diplomacy(to) {
            return Err(DiplomacyError::NotWizards);
        }
        if from == to {
            return Err(DiplomacyError::SameWizard);
        }
        if !self.have_met(from, to) {
            return Err(DiplomacyError::NotContacted);
        }
        Ok(())
    }

    pub(crate) fn command(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        command: DiplomacyCommand,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        if command
            .parties()
            .iter()
            .any(|&p| ctx.view.out_of_diplomacy(p))
        {
            return vec![Event::Rejected(crate::world::Rejection::Diplomacy(
                DiplomacyError::NotWizards,
            ))];
        }
        let talk = !matches!(command, DiplomacyCommand::Greeted { .. });
        let among_humans = command.parties().iter().all(|&p| ctx.view.is_human(p));
        if self.fixed && talk && !among_humans {
            return vec![Event::Rejected(crate::world::Rejection::Diplomacy(
                DiplomacyError::NoDiplomacy,
            ))];
        }
        let actor = match command {
            DiplomacyCommand::Greeted { .. }
            | DiplomacyCommand::Answer { .. }
            | DiplomacyCommand::Counter { .. }
            | DiplomacyCommand::PickUnit { .. }
            | DiplomacyCommand::Overlook { .. } => None,
            DiplomacyCommand::BreakTreaty { player, .. }
            | DiplomacyCommand::DeclareWar { player, .. } => Some(player),
            DiplomacyCommand::Propose { from, .. }
            | DiplomacyCommand::GiveGold { from, .. }
            | DiplomacyCommand::GiveSpell { from, .. }
            | DiplomacyCommand::Warn { from, .. }
            | DiplomacyCommand::Remark { from, .. } => Some(from),
        };
        if actor.is_some_and(|a| ctx.view.wizard(a).is_some_and(|w| w.is_banished())) {
            return vec![Event::Rejected(crate::world::Rejection::Diplomacy(
                DiplomacyError::Banished,
            ))];
        }
        let result = match command {
            DiplomacyCommand::Greeted { player, with } => {
                if self.have_met(player, with) {
                    let s = self.stance_mut(player, with);
                    if s.stage == Stage::Greeted {
                        s.stage = Stage::Established;
                    }
                    Ok(())
                } else {
                    Err(DiplomacyError::NotContacted)
                }
            }
            DiplomacyCommand::Propose { from, to, kind } => self.propose(ctx, from, to, kind),
            DiplomacyCommand::Answer {
                player,
                from,
                accept,
            } => self.answer(ctx, player, from, accept, rng),
            DiplomacyCommand::Counter { player, from, kind } => {
                self.counter(ctx, player, from, kind)
            }
            DiplomacyCommand::PickUnit { player, to, unit } => {
                if !self.have_met(player, to) {
                    Err(DiplomacyError::NotContacted)
                } else if trade::giveable_unit(ctx.view, player, unit).is_none() {
                    Err(DiplomacyError::NotAllowed)
                } else {
                    self.picks.retain(|&(g, r, _)| (g, r) != (player, to));
                    self.picks.push((player, to, unit));
                    Ok(())
                }
            }
            DiplomacyCommand::BreakTreaty { player, with } => {
                if matches!(self.treaty(player, with), Treaty::Pact | Treaty::Alliance) {
                    self.break_treaties(ctx, player, with);
                    Ok(())
                } else {
                    Err(DiplomacyError::NotAllowed)
                }
            }
            DiplomacyCommand::Overlook { player, with } => self.overlook(ctx.view, player, with),
            DiplomacyCommand::DeclareWar { player, on } => {
                if !self.have_met(player, on) {
                    Err(DiplomacyError::NotContacted)
                } else if self.treaty(player, on) == Treaty::War {
                    Err(DiplomacyError::NotAllowed)
                } else {
                    self.declare_war(ctx, player, on);
                    Ok(())
                }
            }
            DiplomacyCommand::GiveGold { from, to, amount } => {
                self.give_gold(ctx, from, to, amount)
            }
            DiplomacyCommand::GiveSpell { from, to, spell } => {
                self.give_spell_as_gift(ctx, from, to, spell)
            }
            DiplomacyCommand::Remark { from, to, why } => {
                self.check_gift(ctx.view, from, to).map(|()| {
                    self.queue.push(DiplomacyEvent::Remarked { from, to, why });
                })
            }
            DiplomacyCommand::Warn { from, to } => self.check_gift(ctx.view, from, to).map(|()| {
                self.queue.push(DiplomacyEvent::Warned { from, to });
            }),
        };
        let mut events = Vec::new();
        if let Err(e) = result {
            events.push(Event::Rejected(crate::world::Rejection::Diplomacy(e)));
        }
        events
    }

    /// The feelings are the wizards' own: they hear of it and change them.
    pub(crate) fn mock(&mut self, caster: PlayerId, target: PlayerId, penalty: i32) {
        self.queue.push(DiplomacyEvent::Mocked {
            caster,
            target,
            penalty,
        });
    }

    /// The original's code then overwrites the new relation with the old one, leaving only the peace ended.
    pub(crate) fn subvert(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        caster: PlayerId,
        target: PlayerId,
        penalty: Option<i32>,
        reputation: Option<i32>,
    ) {
        self.queue.push(DiplomacyEvent::Subverted {
            caster,
            target,
            penalty,
            reputation,
        });
        let others: Vec<PlayerId> = ctx
            .view
            .player_ids()
            .into_iter()
            .filter(|&w| w != target && ctx.view.takes_part_in_diplomacy(w))
            .filter(|&w| self.have_met(w, target))
            .collect();
        for w in others {
            self.stance_mut(w, target).peace_duration = 0;
            self.stance_mut(target, w).peace_duration = 0;
        }
    }

    pub(crate) fn cast_relations(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        caster: PlayerId,
        spell: SpellId,
        target_owner: Option<PlayerId>,
    ) {
        if let Some(owner) = target_owner {
            self.queue.push(DiplomacyEvent::CitySpellCast {
                caster,
                owner,
                spell,
            });
        }
        if !ctx
            .view
            .spell_has_hook(spell, crate::spell::special::SPELL_OF_MASTERY)
            && ctx.view.content().rules.spells.get(spell).duration
                != crate::rules::Duration::Instant
        {
            self.queue
                .push(DiplomacyEvent::EnchantmentCast { caster, spell });
        }
    }

    pub(crate) fn begin_cast_relations(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        player: PlayerId,
        spell: SpellId,
    ) {
        if ctx
            .view
            .spell_has_hook(spell, crate::spell::special::SPELL_OF_MASTERY)
        {
            self.queue.push(DiplomacyEvent::EnchantmentCast {
                caster: player,
                spell,
            });
        }
    }

    pub(crate) fn attack_relations(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        attacker: PlayerId,
        defender: PlayerId,
    ) {
        if !ctx.view.takes_part_in_diplomacy(attacker)
            || !ctx.view.takes_part_in_diplomacy(defender)
        {
            return;
        }
        self.make_contact(ctx, attacker, defender);
    }

    /// The original also declares war here; only a player's decision changes a treaty.
    pub(crate) fn city_taken_relations(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        winner: PlayerId,
        loser: PlayerId,
    ) {
        if !ctx.view.takes_part_in_diplomacy(winner) || !ctx.view.takes_part_in_diplomacy(loser) {
            return;
        }
        self.make_contact(ctx, winner, loser);
    }

    pub(crate) fn city_held_relations(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        attacker: PlayerId,
        defender: PlayerId,
        fortress_city: bool,
    ) {
        if !ctx.view.takes_part_in_diplomacy(attacker)
            || !ctx.view.takes_part_in_diplomacy(defender)
        {
            return;
        }
        self.queue.push(DiplomacyEvent::AssaultFailed {
            attacker,
            defender,
            fortress: fortress_city,
        });
    }

    pub(crate) fn conquest_relations(
        &mut self,
        ctx: &mut DiplomacyCtx<'_>,
        winner: PlayerId,
        loser: PlayerId,
        destroyed: bool,
    ) {
        if destroyed {
            for (&(a, b), pair) in &mut self.pairs {
                if a == loser.0 || b == loser.0 {
                    pair.end_economic_pacts();
                }
            }
            self.lapse_proposals_of(loser);
        }
        if winner == loser {
            return;
        }
        self.queue.push(if destroyed {
            DiplomacyEvent::WizardDestroyed { winner, loser }
        } else {
            DiplomacyEvent::FortressTaken { winner, loser }
        });
        for other in wizards(ctx.view) {
            if other == loser {
                continue;
            }
            if destroyed {
                let pair = self.pair_mut(ctx.view, other, loser);
                pair.status = Treaty::None;
                pair.war_age = None;
                pair.contacted = false;
            }
        }
    }

    pub(crate) fn end_relations(&mut self, ctx: &mut DiplomacyCtx<'_>, player: PlayerId) {
        let treaties: Vec<(PlayerId, PlayerId)> = self
            .pairs
            .iter()
            .filter(|(&(a, b), pair)| {
                (a == player.0 || b == player.0) && pair.status != Treaty::None
            })
            .map(|(&(a, b), _)| (PlayerId(a), PlayerId(b)))
            .collect();
        for (a, b) in treaties {
            self.set_status(ctx, a, b, Treaty::None);
        }
        for (&(from, to), stance) in &mut self.stances {
            if from == player.0 || to == player.0 {
                stance.peace_duration = 0;
            }
        }
        self.lapse_proposals_of(player);
    }

    fn lapse_proposals_of(&mut self, player: PlayerId) {
        let (lapsed, open): (Vec<Proposal>, Vec<Proposal>) = std::mem::take(&mut self.proposals)
            .into_iter()
            .partition(|p| p.concerns(player));
        self.proposals = open;
        self.drop_picks(|g, r| g == player || r == player);
        for proposal in lapsed {
            self.queue.push(DiplomacyEvent::ProposalAnswered {
                proposal,
                accepted: false,
                lapsed: true,
            });
        }
    }

    fn drop_picks(&mut self, which: impl Fn(PlayerId, PlayerId) -> bool) {
        self.picks.retain(|&(g, r, _)| !which(g, r));
    }

    fn bound_players(&self) -> BTreeSet<PlayerId> {
        let treaties = self.pairs.iter().filter(|(_, p)| p.status != Treaty::None);
        let promises = self.stances.iter().filter(|(_, s)| s.peace_duration > 0);
        let proposals = self.proposals.iter().map(|p| (p.from.0, p.to.0));
        treaties
            .map(|(&ids, _)| ids)
            .chain(promises.map(|(&ids, _)| ids))
            .chain(proposals)
            .flat_map(|(a, b)| [PlayerId(a), PlayerId(b)])
            .collect()
    }

    pub(crate) fn lapse_proposals(&mut self) {
        let lapsed = std::mem::take(&mut self.proposals);
        self.picks.clear();
        for proposal in lapsed {
            self.queue.push(DiplomacyEvent::ProposalAnswered {
                proposal,
                accepted: false,
                lapsed: true,
            });
        }
    }

    /// In `Next_Turn_Calc` order.
    pub(crate) fn process_diplomacy(&mut self, ctx: &mut DiplomacyCtx<'_>) {
        for s in self.stances.values_mut() {
            s.peace_duration = s.peace_duration.saturating_sub(1);
        }
        self.contact_sweep(ctx);
    }
}

impl World {
    fn with_diplomacy<R>(
        &mut self,
        f: impl FnOnce(&mut Diplomacy, &mut DiplomacyCtx<'_>) -> R,
    ) -> R {
        let (result, out) = self.run_diplomacy(f);
        for outcome in out {
            self.apply_outcome(outcome);
        }
        result
    }

    fn apply_outcome(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Gold { from, to, amount } => {
                if let Some(t) = self.treasury_mut(from) {
                    t.gold -= amount;
                }
                if let Some(t) = self.treasury_mut(to) {
                    t.gold += amount;
                }
            }
            Outcome::Spell { .. } => debug_assert!(false, "a spell outside a command"),
            Outcome::Item { from, to, item } => self.pass_item(from, to, item),
            Outcome::Maps { a, b } => self.fog.share(a, b),
            Outcome::Unit {
                from,
                to,
                lot,
                pick,
            } => {
                if let Some(unit) = trade::lot_unit(self, from, lot, pick) {
                    let at = trade::unit_delivery(self, to);
                    self.pass_unit(to, unit, at);
                }
            }
            Outcome::Hero { to, hero } => {
                if let Some(unit) = self.units().entity_of_serial(hero) {
                    let at = self
                        .units()
                        .unit_position(unit)
                        .and_then(|from| trade::delivery_square(self, to, from));
                    self.pass_unit(to, unit, at);
                }
            }
            Outcome::DropCityCurses { a, b } => self.drop_city_curses(a, b),
        }
    }

    fn run_diplomacy<R>(
        &mut self,
        f: impl FnOnce(&mut Diplomacy, &mut DiplomacyCtx<'_>) -> R,
    ) -> (R, Vec<Outcome>) {
        let mut diplomacy = std::mem::take(&mut self.diplomacy);
        let (result, out) = {
            let mut ctx = DiplomacyCtx {
                view: &*self,
                out: Vec::new(),
            };
            let result = f(&mut diplomacy, &mut ctx);
            (result, ctx.out)
        };
        self.diplomacy = diplomacy;
        (result, out)
    }

    fn pass_item(&mut self, from: PlayerId, to: PlayerId, serial: crate::world::serial::Serial) {
        let Some((entity, item)) = trade::armory_item(self, from, serial) else {
            return;
        };
        self.despawn_item(entity);
        self.give_item(to, item);
    }

    fn pass_unit(&mut self, to: PlayerId, unit: hecs::Entity, at: Option<Position>) {
        let Some(at) = at else {
            return;
        };
        self.set_owner(unit, to);
        self.put(unit, at);
    }

    fn drop_city_curses(&mut self, a: PlayerId, b: PlayerId) {
        for (city, info, _) in self.economy().cities() {
            let other = if info.owner == a {
                b
            } else if info.owner == b {
                a
            } else {
                continue;
            };
            let cast: Vec<_> = self
                .spells()
                .city_enchantments(city)
                .into_iter()
                .filter(|&(_, caster)| caster == other)
                .collect();
            for (spell, caster) in cast {
                self.remove_city_enchantment(city, spell, caster);
            }
        }
    }

    pub fn wizards(&self) -> Vec<PlayerId> {
        wizards(self)
    }

    pub fn have_met(&self, a: PlayerId, b: PlayerId) -> bool {
        self.diplomacy.have_met(a, b)
    }

    pub fn treaty(&self, a: PlayerId, b: PlayerId) -> Treaty {
        if a != b && (a == crate::player::MONSTERS || b == crate::player::MONSTERS) {
            return Treaty::War;
        }
        self.diplomacy.treaty(a, b)
    }

    pub fn bound_by_treaty(&self, a: PlayerId, b: PlayerId) -> bool {
        matches!(self.treaty(a, b), Treaty::Pact | Treaty::Alliance)
    }

    pub fn war_age(&self, a: PlayerId, b: PlayerId) -> Option<u32> {
        self.diplomacy.war_age(a, b)
    }

    pub fn war_gain(&self, a: PlayerId, b: PlayerId) -> Option<i32> {
        self.diplomacy.war_gain(self, a, b)
    }

    pub fn drain_diplomacy_events(&mut self) -> Vec<Event> {
        self.diplomacy.drain_events()
    }

    pub fn make_contact(&mut self, a: PlayerId, b: PlayerId) -> bool {
        self.with_diplomacy(|d, ctx| d.make_contact(ctx, a, b))
    }

    pub(crate) fn contact_near(&mut self, player: PlayerId, at: Position, radius: u32) {
        self.with_diplomacy(|d, ctx| d.contact_near(ctx, player, at, radius));
    }

    pub(crate) fn subvert(
        &mut self,
        caster: PlayerId,
        target: PlayerId,
        penalty: Option<i32>,
        reputation: Option<i32>,
    ) {
        self.with_diplomacy(|d, ctx| d.subvert(ctx, caster, target, penalty, reputation));
    }

    pub(crate) fn report_diplomacy(&mut self, event: DiplomacyEvent) {
        self.diplomacy.queue.push(event);
    }

    pub fn start_treaty(&mut self, a: PlayerId, b: PlayerId, treaty: Treaty) {
        self.with_diplomacy(|d, ctx| d.start_treaty(ctx, a, b, treaty));
    }

    pub fn break_treaties(&mut self, breaker: PlayerId, victim: PlayerId) {
        self.with_diplomacy(|d, ctx| d.break_treaties(ctx, breaker, victim));
    }

    pub fn declare_war(&mut self, attacker: PlayerId, defender: PlayerId) {
        self.with_diplomacy(|d, ctx| d.declare_war(ctx, attacker, defender));
    }

    pub fn declare_peace(&mut self, a: PlayerId, b: PlayerId, rng: &mut GameRng) {
        self.with_diplomacy(|d, ctx| d.declare_peace(ctx, a, b, rng));
    }

    pub fn land_size(&self) -> i32 {
        land_size(self)
    }

    pub fn city_allowance(&self) -> i32 {
        city_allowance(self)
    }

    pub fn army_strength(&self, player: PlayerId) -> f32 {
        army_strength(self, player)
    }

    pub fn is_call_to_arms(&self, proposal: Proposal) -> bool {
        self.diplomacy.is_call_to_arms(proposal)
    }

    pub fn check_proposal(
        &self,
        from: PlayerId,
        to: PlayerId,
        kind: ProposalKind,
    ) -> Result<(), DiplomacyError> {
        self.diplomacy.check_proposal(self, from, to, kind)
    }

    pub(crate) fn diplomacy_command(
        &mut self,
        command: DiplomacyCommand,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let (events, out) = self.run_diplomacy(|d, ctx| d.command(ctx, command, rng));
        for outcome in out {
            match outcome {
                Outcome::Spell { player, spell } => self.learn_spell(player, spell, rng),
                other => self.apply_outcome(other),
            }
        }
        events
    }

    pub(crate) fn cast_relations(
        &mut self,
        caster: PlayerId,
        spell: SpellId,
        target_owner: Option<PlayerId>,
    ) {
        self.with_diplomacy(|d, ctx| d.cast_relations(ctx, caster, spell, target_owner));
    }

    pub(crate) fn begin_cast_relations(&mut self, player: PlayerId, spell: SpellId) {
        self.with_diplomacy(|d, ctx| d.begin_cast_relations(ctx, player, spell));
    }

    pub(crate) fn city_lost_relations(&mut self, owner: PlayerId) {
        if self.race_of_player(owner).is_some() && self.economy().city_count(owner) == 0 {
            self.with_diplomacy(|d, ctx| {
                d.end_relations(ctx, owner);
                d.queue
                    .push(DiplomacyEvent::IndependenceLost { player: owner });
            });
        }
    }

    pub(crate) fn end_dormant_relations(&mut self) {
        for player in self.diplomacy.bound_players() {
            if self.is_dormant(player) {
                self.with_diplomacy(|d, ctx| d.end_relations(ctx, player));
            }
        }
    }

    pub(crate) fn attack_relations(&mut self, attacker: PlayerId, defender: PlayerId) {
        self.with_diplomacy(|d, ctx| d.attack_relations(ctx, attacker, defender));
    }

    pub(crate) fn city_taken_relations(&mut self, winner: PlayerId, loser: PlayerId) {
        self.with_diplomacy(|d, ctx| d.city_taken_relations(ctx, winner, loser));
    }

    pub(crate) fn city_held_relations(
        &mut self,
        attacker: PlayerId,
        defender: PlayerId,
        fortress_city: bool,
    ) {
        self.with_diplomacy(|d, ctx| d.city_held_relations(ctx, attacker, defender, fortress_city));
    }

    pub(crate) fn conquest_relations(
        &mut self,
        winner: PlayerId,
        loser: PlayerId,
        destroyed: bool,
    ) {
        self.with_diplomacy(|d, ctx| d.conquest_relations(ctx, winner, loser, destroyed));
    }

    pub(crate) fn process_diplomacy(&mut self) {
        self.with_diplomacy(|d, ctx| d.process_diplomacy(ctx));
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiplomacySave {
    pub pairs: Vec<(u8, u8, Pair)>,
    pub stances: Vec<(u8, u8, Stance)>,
    pub personalities: Vec<(u8, crate::wizard::objective::Personality)>,
    #[serde(default)]
    pub objectives: Vec<(u8, crate::wizard::objective::Objective)>,
    pub proposals: Vec<ProposalSave>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub picks: Vec<(u8, u8, crate::world::serial::Serial)>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fixed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalSave {
    pub from: u8,
    pub to: u8,
    pub kind: KindSave,
    #[serde(default)]
    pub round: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum KindSave {
    Pact,
    Alliance,
    Peace,
    WarOn(u8),
    BreakAllianceWith(u8),
    Exchange { give: SpellId, get: SpellId },
    Trade { give: Goods, get: Goods },
    Threat,
    Demand { gold: i32 },
    Priced { deal: Deal, give: Goods, get: Goods },
    WarPrice { third: u8, price: Goods },
    MapExchange,
    TradePact,
    ResearchPact,
}

impl Diplomacy {
    pub(crate) fn to_save(&self) -> DiplomacySave {
        DiplomacySave {
            pairs: self
                .pairs
                .iter()
                .map(|(k, v)| (k.0, k.1, v.clone()))
                .collect(),
            stances: self
                .stances
                .iter()
                .map(|(k, v)| (k.0, k.1, v.clone()))
                .collect(),
            personalities: Vec::new(),
            objectives: Vec::new(),
            fixed: self.fixed,
            proposals: self
                .proposals
                .iter()
                .map(|p| ProposalSave {
                    from: p.from.0,
                    to: p.to.0,
                    round: p.round,
                    kind: match p.kind {
                        ProposalKind::Pact => KindSave::Pact,
                        ProposalKind::Alliance => KindSave::Alliance,
                        ProposalKind::Peace => KindSave::Peace,
                        ProposalKind::WarOn(t) => KindSave::WarOn(t.0),
                        ProposalKind::BreakAllianceWith(t) => KindSave::BreakAllianceWith(t.0),
                        ProposalKind::Threat => KindSave::Threat,
                        ProposalKind::Demand { gold } => KindSave::Demand { gold },
                        ProposalKind::Trade { give, get } => KindSave::Trade { give, get },
                        ProposalKind::Priced { deal, give, get } => {
                            KindSave::Priced { deal, give, get }
                        }
                        ProposalKind::WarPrice { third, price } => KindSave::WarPrice {
                            third: third.0,
                            price,
                        },
                        ProposalKind::MapExchange => KindSave::MapExchange,
                        ProposalKind::TradePact => KindSave::TradePact,
                        ProposalKind::ResearchPact => KindSave::ResearchPact,
                    },
                })
                .collect(),
            picks: self.picks.iter().map(|&(g, r, u)| (g.0, r.0, u)).collect(),
        }
    }

    pub(crate) fn restore(&mut self, save: DiplomacySave) {
        self.fixed = save.fixed;
        self.picks = save
            .picks
            .iter()
            .map(|&(g, r, u)| (PlayerId(g), PlayerId(r), u))
            .collect();
        self.pairs = save
            .pairs
            .into_iter()
            .map(|(a, b, p)| ((a, b), p))
            .collect();
        self.stances = save
            .stances
            .into_iter()
            .map(|(a, b, s)| ((a, b), s))
            .collect();
        self.proposals = save
            .proposals
            .into_iter()
            .map(|p| {
                let kind = match p.kind {
                    KindSave::Pact => ProposalKind::Pact,
                    KindSave::Alliance => ProposalKind::Alliance,
                    KindSave::Peace => ProposalKind::Peace,
                    KindSave::WarOn(t) => ProposalKind::WarOn(PlayerId(t)),
                    KindSave::BreakAllianceWith(t) => ProposalKind::BreakAllianceWith(PlayerId(t)),
                    KindSave::Threat => ProposalKind::Threat,
                    KindSave::Demand { gold } => ProposalKind::Demand { gold },
                    KindSave::Exchange { give, get } => ProposalKind::Trade {
                        give: Goods::spell(give),
                        get: Goods::spell(get),
                    },
                    KindSave::Trade { give, get } => ProposalKind::Trade { give, get },
                    KindSave::Priced { deal, give, get } => {
                        ProposalKind::Priced { deal, give, get }
                    }
                    KindSave::WarPrice { third, price } => ProposalKind::WarPrice {
                        third: PlayerId(third),
                        price,
                    },
                    KindSave::MapExchange => ProposalKind::MapExchange,
                    KindSave::TradePact => ProposalKind::TradePact,
                    KindSave::ResearchPact => ProposalKind::ResearchPact,
                };
                Proposal {
                    from: PlayerId(p.from),
                    to: PlayerId(p.to),
                    kind,
                    round: p.round,
                }
            })
            .collect();
    }
}

impl World {
    pub(crate) fn diplomacy_to_save(&self) -> DiplomacySave {
        let mut save = self.diplomacy.to_save();
        for id in self.player_ids() {
            if let Some(w) = self.wizard(id) {
                if let Some(p) = w.component::<Personality>() {
                    save.personalities.push((id.0, *p));
                }
                save.objectives.extend(w.objective().map(|o| (id.0, o)));
            }
        }
        save
    }

    pub(crate) fn diplomacy_from_save(&mut self, save: DiplomacySave) {
        for &(id, personality) in &save.personalities {
            if let Some(mut w) = self.wizard_mut(PlayerId(id)) {
                w.put(Some(personality));
            }
        }
        for &(id, objective) in &save.objectives {
            if let Some(mut w) = self.wizard_mut(PlayerId(id)) {
                w.put(Some(objective));
            }
        }
        let spells = &self.content.rules.spells;
        let mut save = save;
        save.proposals.retain(|p| match p.kind {
            KindSave::Exchange { give, get } => {
                spells.id_numbered(give.num()).is_some() && spells.id_numbered(get.num()).is_some()
            }
            KindSave::Trade { give, get } => [give.spell, get.spell]
                .into_iter()
                .flatten()
                .all(|s| spells.id_numbered(s.num()).is_some()),
            _ => true,
        });
        let units = &self.content.rules.units;
        save.proposals.retain(|p| {
            let lots = match p.kind {
                KindSave::Trade { give, get } | KindSave::Priced { give, get, .. } => {
                    [give.lot, get.lot]
                }
                KindSave::WarPrice { price, .. } => [price.lot, None],
                _ => [None, None],
            };
            lots.into_iter()
                .flatten()
                .all(|l| units.id_numbered(l.unit.num()).is_some())
        });
        self.diplomacy.restore(save);
    }
}

#[cfg(test)]
mod fact_tests {
    use super::*;
    use crate::world::testutil::fresh;

    fn raised(w: &mut World, f: impl FnOnce(&mut World)) -> Vec<DiplomacyEvent> {
        w.drain_diplomacy_events();
        f(w);
        w.drain_diplomacy_events()
            .into_iter()
            .filter_map(|e| match e {
                Event::Diplomacy(d) => Some(d),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_hooks_report_what_happened_for_the_ais_opinions() {
        let mut w = fresh(3, 3).expect("a game");
        let ids = w.wizards();
        let (a, b, c) = (ids[0], ids[1], ids[2]);
        for &x in &ids {
            for &y in &ids {
                w.make_contact(x, y);
            }
        }
        let spell = SpellId::new(84 /* corruption */);
        let events = raised(&mut w, |w| w.city_held_relations(a, b, true));
        assert!(events.contains(&DiplomacyEvent::AssaultFailed {
            attacker: a,
            defender: b,
            fortress: true
        }));
        let events = raised(&mut w, |w| w.conquest_relations(a, b, false));
        assert!(events.contains(&DiplomacyEvent::FortressTaken {
            winner: a,
            loser: b
        }));
        let events = raised(&mut w, |w| w.conquest_relations(a, c, true));
        assert!(events.contains(&DiplomacyEvent::WizardDestroyed {
            winner: a,
            loser: c
        }));
        let events = raised(&mut w, |w| w.cast_relations(a, spell, Some(b)));
        assert!(events.contains(&DiplomacyEvent::CitySpellCast {
            caster: a,
            owner: b,
            spell
        }));
        let events = raised(&mut w, |w| w.subvert(a, b, None, None));
        assert!(events.contains(&DiplomacyEvent::Subverted {
            caster: a,
            target: b,
            penalty: None,
            reputation: None
        }));
        let events = raised(&mut w, |w| w.cast_relations(a, spell, None));
        assert!(!events
            .iter()
            .any(|e| matches!(e, DiplomacyEvent::CitySpellCast { .. })));
    }
}
