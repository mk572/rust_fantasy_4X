//! Chaos Channels and Call Chaos inside a battle.

use f4x_def::id::PlayerId;
use f4x_def::rules::mutation::Mutation;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::{Ability, ModOp, Modifier, MovementType, Source, SpellId, Stat};

use crate::battle::{Battle, BattleEvent};
use crate::side::Side;

impl Battle {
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
        }) || u.has(m.wings_ability);
        if !flies {
            options.push(Mutation::Wings);
        }
        if u.own_ranged <= 0
            && (u.own_thrown <= 0 || (u.has(m.thrown_ability) && u.own_thrown <= m.thrown_most))
        {
            options.push(Mutation::Breath);
        }
        options
    }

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

    pub(crate) fn mutate_sheet(&self, sheet: &mut crate::unit::Sheet, pick: Mutation) {
        let rules = &self.content.rules;
        let m = rules.config.abilities.mutation.clone();
        let Some(channels) = f4x_def::rules::unit_effect::UnitEffect::ChaosChannels.spell_in(rules)
        else {
            return;
        };
        let source = Source::Spell(channels);
        let grant = |sheet: &mut crate::unit::Sheet, a: Ability| {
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
                sheet.modifiers.push(Modifier::new(
                    Stat::Thrown,
                    ModOp::Set,
                    m.breath_strength,
                    source,
                ));
            }
        }
        grant(sheet, m.mutated);
        grant(sheet, pick.marker(&m));
    }

    pub(crate) fn channel_event(&mut self, spell: SpellId, id: usize) -> Vec<BattleEvent> {
        if self.channel_unit(id) {
            vec![BattleEvent::SpellEnchanted { unit: id, spell }]
        } else {
            Vec::new()
        }
    }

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
                    if let Some(spell) = self.content.rules.spells.id_numbered(88)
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
                            SpellId::new(82), /* fire_bolt */
                            Some(numbers.fire_bolt_strength),
                        ),
                        6 => (SpellId::new(100) /* warp_lightning */, None),
                        _ => (SpellId::new(103) /* doom_bolt */, None),
                    };
                    if let Some((base, types, traits)) = self.damage_of(id) {
                        events.extend(self.strike(
                            side,
                            &[t],
                            strength.unwrap_or(base),
                            types,
                            &traits,
                        ));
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
