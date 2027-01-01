//! Whether the human sees another wizard's spell being cast on the map: the original's test
//! (`OverSpel.c`, `Spells129.c`, `Spells130.c`, `Spells132.c`) is Enemy Spells on, the human's
//! Detect Magic active, and for a summon contact with the caster, for a spell on the map the square
//! explored.

use crate::preferences::Pref;
use crate::view::App;
use f4x_core::map::Position;
use f4x_core::player::PlayerId;
use f4x_core::spell::global_enchantment::GlobalEffect;

impl App {
    pub(crate) fn rival_spell_seen(
        &self,
        caster: PlayerId,
        at: Option<Position>,
        contact: bool,
    ) -> bool {
        self.prefs.get(Pref::EnemySpells)
            && self
                .game
                .has_global_effect(self.me, GlobalEffect::DetectMagic)
            && at.is_none_or(|pos| self.game.is_explored(self.me, pos))
            && (!contact || self.game.have_met(self.me, caster))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rivals_spell_stays_unseen_without_detect_magic() {
        let app = App::for_test();
        assert!(app.prefs.get(Pref::EnemySpells));
        assert!(!app
            .game
            .has_global_effect(app.me, GlobalEffect::DetectMagic));
        assert!(!app.rival_spell_seen(PlayerId(1), None, false));
        assert!(!app.rival_spell_seen(PlayerId(1), None, true));
    }

    #[test]
    fn a_rivals_spell_stays_unseen_with_enemy_spells_off() {
        let mut app = App::for_test();
        app.prefs.toggle(Pref::EnemySpells);
        assert!(!app.rival_spell_seen(PlayerId(1), None, false));
    }
}
