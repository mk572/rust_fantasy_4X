//! The wizard's casts and the casts of its units, from the first check to the effect (task 940): the
//! spells the wizard knows with their prices, what may be cast now and at what, the payment from the
//! battle's own reserve, the stop by the node and by the enemy's Counter Magic, and the effect.
//!
//! The effects that change the overland world in the middle of a fight (Animate and Raise Dead, Chaos
//! Channels and Call Chaos, a Dispel) are not made here: [`Battle::cast`] gives them back as a
//! [`PendingCast`] for the game to carry out (tasks 944 to 946 take them in).
//!
//! Tests: `tests/it/c1_refusal.rs`, `c4_legal.rs`, `c10_magic.rs`, `c14_cast.rs`.

use f4x_def::half_int::HalfInt;
use f4x_def::id::PlayerId;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::{SpellDef, SpellId};

use super::caster::SpellAim;
use super::error::SpellError;
use super::spell::Cast;
use super::spell_type::{BattleSpell, LegalCast, SpellType};
use super::unit_cast::SpellSource;
use crate::battle::{Battle, BattleError, BattleEvent};
use crate::map::{GRID_H, GRID_W};
use crate::side::Side;

/// A spell the wizard knows, with what it costs this wizard in a battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KnownSpell {
    pub spell: SpellId,
    /// The casting skill it costs at least (the retorts' and the books' reductions and Evil Omens in).
    pub cost: i32,
    /// The percent off the mana put in beyond the cost.
    pub cut: i32,
}

/// What a side's wizard brings to the casting of the battle.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WizardMagic {
    /// The spells it knows, in the order of its list.
    pub spells: Vec<KnownSpell>,
    /// How many times its cost a spell of each realm (by [`Realm::index`]) cast by this wizard
    /// resists a dispel.
    pub dispel_multiplier: [u32; 6],
    /// Node Mastery: the node the battle is on does not stop its spells.
    pub node_mastery: bool,
}

impl Default for WizardMagic {
    fn default() -> Self {
        Self {
            spells: Vec::new(),
            dispel_multiplier: [1; 6],
            node_mastery: false,
        }
    }
}

/// A cast that waits for the game to make its effect on the overland world.
#[derive(Debug, Clone)]
pub struct PendingCast {
    pub spell: SpellId,
    pub def: SpellDef,
    pub kind: SpellType,
    pub side: Side,
    pub player: PlayerId,
    pub aim: SpellAim,
    pub pool: i32,
    /// For a unit's cast: the unit and its bonus to the resistance checks of its spells.
    pub unit: Option<(usize, i32)>,
}

/// What a cast did so far.
#[derive(Debug, Clone, Default)]
pub struct Casting {
    /// What happened, in order.
    pub events: Vec<BattleEvent>,
    /// The end of the battle, if the cast brought it (empty while the cast is pending).
    pub ended: Vec<BattleEvent>,
    /// The effect the game still has to make; then it calls [`Battle::settle_cast`].
    pub pending: Option<PendingCast>,
}

/// Whether a cast changes the overland world, so that the game makes it.
fn reaches_world(kind: &SpellType, aim: SpellAim) -> bool {
    matches!(
        (kind, aim),
        (SpellType::CallChaos, _)
            | (SpellType::Channel, SpellAim::Unit(_))
            | (SpellType::Animate, SpellAim::Unit(_))
            | (SpellType::Raise, SpellAim::Unit(_))
            | (SpellType::Dispel(_), SpellAim::Unit(_))
    )
}

impl Battle {
    fn known_spell(&self, side: Side, spell: SpellId) -> Option<&KnownSpell> {
        self.magic[side.index()]
            .spells
            .iter()
            .find(|k| k.spell == spell)
    }

    /// The spells `side`'s wizard knows that can be cast in a battle, in the order of its list;
    /// `castable` says whether it can cast each now.
    pub fn battle_spells(&self, side: Side) -> Vec<BattleSpell> {
        let caster = self.caster(side).copied();
        self.magic[side.index()]
            .spells
            .iter()
            .filter_map(|k| {
                let def = self.content.rules.spells.get(k.spell);
                let kind = SpellType::of(k.spell, def)?;
                Some(BattleSpell {
                    spell: k.spell,
                    cost: k.cost,
                    takes_extra_mana: kind.takes_extra_mana(),
                    target: def.target,
                    castable: caster.is_some_and(|c| !c.cast_this_turn && k.cost <= c.affordable())
                        && !self.ward_stops(side, Some(def.realm)),
                })
            })
            .collect()
    }

    /// What casting `spell` with `mana` put into it takes: the casting skill, and the strength the
    /// spell works with (the mana). `mana` 0 asks for the least. A spell that takes no extra mana
    /// costs the same whatever is asked.
    pub fn spell_price(
        &self,
        side: Side,
        spell: SpellId,
        mana: u32,
    ) -> Result<(i32, i32), SpellError> {
        let def = self.content.rules.spells.get(spell);
        let kind = SpellType::of(spell, def).ok_or(SpellError::Unsupported)?;
        let known = self.known_spell(side, spell);
        let least = known.map_or(def.cost as i32, |k| k.cost);
        if !kind.takes_extra_mana() {
            return Ok((least, def.cost as i32));
        }
        let pool = if mana == 0 {
            def.cost as i32
        } else {
            mana as i32
        };
        if pool < def.cost as i32 {
            return Err(SpellError::TooLittle);
        }
        let cut = known.map_or(0, |k| k.cut);
        Ok((least + (pool - def.cost as i32) * (100 - cut) / 100, pool))
    }

    /// The most mana the wizard of `side` can put into the spell now (its cost, if it takes no
    /// extra).
    pub fn spell_most_mana(&self, side: Side, spell: SpellId) -> i32 {
        let def = self.content.rules.spells.get(spell);
        let Some(caster) = self.caster(side) else {
            return 0;
        };
        let mut best = def.cost as i32;
        while let Ok((skill, pool)) = self.spell_price(side, spell, best as u32 + 1) {
            if skill > caster.affordable() || pool <= best {
                break;
            }
            best = pool;
        }
        best
    }

    /// Everything in a cast that does not depend on the aim, for the wizard of the side to play:
    /// the caster, the spell, its price and the wards. Gives the spell's definition, what it does,
    /// the skill it costs and the strength it works with.
    pub fn check_spell(
        &self,
        spell: SpellId,
        mana: u32,
    ) -> Result<(SpellDef, SpellType, i32, i32), BattleError> {
        let err = BattleError::Spell;
        let caster = self.check_caster()?;
        let side = self.active;
        let def = self.content.rules.spells.get(spell).clone();
        if self.known_spell(side, spell).is_none() {
            return Err(err(SpellError::NotKnown));
        }
        if !def
            .contexts
            .contains(&f4x_def::rules::defs::CastContext::Battle)
        {
            return Err(err(SpellError::NotForBattle));
        }
        let kind = SpellType::of(spell, &def).ok_or(err(SpellError::Unsupported))?;
        let (skill, pool) = self.spell_price(side, spell, mana).map_err(err)?;
        if skill > caster.affordable() {
            return Err(err(SpellError::TooExpensive));
        }
        if self.ward_stops(side, Some(def.realm)) {
            return Err(err(SpellError::Warded));
        }
        Ok((def, kind, skill, pool))
    }

    /// Every check a cast must pass before it is paid for: the wizard, the spell, its price, the
    /// ward and the aim.
    pub fn check_cast(
        &self,
        spell: SpellId,
        aim: SpellAim,
        mana: u32,
    ) -> Result<(SpellDef, SpellType, i32, i32), BattleError> {
        let (def, kind, skill, pool) = self.check_spell(spell, mana)?;
        self.check_aim(self.active, spell, &def, &kind, aim)
            .map_err(BattleError::Spell)?;
        Ok((def, kind, skill, pool))
    }

    /// The casts the wizard of the side to play may make now, for each spell they could cast:
    /// every aim the spell accepts and the least and most mana that can be put in. Empty when the
    /// wizard has cast this turn or there is no wizard.
    pub fn legal_casts(&self) -> Vec<LegalCast> {
        let side = self.active;
        let mut out = Vec::new();
        for s in self.battle_spells(side) {
            if !s.castable {
                continue;
            }
            let cost = self.content.rules.spells.get(s.spell).cost;
            let most = self.spell_most_mana(side, s.spell).max(0) as u32;
            let (least_mana, most_mana) = if s.takes_extra_mana {
                (cost, most.max(cost))
            } else {
                (cost, cost)
            };
            let mut candidates = vec![SpellAim::None];
            candidates.extend(self.units.iter().map(|u| SpellAim::Unit(u.id)));
            for y in 0..GRID_H {
                for x in 0..GRID_W {
                    if self.map.is_playable((x, y)) {
                        candidates.push(SpellAim::Tile((x, y)));
                    }
                }
            }
            // The price and the wards are the same for every aim: asked once.
            let Ok((def, kind, _, _)) = self.check_spell(s.spell, least_mana) else {
                continue;
            };
            let aims: Vec<SpellAim> = candidates
                .into_iter()
                .filter(|&aim| self.check_aim(side, s.spell, &def, &kind, aim).is_ok())
                .collect();
            if !aims.is_empty() {
                out.push(LegalCast {
                    spell: s.spell,
                    aims,
                    least_mana,
                    most_mana,
                });
            }
        }
        out
    }

    /// Whether a spell cast on `side` is stopped before it takes effect: by the magic node the
    /// battle is fought on (not for a caster with Node Mastery), or by the enemy's Counter Magic. A
    /// stopped spell still costs what it cost.
    pub fn spell_stopped(&mut self, side: Side, realm: Option<Realm>, difficulty: u32) -> bool {
        let mastery = self.magic[side.index()].node_mastery;
        if !mastery && self.node_stops(realm, difficulty) {
            return true;
        }
        self.counter_magic_stops(side, difficulty)
    }

    /// How hard a spell of `realm` cast by the wizard of `side` is to dispel: its cost times this.
    pub fn dispel_multiplier_of(&self, side: Side, realm: Realm) -> u32 {
        self.magic[side.index()].dispel_multiplier[realm.index()]
    }

    /// The wizard whose turn it is casts a spell: checked, paid, stopped or made. A cast that
    /// changes the overland world comes back pending.
    pub fn cast(
        &mut self,
        spell: SpellId,
        aim: SpellAim,
        mana: u32,
    ) -> Result<Casting, BattleError> {
        let (def, kind, skill, pool) = self.check_cast(spell, aim, mana)?;
        let side = self.active;
        let player = self.player_of(side);
        // Pay: the skill, and the mana from the reserve.
        let paid = self.pay_for_spell(skill);
        let mut events = vec![BattleEvent::SpellCast {
            side,
            spell,
            skill,
            mana: paid,
        }];
        // The node under the battle, then the enemy's Counter Magic reserve, try to stop it.
        let difficulty = pool as u32 * self.dispel_multiplier_of(side, def.realm);
        if self.spell_stopped(side, Some(def.realm), difficulty) {
            events.push(BattleEvent::SpellCountered { side, spell });
        } else if reaches_world(&kind, aim) {
            return Ok(Casting {
                events,
                ended: Vec::new(),
                pending: Some(PendingCast {
                    spell,
                    def,
                    kind,
                    side,
                    player,
                    aim,
                    pool,
                    unit: None,
                }),
            });
        } else {
            let cast = Cast {
                spell,
                def: &def,
                kind,
                side,
                player,
                aim,
                pool,
            };
            events.extend(self.apply_spell(&cast));
        }
        let ended = self.settle_cast();
        Ok(Casting {
            events,
            ended,
            pending: None,
        })
    }

    /// A unit casts a spell of its own: checked, paid, stopped or made.
    pub fn unit_cast(
        &mut self,
        unit: usize,
        spell: SpellId,
        aim: SpellAim,
        mana: u32,
    ) -> Result<Casting, BattleError> {
        let (def, kind, source, paid, pool) = self.check_unit_cast(unit, spell, aim, mana)?;
        let side = self.active;
        let player = self.player_of(side);
        // Pay: the unit's mana, a charge or the ability, and its turn.
        let spell_save = self.pay_unit_cast(unit, spell, source, paid);
        let mut events = vec![BattleEvent::UnitSpellCast {
            unit,
            spell,
            mana: paid,
        }];
        // The enemy's Counter Magic tries to stop it (not the Web an ability casts).
        let exempt = source == SpellSource::Ability
            && f4x_def::rules::unit_effect::UnitEffect::Web.is_in(&def);
        let difficulty = pool as u32 * self.dispel_multiplier_of(side, def.realm);
        let stopped = !exempt && self.spell_stopped(side, Some(def.realm), difficulty);
        if stopped {
            events.push(BattleEvent::SpellCountered { side, spell });
        } else if reaches_world(&kind, aim) {
            self.save_penalty = spell_save;
            self.spell_caster = Some(unit);
            return Ok(Casting {
                events,
                ended: Vec::new(),
                pending: Some(PendingCast {
                    spell,
                    def,
                    kind,
                    side,
                    player,
                    aim,
                    pool,
                    unit: Some((unit, spell_save)),
                }),
            });
        } else {
            self.save_penalty = spell_save;
            self.spell_caster = Some(unit);
            let cast = Cast {
                spell,
                def: &def,
                kind,
                side,
                player,
                aim,
                pool,
            };
            events.extend(self.apply_spell(&cast));
            self.save_penalty = 0;
            self.spell_caster = None;
        }
        let ended = self.settle_cast();
        Ok(Casting {
            events,
            ended,
            pending: None,
        })
    }

    /// After the effect of a cast: who is invisible now, and whether the battle is over.
    /// Ends the unit's cast bonuses a pending cast set.
    pub fn settle_cast(&mut self) -> Vec<BattleEvent> {
        self.save_penalty = 0;
        self.spell_caster = None;
        self.note_invisibility();
        self.check_winner()
    }

    /// The mana the wizard of `side` has in the reserve now.
    pub fn mana_of(&self, side: Side) -> Option<HalfInt> {
        self.caster(side).map(|c| c.mana)
    }
}
