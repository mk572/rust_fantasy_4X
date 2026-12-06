//! Chaos Channels and Call Chaos inside the battle (task 945). A normal unit that is channelled
//! becomes a creature of chaos and gains one of three mutations, drawn from the battle's own dice
//! among those that suit it: demon-skin armour, demon wings or fiery breath (the numbers are
//! `config.abilities.mutation` of the content). The battle unit is changed here; the world gives the
//! overland unit the same mutation at the outcome (`UnitOutcome::mutation`).
//!
//! Tests: `tests/it/c14_cast.rs`, `c1_refusal.rs`; `f4x-core`'s `c9_battle.rs`.

use f4x_def::id::PlayerId;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::{Ability, ModOp, Modifier, MovementType, Source, SpellId, Stat};

use crate::battle::{Battle, BattleEvent};
use crate::side::Side;

/// What Chaos Channels gave a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mutation {
    Armor,
    Wings,
    Breath,
}

impl Mutation {
    /// The ability that names this mutation on a unit, for the unit sheet.
    pub fn marker(self, rules: &f4x_def::rules::MutationRules) -> Ability {
        Ability::new(match self {
            Mutation::Armor => rules.armor_marker,
            Mutation::Wings => rules.wings_marker,
            Mutation::Breath => rules.breath_marker,
        })
    }
}

impl Battle {
    /// The mutations that suit the unit: wings not for a flier or a ship, breath only for a unit
    /// with no ranged attack (a weak thrown one will do).
    fn mutations_for(&self, id: usize) -> Vec<Mutation> {
        let rules = &self.content.rules;
        let m = &rules.config.abilities.mutation;
        let u = &self.units[id];
        let mut options = vec![Mutation::Armor];
        let flies = u.unit_id.is_some_and(|d| {
            matches!(
                rules.units.get(d).movement,
                MovementType::Flying | MovementType::Sailing
            )
        }) || u.has(Ability::new(m.wings_ability));
        if !flies {
            options.push(Mutation::Wings);
        }
        let ranged = u.own_ranged;
        if ranged <= 0 || (u.has(Ability::new(m.thrown_ability)) && ranged <= m.thrown_most) {
            options.push(Mutation::Breath);
        }
        options
    }

    /// Chaos Channels on a unit: it is mutated for good (the world follows at the outcome).
    /// Whether it was.
    pub(crate) fn channel_unit(&mut self, id: usize) -> bool {
        let Some(unit) = self.units.get(id) else {
            return false;
        };
        if self.mutation_refusal(unit).is_some() {
            return false;
        }
        let rules = &self.content.rules;
        if f4x_def::rules::unit_effect::UnitEffect::ChaosChannels
            .spell_in(rules)
            .is_none()
        {
            return false;
        }
        let options = self.mutations_for(id);
        let pick = options[self.roll(options.len() as u32) as usize - 1];
        let mut sheet = self.units[id].sheet().clone();
        self.mutate_sheet(&mut sheet, pick);
        let lasting = self.units[id].lasting().to_vec();
        self.rebuild_unit(id, sheet, lasting);
        self.units[id].realm = Some(Realm::Chaos);
        self.units[id].mutation = Some(pick);
        self.note_invisibility();
        true
    }

    /// What the mutation does to a unit's sheet: the change in its numbers and the abilities that
    /// name it.
    pub(crate) fn mutate_sheet(&self, sheet: &mut crate::unit::Sheet, pick: Mutation) {
        let rules = &self.content.rules;
        let m = rules.config.abilities.mutation.clone();
        let Some(channels) = f4x_def::rules::unit_effect::UnitEffect::ChaosChannels.spell_in(rules)
        else {
            return;
        };
        let source = Source::Spell(channels);
        let grant = |sheet: &mut crate::unit::Sheet, a: u16| {
            let a = Ability::new(a);
            if !sheet.abilities.contains(&a) {
                sheet.abilities.push(a);
            }
        };
        match pick {
            Mutation::Armor => sheet.modifiers.push(Modifier::new(
                Stat::Defense,
                ModOp::Add,
                m.armor_defense,
                source,
            )),
            Mutation::Wings => {
                grant(sheet, m.wings_ability);
                sheet.modifiers.push(Modifier::new(
                    Stat::Moves,
                    ModOp::Min,
                    m.wings_moves,
                    source,
                ));
            }
            Mutation::Breath => {
                grant(sheet, m.breath_ability);
                for (stat, op, value) in [
                    (Stat::Ranged, ModOp::Set, m.breath_strength),
                    (Stat::Ammo, ModOp::Min, m.breath_ammo),
                ] {
                    sheet.modifiers.push(Modifier::new(stat, op, value, source));
                }
            }
        }
        grant(sheet, m.mutated);
        grant(sheet, pick.marker(&m).num());
    }

    /// Chaos Channels cast on a unit: the event that names it, if the unit was mutated.
    pub(crate) fn channel_event(&mut self, spell: SpellId, id: usize) -> Vec<BattleEvent> {
        if self.channel_unit(id) {
            vec![BattleEvent::SpellEnchanted { unit: id, spell }]
        } else {
            Vec::new()
        }
    }

    /// Call Chaos: every enemy unit gets one of eight effects at random: nothing, healing (not
    /// the dead), Chaos Channels, Warp Creature, a Fire Bolt, Warp Lightning, a Doom Bolt, or
    /// Disintegrate (the numbers are `spells.call_chaos` of `battle.ron`). Chaos Channels and Warp Creature work
    /// as the spells do, on a normal unit that has not got the change already.
    pub(crate) fn call_chaos(&mut self, side: Side, player: PlayerId) -> Vec<BattleEvent> {
        let numbers = self.content.rules.battle.spells.call_chaos;
        let mut events = Vec::new();
        for t in self.enemies_of(side) {
            let roll = self.roll(8);
            events.push(BattleEvent::ChaosCalled {
                unit: t,
                outcome: (roll - 1) as u8,
            });
            match roll {
                3 => {
                    if let Some(spell) = f4x_def::rules::unit_effect::UnitEffect::ChaosChannels
                        .spell_in(&self.content.rules)
                    {
                        events.extend(self.channel_event(spell, t));
                    }
                }
                4 => {
                    let warped = self.units[t].warp.is_some();
                    if let Some(spell) = self.content.rules.spells.id_numbered(89)
                    /* warp_creature */
                    {
                        if !self.units[t].is_fantastic() && !warped {
                            let def = self.content.rules.spells.get(spell).clone();
                            events.extend(self.warp_creature(
                                spell,
                                &def,
                                t,
                                player,
                                def.save.as_ref(),
                            ));
                        }
                    }
                }
                2 => {
                    if self.units[t].realm != Some(Realm::Death) {
                        events.push(BattleEvent::SpellHealed {
                            unit: t,
                            healed: self.spell_heal(t, numbers.healing),
                        });
                    }
                }
                5..=7 => {
                    let (id, strength) = match roll {
                        5 => (
                            SpellId::new(83), /* fire_bolt */
                            Some(numbers.fire_bolt_strength),
                        ),
                        6 => (SpellId::new(101) /* warp_lightning */, None),
                        _ => (SpellId::new(104) /* doom_bolt */, None),
                    };
                    if let Some((base, types, traits)) = self.damage_of(id) {
                        events.extend(self.strike(&[t], strength.unwrap_or(base), types, &traits));
                    }
                }
                8 => {
                    let below = Some(numbers.disintegrate_below);
                    if let Some(d) = self.spell_slay(t, Realm::Chaos, 0, &[], below) {
                        events.push(BattleEvent::SpellSlew {
                            unit: t,
                            kills: d.kills,
                        });
                        if !self.units[t].is_active() {
                            events.push(BattleEvent::UnitDied { unit: t });
                        }
                    }
                }
                _ => {}
            }
        }
        events
    }
}
