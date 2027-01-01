//! What the land under a battle does to the field and to who stands on it (`battle.ron`, `ground`; Warlord's
//! `EnterCombat.CAS`, `CombatEndTurn.CAS` and `UnitCalc.CAS`; `docs/warlord.md`).

use f4x_def::rules::battle_ground::{
    CurseKind, GroundHazard, Harm, HomeBonus, SiegeCurses, Spares, Tactics,
};
use f4x_def::rules::realm::Realm;
use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::unit_flag::{UnitFlag, UnitFlags};
use f4x_def::rules::{BattleGround, SpellId, UnitKind};
use rand::Rng;

use super::facts::GroundFacts;
use super::{Battle, BattleEvent};
use crate::attack::{process_attack, unblockable, Combatant, Damage};
use crate::battlemagic::caster::SpellAim;
use crate::battlemagic::field::Field;
use crate::battlemagic::spell::Cast;
use crate::battlemagic::spell_type::{warp_mods, SpellType};
use crate::map::{city_deployment, deployment, Pos, GRID_H, GRID_W, STRUCTURE};
use crate::side::Side;
use crate::unit::{BattleUnit, WarpKind};

fn squares() -> impl Iterator<Item = Pos> {
    (0..GRID_H).flat_map(|y| (0..GRID_W).map(move |x| (x, y)))
}

impl Battle {
    pub fn ground_at(&self, pos: Pos) -> BattleGround {
        self.map.ground(pos, self.site_terrain)
    }

    fn percent(&mut self, percent: u32) -> bool {
        percent > 0 && self.roll(100) <= percent
    }

    fn spared_squares(&self, spares: Spares) -> Vec<Pos> {
        let mut out = Vec::new();
        if spares == Spares::Nothing {
            return out;
        }
        if self.map.is_city() {
            out.extend(self.map.city_squares());
        }
        out.push(STRUCTURE);
        if spares == Spares::Start {
            let rules = &self.rules().deployment;
            for attacker in [true, false] {
                out.extend(if self.map.is_city() {
                    let wall = &self.rules().city_wall;
                    city_deployment(rules, wall, attacker, usize::MAX, false)
                } else {
                    deployment(rules, attacker, usize::MAX)
                });
            }
            out.extend(self.units.iter().map(|u| u.cell));
        }
        out
    }

    /// As the battle begins, the land shows on the field.
    pub(crate) fn turn_the_land(&mut self) {
        let content = self.content.clone();
        let ground = &content.rules.battle.ground;
        let land = self.land;
        for turn in ground.turns.iter().filter(|t| t.at.holds(&land)) {
            let spared = self.spared_squares(turn.spares);
            for pos in squares() {
                if !self.map.may_be_laid(pos)
                    || spared.contains(&pos)
                    || !turn.from.contains(&self.ground_at(pos))
                {
                    continue;
                }
                if self.percent(turn.percent) {
                    self.map.lay(pos, turn.to);
                }
            }
        }
    }

    /// As a side's turn begins, the ground of some places changes under the armies.
    pub(crate) fn shift_the_land(&mut self, side: Side) {
        let content = self.content.clone();
        for shift in &content.rules.battle.ground.shifts {
            if shift.attacker_turn != (side == Side::Attacker) || !shift.at.holds(&self.land) {
                continue;
            }
            for pos in squares().filter(|&p| p != STRUCTURE) {
                let laid = self.map.laid(pos);
                let bare = laid.is_none() && self.ground_at(pos) != BattleGround::Grass;
                if laid != shift.from || bare || !self.map.may_be_laid(pos) {
                    continue;
                }
                if self.percent(shift.percent) {
                    self.map.lay(pos, shift.to);
                }
            }
        }
    }

    pub(crate) fn break_storms(&mut self) {
        let content = self.content.clone();
        for storm in &content.rules.battle.ground.storms {
            if !storm.at.holds(&self.land) {
                continue;
            }
            let roll = self.roll(100);
            for &(spell, percent) in &storm.spells {
                let field = content.rules.spells.try_get(spell).and_then(Field::of);
                if let (true, Some(field)) = (roll <= percent, field) {
                    for side in [Side::Attacker, Side::Defender] {
                        self.raise_field(side, field, spell);
                    }
                }
            }
        }
    }

    fn tactics(&self, side: Side) -> Option<&Tactics> {
        let retorts = &self.content.rules.retorts;
        self.wizards[side.index()]
            .retorts
            .iter()
            .find_map(|&r| retorts.try_get(r)?.tactics.as_ref())
    }

    /// Whether the attacker's tactics cost the defenders their first turn.
    pub(crate) fn is_surprise(&self, ground: &GroundFacts) -> bool {
        let Some(tactics) = self.tactics(Side::Attacker).filter(|t| t.surprises) else {
            return false;
        };
        let guarded = ground.guarded_node || ground.city.as_ref().is_some_and(|c| c.fortress);
        if guarded || self.tactics(Side::Defender).is_some_and(|t| t.surprises) {
            return false;
        }
        let abilities = &self.content.rules.abilities;
        !self.active_units(Side::Defender).any(|u| {
            let power = |a| abilities.try_get(a).map_or(0, |d| d.power);
            let bright = tactics
                .power_warns_above
                .is_some_and(|most| u.abilities.iter().any(|&a| power(a) > most));
            bright
                || u.enchantments
                    .iter()
                    .any(|s| tactics.spells_warn.contains(s))
        })
    }

    pub(crate) fn lose_first_turn(&mut self, side: Side) -> Option<BattleEvent> {
        if side != Side::Defender || !std::mem::take(&mut self.surprised) {
            return None;
        }
        for u in self
            .units
            .iter_mut()
            .filter(|u| u.side == side && u.is_active())
        {
            u.end_moves();
            u.attacked = true;
        }
        Some(BattleEvent::Surprised { side })
    }

    /// What the score options of the game bring into a battle as it begins.
    pub(crate) fn play_options(&mut self, site: f4x_def::map::Position, node: Option<Realm>) {
        let content = self.content.clone();
        let options = &content.rules.battle.options;
        if let Some(realm) = node.filter(|_| !self.wizards[Side::Defender.index()].is_wizard) {
            for help in options.node_help.iter().filter(|h| h.realm == realm) {
                let at = (site.x + site.y) as usize % help.fields.len().max(1);
                if let Some(&(_, spell)) = help.fields.get(at) {
                    self.help_side(Side::Defender, spell);
                }
                for id in self.enemies_of(Side::Attacker) {
                    self.give_one_of(id, &help.gifts);
                }
            }
        }
        for side in [Side::Attacker, Side::Defender] {
            if self.wizards[side.index()].is_wizard || options.creature_help.is_empty() {
                continue;
            }
            for id in self.enemies_of(side.other()) {
                let Some(realm) = self.units[id]
                    .realm
                    .filter(|_| self.units[id].is_fantastic())
                else {
                    continue;
                };
                for help in options.creature_help.iter().filter(|h| h.realm == realm) {
                    let mut roll = self.roll(100);
                    for &(percent, spell) in &help.fields {
                        if roll <= percent {
                            self.help_side(side, spell);
                            break;
                        }
                        roll -= percent;
                    }
                    self.give_one_of(id, &help.gifts);
                }
            }
        }
        if options.resistance_dice.is_empty() {
            return;
        }
        for id in 0..self.units.len() {
            let mut roll = self.roll(100);
            for &(percent, more) in &options.resistance_dice {
                if roll <= percent {
                    use f4x_def::rules::stats::{ModOp, Modifier, Source, Stat};
                    let fate = Modifier::new(Stat::Resistance, ModOp::Add, more, Source::Other);
                    self.units[id].sheet_mut().modifiers.push(fate);
                    break;
                }
                roll -= percent;
            }
        }
    }

    /// The spell works for a side as if its wizard had cast it.
    fn help_side(&mut self, side: Side, spell: SpellId) {
        let content = self.content.clone();
        let Some(def) = content.rules.spells.try_get(spell) else {
            return;
        };
        if let Some(field) = Field::of(def) {
            self.raise_field(side, field, spell);
        } else if let Some(kind) = SpellType::of(spell, def) {
            let player = match side {
                Side::Attacker => self.attacker,
                Side::Defender => self.defender,
            };
            self.apply_spell(&Cast {
                spell,
                def,
                kind,
                side,
                player,
                aim: SpellAim::None,
                pool: def.cost as i32,
            });
        }
    }

    fn give_one_of(&mut self, id: usize, gifts: &[SpellId]) {
        if !gifts.is_empty() {
            let at = self.roll(gifts.len() as u32) as usize - 1;
            let caster = match self.units[id].side {
                Side::Attacker => self.attacker,
                Side::Defender => self.defender,
            };
            self.lay_enchantment(id, gifts[at], caster);
        }
    }

    fn put_in_stasis(&mut self, id: usize) {
        let u = &mut self.units[id];
        u.in_stasis = true;
        u.attacked = true;
        u.end_moves();
    }

    /// A Time Stop of the attacker holds the defenders that fail their save.
    pub(crate) fn stop_defenders(&mut self) {
        let content = self.content.clone();
        let stops: Vec<(Realm, i32)> = self.wizards[Side::Attacker.index()]
            .globals
            .iter()
            .filter_map(|&s| content.rules.spells.try_get(s))
            .filter_map(|d| Some((d.realm, d.stops_defenders?)))
            .collect();
        for (realm, modifier) in stops {
            for id in self.enemies_of(Side::Attacker) {
                if self.resist_fails(id, Some(realm), modifier) {
                    self.put_in_stasis(id);
                }
            }
        }
    }

    pub(crate) fn curse_attackers(&mut self, rows: &SiegeCurses) {
        let shared = rows.one_roll.then(|| self.roll(100));
        for id in self.enemies_of(Side::Defender) {
            let content = self.content.clone();
            let u = &self.units[id];
            let proof = |t| u.is_immune_to(&[t], &content.rules);
            if rows.magic_immune_spared && proof(f4x_def::rules::damage_type::DamageType::Magic) {
                continue;
            }
            let mut roll = shared.unwrap_or_else(|| self.roll(100));
            for curse in &rows.curses {
                if roll > curse.percent {
                    roll -= curse.percent;
                    continue;
                }
                let u = &self.units[id];
                let hero = u
                    .unit_id
                    .is_some_and(|d| content.rules.units.get(d).kind == UnitKind::Hero);
                let proof = !curse.types.is_empty()
                    && curse
                        .types
                        .iter()
                        .all(|&t| u.is_immune_to(&[t], &content.rules));
                let spared = curse
                    .resistance_below
                    .is_some_and(|r| u.own_resistance >= r)
                    || (curse.only_flying && !u.flag(UnitFlag::Flies))
                    || (curse.spares_fantastic && u.is_fantastic())
                    || curse.spares_abilities.iter().any(|&a| u.has(a))
                    || u.race().is_some_and(|r| curse.spares_races.contains(&r));
                if !proof && !spared && !(hero && curse.spares_heroes) {
                    self.lay_curse(id, curse.kind);
                }
                break;
            }
        }
    }

    fn lay_curse(&mut self, id: usize, kind: CurseKind) {
        let content = self.content.clone();
        let caster = self.defender;
        let warp = |b: &mut Battle, kind| {
            if let Some(spell) = UnitEffect::WarpCreature.spell_in(&content.rules) {
                let mods = warp_mods(kind, spell, b.rules());
                b.enchant_unit(id, spell, caster, &mods, &[]);
                b.units[id].warp = Some(kind);
                b.units[id].warped.push(kind);
            }
        };
        match kind {
            CurseKind::Spell(spell) => self.lay_curse_spell(id, spell),
            CurseKind::ByKind { creature, other } => {
                let fantastic = self.units[id].is_fantastic();
                self.lay_curse_spell(id, if fantastic { creature } else { other });
            }
            CurseKind::WarpAttack => warp(self, WarpKind::Attack),
            CurseKind::WarpDefense => warp(self, WarpKind::Defense),
            CurseKind::WarpResistance => warp(self, WarpKind::Resistance),
            CurseKind::Stasis => self.put_in_stasis(id),
            CurseKind::Frozen(turns) => self.units[id].freeze(turns),
            CurseKind::NoAmmo => self.units[id].set_ammo(0),
        }
    }

    fn lay_curse_spell(&mut self, id: usize, spell: SpellId) {
        let content = self.content.clone();
        let Some(def) = content.rules.spells.try_get(spell) else {
            return;
        };
        let caster = self.defender;
        if let Some(SpellType::Turn { bind, .. }) = SpellType::of(spell, def) {
            if bind {
                self.enchant_unit(id, spell, caster, &[], &[]);
            }
            self.change_sides(id, Side::Defender);
        } else {
            self.lay_enchantment(id, spell, caster);
        }
    }

    fn is_at_home(&self, u: &BattleUnit) -> bool {
        let home = &self.rules().ground.home;
        let race = u.race();
        let of_race = (self.rules().ground.home_races.iter())
            .filter(|(r, _)| Some(*r) == race)
            .map(|(_, on)| on);
        let of_unit = (self.rules().ground.home_units.iter())
            .filter(|(n, _)| Some(*n) == u.unit_id)
            .map(|(_, on)| on);
        let mut grounds = (home.iter().filter(|h| u.flag(h.flag)).map(|h| &h.on))
            .chain(of_race)
            .chain(of_unit)
            .peekable();
        if grounds.peek().is_none() {
            return false;
        }
        let ground = self.ground_at(u.cell);
        grounds.any(|on| on.contains(&ground))
    }

    /// What a unit that knows the ground it stands on fights better by.
    pub(crate) fn home_bonus(&self, u: &BattleUnit) -> Option<HomeBonus> {
        let bonus = self.bonus_at_home(u);
        (self.is_at_home(u) && !(bonus.on_foot && u.flag(UnitFlag::Flies))).then_some(bonus)
    }

    fn bonus_at_home(&self, u: &BattleUnit) -> HomeBonus {
        let ground = &self.rules().ground;
        let creature = ground.home_creatures.filter(|_| u.is_fantastic());
        creature.unwrap_or_else(|| {
            self.tactics(u.side)
                .filter(|_| ground.home_creatures.is_none() || !u.is_fantastic())
                .map_or(ground.home_bonus, |t| t.home_bonus)
        })
    }

    /// What a unit that fights better at home shoots better by from higher ground.
    pub(crate) fn vantage(&self, u: &BattleUnit) -> i32 {
        let Some((ground, percent)) = self.rules().ground.vantage else {
            return 0;
        };
        let knows = self.bonus_at_home(u) != HomeBonus::default();
        if knows && u.has_ranged_attack() && self.ground_at(u.cell) == ground {
            percent
        } else {
            0
        }
    }

    pub(crate) fn given_by_ground(&self, u: &BattleUnit) -> UnitFlags {
        let Some(tactics) = self.tactics(u.side) else {
            return UnitFlags::NONE;
        };
        let mut given = UnitFlags::NONE;
        for &(with, gives) in &tactics.gives {
            if u.flag(with) {
                given.insert(gives);
            }
        }
        if self.is_at_home(u) {
            given.union(UnitFlags::of(&tactics.home_gives));
        }
        given
    }

    fn is_spared(&self, u: &BattleUnit, hazard: &GroundHazard) -> bool {
        let rules = &self.content.rules;
        hazard.spares.iter().any(|&f| u.flag(f))
            || hazard.types.iter().any(|&t| u.is_immune_to(&[t], rules))
            || (hazard.spares_realm.is_some() && hazard.spares_realm == u.realm)
            || hazard.spares_abilities.iter().any(|&a| u.has(a))
    }

    fn hazard_reaches(&self, u: &BattleUnit, hazard: &GroundHazard) -> bool {
        let there = hazard.laid.is_none_or(|l| self.map.laid(u.cell) == Some(l));
        there && (hazard.ground.is_empty() || hazard.ground.contains(&self.ground_at(u.cell)))
    }

    /// As a side's turn ends, its units suffer the ground they stand on.
    pub(crate) fn ground_hazards(&mut self, side: Side) -> Vec<BattleEvent> {
        let content = self.content.clone();
        let mut events = Vec::new();
        for hazard in &content.rules.battle.ground.hazards {
            if !hazard.at.holds(&self.land) {
                continue;
            }
            for id in self.enemies_of(side.other()) {
                let u = &self.units[id];
                if !self.hazard_reaches(u, hazard) || self.is_spared(u, hazard) {
                    continue;
                }
                match hazard.harm {
                    Harm::Points {
                        points,
                        each_figure,
                    } => {
                        let times = if each_figure { u.figures as i32 } else { 1 };
                        events.extend(self.ground_wound(id, points * times));
                    }
                    Harm::Rot { points, modifier } => {
                        if self.resist_fails(id, None, modifier) {
                            events.extend(self.ground_wound(id, points));
                        }
                    }
                    Harm::Blow {
                        strength,
                        hit_percent_more,
                    } => events.extend(self.ground_blow(id, strength, hit_percent_more, hazard)),
                    Harm::Lost { percent, .. } => {
                        if !u.lost_in_woods && self.percent(percent) {
                            self.units[id].lost_in_woods = true;
                            events.push(BattleEvent::LostInWoods { unit: id });
                        }
                    }
                }
            }
        }
        events
    }

    fn ground_wound(&mut self, id: usize, points: i32) -> Vec<BattleEvent> {
        let bonus = self.field_bonus_for(&self.units[id]);
        let mut state = self.units[id].defender_state(&self.content.rules, bonus);
        let dealt = unblockable(&mut state, points);
        self.units[id].set_from(&state);
        self.ground_hurt(id, dealt)
    }

    fn ground_blow(
        &mut self,
        id: usize,
        strength: i32,
        hit_percent_more: i32,
        hazard: &GroundHazard,
    ) -> Vec<BattleEvent> {
        let rules = &self.content.rules;
        let mut attacker = Combatant {
            strength,
            to_hit: hit_percent_more,
            ..Combatant::default()
        };
        attacker.nature.types = f4x_def::rules::damage_type::DamageTypes::of(&hazard.types);
        let bonus = self.field_bonus_for(&self.units[id]);
        let mut state = self.units[id].defender_state(rules, bonus);
        let rng: &mut dyn Rng = &mut self.rng;
        let dealt = process_attack(&self.content.rules.battle, &attacker, 1, &mut state, rng);
        self.units[id].set_from(&state);
        self.ground_hurt(id, dealt)
    }

    fn ground_hurt(&mut self, id: usize, dealt: Damage) -> Vec<BattleEvent> {
        self.units[id].record(dealt);
        if dealt.points <= 0 {
            return Vec::new();
        }
        let mut events = vec![BattleEvent::GroundHurt {
            unit: id,
            cell: self.units[id].cell,
            dealt: dealt.points,
            kills: dealt.kills,
        }];
        if !self.units[id].is_active() {
            events.push(BattleEvent::UnitDied { unit: id });
        }
        events
    }

    /// Units lost in the woods look for a way out as their side's turn begins.
    pub(crate) fn find_ways_out(&mut self, side: Side) -> Vec<BattleEvent> {
        let content = self.content.clone();
        let maze = content.rules.battle.ground.hazards.iter().find_map(|h| {
            let Harm::Lost { out_percent, .. } = h.harm else {
                return None;
            };
            h.at.holds(&self.land).then_some((h, out_percent))
        });
        let mut events = Vec::new();
        for id in self.enemies_of(side.other()) {
            if !self.units[id].lost_in_woods {
                continue;
            }
            let out = maze.is_none_or(|(h, percent)| {
                self.is_spared(&self.units[id], h) || self.percent(percent)
            });
            if out {
                self.units[id].lost_in_woods = false;
                events.push(BattleEvent::FoundTheWay { unit: id });
            }
        }
        events
    }

    /// Creatures of the water mend on wet ground as their side's turn begins.
    pub(crate) fn spring_waters(&mut self, side: Side) -> Vec<BattleEvent> {
        let content = self.content.clone();
        let mut events = Vec::new();
        for spring in &content.rules.battle.ground.springs {
            for id in self.enemies_of(side.other()) {
                let u = &self.units[id];
                if !u.unit_id.is_some_and(|d| spring.units.contains(&d)) {
                    continue;
                }
                let here = self.ground_at(u.cell);
                let Some(on) = spring
                    .on
                    .iter()
                    .find(|g| g.ground == here && g.at.holds(&self.land))
                else {
                    continue;
                };
                let u = &mut self.units[id];
                if on.ammo > 0 && u.ammo < spring.most_ammo {
                    u.set_ammo((u.ammo + on.ammo).min(spring.most_ammo));
                }
                let healed = u.heal_points(on.heals, false);
                if healed > 0 {
                    events.push(BattleEvent::SpellHealed { unit: id, healed });
                }
            }
        }
        events
    }
}
