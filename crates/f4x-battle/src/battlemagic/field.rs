//! The battlefield enchantments: spells that act on the whole field, each cast by one side. What they
//! do to a battle is in `f4x-core`'s `battle/field.rs`.
//!
//! Tests: `tests/it/c10_magic.rs`, `c13_fields.rs`.

use f4x_def::half_int::HalfInt;
use f4x_def::rules::attack_nature::AttackNature;
use f4x_def::rules::damage_type::{DamageType, RangedKind};
use f4x_def::rules::effects::DamageTraits;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::{Ability, SpellDef, SpellId};
use rand::{Rng, RngExt};

use crate::attack::{unblockable, Damage};
use crate::battle::{Battle, BattleEvent};
use crate::map::{self, Pos};
use crate::side::Side;
use crate::unit::UnitNow;
use crate::unit::{BattleUnit, Confusion, FieldBonus};

/// Hooks the spell data names.
pub use f4x_def::rules::hook_name::BATTLEFIELD;

/// The battlefield enchantments.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, strum::EnumIter,
)]
pub enum Field {
    TrueLight,
    Darkness,
    WarpReality,
    BlackPrayer,
    Wrack,
    MetalFires,
    BlazingMarch,
    Prayer,
    HighPrayer,
    Terror,
    CallLightning,
    MassInvisibility,
    Entangle,
    ManaLeak,
    Blur,
    GateOfHades,
    SupremeLight,
}

impl Field {
    /// The argument of the `battlefield` hook for each enchantment, in the enum's order.
    pub const NAMES: &[&'static str] = &[
        "true_light",
        "darkness",
        "warp_reality",
        "black_prayer",
        "wrack",
        "metal_fires",
        "blazing_march",
        "prayer",
        "high_prayer",
        "terror",
        "call_lightning",
        "mass_invisibility",
        "entangle",
        "mana_leak",
        "blur",
        "gate_of_hades",
        "supreme_light",
    ];

    /// The argument of the `battlefield` hook for this enchantment.
    pub fn name(self) -> &'static str {
        match self {
            Field::TrueLight => "true_light",
            Field::Darkness => "darkness",
            Field::WarpReality => "warp_reality",
            Field::BlackPrayer => "black_prayer",
            Field::Wrack => "wrack",
            Field::MetalFires => "metal_fires",
            Field::BlazingMarch => "blazing_march",
            Field::Prayer => "prayer",
            Field::HighPrayer => "high_prayer",
            Field::Terror => "terror",
            Field::CallLightning => "call_lightning",
            Field::MassInvisibility => "mass_invisibility",
            Field::Entangle => "entangle",
            Field::ManaLeak => "mana_leak",
            Field::Blur => "blur",
            Field::GateOfHades => "gate_of_hades",
            Field::SupremeLight => "supreme_light",
        }
    }

    /// The enchantment named by a hook argument.
    pub fn named(name: &str) -> Option<Field> {
        match name {
            "true_light" => Some(Field::TrueLight),
            "darkness" => Some(Field::Darkness),
            "warp_reality" => Some(Field::WarpReality),
            "black_prayer" => Some(Field::BlackPrayer),
            "wrack" => Some(Field::Wrack),
            "metal_fires" => Some(Field::MetalFires),
            "blazing_march" => Some(Field::BlazingMarch),
            "prayer" => Some(Field::Prayer),
            "high_prayer" => Some(Field::HighPrayer),
            "terror" => Some(Field::Terror),
            "call_lightning" => Some(Field::CallLightning),
            "mass_invisibility" => Some(Field::MassInvisibility),
            "entangle" => Some(Field::Entangle),
            "mana_leak" => Some(Field::ManaLeak),
            "blur" => Some(Field::Blur),
            "gate_of_hades" => Some(Field::GateOfHades),
            "supreme_light" => Some(Field::SupremeLight),
            _ => None,
        }
    }

    /// The enchantment a spell puts up: the argument of its `battlefield` hook.
    pub fn of(def: &SpellDef) -> Option<Field> {
        Field::named(def.hook_args(BATTLEFIELD)?.first()?)
    }
}

impl Battle {
    /// Whether `side` has put up the enchantment.
    pub fn has_field(&self, side: Side, field: Field) -> bool {
        self.fields[side.index()].iter().any(|&(f, _)| f == field)
    }

    /// Whether the unit is spared by the spell: it is immune to a type the spell harms with
    /// (`harm_types`), less the types the spell is an exception for while the rule for it is on
    /// (`death_immunity_exceptions`, `magic_immunity_exceptions`).
    pub fn spares(&self, u: &BattleUnit, spell: SpellId) -> bool {
        let types = self
            .content
            .rules
            .spells
            .try_get(spell)
            .expect("a spell")
            .harmful_types(
                self.death_immunity_exceptions,
                self.magic_immunity_exceptions,
            );
        u.is_immune_to_set(types, &self.content.rules)
    }

    /// Whether the unit is spared by the battlefield enchantment `field` (the spell that raises it).
    pub fn field_spares(&self, u: &BattleUnit, field: Field) -> bool {
        // The spells the version has switched off count: a building raises their fields too.
        let spells = &self.content.rules.spells;
        spells
            .iter()
            .map(|(id, _)| id)
            .chain(spells.off_nums().map(f4x_def::rules::SpellId::new))
            .filter(|&id| {
                spells
                    .try_get(id)
                    .is_some_and(|d| Field::of(d) == Some(field))
            })
            .any(|id| self.spares(u, id))
    }

    /// Whether either side has put it up.
    pub fn has_field_either(&self, field: Field) -> bool {
        self.has_field(Side::Attacker, field) || self.has_field(Side::Defender, field)
    }

    /// The enchantments on the field, with who cast each and the spell that did.
    pub fn fields(&self) -> impl Iterator<Item = (Side, Field, SpellId)> + '_ {
        [Side::Attacker, Side::Defender]
            .into_iter()
            .flat_map(|side| {
                self.fields[side.index()]
                    .iter()
                    .map(move |&(f, s)| (side, f, s))
            })
    }

    /// Put an enchantment up for `side`; false if it already has it.
    pub fn raise_field(&mut self, side: Side, field: Field, spell: SpellId) -> bool {
        if self.has_field(side, field) {
            return false;
        }
        self.fields[side.index()].push((field, spell));
        self.note_invisibility();
        true
    }

    /// Take an enchantment of `side` down, and its changes off the units. Returns the spell that
    /// had put it up, or `None` if `side` had not.
    pub fn take_down_field(&mut self, side: Side, field: Field) -> Option<SpellId> {
        let list = &mut self.fields[side.index()];
        let at = list.iter().position(|&(f, _)| f == field)?;
        let (_, spell) = list.remove(at);
        self.note_invisibility();
        Some(spell)
    }

    /// What the battlefield spells do to this unit's numbers now.
    pub fn field_bonus_for(&self, u: &BattleUnit) -> FieldBonus {
        let mine = u.side;
        let fields = &self.rules().fields;
        let own = |f| self.has_field(mine, f);
        let theirs = |f| self.has_field(mine.other(), f);
        let mut b = FieldBonus::default();
        if theirs(Field::Terror) && !self.field_spares(u, Field::Terror) {
            b.to_hit += fields.terror_to_hit;
        }
        // Light and darkness: life and death creatures gain and lose by turns.
        let light = i32::from(
            self.has_field_either(Field::TrueLight) && !self.field_spares(u, Field::TrueLight),
        );
        let dark = i32::from(
            self.has_field_either(Field::Darkness) && !self.field_spares(u, Field::Darkness),
        );
        let swing = match u.realm {
            Some(Realm::Life) => light - dark,
            Some(Realm::Death) => dark - light,
            _ => 0,
        };
        for _ in 0..swing.abs() {
            let step = swing.signum() * fields.light_and_darkness;
            // A gain only helps an attack the creature has; a loss is felt anyway.
            b.melee += if step > 0 && u.own_melee <= 0 {
                0
            } else {
                step
            };
            b.ranged += if step > 0 && !u.has_ranged_attack() {
                0
            } else {
                step
            };
            b.defense += step;
            b.resistance += step;
        }
        if self.has_field_either(Field::WarpReality)
            && u.realm != Some(Realm::Chaos)
            && !self.field_spares(u, Field::WarpReality)
        {
            b.add(fields.warp_reality, true, true);
        }
        if theirs(Field::BlackPrayer) && !self.field_spares(u, Field::BlackPrayer) {
            b.add(fields.black_prayer, true, true);
        }
        // A gain only helps an attack the creature has.
        if own(Field::HighPrayer) {
            b.add(fields.high_prayer, u.own_melee > 0, u.has_ranged_attack());
        } else if own(Field::Prayer) {
            b.add(fields.prayer, u.own_melee > 0, u.has_ranged_attack());
        }
        if own(Field::MetalFires)
            && !u.is_fantastic()
            && !u.enchantments.contains(&SpellId::new(93) /* flame_blade */)
        {
            let shoots = f4x_def::rules::weapon::drawn_shot_of(&u.abilities, &self.content.rules);
            b.add(fields.metal_fires, u.own_melee > 0, shoots);
            b.magical = true;
        }
        // Every unit of the side, creatures and Flame Blade's too.
        if own(Field::BlazingMarch) {
            let shoots = f4x_def::rules::weapon::drawn_shot_of(&u.abilities, &self.content.rules);
            b.add(fields.blazing_march, u.own_melee > 0, shoots);
            b.magical = true;
        }
        // Holy Bonus and Resistance to All: the highest level among the side's standing units,
        // never added up. Holy Bonus gives attack (melee), defence and resistance, and counts
        // towards resistance to all (`Update_Battlefield_Bonuses`, `COMBINIT.c`).
        let level = |ability: Ability| {
            self.units
                .iter()
                .filter(|x| x.side == mine && x.is_active() && x.has(ability))
                .map(|x| x.special_level)
                .max()
                .unwrap_or(0)
        };
        let holy = level(Ability::new(27 /* holy_bonus */));
        let best = |f: fn(&BattleUnit) -> i32| {
            self.units
                .iter()
                .filter(|x| x.side == mine && x.is_active())
                .map(f)
                .max()
                .unwrap_or(0)
        };
        // A hero's Prayermaster counts as Resistance to All; the better of the two applies.
        let resist_all = level(Ability::new(55 /* resist_all */)).max(best(|x| x.prayermaster));
        // Leadership: the best hero's bonus to the melee (and a part of it to the ranged, but not
        // magic) attack of every normal unit, not the fantastic ones or the undead.
        let side = f4x_def::rules::side_bonus::SideBonus {
            holy,
            resist_all,
            leadership: best(|x| x.leadership),
        };
        let gain = side.gain(
            f4x_def::rules::side_bonus::Receiver {
                melee: u.own_melee > 0,
                ranged: u.has_ranged_attack(),
                magic_ranged: u.ranged_kind == RangedKind::Magic,
                led: !u.is_fantastic() && !u.undead,
            },
            fields.leadership_ranged_percent,
            self.content
                .rules
                .abilities
                .by_num(27 /* holy_bonus */)
                .map_or(0, |a| a.ranged_percent),
        );
        b.melee += gain.melee;
        b.ranged += gain.ranged;
        b.defense += gain.defense;
        b.resistance += gain.resistance;
        if self.lit_by_supreme_light(u) {
            let light = self.rules().fields.supreme_light;
            b.melee += if u.own_melee > 0 { light.melee } else { 0 };
            b.ranged += if u.has_ranged_attack() {
                light.ranged
            } else {
                0
            };
            b.defense +=
                (u.own_resistance + b.resistance).max(0) / light.resistance_per_defense.max(1);
        }
        // The army abilities of the side's heroes, the best of each.
        if u.has_ranged_attack() {
            b.ranged += best(|x| x.beacon);
        }
        b.defense += best(|x| x.barrier);
        if u.is_fantastic() {
            // In turn one to hit and one to defend.
            let steps = best(|x| x.linker);
            b.to_hit += (steps + 1) / 2;
            b.to_block += steps / 2;
        }
        // The Bad Moon and the Nature Conjunction, where the rules give them a part in battle.
        b.resistance -= self.sky.resistance_loss;
        if u.is_fantastic() && u.realm != Some(Realm::Death) {
            b.defense += self.sky.creature_bonus;
            b.resistance += self.sky.creature_bonus;
        }
        // Mechanical Expert and its like: the best each of the side's standing bearers gives a
        // unit with the mark, never added up.
        let (to_hit, to_block) = self
            .units
            .iter()
            .filter(|x| x.side == mine && x.is_active())
            .flat_map(|x| x.abilities.iter())
            .filter_map(|&a| self.content.rules.abilities.try_get(a)?.side_skill)
            .filter(|skill| u.has(skill.mark))
            .fold((0, 0), |(hit, block), s| {
                (hit.max(s.to_hit), block.max(s.to_block))
            });
        b.to_hit += to_hit;
        b.to_block += to_block;
        // A percent to hit or to block, in sides of the combat die: Warlord's bonuses are percents.
        let die = self.rules().combat_die;
        let sides_of = |percent: i32| die.sides_of_percent(percent);
        // What the unit was trained with: a percent more to block.
        b.block_sides += sides_of(u.own_block_percent);
        // Warlord's unit abilities: the horde of a boss, the pox of a host, night vision and rage.
        {
            let rules = &self.content.rules;
            let race = u.race();
            let standing = |x: &&BattleUnit| x.is_active();
            // Goblin Horde: the best percent among the side's bearers, for the units of their race.
            let horde = self
                .units
                .iter()
                .filter(|x| x.side == mine)
                .filter(standing)
                .flat_map(|x| x.abilities.iter().map(move |&a| (x, a)))
                .filter_map(|(x, a)| Some((x.race()?, rules.abilities.try_get(a)?.horde?)))
                .filter(|(r, _)| Some(*r) == race)
                .map(|(r, h)| {
                    let units = self
                        .units
                        .iter()
                        // Budded units are not counted (their help text: "not budding during combat").
                        .filter(|y| {
                            y.side == mine
                                && y.is_active()
                                && y.race() == Some(r)
                                && !y.is_reinforcement()
                        })
                        .count() as i32;
                    (units * h.percent_per_unit).min(h.most_percent)
                })
                .max()
                .unwrap_or(0);
            b.hit_sides += sides_of(horde);
            b.block_sides += sides_of(horde);
            // Pox Host: every unit of the battle, the bearer's race less so.
            for bearer in self.units.iter().filter(standing) {
                for pox in bearer
                    .abilities
                    .iter()
                    .filter_map(|&a| rules.abilities.try_get(a)?.pox)
                {
                    let loss = if bearer.race().is_some() && bearer.race() == race {
                        pox.own
                    } else {
                        pox.others
                    };
                    b.melee -= loss.attack;
                    if u.has_ranged_attack() {
                        b.ranged -= loss.attack;
                    }
                    b.defense -= loss.defense;
                    b.resistance -= loss.resistance;
                }
            }
            // Night Vision: in Darkness or Eternal Night.
            let night = self.has_field_either(Field::Darkness)
                || self.wizards.iter().any(|w| {
                    w.globals.iter().any(|&s| {
                        f4x_def::rules::global_effect::GlobalEffect::EternalNight
                            .is_in(rules.spells.get(s))
                    })
                });
            let vision = u
                .abilities
                .iter()
                .filter_map(|&a| rules.abilities.try_get(a))
                .map(|d| d.night_vision)
                .max()
                .unwrap_or(0);
            if night && vision > 0 {
                b.hit_sides += sides_of(vision);
                b.block_sides += sides_of(vision);
            }
            // Rage: a figure lost is a point of attack.
            if u.abilities
                .iter()
                .any(|&a| rules.abilities.try_get(a).is_some_and(|d| d.rage))
            {
                let lost = u.figures_start as i32 - u.figures as i32;
                if lost > 0 {
                    b.melee += lost;
                    if u.has_ranged_attack() {
                        b.ranged += lost;
                    }
                }
            }
        }
        // Warlord's hero abilities: the best bearer of each aura on the side counts, never added up.
        let mut best_of: Vec<(Ability, i32)> = Vec::new();
        for (a, v) in self
            .units
            .iter()
            .filter(|x| x.side == mine && x.is_active())
            .flat_map(|x| x.hero_values.iter().copied())
        {
            match best_of.iter_mut().find(|(b, _)| *b == a) {
                Some(slot) => slot.1 = slot.1.max(v),
                None => best_of.push((a, v)),
            }
        }
        for (a, v) in best_of {
            let Some(def) = self.content.rules.abilities.try_get(a) else {
                continue;
            };
            if let Some(aura) = def.hero_aura {
                let helped = aura.mark.is_some_and(|m| u.has(m))
                    || aura.realm.is_some_and(|r| u.realm == Some(r));
                if helped {
                    b.hit_sides += sides_of(v * aura.to_hit);
                    b.block_sides += sides_of(v * aura.to_block);
                    if aura.resistance_div > 0 {
                        b.resistance += v / aura.resistance_div;
                    }
                    if aura.hits_div > 0 {
                        b.hits += v / aura.hits_div;
                    }
                }
            }
            // Irresistible Charge: a normal unit hits harder for each move it has spent.
            if def.charge > 0 && !u.is_fantastic() {
                let spent = (u.moves.raw() - u.moves_left.raw()).max(0);
                b.melee += def.charge * spent / 20;
            }
        }
        // Rampage: a hero fights harder for the damage it has taken.
        for &(a, v) in &u.hero_values {
            let Some(rampage) = self
                .content
                .rules
                .abilities
                .try_get(a)
                .and_then(|d| d.rampage)
            else {
                continue;
            };
            let level = u.level() as i32 + 1;
            let factor = (rampage.base - v / level).max(rampage.least).max(1);
            let rage = u.front_damage / factor;
            if rage > 0 {
                b.melee += rage;
                if u.has_ranged_attack() {
                    b.ranged += rage;
                }
                b.resistance += rage;
                if factor == rampage.least {
                    b.defense += rage / 2;
                }
            }
        }
        // A node's aura: its own realm's creatures fight harder, on either side.
        if u.realm.is_some() && u.realm == self.node_aura {
            b.melee += self.rules().node_aura_bonus;
            if u.has_ranged_attack() {
                b.ranged += self.rules().node_aura_bonus;
            }
            b.defense += self.rules().node_aura_bonus;
            b.resistance += self.rules().node_aura_bonus;
        }
        b.invisible = own(Field::MassInvisibility);
        b.blur = own(Field::Blur);
        b
    }

    /// A unit as it stands in this battle now: its own numbers with what the battlefield adds.
    pub fn now(&self, id: usize) -> Option<UnitNow<'_>> {
        Some(self.now_of(self.unit(id)?))
    }

    /// [`Battle::now`] for a unit of this battle that is at hand.
    pub fn now_of<'a>(&'a self, unit: &'a BattleUnit) -> UnitNow<'a> {
        UnitNow::new(unit, self.field_bonus_for(unit))
    }

    /// Invisibility that begins now (a field or a spell) hides the unit at once, whatever it
    /// showed before: call it after anything that can make a unit invisible.
    pub fn note_invisibility(&mut self) {
        for i in 0..self.units.len() {
            let invisible = self.now_of(&self.units[i]).is_invisible();
            let u = &mut self.units[i];
            if invisible && !u.was_invisible {
                u.revealed = false;
            }
            u.was_invisible = invisible;
        }
    }

    /// What happens when a new turn begins (the attacker's start): Mana Leak, Call Lightning and
    /// Wrack, for each side that has put them up.
    pub fn turn_effects(&mut self) -> Vec<BattleEvent> {
        let mut events = Vec::new();
        for caster in [Side::Attacker, Side::Defender] {
            if self.has_field(caster, Field::ManaLeak) {
                events.extend(self.mana_leak(caster.other()));
            }
        }
        for caster in [Side::Attacker, Side::Defender] {
            if self.has_field(caster, Field::CallLightning) {
                events.extend(self.call_lightning(caster));
            }
        }
        events.extend(self.fortress_lightning());
        for caster in [Side::Attacker, Side::Defender] {
            if self.has_field(caster, Field::Wrack) {
                events.extend(self.wrack(caster));
            }
            if self.has_field(caster, Field::GateOfHades) {
                events.extend(self.gate_of_hades(caster));
            }
        }
        events.extend(self.vortex_round());
        events
    }

    /// The side's wizard loses mana and its units with spell shots lose a shot.
    pub fn mana_leak(&mut self, victim: Side) -> Vec<BattleEvent> {
        let drain = self.rules().mana_leak_drain;
        if let Some(c) = self.casters[victim.index()].as_mut() {
            c.mana = (c.mana - drain).max(HalfInt::default());
        }
        for u in self
            .units
            .iter_mut()
            .filter(|u| u.side == victim && u.is_active())
        {
            u.leak_mana(drain, &self.content.rules);
        }
        vec![BattleEvent::ManaLeaked { side: victim }]
    }

    /// Bolts of lightning strike random enemy units: how many, and the odds that a try uses the
    /// unit it lands on, are `fields.call_lightning` of `battle.ron`.
    pub fn call_lightning(&mut self, caster: Side) -> Vec<BattleEvent> {
        let mut events = Vec::new();
        let rules = self.rules().fields.call_lightning;
        let mut bolts = self
            .rng
            .random_range(rules.least_bolts as i32..=rules.most_bolts as i32);
        let mut tries = 0;
        let traits = DamageTraits {
            armor_piercing: true,
            ..Default::default()
        };
        let nature = AttackNature::magical(Realm::Nature, &[DamageType::Lightning]);
        while bolts > 0 && tries < rules.tries && !self.units.is_empty() {
            tries += 1;
            let id = self.rng.random_range(0..self.units.len());
            let u = &self.units[id];
            if u.side == caster
                || !u.is_active()
                || self.field_spares(u, Field::CallLightning)
                || self.rng.random_range(1..=rules.one_in.max(1) as i32) != 1
            {
                continue;
            }
            let dmg = self.spell_damage(id, self.rules().call_lightning_strength, &traits, nature);
            events.push(BattleEvent::LightningStruck { unit: id });
            events.extend(self.spell_events_for_damage(id, dmg, nature.types));
            bolts -= 1;
            tries = 0;
        }
        events
    }

    /// The defender's fortress throws a bolt at a random enemy in the first turns of a fight at it
    /// (`fields.fortress_lightning`): armor piercing, like Call Lightning's.
    pub fn fortress_lightning(&mut self) -> Vec<BattleEvent> {
        let Some(rules) = self.rules().fields.fortress_lightning else {
            return Vec::new();
        };
        let Some(skill) = self.casters[Side::Defender.index()]
            .as_ref()
            .map(|c| c.skill)
            .filter(|_| self.fortress)
        else {
            return Vec::new();
        };
        if self.turn > rules.turns_for(skill, self.computer_turns_percent) {
            return Vec::new();
        }
        let targets: Vec<usize> = self
            .units
            .iter()
            .filter(|u| u.side != Side::Defender && u.is_active())
            .map(|u| u.id)
            .collect();
        if targets.is_empty() {
            return Vec::new();
        }
        let id = targets[self.rng.random_range(0..targets.len())];
        let traits = DamageTraits {
            armor_piercing: true,
            ..Default::default()
        };
        let nature = AttackNature::magical(Realm::Nature, &[DamageType::Lightning]);
        let dmg = self.spell_damage(
            id,
            rules.strength(skill, self.computer_difficulty),
            &traits,
            nature,
        );
        let mut events = vec![BattleEvent::LightningStruck { unit: id }];
        events.extend(self.spell_events_for_damage(id, dmg, nature.types));
        events
    }

    /// Whether Supreme Light of its side shines on the unit: a creature of life, or one that
    /// casts or shoots magic.
    pub fn lit_by_supreme_light(&self, u: &BattleUnit) -> bool {
        self.has_field(u.side, Field::SupremeLight)
            && (u.realm == Some(Realm::Life)
                || u.ranged_kind == RangedKind::Magic
                || f4x_def::rules::weapon::caster_mana_of(&u.abilities, &self.content.rules) > 0)
    }

    /// Whether the unit comes back to full health, or from the dead, when the battle ends.
    pub fn regenerates_at_end(&self, u: &BattleUnit) -> bool {
        u.regenerates(&self.content.rules) || self.lit_by_supreme_light(u)
    }

    /// Every figure of every enemy unit without death immunity must resist (`wrack_modifier`) or
    /// lose hit points (`wrack_damage`). Wraith Form gives no shelter: the original's code skips such units and marks that
    /// as a bug, and Call Lightning's identical skip is fixed by the Unofficial Patch.
    pub fn wrack(&mut self, caster: Side) -> Vec<BattleEvent> {
        let fields = &self.content.rules.battle.fields;
        let (modifier, damage) = (fields.wrack_modifier, fields.wrack_damage);
        self.wither(caster, Field::Wrack, modifier, damage, false)
    }

    /// Gate of Hades: as [`Battle::wrack`], with its own numbers (`gate_of_hades_modifier`,
    /// `gate_of_hades_damage`), and what it takes cannot be healed or brought back. The spell
    /// has no `harm_types`, so death immunity does not stop it.
    pub fn gate_of_hades(&mut self, caster: Side) -> Vec<BattleEvent> {
        let fields = &self.content.rules.battle.fields;
        let (modifier, damage) = (fields.gate_of_hades_modifier, fields.gate_of_hades_damage);
        self.wither(caster, Field::GateOfHades, modifier, damage, true)
    }

    /// A resistance check for every figure of the caster's enemies that `field` does not spare:
    /// a figure that fails costs its unit `damage` hit points.
    fn wither(
        &mut self,
        caster: Side,
        field: Field,
        modifier: i32,
        damage: i32,
        for_good: bool,
    ) -> Vec<BattleEvent> {
        let mut events = Vec::new();
        for id in 0..self.units.len() {
            let u = &self.units[id];
            if u.side == caster || !u.is_active() || self.field_spares(u, field) {
                continue;
            }
            let mut state = u.defender_state(&self.content.rules, self.field_bonus_for(u));
            let rng: &mut dyn Rng = &mut self.rng;
            let battle = &self.content.rules.battle;
            let mut lost = Damage::default();
            for _ in 0..state.figures {
                if state.resistance_failure(battle, Some(Realm::Death), modifier, rng) > 0 {
                    lost += unblockable(&mut state, damage);
                }
            }
            if for_good {
                lost = lost.all_gone();
            }
            if lost.points > 0 {
                self.units[id].set_from(&state);
                self.units[id].record(lost);
                events.push(BattleEvent::FieldStruck {
                    unit: id,
                    dealt: lost.points,
                    kills: lost.kills,
                });
                if !self.units[id].is_active() {
                    events.push(BattleEvent::UnitDied { unit: id });
                }
            }
        }
        events
    }

    /// What the side's enchantments from the other side do as its turn begins: Terror and
    /// Entangle.
    pub fn side_turn_effects(&mut self, side: Side) -> Vec<BattleEvent> {
        let mut events = Vec::new();
        let terror = self.has_field(side.other(), Field::Terror);
        let entangle = self.has_field(side.other(), Field::Entangle);
        for id in 0..self.units.len() {
            if self.units[id].side != side || !self.units[id].is_active() {
                continue;
            }
            // Death immunity "negates all spells which cause death and fear" (the help; the
            // original's Terror ignores it, and `death_immunity_exceptions` brings that back).
            if terror && !self.field_spares(&self.units[id], Field::Terror) {
                let state = self.units[id]
                    .defender_state(&self.content.rules, self.field_bonus_for(&self.units[id]));
                let rng: &mut dyn Rng = &mut self.rng;
                let battle = &self.content.rules.battle;
                let modifier = battle.fields.terror_modifier;
                if state.resistance_failure(battle, Some(Realm::Death), modifier, rng) > 0 {
                    let u = &mut self.units[id];
                    u.end_moves();
                    u.attacked = true;
                    events.push(BattleEvent::Terrified { unit: id });
                }
            }
            // Entangle holds only walkers with a body: the help says so.
            if entangle
                && !self.field_spares(&self.units[id], Field::Entangle)
                && (self.content.rules.battle.fields.entangle_fliers
                    || !self.units[id].flag(UnitFlag::Flies))
                && !self.units[id].flag(UnitFlag::NonCorporeal)
            {
                let moves = self.content.rules.battle.fields.entangle_moves;
                self.units[id].spend_moves(moves);
            }
            // A unit in a web spends its whole turn striking at it.
            if self.units[id].held_by_web(&self.content.rules) {
                let strength = self
                    .now(id)
                    .map_or(0, |u| u.web_strength(&self.content.rules));
                let u = &mut self.units[id];
                let dealt = strength.min(u.web_hits);
                u.web_hits -= dealt;
                u.end_moves();
                u.attacked = true;
                events.push(BattleEvent::WebStruck {
                    unit: id,
                    dealt,
                    broken: u.web_hits == 0,
                });
            }
            events.extend(self.regenerate(id));
            events.extend(self.herbal_healing(id));
            // A sleeper (Black Sleep, or Stasis brought into the battle) neither moves nor acts.
            if self.units[id]
                .effects(&self.content.rules)
                .contains(f4x_def::rules::unit_effect::UnitEffect::BlackSleep)
            {
                let u = &mut self.units[id];
                u.end_moves();
                u.attacked = true;
            }
            if self.units[id].in_stasis || self.units[id].trapped > 0 {
                let u = &mut self.units[id];
                u.end_moves();
                u.attacked = true;
            }
            events.extend(self.confusion(id));
        }
        // The enemy's units that confusion has put in this side's hands (they go back as the
        // next turn begins).
        for u in &mut self.units {
            if u.seized && u.side == side.other() && u.is_active() {
                u.seized = false;
                u.turned_from = Some(u.side);
                u.side = side;
                u.refill_moves();
                u.attacked = false;
            }
        }
        events
    }

    /// A confused unit does one of four things each turn, each as likely: nothing, a move to a
    /// random free square, the enemy's orders, or its own business as usual.
    pub fn confusion(&mut self, id: usize) -> Option<BattleEvent> {
        if !self.units[id]
            .enchantments
            .contains(&SpellId::new(45) /* confusion */)
        {
            return None;
        }
        let act = match self.rng.random_range(0..4) {
            0 => Confusion::Idle,
            1 => Confusion::Wandered,
            2 => Confusion::Seized,
            _ => return None,
        };
        if act == Confusion::Wandered {
            let free: Vec<Pos> = (0..map::GRID_H)
                .flat_map(|y| (0..map::GRID_W).map(move |x| (x, y)))
                .filter(|&p| {
                    self.map.enter_cost(p, false).is_some()
                        && !self.map.is_shut_tower(p)
                        && self.unit_at(p).is_none()
                })
                .collect();
            if !free.is_empty() {
                let to = free[self.rng.random_range(0..free.len())];
                self.units[id].cell = to;
            }
        }
        let u = &mut self.units[id];
        u.end_moves();
        u.attacked = true;
        u.seized = act == Confusion::Seized;
        Some(BattleEvent::Confused { unit: id, act })
    }

    fn keeps_herb_mastery(&self, side: Side) -> bool {
        self.wizards[side.index()].globals.iter().any(|&s| {
            f4x_def::rules::global_effect::GlobalEffect::HerbMastery
                .is_in(self.content.rules.spells.get(s))
        })
    }

    /// A regenerating unit (the ability, or the Regeneration spell) heals as its side's turn
    /// begins (`regeneration_heals`).
    pub fn herbal_healing(&mut self, id: usize) -> Option<BattleEvent> {
        let heals = self.content.rules.battle.changes.herb_mastery_heals;
        if heals == 0 || !self.keeps_herb_mastery(self.units[id].side) {
            return None;
        }
        let healed = self.units[id].heal_points(heals, false);
        (healed > 0).then_some(BattleEvent::SpellHealed { unit: id, healed })
    }

    pub fn regenerate(&mut self, id: usize) -> Option<BattleEvent> {
        let kept = self.keeps_herb_mastery(self.units[id].side);
        let rules = &self.content.rules;
        let u = &mut self.units[id];
        if !u.regenerates(rules) {
            return None;
        }
        let common = rules.battle.regeneration_heals;
        let own = u
            .abilities
            .iter()
            .filter_map(|&a| rules.abilities.try_get(a))
            .filter_map(|d| d.regeneration_heals)
            .max();
        // Where several apply only the most counts, what Herb Mastery has healed included.
        let herbs = if kept {
            rules.battle.changes.herb_mastery_heals
        } else {
            0
        };
        let heals = (own.unwrap_or(common) - herbs).max(0);
        let healed = u.heal_points(heals, false);
        (healed > 0).then_some(BattleEvent::SpellHealed { unit: id, healed })
    }
}
