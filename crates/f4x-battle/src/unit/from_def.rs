//! A unit made in a battle: a creature summoned there exists only on that battlefield, so it is
//! made from its definition alone, with no overland unit behind it. What the wizards' global
//! enchantments do to it is worked out from the ids the battle holds (`unit/stats.rs`).
//!
//! Tests: `f4x-core`'s `c9_battle.rs` (the same sheet as an overland unit of its kind); every unit
//! of the content in the matrix of `tests/it/`.

use f4x_def::rules::stats::{compute, passive_modifiers, Modifier, Source, Stat};
use f4x_def::rules::unit_flag::{UnitFlag, UnitFlags};
use f4x_def::rules::{MovementType, Rules, UnitId};

use super::{BattleUnit, Sheet, UnitCasting};
use crate::side::Side;
use f4x_def::rules::weapon::ranged_kind_of;

impl BattleUnit {
    /// A fresh unit of this kind: its definition's numbers with what its own abilities and its
    /// first level add, no wounds, no items, no lasting spells. Give it the content with `bind`.
    pub fn from_def(rules: &Rules, unit: UnitId, side: Side) -> Self {
        let def = rules.units.get(unit);
        let abilities = def.abilities.clone();
        let mut modifiers: Vec<Modifier> = Vec::new();
        for &a in &abilities {
            modifiers.extend(passive_modifiers(
                &rules.abilities.get(a).effects,
                Source::Ability(a),
            ));
        }
        let mut flags = UnitFlags::NONE;
        if def.movement == MovementType::Flying {
            flags.insert(UnitFlag::Flies);
        }
        if def.innate_magical_weapon() {
            flags.insert(UnitFlag::MagicalWeapon);
        }
        let mut sheet = Sheet::plain(side, def.stats.clone());
        sheet.ranged_kind = ranged_kind_of(&abilities, rules);
        sheet.abilities = abilities;
        sheet.modifiers = modifiers;
        sheet.flags = flags;
        let mut level_mods = sheet.modifiers.clone();
        if let Some(effects) = def
            .level_path
            .map(|p| rules.level_paths.get(p))
            .and_then(|path| path.level(0))
        {
            level_mods.extend(passive_modifiers(effects, Source::Level(0)));
        }
        let figures =
            compute(Stat::Figures, sheet.number(Stat::Figures), &level_mods).max(1) as u32;
        let casting = UnitCasting::of_abilities(&sheet.abilities, rules).with_cast(def.cast);
        let mut built = BattleUnit::from_sheet(side, sheet, figures);
        built.unit_id = Some(unit);
        built.casting = casting;
        built.sails = def.movement == MovementType::Sailing;
        built.swims = def.movement == MovementType::Swimming;
        built.realm = def.realm;
        built
    }
}

impl BattleUnit {
    /// A bud of this unit (Warlord's Budding, `COSpell.CAS` from line 29): a fresh unit of `unit`
    /// that keeps what the host has for good, its enchantments and the bonuses and abilities its
    /// spells gave, and leaves what it earned or carries (its experience, its items, its hero's
    /// abilities). It has no overland unit behind it, so it is a reinforcement, for this battle only. Its wounds are for the
    /// caller, who can tell the hit points once the unit is bound (`bud_wounds`).
    pub fn bud_of(&self, rules: &Rules, unit: UnitId, side: Side) -> BattleUnit {
        let mut bud = BattleUnit::from_def(rules, unit, side);
        let host = self.sheet();
        let sheet = bud.sheet_mut();
        sheet
            .modifiers
            .extend(host.modifiers.iter().copied().filter(|m| match m.source {
                Source::Spell(_) => true,
                Source::Ability(a) => host.granted.contains(&a),
                // What the city's buildings gave it where it was trained (the Mother Fungus's).
                Source::Building(b) => !rules.buildings.get(b).trained.is_empty(),
                _ => false,
            }));
        for &a in &host.granted {
            if !sheet.granted.contains(&a) {
                sheet.granted.push(a);
            }
            if !sheet.abilities.contains(&a) {
                sheet.abilities.push(a);
            }
        }
        sheet.enchantments = host.enchantments.clone();
        // Its charges are the unit's own with what the gifts make of them.
        let cast = rules.units.get(unit).cast.map(|mut c| {
            c.charges =
                compute(Stat::Charges, c.charges as i32, &bud.sheet().modifiers).max(0) as u32;
            c
        });
        bud.casting = UnitCasting::of_abilities(&bud.sheet().abilities, rules).with_cast(cast);
        bud
    }

    /// The hit points a bud loses at once, over all figures: the host's share of wounds, and
    /// never more hit points left than the host has (`TRANSFERDAMAGE` of the script, which leaves
    /// at least one). Needs both units bound.
    pub fn bud_wounds(&self, bud: &BattleUnit) -> i32 {
        let whole = bud.max_hit_points();
        let share = whole * self.lost() / self.max_hit_points().max(1);
        let cap = whole - self.hit_points().max(1);
        share.max(cap).clamp(0, (whole - 1).max(0))
    }

    /// Whether the unit was made in this battle (a bud, a creature a spell called) and so has no
    /// overland unit behind it: a reinforcement, for this battle only. A Warboss's horde does not
    /// count it.
    pub fn is_reinforcement(&self) -> bool {
        self.source.is_none()
    }
}
