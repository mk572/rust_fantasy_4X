//! A preview of one attack: what the dice are expected to do, worked out by the battle's own rules
//! so that nobody else (the battle AI, a client's tooltip) keeps a copy of them.

use crate::attack::Mode;
use crate::battle::Battle;
use crate::unit::BattleUnit;
use f4x_def::rules::attack_nature::AttackNature;
use f4x_def::rules::immunity::Immunities;
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::Ability;
use f4x_def::settings::MeleeVsFliers;

/// The expected result of one attack, before anything else tunes it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AttackPreview {
    /// The hit points the dice that hit would take (a die's chance to hit times the dice, an
    /// invisible target's misses counted).
    pub hits: f32,
    /// The hit points the target's defence is expected to block.
    pub blocked: f32,
}

impl AttackPreview {
    /// The expected damage: the hits less the blocks, never below `least_share` of the hits.
    pub fn damage(self, least_share: f32) -> f32 {
        (self.hits - self.blocked).max(self.hits * least_share)
    }
}

impl Battle {
    /// What one attack of `attacker` on `target` is expected to do: of kind `ranged` or melee
    /// (`vs_fliers` is the melee strength rule against fliers). Nothing when the target is immune
    /// to what the attack is made of.
    pub fn attack_preview(
        &self,
        attacker: &BattleUnit,
        target: &BattleUnit,
        ranged: bool,
        vs_fliers: MeleeVsFliers,
        magic_exceptions: bool,
    ) -> AttackPreview {
        let rules = &self.content.rules;
        let (attacker, target) = (self.now_of(attacker), self.now_of(target));
        let (mode, strength, parts) = if ranged {
            (Mode::Ranged, attacker.ranged(), &attacker.ranged_parts)
        } else if target.flag(UnitFlag::Flies) && !attacker.flag(UnitFlag::Flies) {
            (
                Mode::Melee,
                vs_fliers.strength(attacker.melee()),
                &attacker.melee_parts,
            )
        } else {
            (Mode::Melee, attacker.melee(), &attacker.melee_parts)
        };
        let nature = AttackNature::of_unit_attack(
            mode,
            &attacker.abilities_for(mode),
            attacker.flag(UnitFlag::MagicalWeapon) || attacker.weapons_beat_immunity(rules),
            magic_exceptions,
            rules,
        );
        let immunities = Immunities::of(&target.abilities, &target.enchantments, rules);
        if immunities.meets(nature.types) {
            return AttackPreview::default();
        }
        // The dice of a part the target is immune to do nothing to it.
        let lost: i32 = parts
            .iter()
            .filter(|(_, types)| immunities.stops(*types))
            .map(|(dice, _)| dice)
            .sum();
        let strength = strength - lost.clamp(0, strength);
        if strength <= 0 {
            return AttackPreview::default();
        }
        let p_hit = attacker.hit_chance(rules.battle.combat_die);
        let p_block = target.block_chance(rules.battle.combat_die);
        // An invisible target loses a part of the hits.
        let p_lands = 1.0
            - if target.is_invisible()
                && !attacker.has(Ability::new(30 /* illusion_immunity */))
            {
                rules
                    .abilities
                    .by_num(32 /* invisibility */)
                    .map_or(0, |a| a.miss_percent) as f32
                    / 100.0
            } else {
                0.0
            };
        let hits = attacker.figures as f32 * strength as f32 * p_hit * p_lands;
        let defence = if nature.armor_piercing {
            rules.battle.pierced(target.defense())
        } else {
            target.defense()
        }
        .max(0) as f32;
        let blocked = attacker.figures.min(target.figures) as f32 * defence * p_block;
        AttackPreview { hits, blocked }
    }
}
