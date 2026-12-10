//! Class 9, the spell: the instant spells that strike at a wizard, a city or the whole map (`spell/wizard.rs`):
//! Drain Power, Cruel Unminding, Subversion, Great Unsummoning, Death Wish, Earthquake and Lycanthropy.
//!
//! What they take is drawn: a test checks what holds for every draw (what was spared, that the told amount is
//! what was lost), and casts again until a chance comes up where it needs one.

use crate::support::{around, worlds};
use f4x_core::map::Position;
use f4x_core::player::PlayerId;
use f4x_core::rules::exec::Target;
use f4x_core::rules::{SpellId, UnitId, UnitKind};
use f4x_core::spell::target_error::TargetError;
use f4x_core::wizard::magic::MagicError;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event, Rejection, World};
use f4x_def::half_int::HalfInt;

/// The most casts a test makes for a drawn outcome to come up once.
const TRIES: usize = 200;

/// Two wizards who have met, the first with plenty of mana.
fn rivals() -> Vec<(String, Table, PlayerId, PlayerId)> {
    worlds()
        .into_iter()
        .map(|(name, mut w)| {
            let ids: Vec<PlayerId> = w
                .player_ids()
                .into_iter()
                .filter(|&p| !w.is_neutral_player(p) && w.wizard(p).is_some())
                .collect();
            w.make_contact(ids[0], ids[1]);
            w.make_contact(ids[1], ids[0]);
            w.treasury_mut(ids[0]).expect("a treasury").mana = HalfInt::from_int(100_000);
            (name, w, ids[0], ids[1])
        })
        .collect()
}

/// `player` casts spell `number` on `target`, paid at once. A spell with no target takes effect as the
/// caster's turn ends.
fn cast_at(w: &mut Table, player: PlayerId, number: u16, target: Option<Target>) -> Vec<Event> {
    let spell = SpellId::new(number);
    w.cheat_learn_spell(player, spell);
    w.scenario_casting_with(player, spell, 0, 0);
    match target {
        Some(target) => w.apply(Command::ResolveCast { player, target }),
        None => w.end_player_turn(player),
    }
}

fn refusal(events: &[Event]) -> Option<Rejection> {
    events.iter().find_map(|e| match e {
        Event::Rejected(r) => Some(*r),
        _ => None,
    })
}

fn mana(w: &World, p: PlayerId) -> HalfInt {
    w.player(p).expect("a player").treasury().mana
}

fn skill(w: &World, p: PlayerId) -> i32 {
    w.wizard(p)
        .expect("a wizard")
        .casting_skill(&w.content().rules)
}

/// A unit of `unit` for `owner` on their first city's square or a square next to it; `None` when the game
/// takes it nowhere there.
fn place(w: &mut Table, owner: PlayerId, unit: UnitId) -> Option<hecs::Entity> {
    let at = w.economy().cities_of(owner).first()?.1;
    let mut squares = vec![at];
    squares.extend(around(w, at));
    squares.into_iter().find_map(|pos: Position| {
        w.apply(Command::CreateUnit { owner, pos, unit })
            .iter()
            .find_map(|e| match e {
                Event::UnitCreated { unit, .. } => Some(*unit),
                _ => None,
            })
    })
}

/// The units of the content of `kind`, with a realm (a creature of magic) or without.
fn units_of(w: &World, kind: UnitKind, realm: bool) -> Vec<UnitId> {
    w.content()
        .rules
        .units
        .defs()
        .iter()
        .filter(|d| d.kind == kind && d.realm.is_some() == realm)
        .map(|d| UnitId::new(d.num))
        .collect()
}

fn alive(w: &World, unit: hecs::Entity) -> bool {
    w.units().unit_def(unit).is_some()
}

#[test]
fn drain_power_takes_what_it_tells_and_no_more_than_the_victim_has() {
    for (name, mut w, p, other) in rivals() {
        // Spell 171, drain_power. The rolls and the die are `spell_effects.drain_rolls` and `drain_die`.
        let e = w.content().rules.config.spell_effects.clone();
        let (least, most) = (e.drain_rolls as i32, (e.drain_rolls * e.drain_die) as i32);
        w.treasury_mut(other).expect("a treasury").mana = HalfInt::from_int(most * 2);
        let events = cast_at(&mut w, p, 171, Some(Target::Player(other)));
        let taken = events
            .iter()
            .find_map(|e| match e {
                Event::PowerDrained { victim, amount, .. } if *victim == other => Some(*amount),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{name}: no drain told: {events:?}"));
        assert_eq!(
            mana(&w, other),
            HalfInt::from_int(most * 2) - taken,
            "{name}: the victim lost other than was told"
        );
        assert!(
            taken >= HalfInt::from_int(least) && taken <= HalfInt::from_int(most),
            "{name}: {taken:?} is outside the rolls, {least} to {most}"
        );

        // A victim with less than the least roll loses all of it, and no more.
        let little = HalfInt::from_int(least - 1);
        w.treasury_mut(other).expect("a treasury").mana = little;
        let events = cast_at(&mut w, p, 171, Some(Target::Player(other)));
        assert!(
            events.iter().any(|e| matches!(e,
                Event::PowerDrained { victim, amount, .. } if *victim == other && *amount == little)),
            "{name}: {events:?}"
        );
        assert_eq!(mana(&w, other), HalfInt::ZERO, "{name}");
    }
}

#[test]
fn cruel_unminding_takes_at_least_a_point_of_skill_for_good_and_tells_how_much() {
    for (name, mut w, p, other) in rivals() {
        let before = skill(&w, other);
        // Spell 191, cruel_unminding.
        let events = cast_at(&mut w, p, 191, Some(Target::Player(other)));
        let lost = events
            .iter()
            .find_map(|e| match e {
                Event::SkillDestroyed { victim, amount, .. } if *victim == other => Some(*amount),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{name}: no loss told: {events:?}"));
        assert!(lost >= 1, "{name}: nothing was taken");
        assert!(
            lost < before,
            "{name}: all of a skill of {before} was taken"
        );
        assert_eq!(skill(&w, other), before - lost, "{name}");
        // For good: a new turn's skill is the lessened one.
        w.end_player_turn(other);
        assert_eq!(
            skill(&w, other),
            before - lost,
            "{name}: the skill came back"
        );
    }
}

#[test]
fn subversion_ends_the_peace_its_victim_has_made_with_a_wizard_who_knows_them() {
    use f4x_core::diplomacy::{DiplomacyCommand as D, ProposalKind};
    use f4x_core::player::view::PlayerView;
    let mut tried = 0;
    for (name, mut w, p, other) in rivals() {
        let Some(third) = w.wizards().into_iter().find(|&x| x != p && x != other) else {
            continue;
        };
        w.make_contact(third, other);
        w.make_contact(other, third);
        w.apply(Command::Diplomacy(D::DeclareWar {
            player: third,
            on: other,
        }));
        w.apply(Command::Diplomacy(D::Propose {
            from: third,
            to: other,
            kind: ProposalKind::Peace,
        }));
        w.apply(Command::Diplomacy(D::Answer {
            player: other,
            from: third,
            accept: true,
        }));
        assert!(
            PlayerView::new(&w, third).peace_period_with(other),
            "{name}: no peace was made"
        );
        // Spell 177, subversion.
        let events = cast_at(&mut w, p, 177, Some(Target::Player(other)));
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        assert!(
            events.iter().any(|e| matches!(e,
                Event::SpellCastOnWizard { player, victim, .. } if *player == p && *victim == other)),
            "{name}: {events:?}"
        );
        assert!(
            !PlayerView::new(&w, third).peace_period_with(other)
                && !PlayerView::new(&w, other).peace_period_with(third),
            "{name}: the peace held"
        );
        // Not on the caster.
        let events = cast_at(&mut w, p, 177, Some(Target::Player(p)));
        assert!(refusal(&events).is_some(), "{name}: cast on its own caster");
        tried += 1;
    }
    assert!(tried > 0, "no world has three wizards");
}

#[test]
fn great_unsummoning_spares_the_normal_units_and_slays_creatures_of_anybody_as_it_tells() {
    let (name, mut w, p, other) = rivals().remove(0);
    let creatures = units_of(&w, UnitKind::Summoned, true);
    let normals = units_of(&w, UnitKind::Normal, false);
    let mut spared = Vec::new();
    let mut summoned = Vec::new();
    for owner in [p, other] {
        spared.extend(
            normals
                .iter()
                .take(2)
                .filter_map(|&u| place(&mut w, owner, u)),
        );
        summoned.extend(
            creatures
                .iter()
                .take(3)
                .filter_map(|&u| place(&mut w, owner, u)),
        );
    }
    assert!(
        !spared.is_empty() && summoned.len() >= 4,
        "{name}: units not placed"
    );
    let mut slain = 0;
    for _ in 0..TRIES {
        let before: Vec<bool> = summoned.iter().map(|&u| alive(&w, u)).collect();
        // Spell 75, great_unsummoning.
        let events = cast_at(&mut w, p, 75, None);
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        let told = events
            .iter()
            .find_map(|e| match e {
                Event::UnitsSlain { count, .. } => Some(*count),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{name}: no count told: {events:?}"));
        let gone = summoned
            .iter()
            .zip(&before)
            .filter(|(&u, &was)| was && !alive(&w, u))
            .count() as u32;
        // Other creatures of the world may fall too, never fewer than those of the test.
        assert!(
            told >= gone,
            "{name}: {gone} of the test's creatures gone, {told} told"
        );
        assert!(
            spared.iter().all(|&u| alive(&w, u)),
            "{name}: a normal unit was unsummoned"
        );
        slain += gone;
        if summoned.iter().all(|&u| !alive(&w, u)) {
            break;
        }
    }
    assert!(slain > 0, "{name}: no creature fell in {TRIES} casts");
    assert!(
        summoned.iter().all(|&u| !alive(&w, u)),
        "{name}: a creature withstood {TRIES} casts"
    );
}

#[test]
fn death_wish_slays_only_the_normal_units_of_the_other_wizards() {
    let (name, mut w, p, other) = rivals().remove(0);
    let normals = units_of(&w, UnitKind::Normal, false);
    let creatures = units_of(&w, UnitKind::Summoned, true);
    let own: Vec<_> = normals
        .iter()
        .take(3)
        .filter_map(|&u| place(&mut w, p, u))
        .collect();
    let beasts: Vec<_> = creatures
        .iter()
        .take(2)
        .filter_map(|&u| place(&mut w, other, u))
        .collect();
    let theirs: Vec<_> = normals
        .iter()
        .take(3)
        .filter_map(|&u| place(&mut w, other, u))
        .collect();
    assert!(
        !own.is_empty() && !beasts.is_empty() && !theirs.is_empty(),
        "{name}: units not placed"
    );
    for _ in 0..TRIES {
        // Spell 199, death_wish.
        let events = cast_at(&mut w, p, 199, None);
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        assert!(
            own.iter().all(|&u| alive(&w, u)),
            "{name}: the caster's own unit died"
        );
        assert!(
            beasts.iter().all(|&u| alive(&w, u)),
            "{name}: a creature died"
        );
        if theirs.iter().all(|&u| !alive(&w, u)) {
            return;
        }
    }
    panic!("{name}: the rival's normal units withstood {TRIES} casts");
}

#[test]
fn an_earthquake_tells_the_units_and_buildings_the_city_lost_and_spares_the_fliers() {
    let (name, mut w, p, other) = rivals().remove(0);
    let (city, at) = w.economy().cities_of(other)[0];
    let fliers: Vec<UnitId> = w
        .content()
        .rules
        .units
        .defs()
        .iter()
        .filter(|d| d.movement == f4x_core::rules::MovementType::Flying)
        .map(|d| UnitId::new(d.num))
        .collect();
    let flier = fliers
        .iter()
        .find_map(|&u| {
            let events = w.apply(Command::CreateUnit {
                owner: other,
                pos: at,
                unit: u,
            });
            events.iter().find_map(|e| match e {
                Event::UnitCreated { unit, .. } => Some(*unit),
                _ => None,
            })
        })
        .expect("a flying unit in the city");
    let mut shaken = false;
    for _ in 0..TRIES {
        let units = w.units().units_at(at).len() as u32;
        let buildings = w.city_buildings(city).len() as u32;
        // Spell 26, earthquake.
        let events = cast_at(&mut w, p, 26, Some(Target::City(city)));
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        let (units_lost, buildings_lost) = events
            .iter()
            .find_map(|e| match e {
                Event::EarthquakeStruck {
                    city: c,
                    units_lost,
                    buildings_lost,
                } if *c == city => Some((*units_lost, *buildings_lost)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{name}: no quake told: {events:?}"));
        assert_eq!(
            w.units().units_at(at).len() as u32,
            units - units_lost,
            "{name}"
        );
        assert_eq!(
            w.city_buildings(city).len() as u32,
            buildings - buildings_lost,
            "{name}"
        );
        assert!(alive(&w, flier), "{name}: the flier fell in the quake");
        shaken |= buildings_lost > 0;
        if shaken && w.units().units_at(at).len() == 1 {
            return;
        }
    }
    assert!(shaken, "{name}: no building fell in {TRIES} quakes");
}

#[test]
fn lycanthropy_makes_a_normal_unit_a_werewolf_and_is_refused_on_heroes_creatures_and_ships() {
    let (name, mut w, p, _) = rivals().remove(0);
    // `spell_effects.werewolves`: what the unit becomes.
    let werewolves = UnitId::new(w.content().rules.config.spell_effects.werewolves);
    let defs: Vec<(UnitId, UnitKind, bool, bool)> = w
        .content()
        .rules
        .units
        .defs()
        .iter()
        .map(|d| {
            (
                UnitId::new(d.num),
                d.kind,
                d.realm.is_some(),
                d.movement == f4x_core::rules::MovementType::Sailing,
            )
        })
        .collect();
    let (mut became, mut refused) = (0, 0);
    for (def, kind, magic, ship) in defs {
        let Some(unit) = place(&mut w, p, def) else {
            continue;
        };
        w.scenario_set_experience(unit, 100);
        // Spell 173, lycanthropy.
        let events = cast_at(&mut w, p, 173, Some(Target::Unit(unit)));
        let normal =
            kind == UnitKind::Normal && !magic && !ship && !w.units().unit_counts_as_undead(unit);
        if normal {
            assert_eq!(refusal(&events), None, "{name}: unit {def:?}: {events:?}");
            assert!(
                events.iter().any(|e| matches!(e,
                    Event::UnitTransformed { unit: u, from, to } if *u == unit && *from == def && *to == werewolves)),
                "{name}: unit {def:?}: {events:?}"
            );
            assert_eq!(
                w.units().unit_experience(unit),
                0,
                "{name}: kept its experience"
            );
            assert!(
                w.units().unit_hits(unit).0 > 0,
                "{name}: left with no hit points"
            );
            became += 1;
        } else {
            let why = refusal(&events)
                .unwrap_or_else(|| panic!("{name}: unit {def:?} {kind:?} became a werewolf"));
            let want = match kind {
                UnitKind::Hero => TargetError::Hero,
                UnitKind::Summoned => TargetError::Summoned,
                UnitKind::Fantastic => TargetError::NotNormalUnit,
                UnitKind::Normal if magic => TargetError::NotNormalUnit,
                UnitKind::Normal if ship => TargetError::Ship,
                UnitKind::Normal => TargetError::Undead,
            };
            assert_eq!(
                why,
                Rejection::Magic(MagicError::Target(want)),
                "{name}: unit {def:?}"
            );
            assert_eq!(
                w.units().unit_def(unit).map(|d| d.num),
                Some(def.num()),
                "{name}"
            );
            refused += 1;
        }
        w.cheat_remove_unit(unit);
    }
    assert!(
        became > 0 && refused > 0,
        "{name}: {became} became, {refused} refused"
    );
}
