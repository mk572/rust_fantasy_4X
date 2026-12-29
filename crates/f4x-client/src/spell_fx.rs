//! How a spell cast in a battle is played (`Combat_Spell_Animation`,
//! `Spell_Animation_Load_Graphics` in ReMoM): how its animation moves.

use crate::spell_art::{Motion, Role, SpellArt};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Bolt {
    Fire,
    Fireball,
    Ice,
    Doom,
    Comet,
}

impl Bolt {
    pub fn frames(self) -> usize {
        match self {
            Bolt::Fire | Bolt::Ice => 11,
            Bolt::Fireball | Bolt::Comet => 16,
            Bolt::Doom => 13,
        }
    }

    pub fn path(self) -> ((f32, f32), (f32, f32), (f32, f32)) {
        match self {
            Bolt::Fire => ((-16.0, -20.0), (110.0, -66.0), (-10.0, 6.0)),
            Bolt::Fireball => ((-14.0, -21.0), (110.0, -66.0), (-10.0, 6.0)),
            Bolt::Ice => ((-12.0, -20.0), (-110.0, -66.0), (10.0, 6.0)),
            Bolt::Doom => ((-14.0, -25.0), (0.0, -72.0), (0.0, 6.0)),
            Bolt::Comet => ((-19.0, -36.0), (88.0, -96.0), (-8.0, 8.0)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpellFx {
    Cell {
        lbx: String,
        entry: usize,
        big: bool,
    },
    Bolt {
        lbx: String,
        entry: usize,
        bolt: Bolt,
    },
    Ground {
        lbx: String,
        entry: usize,
    },
    Chaos,
    Lightning,
    Tint {
        realm: usize,
    },
}

pub fn realm_number(realm: &str) -> usize {
    ["nature", "sorcery", "chaos", "life", "death", "arcane"]
        .iter()
        .position(|r| *r == realm)
        .unwrap_or(5)
}

pub fn realm_tint(realm: usize) -> (f32, f32, f32) {
    match realm {
        0 => (0.0, 1.0, 0.0),
        1 => (0.0, 0.0, 1.0),
        2 => (1.0, 0.0, 0.0),
        4 => (0.0, 0.0, 0.0),
        _ => (1.0, 1.0, 1.0),
    }
}

const CHAOS_BIG: &[bool] = &[false, true, true, true, false, false, false, false];

pub fn chaos_effect(art: &SpellArt, outcome: u8) -> Option<(String, usize, bool)> {
    let outcome = outcome % 8;
    let (lbx, entry) = art.chaos(outcome)?;
    Some((lbx.to_string(), entry, CHAOS_BIG[usize::from(outcome)]))
}

pub fn fx_for(art: &SpellArt, spell: u16, realm: &str, summons: bool, field: bool) -> SpellFx {
    let play = art.play(spell);
    if play.side.is_none() && (field || play.motion == Some(Motion::Tint)) {
        return SpellFx::Tint {
            realm: realm_number(realm),
        };
    }
    let own = art
        .picture(spell, &Role::Cast)
        .map(|(lbx, entry)| (lbx.to_string(), entry));
    let cell = |(lbx, entry): (String, usize), big| SpellFx::Cell { lbx, entry, big };
    match play.motion {
        Some(Motion::Bolt(bolt)) => {
            own.clone()
                .map(|(lbx, entry)| SpellFx::Bolt { lbx, entry, bolt })
        }
        Some(Motion::Lightning) => Some(SpellFx::Lightning),
        Some(Motion::Ground) => own
            .clone()
            .map(|(lbx, entry)| SpellFx::Ground { lbx, entry }),
        Some(Motion::Chaos) => Some(SpellFx::Chaos),
        Some(Motion::Big) => own.clone().map(|pic| cell(pic, true)),
        Some(Motion::Tint | Motion::Rise(_)) | None => own.clone().map(|pic| cell(pic, false)),
    }
    .or_else(|| {
        if summons && !play.no_summon_flame {
            art.shared(&Role::Summon)
                .map(|(lbx, entry)| cell((lbx.to_string(), entry), false))
        } else {
            None
        }
    })
    .unwrap_or_else(|| match art.realm(realm) {
        Some((lbx, entry)) => cell((lbx.to_string(), entry), true),
        None => SpellFx::Tint {
            realm: realm_number(realm),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ice_bolt_comes_in_from_the_left_where_fire_bolt_comes_from_the_right() {
        let (_, fire_start, fire_step) = Bolt::Fire.path();
        let (_, ice_start, ice_step) = Bolt::Ice.path();
        assert!(fire_start.0 > 0.0 && fire_step.0 < 0.0);
        assert!(ice_start.0 < 0.0 && ice_step.0 > 0.0);
        assert_eq!((ice_start.1, ice_step.1), (fire_start.1, fire_step.1));
    }

    fn art() -> &'static SpellArt {
        crate::test_app::shipped::spell_art()
    }

    fn own(spell: u16, role: Role) -> (String, usize) {
        let (file, entry) = art().picture(spell, &role).expect("a picture in the table");
        (file.to_string(), entry)
    }

    fn realm(name: &str) -> (String, usize) {
        let (file, entry) = art().realm(name).expect("a realm picture");
        (file.to_string(), entry)
    }

    fn cell((lbx, entry): (String, usize), big: bool) -> SpellFx {
        SpellFx::Cell { lbx, entry, big }
    }

    #[test]
    fn spells_find_their_pictures() {
        let art = art();
        let fireball = own(95 /* fireball */, Role::Cast).0;
        assert!(matches!(
            fx_for(art, 95 /* fireball */, "chaos", false, false),
            SpellFx::Bolt { lbx, .. } if lbx == fireball
        ));
        assert!(matches!(
            fx_for(art, 139 /* prayer */, "life", false, true),
            SpellFx::Tint { realm: 3 }
        ));
        assert_eq!(
            fx_for(art, 129 /* heroism */, "life", false, false),
            cell(realm("life"), true)
        );
        assert_eq!(
            fx_for(art, 204 /* recall_hero */, "arcane", false, false),
            cell(realm("arcane"), true)
        );
        let summon = art.shared(&Role::Summon).expect("the summon picture");
        assert_eq!(
            fx_for(art, 110 /* hydra */, "chaos", true, false),
            cell((summon.0.to_string(), summon.1), false)
        );
        let flame = own(108 /* flame_strike */, Role::Cast).0;
        assert!(matches!(
            fx_for(art, 108 /* flame_strike */, "chaos", false, false),
            SpellFx::Cell { lbx, .. } if lbx == flame
        ));
        assert_eq!(
            fx_for(art, 0 /* earth_to_mud */, "nature", false, false),
            cell(own(0 /* earth_to_mud */, Role::Cast), true)
        );
    }

    #[test]
    fn call_chaos_has_a_picture_for_each_outcome_but_the_first() {
        let art = art();
        assert_eq!(chaos_effect(art, 0), None);
        for n in 1..8 {
            let (file, entry) = own(114 /* call_chaos */, Role::Chaos(n));
            assert!(
                matches!(chaos_effect(art, n), Some((f, e, _)) if f == file && e == entry),
                "outcome {n}"
            );
        }
    }
}
