//! Class 9, the spell: the spells that strike at a wizard, a city or the whole map (`spell/wizard.rs`,
//! `spell/world.rs`): Drain Power, Cruel Unminding, Subversion, Great Unsummoning, Death Wish, Earthquake,
//! Lycanthropy, Call the Void, Nature's Wrath, and the global enchantments Meteor Storm, Great Wasting and
//! Armageddon.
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
        // Spell 170, drain_power. The rolls and the die are `spell_effects.drain_rolls` and `drain_die`.
        let e = w.content().rules.config.spell_effects.clone();
        let (least, most) = (e.drain_rolls as i32, (e.drain_rolls * e.drain_die) as i32);
        w.treasury_mut(other).expect("a treasury").mana = HalfInt::from_int(most * 2);
        let events = cast_at(&mut w, p, 170, Some(Target::Player(other)));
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
        let events = cast_at(&mut w, p, 170, Some(Target::Player(other)));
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
        // Spell 190, cruel_unminding.
        let events = cast_at(&mut w, p, 190, Some(Target::Player(other)));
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
        // Spell 176, subversion.
        let events = cast_at(&mut w, p, 176, Some(Target::Player(other)));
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
        let events = cast_at(&mut w, p, 176, Some(Target::Player(p)));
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
        // Spell 74, great_unsummoning.
        let events = cast_at(&mut w, p, 74, None);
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
        // Spell 198, death_wish.
        let events = cast_at(&mut w, p, 198, None);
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
        // Spell 25, earthquake.
        let events = cast_at(&mut w, p, 25, Some(Target::City(city)));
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
fn lycanthropy_makes_a_normal_unit_a_werewolf_and_is_refused_on_heroes_creatures_and_constructs() {
    let (name, mut w, p, _) = rivals().remove(0);
    // `spell_effects.werewolves`: what the unit becomes.
    let werewolves = w.content().rules.config.spell_effects.werewolves;
    let defs: Vec<(UnitId, UnitKind, bool)> = w
        .content()
        .rules
        .units
        .defs()
        .iter()
        .map(|d| (UnitId::new(d.num), d.kind, d.realm.is_some()))
        .collect();
    let (mut became, mut refused) = (0, 0);
    for (def, kind, magic) in defs {
        let Some(unit) = place(&mut w, p, def) else {
            continue;
        };
        w.scenario_set_experience(unit, 100);
        // Spell 172, lycanthropy.
        let events = cast_at(&mut w, p, 172, Some(Target::Unit(unit)));
        let normal = kind == UnitKind::Normal && !magic && !w.units().unit_counts_as_undead(unit);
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
                UnitKind::Construct | UnitKind::Ship => TargetError::Construct,
                UnitKind::Undead => TargetError::NotNormalUnit,
                UnitKind::Normal if magic => TargetError::NotNormalUnit,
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

/// The told numbers of a `WorldSpellStruck` of `spell`: units, buildings and citizens lost.
fn struck(events: &[Event], spell: u16) -> Option<(u32, u32, u32)> {
    events.iter().find_map(|e| match e {
        Event::WorldSpellStruck {
            spell: s,
            units_lost,
            buildings_lost,
            population_lost,
            ..
        } if *s == SpellId::new(spell) => Some((*units_lost, *buildings_lost, *population_lost)),
        _ => None,
    })
}

#[test]
fn call_the_void_hurts_every_unit_in_the_city_by_its_damage_and_never_empties_it() {
    for (name, mut w, p, other) in rivals() {
        let (city, at) = w.economy().cities_of(other)[0];
        let most = w.economy().max_city_size();
        w.scenario_set_citizens(city, most);
        let normals = units_of(&w, UnitKind::Normal, false);
        for &u in normals.iter().take(3) {
            w.apply(Command::CreateUnit {
                owner: other,
                pos: at,
                unit: u,
            });
        }
        // `spell_effects.void_unit_damage`: what each unit inside takes, whatever its defence.
        let damage = w.content().rules.config.spell_effects.void_unit_damage;
        let before: Vec<(hecs::Entity, u32)> = w
            .units()
            .units_at(at)
            .into_iter()
            .map(|u| (u, w.units().unit_hits(u).0))
            .collect();
        let people = w.city_population(city).figures;
        let buildings = w.city_buildings(city).len() as u32;
        // Spell 118, call_the_void.
        let events = cast_at(&mut w, p, 118, Some(Target::City(city)));
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        let (units_lost, buildings_lost, citizens_lost) =
            struck(&events, 118).unwrap_or_else(|| panic!("{name}: nothing told: {events:?}"));
        let mut dead = 0;
        for (u, left) in before {
            if alive(&w, u) {
                assert_eq!(
                    w.units().unit_hits(u).0,
                    left - damage,
                    "{name}: unit {u:?}"
                );
            } else {
                assert!(
                    left <= damage,
                    "{name}: a unit of {left} hits died of {damage}"
                );
                dead += 1;
            }
        }
        assert_eq!(dead, units_lost, "{name}");
        assert_eq!(
            w.city_buildings(city).len() as u32,
            buildings - buildings_lost,
            "{name}"
        );
        assert_eq!(
            w.city_population(city).figures,
            people - citizens_lost,
            "{name}"
        );
        assert!(
            w.city_population(city).figures >= 1,
            "{name}: the city was emptied"
        );
        // The last citizen is never taken.
        w.scenario_set_citizens(city, 1);
        for _ in 0..TRIES / 10 {
            cast_at(&mut w, p, 118, Some(Target::City(city)));
            assert_eq!(
                w.city_population(city).figures,
                1,
                "{name}: the last citizen died"
            );
        }
    }
}

#[test]
fn natures_wrath_shakes_the_cities_of_a_wizard_who_casts_a_spell_of_the_realms_it_names() {
    // `spell_effects.natures_wrath_realms`: the realms whose spells set it off. Spell 39, natures_wrath.
    let (name, mut w, p, other) = rivals().remove(0);
    let shaking = w
        .content()
        .rules
        .config
        .spell_effects
        .natures_wrath_realms
        .clone();
    let (city, _) = w.economy().cities_of(other)[0];
    let realm = |w: &World, n: u16| w.content().rules.spells.get(SpellId::new(n)).realm;
    // Spells 170, drain_power, and 25, earthquake: each aimed at the rival.
    let tries = [(170, Target::Player(other)), (25, Target::City(city))];
    let mut seen = (false, false);
    for (spell, target) in tries {
        let sets_off = shaking.contains(&realm(&w, spell));
        // Kept by the one who casts: no wrath.
        w.scenario_add_global(p, SpellId::new(39));
        let events = cast_at(&mut w, p, spell, Some(target));
        assert_eq!(
            struck(&events, 39),
            None,
            "{name}: spell {spell}: the keeper's own cast"
        );
        // Kept by another.
        w.scenario_add_global(other, SpellId::new(39));
        let events = cast_at(&mut w, p, spell, Some(target));
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        let wrath = events.iter().any(|e| {
            matches!(e, Event::WorldSpellStruck { spell: s, victim, .. }
                if *s == SpellId::new(39) && *victim == Some(p))
        });
        assert_eq!(wrath, sets_off, "{name}: spell {spell}: {events:?}");
        if sets_off {
            seen.0 = true;
        } else {
            seen.1 = true;
        }
    }
    assert_eq!(
        seen,
        (true, true),
        "{name}: a realm that shakes and one that does not"
    );
}

#[test]
fn meteor_storm_spares_the_units_in_cities_and_its_keepers_buildings_and_tells_what_fell() {
    let (name, mut w, p, other) = rivals().remove(0);
    // Spell 112, meteor_storm, kept by `p`.
    w.scenario_add_global(p, SpellId::new(112));
    let normals = units_of(&w, UnitKind::Normal, false);
    for owner in [p, other] {
        for &u in normals.iter().take(3) {
            place(&mut w, owner, u);
        }
    }
    let in_city = |w: &World, u| {
        w.units()
            .unit_position(u)
            .is_some_and(|at| w.economy().city_at(at).is_some())
    };
    let mut fell = (0, 0);
    for _ in 0..TRIES {
        let units = w.units().all_units();
        let sheltered: Vec<(hecs::Entity, u32)> = units
            .iter()
            .filter(|&&u| in_city(&w, u))
            .map(|&u| (u, w.units().unit_hits(u).0))
            .collect();
        let outside: Vec<hecs::Entity> =
            units.iter().copied().filter(|&u| !in_city(&w, u)).collect();
        let buildings = |w: &World, mine: bool| -> u32 {
            w.economy()
                .cities()
                .into_iter()
                .filter(|(_, c, _)| (c.owner == p) == mine)
                .map(|(c, ..)| w.city_buildings(c).len() as u32)
                .sum()
        };
        let (own, others) = (buildings(&w, true), buildings(&w, false));
        let events = w.end_round();
        let (units_lost, buildings_lost, _) =
            struck(&events, 112).unwrap_or_else(|| panic!("{name}: no storm told: {events:?}"));
        for (u, left) in sheltered {
            assert_eq!(
                w.units().unit_hits(u).0,
                left,
                "{name}: a unit in a city was struck"
            );
        }
        let gone = outside.iter().filter(|&&u| !alive(&w, u)).count() as u32;
        assert_eq!(gone, units_lost, "{name}");
        assert_eq!(
            buildings(&w, true),
            own,
            "{name}: the keeper lost a building"
        );
        assert_eq!(buildings(&w, false), others - buildings_lost, "{name}");
        fell.0 += units_lost;
        fell.1 += buildings_lost;
        if fell.0 > 0 && fell.1 > 0 {
            return;
        }
    }
    panic!(
        "{name}: in {TRIES} rounds, {} units and {} buildings fell",
        fell.0, fell.1
    );
}

#[test]
fn great_wasting_corrupts_land_and_its_keeper_is_proof_against_the_blight() {
    let (name, mut w, p, other) = rivals().remove(0);
    // Spell 113, great_wasting, kept by `p`.
    w.scenario_add_global(p, SpellId::new(113));
    let mut corrupted = 0;
    for _ in 0..TRIES {
        let events = w.end_round();
        for e in &events {
            if let Event::LandCorrupted { pos } = e {
                let class = w
                    .economy()
                    .terrain_class_at(*pos)
                    .expect("a square of the map");
                assert!(
                    class != f4x_core::map::terrain::TerrainClass::Ocean && !class.is_node(),
                    "{name}: {pos:?} of {class:?} corrupted"
                );
                corrupted += 1;
            }
        }
        if corrupted > 0 {
            break;
        }
    }
    assert!(corrupted > 0, "{name}: no land corrupted in {TRIES} rounds");

    // The keeper's city works a square the rival corrupts (spell 84, corruption): it yields as before.
    let (city, at) = w.economy().cities_of(p)[0];
    let clean = w.economy().city_economy(city);
    let worked: Vec<Position> = w
        .economy()
        .city_area(at)
        .into_iter()
        .map(|(sq, _)| sq)
        .filter(|&sq| sq != at && w.check_corrupt(sq).is_ok())
        .collect();
    w.make_contact(other, p);
    w.treasury_mut(other).expect("a treasury").mana = HalfInt::from_int(100_000);
    for sq in worked {
        cast_at(&mut w, other, 84, Some(Target::Tile(sq)));
    }
    assert_eq!(
        w.economy().city_economy(city),
        clean,
        "{name}: the keeper's city felt the blight"
    );
    w.apply(Command::TurnOffSpell {
        player: p,
        spell: SpellId::new(113),
    });
    assert_ne!(
        w.economy().city_economy(city),
        clean,
        "{name}: the blight costs nothing at all"
    );
}

#[test]
fn armageddon_raises_volcanoes_that_belong_to_its_keeper() {
    let (name, mut w, p, _) = rivals().remove(0);
    // Spell 119, armageddon, kept by `p`.
    w.scenario_add_global(p, SpellId::new(119));
    for _ in 0..TRIES {
        let events = w.end_round();
        let raised: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                Event::VolcanoRaised { player, pos } => Some((*player, *pos)),
                _ => None,
            })
            .collect();
        assert!(raised.iter().all(|(o, _)| *o == p), "{name}: {raised:?}");
        if !raised.is_empty() {
            return;
        }
    }
    panic!("{name}: no volcano in {TRIES} rounds");
}

#[test]
fn the_blight_a_great_wasting_keeper_works_adds_its_squares_to_the_power_base() {
    let (name, mut w, p, other) = rivals().remove(0);
    // Spell 113, great_wasting, kept by `p`; spell 84, corruption, cast by the rival.
    w.scenario_add_global(p, SpellId::new(113));
    let (_, at) = w.economy().cities_of(p)[0];
    let (blight0, base0) = (w.economy().blight_power(p), w.income(p).power_base);
    let worked: Vec<Position> = w
        .economy()
        .city_area(at)
        .into_iter()
        .map(|(sq, _)| sq)
        .filter(|&sq| sq != at && w.check_corrupt(sq).is_ok())
        .collect();
    w.make_contact(other, p);
    w.treasury_mut(other).expect("a treasury").mana = HalfInt::from_int(100_000);
    for sq in worked {
        cast_at(&mut w, other, 84, Some(Target::Tile(sq)));
    }
    let (blight1, base1) = (w.economy().blight_power(p), w.income(p).power_base);
    assert!(blight1 > blight0, "{name}: no blight in the city's area");
    // The keeper's cities are proof against it, so the power base grows by the blight alone.
    assert_eq!(
        base1 - base0,
        HalfInt::from_int(blight1 - blight0),
        "{name}"
    );
    // And nobody else's does.
    assert_eq!(w.economy().blight_power(other), 0, "{name}");
}

#[test]
fn armageddon_raises_as_many_volcanoes_a_turn_as_the_rules_give_each_step_of_the_land_size() {
    // The shipped game raises a few at random; Caster of Magic raises so many for each step.
    let content = std::sync::Arc::new(crate::support::with_mod("caster_of_magic"));
    let per_land = content.rules.config.spell_effects.armageddon_per_land_size;
    assert!(per_land > 0, "Caster of Magic sets the number of a step");
    for (name, mut w, p, _) in rivals() {
        w.set_content(content.clone());
        // Spell 119, armageddon, kept by `p`.
        w.scenario_add_global(p, SpellId::new(119));
        let wanted = per_land as usize * (w.land_size() as usize + 1);
        let mut most = 0;
        for _ in 0..TRIES {
            let raised = w
                .end_round()
                .iter()
                .filter(|e| matches!(e, Event::VolcanoRaised { .. }))
                .count();
            assert!(raised <= wanted, "{name}: {raised} of {wanted} in a turn");
            most = most.max(raised);
        }
        assert_eq!(most, wanted, "{name}: no turn raised them all");
    }
}

#[test]
fn evil_omens_makes_its_keepers_own_spells_dearer_only_where_the_rules_say() {
    // The shipped game charges everyone, the keeper too; Caster of Magic spares the keeper.
    let modded = std::sync::Arc::new(crate::support::with_mod("caster_of_magic"));
    assert!(
        modded
            .rules
            .config
            .spell_effects
            .changes
            .evil_omens_spares_keeper
    );
    for content in [None, Some(modded)] {
        for (name, mut w, p, other) in rivals() {
            let spares = content.is_some();
            if let Some(c) = &content {
                w.set_content(c.clone());
            }
            // A dear spell of a realm Evil Omens touches, cast overland.
            let rules = w.content().rules.clone();
            let spell = rules
                .spells
                .iter()
                .filter(|(_, d)| {
                    !d.fixed_cost
                        && d.cost >= 100
                        && rules
                            .config
                            .spell_effects
                            .evil_omens_realms
                            .contains(&d.realm)
                })
                .map(|(id, _)| id)
                .next()
                .expect("a spell Evil Omens touches");
            let before = (
                w.casting_cost(p, spell, false),
                w.casting_cost(other, spell, false),
            );
            // Spell 197, evil_omens, kept by `p`.
            w.scenario_add_global(p, SpellId::new(197));
            assert!(
                w.casting_cost(other, spell, false) > before.1,
                "{name}: the other wizard pays no more"
            );
            let keeper = w.casting_cost(p, spell, false);
            if spares {
                assert_eq!(keeper, before.0, "{name}: the keeper pays more");
            } else {
                assert!(keeper > before.0, "{name}: the keeper pays no more");
            }
        }
    }
}

#[test]
fn a_spell_cast_overland_costs_the_battle_price_times_the_factor_of_the_spell_or_the_rules() {
    // A version may price some spells at a factor of their own, the rest at the rules' factor.
    let modded = crate::support::with_mod("caster_of_magic");
    let rules = &modded.rules;
    for (_, def) in rules.spells.iter() {
        if !def.overland_x5 || def.fixed_cost {
            continue;
        }
        let factor = def
            .overland_factor
            .unwrap_or(rules.config.wizard.overland_cost_factor);
        let got = f4x_core::wizard::sheet::casting_cost(rules, None, def, false, false);
        assert_eq!(got, def.cost as i32 * factor, "spell {}", def.num);
    }
}

/// With `lycanthropy_clears` Lycanthropy (task 1105) takes off the unit the spells, the ore armor
/// and the weapon quality the rule names, and no other spell; without it nothing comes off.
#[test]
fn lycanthropy_clears_what_the_rule_names_and_without_it_nothing() {
    use f4x_def::rules::defs::LycanthropyClears;
    let clears = LycanthropyClears {
        spells: [
            93,  /* flame_blade */
            123, /* holy_weapon */
            129, /* heroism */
        ]
        .map(SpellId::new)
        .to_vec(),
        abilities: vec![f4x_def::rules::Ability::new(147 /* orihalcon_armor */)],
        weapon_quality: true,
    };
    let mut rule = crate::support::content();
    rule.rules.config.spell_effects.lycanthropy_clears = clears.clone();
    let modded = std::sync::Arc::new(rule);
    for (with_rule, (name, mut w, p, _)) in [true, false]
        .into_iter()
        .flat_map(|m| rivals().into_iter().map(move |r| (m, r)))
    {
        if with_rule {
            w.set_content(modded.clone());
        }
        let defs: Vec<UnitId> = w
            .content()
            .rules
            .units
            .defs()
            .iter()
            .map(|d| UnitId::new(d.num))
            .collect();
        let unit = defs
            .into_iter()
            .find_map(|def| {
                let unit = place(&mut w, p, def)?;
                let ok = w.check_become_werewolf(unit).is_ok();
                if !ok {
                    w.cheat_remove_unit(unit);
                }
                ok.then_some(unit)
            })
            .expect("a unit that may become a werewolf");
        // A spell the mod does not name stays with the unit.
        let other = w
            .content()
            .rules
            .spells
            .iter()
            .map(|(id, _)| id)
            .find(|id| {
                !clears.spells.contains(id)
                    && w.content().rules.spells.get(*id).target
                        == f4x_core::rules::SpellTarget::OwnUnit
                    && w.content().rules.spells.get(*id).duration
                        == f4x_core::rules::Duration::Permanent
            })
            .expect("another unit enchantment");
        for &s in clears.spells.iter().chain(std::iter::once(&other)) {
            w.scenario_enchant_unit(unit, s, p);
        }
        for &a in &clears.abilities {
            if !w
                .content()
                .rules
                .abilities
                .defs()
                .iter()
                .any(|d| d.num == a.num())
            {
                continue;
            }
            w.grant_temp_ability(Target::Unit(unit), a);
        }
        w.scenario_set_weapon_quality(unit, 1);
        let events = cast_at(&mut w, p, 172, Some(Target::Unit(unit)));
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        let left: Vec<SpellId> = w
            .spells()
            .unit_enchantments(unit)
            .into_iter()
            .map(|(s, _)| s)
            .collect();
        let abilities = w.units().unit_abilities(unit);
        if with_rule {
            assert_eq!(left, vec![other], "{name}: the spells left");
            assert!(
                clears.abilities.iter().all(|a| !abilities.contains(a)),
                "{name}: the ore armor stayed"
            );
            assert_eq!(w.units().unit_weapon_quality(unit), 0, "{name}");
        } else {
            assert_eq!(
                left.len(),
                clears.spells.len() + 1,
                "{name}: without the rule"
            );
            assert_eq!(w.units().unit_weapon_quality(unit), 1, "{name}");
        }
    }
}

/// With `dispel_squares` a dispel of a square asks whose square it is: an area dispel the rule calls
/// `Own` takes only a square of the caster's, one it calls `Foreign` only another wizard's (task
/// 1108); a spell the rule does not name takes any square with something to dispel.
#[test]
fn a_dispel_of_a_square_asks_whose_square_it_is_where_the_rules_say() {
    use f4x_def::rules::DispelSquare;
    let asked = vec![
        (SpellId::new(203 /* disenchant_area */), DispelSquare::Own),
        (
            SpellId::new(51 /* disenchant_true */),
            DispelSquare::Foreign,
        ),
    ];
    let mut rule = crate::support::content();
    rule.rules.config.spell_effects.changes.dispel_squares = asked.clone();
    let modded = std::sync::Arc::new(rule);
    let refused = Some(Rejection::Magic(MagicError::Target(
        TargetError::NothingToDispel,
    )));
    for &(spell, square) in &asked {
        for on_own in [true, false] {
            for (name, mut w, p, other) in rivals() {
                w.set_content(modded.clone());
                let curses: Vec<SpellId> = w
                    .content()
                    .rules
                    .spells
                    .defs()
                    .iter()
                    .filter(|d| {
                        d.contexts.contains(&f4x_def::rules::CastContext::Overland)
                            && d.target == f4x_def::rules::SpellTarget::OwnCity
                            && d.duration == f4x_def::rules::Duration::Permanent
                    })
                    .map(|d| SpellId::new(d.num))
                    .take(2)
                    .collect();
                assert_eq!(curses.len(), 2, "{name}");
                let (mine, theirs) = (w.economy().cities_of(p)[0], w.economy().cities_of(other)[0]);
                // Each city carries a spell of the other wizard, so there is always something to
                // dispel; the rival's city carries one of the caster's too.
                w.scenario_enchant_city(mine.0, curses[0], other);
                w.scenario_enchant_city(theirs.0, curses[0], other);
                w.scenario_enchant_city(theirs.0, curses[1], p);
                let at = if on_own { mine.1 } else { theirs.1 };
                let fits = on_own == (square == f4x_def::rules::DispelSquare::Own);
                let events = cast_at(&mut w, p, spell.num(), Some(Target::Tile(at)));
                assert_eq!(
                    refusal(&events) == refused,
                    !fits,
                    "{name}: spell {} at {at:?}: {events:?}",
                    spell.num()
                );
            }
        }
    }
}
