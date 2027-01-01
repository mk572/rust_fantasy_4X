//! Tactical battles: a self-contained record, built from the units that meet and played through
//! [`Battle::apply`]; the game takes the results back at the end.

mod carried;
pub mod content_ref;
pub mod facts;
mod ground;
pub mod info;
mod land;
pub mod legal_command;
pub mod load;
pub mod outcome;
pub mod setup;
pub mod spoils;
pub mod undead;

use f4x_def::half_int::HalfInt;
use f4x_def::id::PlayerId;
use f4x_def::map::Position;
use f4x_def::rules::attack_nature::{AttackNature, Mode};
use f4x_def::rules::damage_type::DamageType;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::{BattleRules, SpellId};
use f4x_def::settings::MeleeVsFliers;
use rand::Rng;
use rand::RngExt;

use crate::attack::{self, Damage, Fighter};
use crate::battlemagic::field::Field;
use crate::battlemagic::{trap, vortex};
use crate::map::squares::Squares;
use crate::map::{distance, BattleMap, Pos};
use f4x_def::rng::GameRng;

pub use crate::battlemagic::caster::{BattleCaster, SpellAim};
pub use crate::battlemagic::error::SpellError;
pub use crate::side::Side;
pub use crate::unit::{
    BattleUnit, Confusion, Fate, FieldBonus, ItemCharge, Lasting, Status, UnitCasting, WarpKind,
    WizardSheet,
};
pub use f4x_def::rules::damage_type::RangedKind;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum BattleCommand {
    Move {
        unit: usize,
        to: Pos,
    },
    Attack {
        unit: usize,
        target: usize,
    },
    Shoot {
        unit: usize,
        target: usize,
    },
    AttackWall {
        unit: usize,
        cell: Pos,
    },
    ShootWall {
        unit: usize,
        cell: Pos,
    },
    Cast {
        spell: SpellId,
        aim: SpellAim,
        mana: u32,
    },
    UnitCast {
        unit: usize,
        spell: SpellId,
        aim: SpellAim,
        mana: u32,
    },
    SummonDemon {
        unit: usize,
    },
    MoveVortex {
        index: usize,
        to: Pos,
    },
    Merge {
        unit: usize,
    },
    Surface {
        unit: usize,
        to: Pos,
    },
    Done {
        unit: usize,
    },
    EndTurn,
    Flee,
}

impl BattleCommand {
    /// Whether a wizard or a unit casts.
    pub fn is_spell(&self) -> bool {
        matches!(self, Self::Cast { .. } | Self::UnitCast { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BattleError {
    Over,
    NoSuchUnit,
    NotYours,
    NoMovesLeft,
    Unreachable,
    NotAdjacent,
    AlreadyAttacked,
    NoRangedAttack,
    OutOfAmmo,
    BadTarget,
    Unseen,
    NoWall,
    NotWallCrusher,
    Spell(SpellError),
    WallOfDarkness,
    CannotMerge,
    NotMerged,
}

impl BattleError {
    pub fn key(self) -> &'static str {
        match self {
            Self::Over => "refuse_battle.battle_error_over",
            Self::NoSuchUnit => "refuse_battle.battle_error_no_such_unit",
            Self::NotYours => "refuse_battle.battle_error_not_yours",
            Self::NoMovesLeft => "refuse_battle.battle_error_no_moves_left",
            Self::Unreachable => "refuse_battle.battle_error_unreachable",
            Self::NotAdjacent => "refuse_battle.battle_error_not_adjacent",
            Self::AlreadyAttacked => "refuse_battle.battle_error_already_attacked",
            Self::NoRangedAttack => "refuse_battle.battle_error_no_ranged_attack",
            Self::OutOfAmmo => "refuse_battle.battle_error_out_of_ammo",
            Self::BadTarget => "refuse_battle.battle_error_bad_target",
            Self::Unseen => "refuse_battle.battle_error_unseen",
            Self::NoWall => "refuse_battle.battle_error_no_wall",
            Self::NotWallCrusher => "refuse_battle.battle_error_not_wall_crusher",
            Self::Spell(e) => e.key(),
            Self::WallOfDarkness => "refuse_battle.battle_error_wall_of_darkness",
            Self::CannotMerge => "refuse_battle.battle_error_cannot_merge",
            Self::NotMerged => "refuse_battle.battle_error_not_merged",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BattleEvent {
    Raised {
        unit: usize,
    },
    Moved {
        unit: usize,
        path: Vec<Pos>,
    },
    Attacked {
        attacker: usize,
        defender: usize,
        dealt: i32,
        dealt_kills: u32,
        taken: i32,
        taken_kills: u32,
    },
    Shot {
        attacker: usize,
        defender: usize,
        dealt: i32,
        kills: u32,
    },
    WallAttacked {
        unit: usize,
        cell: Pos,
        destroyed: bool,
    },
    UnitDied {
        unit: usize,
    },
    SpellCast {
        side: Side,
        spell: SpellId,
        skill: i32,
        mana: HalfInt,
    },
    UnitSpellCast {
        unit: usize,
        spell: SpellId,
        mana: i32,
    },
    SpellCountered {
        side: Side,
        spell: SpellId,
    },
    ChaosCalled {
        unit: usize,
        outcome: u8,
    },
    SpellDamaged {
        unit: usize,
        dealt: i32,
        kills: u32,
    },
    SpellImmune {
        unit: usize,
        by: Option<DamageType>,
    },
    Unharmed {
        attacker: usize,
        defender: usize,
        by: DamageType,
    },
    SpellHealed {
        unit: usize,
        healed: i32,
    },
    SpellEnchanted {
        unit: usize,
        spell: SpellId,
    },
    SpellDispelled {
        unit: usize,
        removed: u32,
        spells: Vec<(SpellId, PlayerId)>,
    },
    FieldDispelled {
        side: Side,
        spell: SpellId,
    },
    FieldRaised {
        side: Side,
        spell: SpellId,
    },
    WallRaised {
        side: Side,
        spell: SpellId,
    },
    SpellResisted {
        unit: usize,
    },
    SpellSlew {
        unit: usize,
        kills: u32,
    },
    FieldStruck {
        unit: usize,
        dealt: i32,
        kills: u32,
    },
    Terrified {
        unit: usize,
    },
    WebStruck {
        unit: usize,
        dealt: i32,
        broken: bool,
    },
    Confused {
        unit: usize,
        act: Confusion,
    },
    LightningStruck {
        unit: usize,
    },
    MeteorStruck {
        unit: usize,
        spell: SpellId,
    },
    ManaLeaked {
        side: Side,
    },
    Retreated {
        unit: usize,
    },
    Summoned {
        unit: usize,
    },
    CounterMagicRaised {
        side: Side,
        strength: u32,
    },
    TurnStarted {
        side: Side,
        turn: u32,
    },
    Fled {
        side: Side,
    },
    WallDestroyed {
        cell: Pos,
    },
    MudMade {
        cell: Pos,
    },
    FissureOpened {
        cell: Pos,
    },
    VortexMade {
        cell: Pos,
    },
    TrapSet {
        side: Side,
        cell: Pos,
    },
    TrapSprung {
        unit: usize,
        cell: Pos,
        dealt: i32,
        kills: u32,
        held: bool,
    },
    GroundHurt {
        unit: usize,
        cell: Pos,
        dealt: i32,
        kills: u32,
    },
    /// It is under the earth for the rest of the battle.
    Buried {
        unit: usize,
    },
    LostInWoods {
        unit: usize,
    },
    FoundTheWay {
        unit: usize,
    },
    Surprised {
        side: Side,
    },
    VortexMoved {
        index: usize,
        to: Pos,
    },
    LifeDrained {
        unit: usize,
        points: i32,
    },
    PowerDrained {
        unit: usize,
        amount: i32,
    },
    Merged {
        unit: usize,
    },
    Surfaced {
        unit: usize,
        cell: Pos,
    },
    HeroRecalled {
        unit: usize,
    },
    Exhausted,
    Ended {
        winner: Side,
    },
}

fn default_side_limit() -> usize {
    f4x_def::settings::MAX_STACK
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Battle {
    pub attacker: PlayerId,
    pub defender: PlayerId,
    pub site: Option<Position>,
    pub map: BattleMap,
    pub units: Vec<BattleUnit>,
    pub turn: u32,
    pub active: Side,
    pub winner: Option<Side>,
    pub counter_magic: [u32; 2],
    /// The meteors each side's wizard has seen fall.
    #[serde(default)]
    pub meteors_fallen: [u32; 2],
    pub casters: [Option<BattleCaster>; 2],
    pub fields: [Vec<(Field, SpellId)>; 2],
    /// `Add_City_Damage_From_Battle_Units_Within`.
    pub city_damage: u32,
    pub wall_of_fire: bool,
    #[serde(default)]
    pub fortress: bool,
    #[serde(default)]
    pub computer_difficulty: Option<u32>,
    #[serde(default)]
    pub computer_turns_percent: Option<u32>,
    pub wall_of_darkness: bool,
    #[serde(default)]
    pub wall_of_fire_of_city: bool,
    #[serde(default)]
    pub wall_of_darkness_of_city: bool,
    pub warded_realms: Vec<f4x_def::rules::Realm>,
    #[serde(default)]
    pub summon_circles: [Vec<Position>; 2],
    #[serde(default)]
    pub magic: [crate::battlemagic::wizard_cast::WizardMagic; 2],
    #[serde(default)]
    pub revival: std::collections::BTreeMap<usize, facts::Revival>,
    #[serde(default)]
    pub overland: std::collections::BTreeMap<usize, facts::Overland>,
    #[serde(default)]
    pub evil_omens: [bool; 2],
    #[serde(default)]
    pub sky: f4x_def::rules::EventSky,
    #[serde(default)]
    pub attackers_flee_safely: bool,
    /// A taken unit dies for good at the end whoever wins, and what it loses while taken is lost for good.
    #[serde(default)]
    pub taken_units_die: bool,
    #[serde(default)]
    pub illusion_immunity_protects: bool,
    #[serde(skip)]
    pub confirmed: bool,
    /// `Battle_Unit_Special_Stats`.
    pub node_aura: Option<Realm>,
    /// `Combat_Cast_Spell`.
    pub node_site: Option<Realm>,
    /// The land of the square of the map, and the ore on it.
    #[serde(default)]
    pub site_terrain: Option<f4x_def::map::TerrainClass>,
    #[serde(default)]
    pub site_ore: Option<f4x_def::map::FeatureId>,
    #[serde(default)]
    pub land: f4x_def::rules::battle_ground::SiteLand,
    /// The defenders lose their first turn.
    #[serde(default)]
    pub surprised: bool,
    /// The spells cast in the battle, those a counter stopped left out.
    #[serde(default)]
    pub casts: u32,
    pub vortices: Vec<vortex::Vortex>,
    #[serde(default)]
    pub traps: Vec<trap::Trap>,
    pub save_penalty: i32,
    pub spell_caster: Option<usize>,
    #[serde(default)]
    pub melee_vs_fliers: MeleeVsFliers,
    #[serde(default)]
    pub walls_cover_city: bool,
    pub city_cover: Vec<f4x_def::rules::SiegeCover>,
    #[serde(default)]
    pub death_immunity_exceptions: bool,
    #[serde(default)]
    pub magic_immunity_exceptions: bool,
    #[serde(default = "default_side_limit")]
    pub max_side: usize,
    /// Not saved: the game that loads the battle attaches its own.
    #[serde(skip)]
    pub content: content_ref::ContentRef,
    pub rng: GameRng,
    #[serde(default)]
    pub wizards: [WizardSheet; 2],
}

impl Battle {
    pub fn cast_counter_magic(&mut self, side: Side, strength: u32) {
        self.counter_magic[side.index()] = strength;
    }

    pub fn counter_magic_stops(&mut self, side: Side, difficulty: u32) -> bool {
        let drain = self.rules().counter_magic_drain;
        let reserve = &mut self.counter_magic[side.other().index()];
        let strength = *reserve;
        let tires_on_stops = self
            .content
            .rules
            .battle
            .changes
            .counter_magic_tires_on_stops;
        if !tires_on_stops {
            *reserve = reserve.saturating_sub(drain);
        }
        if self.content.rules.battle.counter_magic_pool.is_some() {
            let stops = self.reserve_stops(strength, difficulty);
            if stops && tires_on_stops {
                self.counter_magic[side.other().index()] = strength.saturating_sub(drain);
            }
            return stops;
        }
        f4x_def::rules::resistance::dispel_roll(
            &self.content.rules.battle,
            strength,
            difficulty,
            &mut self.rng,
        )
    }

    /// Cost over reserve is the chance to get through.
    fn reserve_stops(&mut self, strength: u32, difficulty: u32) -> bool {
        difficulty < strength && self.rng.roll(strength) > difficulty
    }

    pub fn node_stops(&mut self, realm: Option<Realm>, difficulty: u32) -> bool {
        let Some(node) = self.node_site else {
            return false;
        };
        if realm == Some(node) {
            return false;
        }
        let strength = self.content.rules.battle.node_counter_strength;
        if self.content.rules.battle.changes.node_counters_as_reserve {
            return self.reserve_stops(strength, difficulty);
        }
        f4x_def::rules::resistance::dispel_roll(
            &self.content.rules.battle,
            strength,
            difficulty,
            &mut self.rng,
        )
    }

    pub fn rules(&self) -> &BattleRules {
        &self.content.rules.battle
    }

    pub fn new(
        content: std::sync::Arc<f4x_def::content::Content>,
        attacker: PlayerId,
        defender: PlayerId,
        map: BattleMap,
        mut units: Vec<BattleUnit>,
        seed: u64,
    ) -> Self {
        for (i, u) in units.iter_mut().enumerate() {
            u.id = i;
        }
        let mut b = Self {
            attacker,
            defender,
            site: None,
            map,
            units,
            turn: 1,
            active: Side::Attacker,
            winner: None,
            counter_magic: [0, 0],
            meteors_fallen: [0, 0],
            casters: [None, None],
            fields: [Vec::new(), Vec::new()],
            city_damage: 0,
            wall_of_fire: false,
            fortress: false,
            computer_difficulty: None,
            computer_turns_percent: None,
            wall_of_darkness: false,
            wall_of_fire_of_city: false,
            wall_of_darkness_of_city: false,
            warded_realms: Vec::new(),
            summon_circles: Default::default(),
            magic: Default::default(),
            evil_omens: [false; 2],
            sky: Default::default(),
            attackers_flee_safely: false,
            taken_units_die: false,
            revival: Default::default(),
            overland: Default::default(),
            illusion_immunity_protects: false,
            confirmed: false,
            node_aura: None,
            node_site: None,
            site_terrain: None,
            site_ore: None,
            land: Default::default(),
            surprised: false,
            casts: 0,
            vortices: Vec::new(),
            traps: Vec::new(),
            save_penalty: 0,
            spell_caster: None,
            melee_vs_fliers: MeleeVsFliers::default(),
            walls_cover_city: false,
            city_cover: Vec::new(),
            death_immunity_exceptions: false,
            magic_immunity_exceptions: false,
            max_side: default_side_limit(),
            content: content_ref::ContentRef::new(content),
            rng: GameRng::new(seed),
            wizards: Default::default(),
        };
        b.bind_units();
        b
    }

    pub fn start(&mut self) -> Vec<BattleEvent> {
        self.grant_sapping_wall();
        let mut events = self.begin_side_turn();
        events.extend(self.check_winner());
        events
    }

    pub fn bind_units(&mut self) {
        let content = self.content.arc();
        for u in &mut self.units {
            u.bind(&content);
            u.set_wizards(self.wizards.clone());
        }
    }

    pub fn put_unit(&mut self, id: usize, mut unit: BattleUnit) {
        unit.bind(&self.content.arc());
        unit.set_wizards(self.wizards.clone());
        self.units[id] = unit;
    }

    pub fn set_wizard(&mut self, side: Side, wizard: WizardSheet) {
        self.wizards[side.index()] = wizard;
        self.bind_units();
    }

    pub fn player_of(&self, side: Side) -> PlayerId {
        match side {
            Side::Attacker => self.attacker,
            Side::Defender => self.defender,
        }
    }

    pub fn unit(&self, id: usize) -> Option<&BattleUnit> {
        self.units.get(id)
    }

    pub fn active_units(&self, side: Side) -> impl Iterator<Item = &BattleUnit> {
        self.units
            .iter()
            .filter(move |u| u.side == side && u.is_active())
    }

    pub fn unit_at(&self, cell: Pos) -> Option<&BattleUnit> {
        self.units.iter().find(|u| u.is_active() && u.cell == cell)
    }

    pub fn reachable(&self, unit: usize) -> Squares<HalfInt> {
        let Some(u) = self.units.get(unit).filter(|u| u.is_active()) else {
            return Default::default();
        };
        if self.is_tangled(u) {
            return Default::default();
        }
        if u.moves_left > 0 && u.moves_instantly() {
            return self.instant_squares(unit);
        }
        let taken = self.taken_squares();
        let occupied = |p: Pos| taken.contains_key(&p);
        self.map
            .reachable_as(u.cell, u.moves_left, u.mover(), &occupied)
            .entries()
            .filter(|&(p, _)| p != u.cell)
            .map(|(p, (c, _))| (p, c))
            .collect()
    }

    /// Whether an enemy beside the unit holds it by the feet.
    pub fn is_tangled(&self, u: &BattleUnit) -> bool {
        u.on_the_ground()
            && self.units.iter().any(|e| {
                e.is_active()
                    && e.side != u.side
                    && distance(e.cell, u.cell) == 1
                    && e.flag(UnitFlag::TanglesFeet)
            })
    }

    /// `Move_Battle_Unit`: no path is walked, and a unit with less left spends that.
    pub fn instant_squares(&self, unit: usize) -> Squares<HalfInt> {
        let cell = self.units[unit].cell;
        self.free_squares()
            .into_iter()
            .filter(|&p| p != cell)
            .map(|p| (p, self.map.movement().teleport))
            .collect()
    }

    /// Every square `is_occupied` holds for.
    pub fn taken_squares(&self) -> Squares<()> {
        let units = self.units.iter().filter(|u| u.is_active());
        let cells = units
            .map(|u| u.cell)
            .chain(self.vortices.iter().map(|v| v.cell));
        cells.map(|cell| (cell, ())).collect()
    }

    pub fn free_squares(&self) -> Vec<Pos> {
        let standing = self.units.iter().filter(|u| u.is_active());
        let standing: Squares<()> = standing.map(|u| (u.cell, ())).collect();
        let mut squares = Vec::new();
        for y in 0..crate::map::GRID_H {
            for x in 0..crate::map::GRID_W {
                let p = (x, y);
                let open = self.map.enter_cost(p, false).is_some() && !self.map.is_shut_tower(p);
                if open && !standing.contains_key(&p) {
                    squares.push(p);
                }
            }
        }
        squares
    }

    /// Moves whoever may no longer stand on one of these squares, where a wall has just risen: a wall keeps a
    /// defender in and an attacker out, as it does one that walks.
    pub fn clear_squares(&mut self, changed: &[Pos]) -> Vec<BattleEvent> {
        let mut events = Vec::new();
        for &cell in changed {
            let Some(unit) = self.unit_at(cell) else {
                continue;
            };
            let (id, inside) = (unit.id, unit.side == Side::Defender);
            if !self.map.may_stand(cell, unit.mover(), inside) {
                events.extend(self.move_aside(id, u32::MAX));
            }
        }
        events
    }

    /// Whether the unit can be on its square at all: not a flyer that lost its flight over water, rock or a tower.
    pub fn is_well_placed(&self, u: &BattleUnit) -> bool {
        let ground =
            self.map.enter_cost_as(u.cell, u.mover()).is_some() || self.map.is_ship_deck(u.cell);
        ground && !self.map.is_tower_shut_to(u.cell, u.mover())
    }

    /// Puts the unit on the nearest free square where it may stand, on its own side of the city's edge if two are
    /// as near. It costs no moves. A unit with nowhere to go within `most` squares stays.
    fn move_aside(&mut self, id: usize, most: u32) -> Option<BattleEvent> {
        let u = &self.units[id];
        let (cell, mover, inside) = (u.cell, u.mover(), u.side == Side::Defender);
        let to = (0..crate::map::GRID_H)
            .flat_map(|y| (0..crate::map::GRID_W).map(move |x| (x, y)))
            .filter(|&p| distance(cell, p) <= most)
            .filter(|&p| self.map.may_stand(p, mover, inside) && !self.is_occupied(p))
            .min_by_key(|&p| {
                let straight = (p.0 - cell.0).abs() + (p.1 - cell.1).abs();
                let across = self.map.in_city_area(p) != inside;
                (distance(cell, p), across, straight, p.1, p.0)
            })?;
        self.units[id].cell = to;
        Some(BattleEvent::Moved {
            unit: id,
            path: vec![to],
        })
    }

    /// What every command ends with: units that cannot be where they are move to a square beside it, if there is
    /// one (a flyer webbed far out over water hangs there), and a side may have won.
    pub fn settle(&mut self) -> Vec<BattleEvent> {
        let astray: Vec<usize> = self
            .units
            .iter()
            .filter(|u| u.is_active() && !self.is_well_placed(u))
            .map(|u| u.id)
            .collect();
        let mut events: Vec<BattleEvent> = astray
            .into_iter()
            .filter_map(|id| {
                // Nobody could ever leave the middle of a mountain on foot.
                let steep = self.map.is_steep(self.units[id].cell);
                self.move_aside(id, if steep { u32::MAX } else { 1 })
            })
            .collect();
        events.extend(self.check_winner());
        events
    }

    pub fn begin_side_turn(&mut self) -> Vec<BattleEvent> {
        let side = self.active;
        let mut events = Vec::new();
        if side == Side::Attacker {
            events.extend(self.turn_effects());
        }
        for u in self.units.iter_mut().filter(|u| u.side == side) {
            u.surfaced = false;
            u.merged_this_turn = false;
        }
        for u in &mut self.units {
            u.teleports_now = false;
            if let Some(owner) = u.turned_from.take() {
                u.side = owner;
            }
        }
        self.note_invisibility();
        let best = |f: fn(&BattleUnit) -> i32| self.active_units(side).map(f).max().unwrap_or(0);
        let march = best(|u| u.logistics);
        let supply = if self.turn == 2 {
            best(|u| u.supply)
        } else {
            0
        };
        for u in self.units.iter_mut().filter(|u| u.side == side) {
            u.set_march(march);
            if supply > 0 && u.own_ranged > 0 {
                u.set_ammo(u.ammo + supply);
            }
        }
        for u in self
            .units
            .iter_mut()
            .filter(|u| u.side == side && u.is_active())
        {
            u.refill_moves();
            u.attacked = false;
            u.revealed = false;
        }
        if let Some(caster) = &mut self.casters[side.index()] {
            caster.cast_this_turn = false;
        }
        self.vortex_new_turn(side);
        events.extend(self.open_boxes(side));
        self.shift_the_land(side);
        events.extend(self.find_ways_out(side));
        events.extend(self.spring_waters(side));
        events.extend(self.side_turn_effects(side));
        events.extend(self.lose_first_turn(side));
        events.extend(self.healing_auras(side));
        events.extend(self.junk_repairs(side));
        let surge = self.rules().fields.surge_recharge;
        let turn = self.turn;
        for u in self
            .units
            .iter_mut()
            .filter(|u| u.side == side && u.is_active())
        {
            u.casting.recharge();
            if let Some(s) = surge {
                if u.surge_regain > 0 && s.every > 0 && turn.is_multiple_of(s.every) {
                    u.casting.refill_slower_than(s.slower_than);
                }
            }
        }
        if side == Side::Attacker && self.map.is_city() {
            let inside = self
                .active_units(Side::Attacker)
                .filter(|u| self.map.in_city_area(u.cell))
                .count() as u32;
            self.city_damage += inside;
        }
        events
    }

    fn junk_repairs(&mut self, side: Side) -> Vec<BattleEvent> {
        let rules = &self.content.rules;
        let repairs: Vec<_> = self
            .active_units(side)
            .flat_map(|u| u.abilities.iter().map(|&a| (u.id, a)))
            .filter_map(|(by, a)| Some((by, rules.abilities.try_get(a)?.repair?)))
            .collect();
        let mut events = Vec::new();
        for (by, repair) in repairs {
            for id in 0..self.units.len() {
                let u = &self.units[id];
                let hurt = u.lost() * 100 > u.max_hit_points() * repair.below_percent;
                let barred = repair.own && id != by;
                if u.side != side || !u.is_active() || !u.has(repair.mark) || !hurt || barred {
                    continue;
                }
                let healed = self.units[id].heal_points(repair.heals, false);
                if healed > 0 {
                    events.push(BattleEvent::SpellHealed { unit: id, healed });
                }
            }
        }
        events
    }

    fn healing_auras(&mut self, side: Side) -> Vec<BattleEvent> {
        let rules = &self.content.rules;
        let points: i32 = self
            .active_units(side)
            .flat_map(|u| u.abilities.iter())
            .filter_map(|&a| rules.abilities.try_get(a))
            .map(|a| a.side_healing)
            .sum();
        let mut healed = std::collections::BTreeMap::new();
        for _ in 0..points {
            let hurt: Vec<usize> = (0..self.units.len())
                .filter(|&id| {
                    let u = &self.units[id];
                    u.side == side
                        && u.is_active()
                        && u.realm.is_none()
                        && u.sheet().hero.is_none()
                        && !u.unhealable
                        && u.healable() > 0
                })
                .collect();
            if hurt.is_empty() {
                break;
            }
            let id = hurt[self.rng.random_range(0..hurt.len())];
            *healed.entry(id).or_insert(0) += self.units[id].heal_points(1, false);
        }
        healed
            .into_iter()
            .filter(|&(_, n)| n > 0)
            .map(|(unit, healed)| BattleEvent::SpellHealed { unit, healed })
            .collect()
    }

    pub fn check_winner(&mut self) -> Vec<BattleEvent> {
        if self.winner.is_some() {
            return Vec::new();
        }
        // A side with every unit left lent to the enemy loses at once (wiki "Confusion").
        let all_lent = |s| {
            let mut mine = self
                .units
                .iter()
                .filter(|u| u.is_active() && u.turned_from.unwrap_or(u.side) == s);
            let any = mine.clone().next().is_some();
            any && mine.all(|u| u.turned_from.is_some())
        };
        let lost_to_confusion = [Side::Attacker, Side::Defender]
            .into_iter()
            .find(|&s| all_lent(s));
        let mut died = Vec::new();
        if let Some(loser) = lost_to_confusion {
            for u in &mut self.units {
                if u.is_active() && u.turned_from == Some(loser) {
                    u.kill();
                    u.status = Status::Dead;
                    died.push(u.id);
                }
            }
        }
        let alive = |s| {
            self.units
                .iter()
                .filter(|u| u.is_active() && u.turned_from.unwrap_or(u.side) == s)
                .count()
        };
        let mut exhausted = false;
        let winner = if alive(Side::Attacker) == 0 {
            Some(Side::Defender)
        } else if alive(Side::Defender) == 0 {
            Some(Side::Attacker)
        } else if self.turn > self.rules().turn_limit {
            exhausted = true;
            Some(Side::Defender)
        } else {
            None
        };
        self.winner = winner;
        if let Some(won) = winner {
            for u in self.units.iter_mut().filter(|u| u.status == Status::Merged) {
                if u.side == won {
                    u.status = Status::Active;
                } else {
                    u.slipped = true;
                    u.status = Status::Fled;
                }
            }
        }
        if winner.is_some() {
            for u in &mut self.units {
                // A lent unit goes back first: a taken unit lent back to its owner is still its taker's.
                if let Some(owner) = u.turned_from.take() {
                    u.side = owner;
                }
                if self.taken_units_die {
                    if u.bound_from.is_some() && u.lose_for_good() {
                        died.push(u.id);
                    }
                // ReMoM `End_Of_Combat`.
                } else if u.is_active() && u.bound_from.is_some() && winner == Some(u.side) {
                    u.kill();
                    u.status = Status::Dead;
                    u.damage_kinds[2] = u.damage_kinds[2].max(1);
                    died.push(u.id);
                }
                if let Some(owner) = u.bound_from.take() {
                    u.side = owner;
                }
            }
        }
        if winner.is_some() {
            let changes = self.content.rules.battle.changes.clone();
            let content = self.content.clone();
            for u in &mut self.units {
                let deserts = changes.confused_desert
                    && u.effects(&content.rules).contains(UnitEffect::Confusion);
                let returns_to_death = changes.animate_bonus.is_some() && u.animated_enemy;
                if deserts {
                    if u.lose_for_good() {
                        died.push(u.id);
                    }
                } else if u.is_active() && returns_to_death {
                    u.kill();
                    u.status = Status::Dead;
                    u.damage_kinds[2] = u.damage_kinds[2].max(1);
                    died.push(u.id);
                }
            }
        }
        let mut events: Vec<BattleEvent> = died
            .into_iter()
            .map(|unit| BattleEvent::UnitDied { unit })
            .collect();
        if exhausted {
            events.push(BattleEvent::Exhausted);
        }
        events.extend(winner.map(|winner| BattleEvent::Ended { winner }));
        events
    }

    pub fn check_unit(&self, unit: usize) -> Result<&BattleUnit, BattleError> {
        if self.winner.is_some() {
            return Err(BattleError::Over);
        }
        let u = self.units.get(unit).ok_or(BattleError::NoSuchUnit)?;
        if u.side != self.active || !u.is_active() {
            return Err(BattleError::NotYours);
        }
        Ok(u)
    }

    pub fn check_can_attack(u: &BattleUnit) -> Result<(), BattleError> {
        if u.attacked {
            return Err(BattleError::AlreadyAttacked);
        }
        if u.moves_left == 0 {
            return Err(BattleError::NoMovesLeft);
        }
        Ok(())
    }

    pub fn check_wall_attacker(&self, unit: usize, cell: Pos) -> Result<&BattleUnit, BattleError> {
        let u = self.check_unit(unit)?;
        Self::check_can_attack(u)?;
        if u.side != Side::Attacker || !self.crushes_walls(u) {
            return Err(BattleError::NotWallCrusher);
        }
        if !self.map.has_wall(cell) {
            return Err(BattleError::NoWall);
        }
        Ok(u)
    }

    pub fn attack_wall(&mut self, unit: usize, cell: Pos, ranged: bool) -> Vec<BattleEvent> {
        let destroyed = self.roll_wall_falls(ranged);
        if destroyed {
            self.map.break_wall(cell);
        }
        let shot_mana = self.rules().shot_mana;
        let u = &mut self.units[unit];
        u.revealed = true;
        if ranged {
            u.spend_shot(shot_mana, &self.content.rules);
            u.spend_ranged_moves(self.content.rules.battle.shot_moves);
        } else {
            u.spend_melee_moves();
        }
        vec![BattleEvent::WallAttacked {
            unit,
            cell,
            destroyed,
        }]
    }

    pub fn roll_wall_falls(&mut self, ranged: bool) -> bool {
        use rand::RngExt;
        let wall = &self.content.rules.battle.city_wall;
        let percent = if ranged {
            wall.crush_ranged_percent
        } else {
            wall.crush_melee_percent
        };
        self.rng.random_range(1..=100) <= percent
    }

    /// The position counts, not the attack (`Battle_Unit_Process_Attack`).
    pub fn city_defense_bonus(&self, hit: usize, from: usize) -> i32 {
        let (hit, from) = (&self.units[hit], &self.units[from]);
        if !self.map.is_walled()
            || !self.map.in_city_area(hit.cell)
            || self.map.in_city_area(from.cell)
        {
            return 0;
        }
        let rules = &self.content.rules.battle;
        if self.walls_cover_city || self.map.has_wall(hit.cell) {
            rules.wall_defence
        } else {
            rules.city_defence
        }
    }

    pub fn city_cover_abilities(&self, unit: usize) -> Vec<f4x_def::rules::Ability> {
        use f4x_def::rules::Ability;
        let u = &self.units[unit];
        if u.side != Side::Defender || !self.map.in_city_area(u.cell) {
            return Vec::new();
        }
        self.city_cover
            .iter()
            .filter(|c| c.inside)
            .map(|c| match c.instead {
                Some((has, then)) if u.has(Ability::new(has.num())) => Ability::new(then.num()),
                _ => Ability::new(c.grant.num()),
            })
            .collect()
    }

    pub fn apply_city_cover(&self, unit: usize, state: &mut crate::attack::DefenderState) {
        let cover = self.city_cover_abilities(unit);
        if !cover.is_empty() {
            state.immunities.add_abilities(&cover, &self.content.rules);
        }
    }

    pub fn garrison_defense_bonus(&self, unit: usize) -> i32 {
        if self.units[unit].side != Side::Defender || !(self.map.is_walled() || self.wall_of_fire) {
            return 0;
        }
        self.content.rules.battle.changes.garrison_defense
    }

    pub fn crush_wall_under(&mut self, attacker: usize, target: usize) -> Vec<BattleEvent> {
        let cell = self.units[target].cell;
        let a = &self.units[attacker];
        if a.side != Side::Attacker || !self.crushes_walls(a) || !self.map.has_wall(cell) {
            return Vec::new();
        }
        let ranged = distance(a.cell, cell) > 1;
        let destroyed = self.roll_wall_falls(ranged);
        if destroyed {
            self.map.break_wall(cell);
        }
        vec![BattleEvent::WallAttacked {
            unit: attacker,
            cell,
            destroyed,
        }]
    }

    pub fn blur_penalty(&self, attacker: usize, hit: usize) -> i32 {
        let blurred = self.now(hit).is_some_and(|u| u.blur())
            && !self.units[attacker].flag(UnitFlag::IllusionImmune)
            && !self.field_spares(&self.units[attacker], Field::Blur);
        if blurred {
            self.rules().to_hit.blur_penalty
        } else {
            0
        }
    }

    pub fn invisibility_penalty(&self, attacker: usize, hit: usize) -> i32 {
        if self.now(hit).is_some_and(|u| u.is_invisible())
            && !self.units[attacker].flag(UnitFlag::IllusionImmune)
        {
            distance(self.units[attacker].cell, self.units[hit].cell) as i32
                * self.rules().to_hit.invisibility_penalty_per_square
        } else {
            0
        }
    }

    pub fn unseen_miss(&self, attacker: usize, hit: usize) -> i32 {
        let rules = &self.rules().to_hit;
        let invisible = self.invisibility_miss(attacker, hit);
        let blurred = self.now(hit).is_some_and(|u| u.blur())
            && !self.units[attacker].flag(UnitFlag::IllusionImmune)
            && !self.field_spares(&self.units[attacker], Field::Blur);
        match (invisible > 0, blurred) {
            (true, true) if rules.blur_invisible_miss_percent > 0 => {
                rules.blur_invisible_miss_percent
            }
            (_, true) => invisible.max(rules.blur_miss_percent),
            _ => invisible,
        }
    }

    pub fn invisibility_miss(&self, attacker: usize, hit: usize) -> i32 {
        if self.now(hit).is_some_and(|u| u.is_invisible())
            && !self.units[attacker].flag(UnitFlag::IllusionImmune)
        {
            self.content
                .rules
                .abilities
                .by_num(32 /* invisibility */)
                .map_or(0, |a| a.miss_percent)
        } else {
            0
        }
    }

    pub fn seen_by(&self, viewer: Side, id: usize) -> bool {
        let Some(u) = self.units.get(id) else {
            return false;
        };
        if u.side == viewer || !self.now_of(u).is_invisible() || u.revealed {
            return true;
        }
        self.active_units(viewer)
            .any(|e| e.flag(UnitFlag::IllusionImmune) || distance(e.cell, u.cell) == 1)
    }

    pub fn ward_stops(&self, side: Side, realm: Option<f4x_def::rules::Realm>) -> bool {
        side == Side::Attacker && realm.is_some_and(|r| self.warded_realms.contains(&r))
    }

    pub fn burns_at_the_wall(&self, unit: usize) -> bool {
        let u = &self.units[unit];
        !u.flag(UnitFlag::Flies) && !u.moves_instantly()
    }

    /// The wall of fire burns who strikes into the city from outside it.
    pub(crate) fn burns_before_striking(&self, unit: usize, target: usize) -> bool {
        self.wall_of_fire
            && self.burns_at_the_wall(unit)
            && !self.map.in_city_area(self.units[unit].cell)
            && self.map.in_city_area(self.units[target].cell)
    }

    pub(crate) fn wall_fire(&self) -> attack::Combatant {
        attack::Combatant {
            strength: self.rules().wall_of_fire_strength,
            mode: Mode::Ranged,
            nature: AttackNature::magical(Realm::Chaos, &[DamageType::Fire]),
            ..attack::Combatant::default()
        }
    }

    pub fn burn(&mut self, unit: usize) -> Vec<BattleEvent> {
        let traits = f4x_def::rules::effects::DamageTraits {
            area: true,
            ..Default::default()
        };
        let fire = self.wall_fire();
        let dmg = self.spell_damage(unit, fire.strength, &traits, fire.nature);
        self.spell_events_for_damage(unit, dmg, fire.nature.types)
    }

    /// The original's code forgets the innate immunity; its help text allows it, and so do we.
    pub fn blocked_by_darkness(&self, unit: usize, target: usize) -> bool {
        let shooter = self.map.in_city_area(self.units[unit].cell);
        let shot = self.map.in_city_area(self.units[target].cell);
        let across = if self.rules().changes.wall_of_darkness_both_ways {
            shot != shooter
        } else {
            shot && !shooter
        };
        self.wall_of_darkness && across && !self.units[unit].flag(UnitFlag::IllusionImmune)
    }

    pub fn check_target(&self, unit: usize, target: usize) -> Result<&BattleUnit, BattleError> {
        let t = self.units.get(target).ok_or(BattleError::NoSuchUnit)?;
        if !t.is_active() || t.side == self.units[unit].side {
            return Err(BattleError::BadTarget);
        }
        if !self.seen_by(self.units[unit].side, target) {
            return Err(BattleError::Unseen);
        }
        Ok(t)
    }

    pub fn apply(&mut self, command: BattleCommand) -> Result<Vec<BattleEvent>, BattleError> {
        if self.winner.is_some() {
            return Err(BattleError::Over);
        }
        let mut events = Vec::new();
        match command {
            BattleCommand::Move { unit, to } => {
                let u = self.check_unit(unit)?;
                if u.moves_left == 0 {
                    return Err(BattleError::NoMovesLeft);
                }
                if self.is_tangled(u) {
                    return Err(BattleError::Unreachable);
                }
                if to == u.cell {
                    return Err(BattleError::Unreachable);
                }
                if u.moves_instantly() {
                    let cost = *self
                        .instant_squares(unit)
                        .get(&to)
                        .ok_or(BattleError::Unreachable)?;
                    let left = u.moves_left.saturating_sub(cost);
                    let u = &mut self.units[unit];
                    u.cell = to;
                    u.set_moves_left(left);
                    events.push(BattleEvent::Moved {
                        unit,
                        path: vec![to],
                    });
                } else {
                    let taken = self.taken_squares();
                    let occupied = |p: Pos| taken.contains_key(&p);
                    let reach = self
                        .map
                        .reachable_as(u.cell, u.moves_left, u.mover(), &occupied);
                    let (cost, _) = *reach.get(&to).ok_or(BattleError::Unreachable)?;
                    let mut path = vec![to];
                    let mut at = to;
                    while let Some(&(_, from)) = reach.get(&at) {
                        if from == u.cell {
                            break;
                        }
                        path.push(from);
                        at = from;
                    }
                    path.reverse();
                    let left = u.moves_left.saturating_sub(cost);
                    let mut burned = Vec::new();
                    let mut stopped = false;
                    if self.wall_of_fire && self.burns_at_the_wall(unit) {
                        let mut cell = u.cell;
                        for (i, &step) in path.iter().enumerate() {
                            if !self.map.in_city_area(cell) && self.map.in_city_area(step) {
                                burned = self.burn(unit);
                                if !self.units[unit].is_active() {
                                    path.truncate(i);
                                    stopped = true;
                                    break;
                                }
                            }
                            cell = step;
                        }
                    }
                    let u = &mut self.units[unit];
                    u.cell = path.last().copied().unwrap_or(u.cell);
                    u.set_moves_left(left);
                    if !stopped || !path.is_empty() {
                        events.push(BattleEvent::Moved { unit, path });
                    }
                    events.extend(burned);
                }
            }
            BattleCommand::Attack { unit, target } => {
                let u = self.check_unit(unit)?;
                Self::check_can_attack(u)?;
                let t = self.check_target(unit, target)?;
                if distance(u.cell, t.cell) != 1 {
                    return Err(BattleError::NotAdjacent);
                }
                if self.burns_before_striking(unit, target) {
                    events.extend(self.burn(unit));
                }
                if self.units[unit].is_active() {
                    events.extend(self.melee(unit, target));
                }
            }
            BattleCommand::Shoot { unit, target } => {
                let u = self.check_unit(unit)?;
                Self::check_can_attack(u)?;
                if !matches!(u.ranged_kind, RangedKind::Missile | RangedKind::Magic)
                    || self.now_of(u).ranged() <= 0
                {
                    return Err(BattleError::NoRangedAttack);
                }
                if u.ammo <= 0 {
                    return Err(BattleError::OutOfAmmo);
                }
                self.check_target(unit, target)?;
                if self.blocked_by_darkness(unit, target) {
                    return Err(BattleError::WallOfDarkness);
                }
                events.extend(self.shoot(unit, target));
            }
            BattleCommand::AttackWall { unit, cell } => {
                let u = self.check_wall_attacker(unit, cell)?;
                if distance(u.cell, cell) != 1 {
                    return Err(BattleError::NotAdjacent);
                }
                events.extend(self.attack_wall(unit, cell, false));
            }
            BattleCommand::ShootWall { unit, cell } => {
                let u = self.check_wall_attacker(unit, cell)?;
                if !matches!(u.ranged_kind, RangedKind::Missile | RangedKind::Magic)
                    || self.now_of(u).ranged() <= 0
                {
                    return Err(BattleError::NoRangedAttack);
                }
                if u.ammo <= 0 {
                    return Err(BattleError::OutOfAmmo);
                }
                events.extend(self.attack_wall(unit, cell, true));
            }
            BattleCommand::Cast { .. }
            | BattleCommand::UnitCast { .. }
            | BattleCommand::SummonDemon { .. } => {
                return Err(BattleError::Spell(SpellError::NeedsGame))
            }
            BattleCommand::Merge { unit } => {
                let u = self.check_unit(unit)?;
                if !u.can_merge() {
                    return Err(BattleError::CannotMerge);
                }
                let u = &mut self.units[unit];
                u.status = Status::Merged;
                u.merged_this_turn = true;
                u.end_moves();
                events.push(BattleEvent::Merged { unit });
            }
            BattleCommand::Surface { unit, to } => {
                let u = self.units.get(unit).ok_or(BattleError::NoSuchUnit)?;
                if u.side != self.active || u.status != Status::Merged || u.merged_this_turn {
                    return Err(BattleError::NotMerged);
                }
                if !self.free_squares().contains(&to) {
                    return Err(BattleError::Unreachable);
                }
                let u = &mut self.units[unit];
                u.status = Status::Active;
                u.cell = to;
                u.surfaced = true;
                u.refill_moves();
                u.attacked = false;
                events.push(BattleEvent::Surfaced { unit, cell: to });
            }
            BattleCommand::Done { unit } => {
                self.check_unit(unit)?;
                self.units[unit].end_moves();
                self.units[unit].attacked = true;
            }
            BattleCommand::MoveVortex { index, to } => {
                events.extend(self.steer_vortex(index, to)?);
            }
            BattleCommand::EndTurn => {
                events.extend(self.spring_traps(self.active));
                events.extend(self.ground_hazards(self.active));
                self.active = self.active.other();
                if self.active == Side::Attacker {
                    self.turn += 1;
                }
                events.push(BattleEvent::TurnStarted {
                    side: self.active,
                    turn: self.turn,
                });
                events.extend(self.begin_side_turn());
            }
            BattleCommand::Flee => {
                let side = self.active;
                for u in self.units.iter_mut().filter(|u| u.side == side) {
                    if u.status == Status::Merged {
                        u.slipped = true;
                        u.status = Status::Fled;
                    } else if u.is_active() {
                        u.status = Status::Fled;
                    }
                }
                events.push(BattleEvent::Fled { side });
            }
        }
        events.extend(self.settle());
        Ok(events)
    }

    pub fn flight_loss_percent(&self, u: &BattleUnit) -> u32 {
        if u.status == Status::Merged {
            return 0;
        }
        if u.is_held(&self.content.rules) {
            return 100;
        }
        if u.side == Side::Attacker && self.attackers_flee_safely {
            return 0;
        }
        let hero = u.unit_id.is_some_and(|id| {
            self.content.rules.units.get(id).kind == f4x_def::rules::UnitKind::Hero
        });
        let fastest = self
            .units
            .iter()
            .filter(|e| e.side != u.side)
            .map(|e| e.sheet().overland_moves)
            .max()
            .unwrap_or(0);
        self.content
            .rules
            .battle
            .flee
            .loss(hero, u.sheet().overland_moves, fastest)
    }

    pub(crate) fn work_out_worth(&self, u: &BattleUnit) -> f32 {
        let rules = &self.content.rules;
        let Some(def) = u.unit_id.map(|d| rules.units.get(d)) else {
            return 0.0;
        };
        let heroism = |spell: SpellId| {
            rules
                .spells
                .get(spell)
                .has_hook(f4x_def::rules::hook_name::HEROISM)
        };
        let owner = self.player_of(u.sheet().home);
        let mut spells = u
            .sheet()
            .enchantments
            .iter()
            .filter(|&&s| !heroism(s))
            .count();
        let mut curses = 0;
        for (spell, caster) in u.combat_spells() {
            if heroism(spell) {
                continue;
            }
            if caster == owner {
                spells += 1;
            } else {
                curses += 1;
            }
        }
        let factor = rules
            .estimate
            .carried_factor(u.sheet().items as usize, spells, curses);
        let health = (u.hit_points().max(0) as f32 / u.max_hit_points().max(1) as f32).min(1.0);
        rules.unit_worth(def, u.level()) * factor * health
    }

    pub fn fighter(&self, id: usize, vs_flier_blocked: bool) -> Fighter {
        let u = self.now_of(&self.units[id]);
        let rules = &self.content.rules;
        let mut melee = u.melee_combatant(rules, self.magic_immunity_exceptions);
        if vs_flier_blocked {
            // Divergence 26: by setting, walkers reach fliers not at all (the original), at half, or in full.
            melee.strength = self.melee_vs_fliers.strength(melee.strength);
        }
        Fighter {
            melee,
            thrown: u.thrown_combatant(rules, self.magic_immunity_exceptions),
            thrown_second: u.thrown_second_combatant(rules, self.magic_immunity_exceptions),
            gaze: u.gaze_combatant(rules, self.magic_immunity_exceptions),
            first_strike: u.flag(UnitFlag::FirstStrike),
            negate_first_strike: u.flag(UnitFlag::NegatesFirstStrike),
            first_strike_most: rules
                .abilities
                .by_num(22 /* first_strike */)
                .map_or(0, |a| a.first_blow_most),
            hasted: u.is_hasted(),
            state: u.defender_state(rules),
        }
    }

    pub fn power_drained(&mut self, unit: usize, amount: i32) -> Option<BattleEvent> {
        let lost = self.units[unit].drain_power(amount);
        (lost > 0).then_some(BattleEvent::PowerDrained { unit, amount: lost })
    }

    fn bloodlust_strength(&self, by: usize, against: usize, strength: i32) -> i32 {
        let rules = &self.content.rules;
        let target = &self.units[against];
        let effects = self.units[by].effects(rules);
        let lusts = effects.contains(UnitEffect::BloodLust) && target.sheet().hero.is_none();
        if target.is_fantastic() || !(lusts || effects.contains(UnitEffect::Frenzy)) {
            return strength;
        }
        strength * rules.config.spell_effects.blood_lust_percent / 100
    }

    pub fn melee_fighters(&self, att: usize, def: usize) -> (Fighter, Fighter) {
        let _held = self.hold();
        let reach_blocked =
            self.units[def].flag(UnitFlag::Flies) && !self.units[att].flag(UnitFlag::Flies);
        let mut a = self.fighter(att, reach_blocked);
        let mut d = self.fighter(def, false);
        a.state.defense += self.city_defense_bonus(att, def) + self.garrison_defense_bonus(att);
        d.state.defense += self.city_defense_bonus(def, att) + self.garrison_defense_bonus(def);
        self.apply_city_cover(att, &mut a.state);
        self.apply_city_cover(def, &mut d.state);
        for (fighter, hits, hit) in [(&mut a, att, def), (&mut d, def, att)] {
            let penalty = self.invisibility_penalty(hits, hit) + self.blur_penalty(hits, hit);
            fighter.melee.to_hit -= penalty;
            fighter.melee.miss_percent = self.unseen_miss(hits, hit);
            for t in [
                &mut fighter.thrown,
                &mut fighter.thrown_second,
                &mut fighter.gaze,
            ]
            .into_iter()
            .flatten()
            {
                t.to_hit -= penalty;
                t.miss_percent = fighter.melee.miss_percent;
            }
        }
        a.melee.strength = self.bloodlust_strength(att, def, a.melee.strength);
        d.melee.strength = self.bloodlust_strength(def, att, d.melee.strength);
        (a, d)
    }

    pub fn melee(&mut self, att: usize, def: usize) -> Vec<BattleEvent> {
        let (mut a, mut d) = self.melee_fighters(att, def);
        let stopped_def = d.state.immunities.stopped_by(a.melee.types());
        let stopped_att = a.state.immunities.stopped_by(d.melee.types());
        let rng: &mut dyn Rng = &mut self.rng;
        let out = attack::melee_exchange(&self.content.rules.battle, &mut a, &mut d, rng);
        let mut events = vec![BattleEvent::Attacked {
            attacker: att,
            defender: def,
            dealt: out.dealt.points,
            dealt_kills: out.dealt.kills,
            taken: out.taken.points,
            taken_kills: out.taken.kills,
        }];
        if let Some(by) = stopped_def.filter(|_| out.dealt.points == 0) {
            events.push(BattleEvent::Unharmed {
                attacker: att,
                defender: def,
                by,
            });
        }
        if let Some(by) = stopped_att.filter(|_| out.taken.points == 0) {
            events.push(BattleEvent::Unharmed {
                attacker: def,
                defender: att,
                by,
            });
        }
        self.units[att].set_from(&a.state);
        self.units[def].set_from(&d.state);
        self.units[def].record(out.dealt);
        self.units[att].record(out.taken);
        self.units[att].heal_kinds(out.dealt.healed);
        self.units[def].heal_kinds(out.taken.healed);
        self.units[att].revealed = true;
        self.units[att].spend_melee_moves();
        let struck_back = d.melee.strength > 0;
        for (id, fought) in [(att, true), (def, struck_back)] {
            let gain = self.units[id].battlemage;
            if fought && gain > 0 {
                self.units[id].regain_mana(gain);
            }
        }
        for (id, mana_lost) in [(def, out.dealt.mana_lost), (att, out.taken.mana_lost)] {
            events.extend(self.power_drained(id, mana_lost));
        }
        for id in [att, def] {
            if !self.units[id].is_active() {
                events.push(BattleEvent::UnitDied { unit: id });
            }
        }
        events.extend(self.crush_wall_under(att, def));
        events
    }

    pub fn shot_of(&self, att: usize, def: usize) -> (attack::Combatant, attack::DefenderState) {
        let _held = self.hold();
        let penalty = {
            let a = &self.units[att];
            if a.ranged_kind == RangedKind::Missile
                && !a.shoots_without_range_penalty(&self.content.rules)
            {
                self.content.rules.battle.to_hit.range_penalty(
                    distance(a.cell, self.units[def].cell),
                    a.flag(UnitFlag::LongRange),
                )
            } else {
                0
            }
        };
        let a = self.now_of(&self.units[att]);
        let penalty = penalty + self.invisibility_penalty(att, def) + self.blur_penalty(att, def);
        let plus = if a.ranged_kind == RangedKind::Missile {
            a.weapon_plus(&self.content.rules)
        } else {
            0
        };
        let miss = self.unseen_miss(att, def);
        let mut shooter = a.combatant(
            Mode::Ranged,
            a.ranged(),
            a.to_hit() + a.bonus().shot_to_hit + plus + a.ranged_plus + a.shot_plus - penalty,
            &self.content.rules,
            self.magic_immunity_exceptions,
            a.bonus(),
        );
        shooter.miss_percent = miss;
        let mut state = self
            .now_of(&self.units[def])
            .defender_state(&self.content.rules);
        state.defense += self.city_defense_bonus(def, att) + self.garrison_defense_bonus(def);
        self.apply_city_cover(def, &mut state);
        (shooter, state)
    }

    pub fn shoot(&mut self, att: usize, def: usize) -> Vec<BattleEvent> {
        let (shooter, mut state) = self.shot_of(att, def);
        let a = self.now_of(&self.units[att]);
        let figures = a.figures;
        let volleys = if a.is_hasted() { 2 } else { 1 };
        let shot_mana = self.rules().shot_mana;
        let stopped = state.immunities.stopped_by(shooter.types());
        let mut dmg = Damage::default();
        for volley in 0..volleys {
            if volley > 0 && (self.units[att].ammo <= 0 || state.figures == 0) {
                break;
            }
            let rng: &mut dyn Rng = &mut self.rng;
            let d = attack::ranged_attack(
                &self.content.rules.battle,
                &shooter,
                figures,
                &mut state,
                rng,
            );
            self.units[def].set_from(&state);
            self.units[def].record(d);
            let a = &mut self.units[att];
            if d.healed > 0 {
                a.heal_points(d.healed, true);
            }
            a.spend_shot(shot_mana, &self.content.rules);
            dmg += d;
        }
        let a = &mut self.units[att];
        a.revealed = true;
        a.spend_ranged_moves(self.content.rules.battle.shot_moves);
        let mut events = vec![BattleEvent::Shot {
            attacker: att,
            defender: def,
            dealt: dmg.points,
            kills: dmg.kills,
        }];
        if let Some(by) = stopped.filter(|_| dmg.points == 0) {
            events.push(BattleEvent::Unharmed {
                attacker: att,
                defender: def,
                by,
            });
        }
        events.extend(self.power_drained(def, dmg.mana_lost));
        if !self.units[def].is_active() {
            events.push(BattleEvent::UnitDied { unit: def });
        }
        events.extend(self.crush_wall_under(att, def));
        events
    }
}
