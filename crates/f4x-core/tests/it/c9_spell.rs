//! Class 9, the spell: what the content says a spell may be cast on, what casting and keeping it costs,
//! what the wizard gives up when the mana runs short, and how dispels fare.
//!
//! The matrix is every spell of the shipped content against every kind of target the world has (an own
//! unit, an enemy unit, an own city, an enemy city, an empty square, the caster, another wizard): a spell
//! is never cast on a kind of target its definition (`target`) does not name, and a spell that names it is
//! not refused for the kind.

use crate::support::{content, state, text, worlds};
use f4x_core::item::crafting::Craft;
use f4x_core::map::Position;
use f4x_core::player::PlayerId;
use f4x_core::rules::exec::Target;
use f4x_core::rules::{Realm, SpellId};
use f4x_core::spell::dispel::CounterEffect;
use f4x_core::spell::facts::{SpellAimedAt, SpellKind, SpellLearn};
use f4x_core::spell::target_error::TargetError;
use f4x_core::wizard::magic::{MagicError, Retort};
use f4x_core::world::save::Snapshot;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event, Rejection, World};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::effects::{Effect, EffectRule, Trigger};
use f4x_def::rules::{CastContext, ModOp, RaceId, SpellTarget, Stat, UnitId};

/// What a target is, for the table of what each spell takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    OwnUnit,
    EnemyUnit,
    OwnCity,
    EnemyCity,
    Tile,
    SelfWizard,
    OtherWizard,
}

const KINDS: [Kind; 7] = [
    Kind::OwnUnit,
    Kind::EnemyUnit,
    Kind::OwnCity,
    Kind::EnemyCity,
    Kind::Tile,
    Kind::SelfWizard,
    Kind::OtherWizard,
];

/// Whether a spell whose definition names `wanted` may be aimed at a target of `kind`.
fn named(wanted: SpellTarget, kind: Kind) -> bool {
    match wanted {
        SpellTarget::OwnUnit => kind == Kind::OwnUnit,
        SpellTarget::EnemyUnit => kind == Kind::EnemyUnit,
        SpellTarget::AnyUnit => matches!(kind, Kind::OwnUnit | Kind::EnemyUnit),
        SpellTarget::OwnCity => kind == Kind::OwnCity,
        SpellTarget::EnemyCity => kind == Kind::EnemyCity,
        SpellTarget::Tile => kind == Kind::Tile,
        SpellTarget::EnemyWizard => kind == Kind::OtherWizard,
        // The others take no target of these kinds, or none at all.
        _ => false,
    }
}

/// The target of each kind in the game, for the wizard `p` against the wizard `other`.
fn target_of(w: &World, p: PlayerId, other: PlayerId, kind: Kind) -> Option<Target> {
    let unit_of = |who: PlayerId| w.units().player_units(who).into_iter().next();
    let city_of = |who: PlayerId| w.economy().cities_of(who).into_iter().next().map(|c| c.0);
    match kind {
        Kind::OwnUnit => unit_of(p).map(Target::Unit),
        Kind::EnemyUnit => unit_of(other).map(Target::Unit),
        Kind::OwnCity => city_of(p).map(Target::City),
        Kind::EnemyCity => city_of(other).map(Target::City),
        Kind::SelfWizard => Some(Target::Player(p)),
        Kind::OtherWizard => Some(Target::Player(other)),
        Kind::Tile => {
            // An empty land square next to the caster's first city.
            let at = w.economy().cities_of(p).first()?.1;
            f4x_core_around(w, at)
                .into_iter()
                .find(|&q| w.units().units_at(q).is_empty() && w.economy().city_at(q).is_none())
                .map(Target::Tile)
        }
    }
}

fn f4x_core_around(w: &World, at: Position) -> Vec<Position> {
    crate::support::around(w, at)
}

/// Whether the refusal is about the kind of target, not about something else the spell asks.
fn about_the_kind(why: MagicError) -> bool {
    matches!(
        why,
        MagicError::NeedsTarget
            | MagicError::Target(
                TargetError::WrongTarget
                    | TargetError::NotYourUnit
                    | TargetError::NotEnemyUnit
                    | TargetError::NotYourCity
                    | TargetError::NotEnemyCity
                    | TargetError::NotEnemyWizard
                    | TargetError::NotGlobalSpell
                    // Evil Presence names an enemy city; on a city of a wizard with death magic it is
                    // refused as wasted before the owner is looked at (`spell/cast.rs`).
                    | TargetError::EvilPresenceWasted
            )
    )
}

/// The game of `snapshot`, with the dice of the game it was taken from.
fn restored(snapshot: &Snapshot, base: &Table) -> Table {
    let world = snapshot.clone().restore(content()).expect("restores");
    Table::new(world, base.rng.clone())
}

#[test]
fn a_spell_is_cast_only_on_the_kinds_of_target_its_definition_names() {
    let (_, base) = worlds().remove(0);
    let snapshot = Snapshot::from_text(&text(&base)).expect("reads");
    let wizards: Vec<PlayerId> = base
        .player_ids()
        .into_iter()
        .filter(|&p| !base.is_neutral_player(p) && base.wizard(p).is_some())
        .collect();
    let (p, other) = (wizards[0], wizards[1]);
    let spells: Vec<SpellId> = base
        .content()
        .rules
        .spells
        .defs()
        .iter()
        .filter(|d| d.contexts.contains(&CastContext::Overland))
        .map(|d| SpellId::new(d.num))
        .collect();
    let stride = if f4x_def::testdir::deep() { 1 } else { 3 };
    let (mut accepted, mut refused_kind, mut tried) = (0, 0, 0);
    for spell in spells.into_iter().step_by(stride) {
        let def = base.content().rules.spells.get(spell).clone();
        // The spells that name no target, or a hero, a fortress or a circle, are not in the table.
        if !matches!(
            def.target,
            SpellTarget::OwnUnit
                | SpellTarget::EnemyUnit
                | SpellTarget::AnyUnit
                | SpellTarget::OwnCity
                | SpellTarget::EnemyCity
                | SpellTarget::Tile
                | SpellTarget::EnemyWizard
        ) {
            continue;
        }
        for kind in KINDS {
            let mut w = restored(&snapshot, &base);
            let Some(target) = target_of(&w, p, other, kind) else {
                continue;
            };
            // A summoning spell takes no target while its wizard has a circle to summon at.
            if !w.spell_needs_target(p, spell) {
                continue;
            }
            w.cheat_learn_spell(p, spell);
            w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
            // Paid for, so that the target is chosen now.
            w.scenario_casting(p, spell, 0);
            let before = state(&w);
            let events = w.apply(Command::ResolveCast { player: p, target });
            tried += 1;
            let refusal = events.iter().find_map(|e| match e {
                Event::Rejected(Rejection::Magic(why)) => Some(*why),
                _ => None,
            });
            match (named(def.target, kind), refusal) {
                (false, None) => panic!(
                    "{}: cast on {kind:?}, which it does not name ({:?})",
                    def.id, def.target
                ),
                (false, Some(why)) => {
                    assert!(about_the_kind(why), "{}: on {kind:?}: {why:?}", def.id);
                    assert_eq!(
                        state(&w),
                        before,
                        "{}: a refused cast changed the game",
                        def.id
                    );
                    refused_kind += 1;
                }
                (true, None) => accepted += 1,
                // A Spell Ward is aimed at a city and a realm (`Target::CityRealm`), not at a city alone.
                (true, Some(why)) => assert!(
                    def.id == "spell_ward"
                        || !matches!(why, MagicError::Target(TargetError::WrongTarget)),
                    "{}: on {kind:?}, which it names: {why:?}",
                    def.id
                ),
            }
        }
    }
    assert!(
        tried > 100 && accepted > 10 && refused_kind > 100,
        "{tried} {accepted} {refused_kind}"
    );
}

fn refusal(events: &[Event]) -> Option<Rejection> {
    events.iter().find_map(|e| match e {
        Event::Rejected(r) => Some(*r),
        _ => None,
    })
}

/// Found a city of `race` for the wizard a few squares from their first one.
fn found_near(w: &mut Table, p: PlayerId, race: Option<RaceId>) -> hecs::Entity {
    let home = w.economy().cities_of(p)[0].1;
    for dx in -6i32..=6 {
        for dy in -6i32..=6 {
            let (x, y) = (home.x as i32 + dx, home.y as i32 + dy);
            if x < 0 || y < 0 {
                continue;
            }
            let pos = Position {
                x: x as u32,
                y: y as u32,
                plane: home.plane,
            };
            let events = w.apply(Command::FoundCity {
                owner: p,
                pos,
                name: format!("Town {dx} {dy}"),
                race,
                population: 3,
            });
            if refusal(&events).is_none() {
                return w.economy().city_at(pos).expect("the new city");
            }
        }
    }
    panic!("no city could be founded");
}

/// A wizard with two cities, the circle in the first, and a summoning spell they know.
pub(crate) fn two_cities(w: &mut Table) -> (PlayerId, hecs::Entity, hecs::Entity, SpellId) {
    let p = w
        .player_ids()
        .into_iter()
        .find(|&p| !w.is_neutral_player(p) && w.wizard(p).is_some())
        .expect("a wizard");
    // A second city, a few squares from the first.
    found_near(w, p, None);
    let cities = w.economy().cities_of(p);
    assert!(cities.len() >= 2, "no second city could be founded");
    let spell = w
        .content()
        .rules
        .spells
        .defs()
        .iter()
        .map(|d| SpellId::new(d.num))
        .find(|&s| {
            let d = w.content().rules.spells.get(s);
            d.contexts.contains(&CastContext::Overland)
                && w.spell_summons(s)
                && d.target == SpellTarget::Tile
        })
        .expect("a summoning spell");
    w.cheat_learn_spell(p, spell);
    w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
    (p, cities[0].0, cities[1].0, spell)
}

fn pos_of(w: &World, p: PlayerId, city: hecs::Entity) -> Position {
    w.economy()
        .cities_of(p)
        .into_iter()
        .find(|c| c.0 == city)
        .expect("a city")
        .1
}

fn circles(w: &World, p: PlayerId) -> Vec<Position> {
    w.wizard(p).expect("a wizard").summon_circles()
}

#[test]
fn a_second_summoning_circle_replaces_the_first_unless_the_setting_keeps_both() {
    for keep in [false, true] {
        let (_, mut w) = worlds().remove(0);
        w.scenario_change_settings(|s| s.rules.multiple_summoning_circles = keep);
        let (p, first, second, _) = two_cities(&mut w);
        let (a, b) = (pos_of(&w, p, first), pos_of(&w, p, second));
        assert_eq!(circles(&w, p), [a]);
        w.move_summoning_circle(p, second).expect("moved");
        assert_eq!(circles(&w, p), if keep { vec![a, b] } else { vec![b] });
        // Again in the same city: still one circle there.
        w.move_summoning_circle(p, second).expect("moved");
        assert_eq!(circles(&w, p).iter().filter(|&&c| c == b).count(), 1);
        // The fortress moved to the second city keeps the circles too.
        w.move_fortress(p, second).expect("moved");
        assert_eq!(circles(&w, p).contains(&a), keep);
        // The text of the save keeps them.
        let again = Snapshot::from_text(&text(&w))
            .expect("reads")
            .restore(content())
            .expect("restores");
        assert_eq!(circles(&again, p), circles(&w, p));
    }
}

#[test]
fn a_moved_fortress_takes_the_citys_race_and_leaves_a_circle_that_stood_elsewhere() {
    let (_, mut w) = worlds().remove(0);
    let (p, first, second, _) = two_cities(&mut w);
    let capital = w.wizard(p).expect("a wizard").capital_race();
    let other = w
        .content()
        .rules
        .races
        .iter()
        .map(|(id, _)| id)
        .find(|&r| Some(r) != capital)
        .expect("another race");
    let third = found_near(&mut w, p, Some(other));
    let (b, c) = (pos_of(&w, p, second), pos_of(&w, p, third));

    // The circle stands in the second city, the fortress in the first.
    w.move_summoning_circle(p, second).expect("moved");
    w.move_fortress(p, third).expect("moved");
    assert_eq!(w.wizard(p).expect("a wizard").capital_race(), Some(other));
    assert_eq!(circles(&w, p), [b]);

    // A city with no race leaves the capital race as it was.
    w.move_fortress(p, second).expect("moved");
    assert_eq!(w.wizard(p).expect("a wizard").capital_race(), Some(other));
    // Now the circle stands with the fortress and goes with it.
    w.move_fortress(p, third).expect("moved");
    assert_eq!(circles(&w, p), [c]);
    let first_race = w.economy().city_race(first);
    w.move_fortress(p, first).expect("moved");
    assert_eq!(
        w.wizard(p).expect("a wizard").capital_race(),
        first_race.or(Some(other))
    );
    assert_eq!(circles(&w, p), [pos_of(&w, p, first)]);
}

#[test]
fn with_several_circles_a_summoning_asks_for_the_city_and_the_creature_appears_there() {
    let (_, mut w) = worlds().remove(0);
    w.scenario_change_settings(|s| s.rules.multiple_summoning_circles = true);
    let (p, first, second, spell) = two_cities(&mut w);
    let (a, b) = (pos_of(&w, p, first), pos_of(&w, p, second));
    // The spell is paid for, so that its target is chosen now.
    let cast = |w: &mut Table, target: Option<Target>| match target {
        Some(target) => w.apply(Command::ResolveCast { player: p, target }),
        None => vec![Event::Rejected(Rejection::Magic(
            w.check_target(p, spell, None)
                .expect_err("a target is asked"),
        ))],
    };

    // One circle: no target is asked.
    assert!(!w.spell_needs_target(p, spell));
    // Two: the city is asked for, and only a city with a circle will do.
    w.move_summoning_circle(p, second).expect("moved");
    assert!(w.spell_needs_target(p, spell));
    let third = w
        .economy()
        .cities_of(p)
        .into_iter()
        .map(|c| c.0)
        .find(|&c| c != first && c != second);
    w.scenario_casting(p, spell, 0);
    let before = state(&w);
    assert_eq!(
        refusal(&cast(&mut w, None)),
        Some(Rejection::Magic(MagicError::NeedsTarget))
    );
    if let Some(third) = third {
        assert!(refusal(&cast(&mut w, Some(Target::City(third)))).is_some());
    }
    let rival = w
        .economy()
        .cities()
        .into_iter()
        .find(|c| c.1.owner != p)
        .map(|c| c.0)
        .expect("a rival city");
    assert!(refusal(&cast(&mut w, Some(Target::City(rival)))).is_some());
    assert_eq!(state(&w), before, "a refused cast changed the game");
    for (city, at) in [(second, b), (first, a)] {
        w.scenario_casting(p, spell, 0);
        let here = w.units().units_at(at).len();
        let events = cast(&mut w, Some(Target::City(city)));
        assert_eq!(refusal(&events), None, "{events:?}");
        assert!(
            w.units().units_at(at).len() > here,
            "nothing appeared at {at:?}"
        );
    }
}

#[test]
fn with_several_circles_word_of_recall_asks_for_the_circle_and_sends_the_unit_there() {
    use f4x_core::spell::special::{RECALL, RECALL_ANYONE};
    let (_, mut w) = worlds().remove(0);
    w.scenario_change_settings(|s| s.rules.multiple_summoning_circles = true);
    let (p, _, second, _) = two_cities(&mut w);
    let recall = w
        .content()
        .rules
        .spells
        .defs()
        .iter()
        .filter(|d| d.contexts.contains(&CastContext::Overland))
        .find(|d| d.has_hook_arg(RECALL, RECALL_ANYONE))
        .map(|d| SpellId::new(d.num))
        .expect("a Word of Recall");
    w.cheat_learn_spell(p, recall);
    w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
    w.move_summoning_circle(p, second).expect("moved");
    let circles = w.wizard(p).expect("a wizard").summon_circles();
    let (a, b) = (circles[0], circles[1]);
    let unit = w.units().player_units(p)[0];
    w.cheat_move_unit(unit, a);
    assert!(w.check_target(p, recall, Some(Target::Unit(unit))).is_err());
    let elsewhere = Position {
        x: a.x.wrapping_add(1),
        ..a
    };
    assert_eq!(
        w.check_target(p, recall, Some(Target::UnitAt(unit, elsewhere))),
        Err(MagicError::Target(TargetError::WrongCircle))
    );
    w.scenario_casting(p, recall, 0);
    let events = w.apply(Command::ResolveCast {
        player: p,
        target: Target::UnitAt(unit, b),
    });
    assert_eq!(refusal(&events), None, "{events:?}");
    assert_eq!(w.units().unit_position(unit), Some(b));
}

/// A wizard who knows Time Stop (spell 79, `time_stop`, the dearest spell with no target) and has the
/// mana for it: a cast that takes many turns to pay.
fn slow_caster() -> Vec<(String, Table, PlayerId, SpellId)> {
    worlds()
        .into_iter()
        .map(|(name, mut w)| {
            let p = w
                .wizards()
                .into_iter()
                .find(|&p| w.wizard(p).is_some())
                .expect("a wizard");
            let spell = w.content().rules.spells.id_numbered(79).expect("time_stop");
            w.cheat_learn_spell(p, spell);
            w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
            (name, w, p, spell)
        })
        .collect()
}

#[test]
fn a_spell_dearer_than_the_skill_is_paid_over_turns_and_takes_effect_when_paid() {
    for (name, mut w, p, spell) in slow_caster() {
        let events = w.apply(Command::CastSpell {
            player: p,
            spell,
            target: None,
            extra: 0,
        });
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        let mut owed = w
            .wizard(p)
            .expect("a wizard")
            .casting()
            .map(|c| c.remaining);
        assert!(
            owed.is_some_and(|o| o > 0),
            "{name}: a spell dearer than a turn's skill is not begun: {owed:?}"
        );
        let mut turns = 0;
        let mut cast = false;
        while turns < 5_000 && !cast {
            turns += 1;
            let events = w.end_player_turn(p);
            cast = events
                .iter()
                .any(|e| matches!(e, Event::SpellCast { player, spell: s } if *player == p && *s == spell));
            let now = w
                .wizard(p)
                .expect("a wizard")
                .casting()
                .map(|c| c.remaining);
            if !cast {
                assert!(
                    now.zip(owed).is_some_and(|(n, o)| n < o),
                    "{name}: turn {turns}: nothing was paid: {owed:?} then {now:?}"
                );
            }
            owed = now;
        }
        assert!(cast, "{name}: not cast in {turns} turns");
        assert!(turns > 1, "{name}: paid in one turn after all");
        assert!(w.wizard(p).expect("a wizard").casting().is_none(), "{name}");
        assert_eq!(
            w.time_stopper(),
            Some(p),
            "{name}: the spell did not take effect"
        );
    }
}

#[test]
fn cancelling_a_cast_stops_it_and_cancelling_nothing_changes_nothing() {
    for (name, mut w, p, spell) in slow_caster() {
        let before = state(&w);
        let events = w.apply(Command::CancelCast { player: p });
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        assert_eq!(
            state(&w),
            before,
            "{name}: cancelling nothing changed the game"
        );
        w.apply(Command::CastSpell {
            player: p,
            spell,
            target: None,
            extra: 0,
        });
        w.end_player_turn(p);
        assert!(w.wizard(p).expect("a wizard").casting().is_some(), "{name}");
        let events = w.apply(Command::CancelCast { player: p });
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        assert!(w.wizard(p).expect("a wizard").casting().is_none(), "{name}");
        for _ in 0..3 {
            let events = w.end_player_turn(p);
            assert!(
                !events.iter().any(|e| matches!(e, Event::SpellCast { .. })),
                "{name}: a cancelled spell was cast"
            );
        }
        assert_eq!(w.time_stopper(), None, "{name}");
    }
}

#[test]
fn a_wizard_who_cannot_pay_the_upkeep_gives_up_the_dearest_spells_first() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        // Lasting spells of the world, in the order they were cast: those of the content that are
        // global and cost upkeep.
        let held: Vec<SpellId> = w
            .content()
            .rules
            .spells
            .defs()
            .iter()
            .filter(|d| {
                d.contexts.contains(&CastContext::Overland)
                    && d.target == SpellTarget::None
                    && d.upkeep > 0
                    // Its keeper pays for that spell alone.
                    && d.num != 79 /* time_stop */
                    && d.duration == f4x_def::rules::Duration::Permanent
            })
            .map(|d| SpellId::new(d.num))
            .collect();
        for &s in &held {
            w.scenario_add_global(p, s);
        }
        let kept_before: Vec<_> = held
            .iter()
            .copied()
            .filter(|&s| w.has_global(p, s))
            .collect();
        if kept_before.len() < 3 {
            continue;
        }
        tried += 1;
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::ZERO;
        let events = w.end_player_turn(p);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::Shortage { player, what: f4x_core::world::Shortage::Mana } if *player == p)),
            "{name}: no shortage told: {events:?}"
        );
        let gone: Vec<usize> = (0..kept_before.len())
            .filter(|&i| !w.has_global(p, kept_before[i]))
            .collect();
        let stayed: Vec<usize> = (0..kept_before.len())
            .filter(|&i| w.has_global(p, kept_before[i]))
            .collect();
        assert!(!gone.is_empty(), "{name}: nothing was given up");
        // The order of giving up: the highest upkeep, then the cheapest to replace, then the newest
        // (`upkeep_release_order`). Whatever went comes before whatever stayed in it.
        let rules = &w.content().rules;
        let key = |i: usize| {
            let d = rules.spells.get(kept_before[i]);
            (std::cmp::Reverse(d.upkeep), d.cost, std::cmp::Reverse(i))
        };
        let last_gone = gone.iter().map(|&i| key(i)).max().expect("one");
        assert!(
            stayed.iter().all(|&i| key(i) > last_gone),
            "{name}: a spell that stayed comes before one that went in the order of giving up"
        );
        let lapsed = events
            .iter()
            .filter(|e| matches!(e, Event::EnchantmentLapsed { player, .. } if *player == p))
            .count();
        assert_eq!(lapsed, gone.len(), "{name}: {events:?}");
    }
    assert!(tried > 0, "no world held enough lasting spells");
}

#[test]
fn a_lasting_spell_takes_hold_on_its_target_once_and_turning_it_off_ends_it() {
    use f4x_core::check::world_problems;
    use f4x_core::spell::instance::SpellTarget as On;
    use f4x_def::rules::Duration;
    let (_, base) = worlds().remove(0);
    let snapshot = Snapshot::from_text(&text(&base)).expect("reads");
    let wizards: Vec<PlayerId> = base
        .player_ids()
        .into_iter()
        .filter(|&p| !base.is_neutral_player(p) && base.wizard(p).is_some())
        .collect();
    let (p, other) = (wizards[0], wizards[1]);
    let stride = if f4x_def::testdir::deep() { 1 } else { 2 };
    let (mut held, mut ended) = (0, 0);
    let spells: Vec<SpellId> = base
        .content()
        .rules
        .spells
        .defs()
        .iter()
        .filter(|d| {
            d.contexts.contains(&CastContext::Overland) && d.duration == Duration::Permanent
        })
        .map(|d| SpellId::new(d.num))
        .collect();
    for spell in spells.into_iter().step_by(stride) {
        let def = base.content().rules.spells.get(spell).clone();
        // The kind of target each names; the spells with no target or another kind are not in this table.
        let kind = match def.target {
            SpellTarget::OwnUnit | SpellTarget::AnyUnit => Kind::OwnUnit,
            SpellTarget::EnemyUnit => Kind::EnemyUnit,
            SpellTarget::OwnCity => Kind::OwnCity,
            SpellTarget::EnemyCity => Kind::EnemyCity,
            _ => continue,
        };
        let mut w = restored(&snapshot, &base);
        let Some(target) = target_of(&w, p, other, kind) else {
            continue;
        };
        w.cheat_learn_spell(p, spell);
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
        w.scenario_casting(p, spell, 0);
        let events = w.apply(Command::ResolveCast { player: p, target });
        if refusal(&events).is_some() {
            // A refusal for what the target is (a unit the spell does not take) is the matrix's.
            continue;
        }
        let on = match target {
            Target::Unit(u) => On::Unit(u),
            Target::City(c) => On::City(c),
            _ => unreachable!("a unit or a city"),
        };
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::SpellCast { player, spell: s } if *player == p && *s == spell)),
            "{}: the cast is not told: {events:?}",
            def.id
        );
        let wizard = w.wizard(p).expect("a wizard").entity();
        let spells = w.spells();
        let mine: Vec<_> = spells
            .of_def(spell)
            .into_iter()
            .filter(|&i| spells.target(i) == Some(on) && spells.caster(i) == Some(wizard))
            .collect();
        assert_eq!(mine.len(), 1, "{}: on {kind:?}: {events:?}", def.id);
        held += 1;
        // A second cast on the same target never doubles it.
        w.scenario_casting(p, spell, 0);
        w.apply(Command::ResolveCast { player: p, target });
        assert_eq!(
            w.spells()
                .of_def(spell)
                .into_iter()
                .filter(|&i| w.spells().target(i) == Some(on))
                .count(),
            1,
            "{}: the spell is on the target twice",
            def.id
        );
        // The wizard turns it off.
        let off = match target {
            Target::Unit(unit) => Command::TurnOffUnitSpell {
                player: p,
                unit,
                spell,
            },
            Target::City(city) => Command::TurnOffCitySpell {
                player: p,
                city,
                spell,
            },
            _ => unreachable!(),
        };
        let events = w.apply(off);
        assert_eq!(refusal(&events), None, "{}: {events:?}", def.id);
        assert!(
            !w.spells().has(on, spell),
            "{}: still on after turning it off",
            def.id
        );
        ended += 1;
        let bad = world_problems(&w);
        assert!(bad.is_empty(), "{}: {bad:#?}", def.id);
    }
    assert!(held > 10 && ended == held, "{held} held, {ended} ended");
}

/// The first lasting spells of the content that name a city of their own caster, for a city to carry.
fn city_spells(w: &World, n: usize) -> Vec<SpellId> {
    w.content()
        .rules
        .spells
        .defs()
        .iter()
        .filter(|d| {
            d.contexts.contains(&CastContext::Overland)
                && d.target == SpellTarget::OwnCity
                && d.duration == f4x_def::rules::Duration::Permanent
        })
        .map(|d| SpellId::new(d.num))
        .take(n)
        .collect()
}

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

/// `player` casts spell `number` on `target` with `extra` mana in it, paid at once.
fn cast_at(w: &mut Table, player: PlayerId, number: u16, target: Target, extra: i32) -> Vec<Event> {
    let spell = SpellId::new(number);
    w.cheat_learn_spell(player, spell);
    w.scenario_casting_with(player, spell, 0, extra);
    w.apply(Command::ResolveCast { player, target })
}

#[test]
fn a_strong_disenchant_area_takes_off_the_other_wizards_spells_and_leaves_the_casters_own() {
    use f4x_core::spell::instance::SpellTarget as On;
    for (name, mut w, p, other) in rivals() {
        let city = w.economy().cities_of(other)[0].0;
        let at = w.economy().cities_of(other)[0].1;
        let spells = city_spells(&w, 2);
        assert_eq!(spells.len(), 2, "{name}");
        w.scenario_enchant_city(city, spells[0], other);
        w.scenario_enchant_city(city, spells[1], p);
        let events = cast_at(
            &mut w,
            p,
            203, /* disenchant_area */
            Target::Tile(at),
            100_000,
        );
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        assert!(
            !w.spells().has(On::City(city), spells[0]),
            "{name}: the rival's spell stayed under a dispel of any strength"
        );
        assert!(
            w.spells().has(On::City(city), spells[1]),
            "{name}: the caster's own spell was dispelled"
        );
    }
}

#[test]
fn a_dispel_on_a_bare_square_is_refused_as_there_being_nothing_to_dispel() {
    for (name, mut w, p, other) in rivals() {
        let at = w.economy().cities_of(other)[0].1;
        let events = cast_at(
            &mut w,
            p,
            203, /* disenchant_area */
            Target::Tile(at),
            0,
        );
        assert_eq!(
            refusal(&events),
            Some(Rejection::Magic(MagicError::Target(
                TargetError::NothingToDispel
            ))),
            "{name}: {events:?}"
        );
    }
}

#[test]
fn a_strong_disjunction_takes_a_rivals_global_spell_and_is_refused_on_the_casters_own() {
    for (name, mut w, p, other) in rivals() {
        let global = SpellId::new(157 /* crusade */);
        w.scenario_add_global(other, global);
        w.scenario_add_global(p, global);
        let theirs = w.global_instance(other, global).expect("an instance");
        let own = w.global_instance(p, global).expect("an instance");
        let events = cast_at(
            &mut w,
            p,
            209, /* disjunction */
            Target::Spell(own),
            100_000,
        );
        assert_eq!(
            refusal(&events),
            Some(Rejection::Magic(MagicError::Target(
                TargetError::NotGlobalSpell
            ))),
            "{name}: {events:?}"
        );
        assert!(w.has_global(p, global), "{name}");
        let events = cast_at(&mut w, p, 209, Target::Spell(theirs), 100_000);
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        assert!(!w.has_global(other, global), "{name}: the rival keeps it");
        assert!(w.has_global(p, global), "{name}: the caster lost its own");
        assert!(
            events.iter().any(
                |e| matches!(e, Event::GlobalSpellRemoved { player, victim, spell }
                if *player == p && *victim == other && *spell == global)
            ),
            "{name}: {events:?}"
        );
    }
}

#[test]
fn spell_blast_ends_a_cast_at_the_price_of_what_its_wizard_had_spent() {
    for (name, mut w, p, other) in rivals() {
        let spell = SpellId::new(79 /* time_stop */);
        let cost = i32::try_from(w.content().rules.spells.get(spell).cost).expect("a cost");
        let owed = cost / 3;
        w.cheat_learn_spell(other, spell);
        w.scenario_casting(other, spell, owed);
        let before = w.player(p).expect("a player").treasury().mana;
        let events = cast_at(
            &mut w,
            p,
            57, /* spell_blast */
            Target::Player(other),
            0,
        );
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        let paid = events
            .iter()
            .find_map(|e| match e {
                Event::SpellBlasted { mana, victim, .. } if *victim == other => Some(*mana),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{name}: no blast told: {events:?}"));
        assert_eq!(paid, cost - owed, "{name}: the price is what was spent");
        assert!(
            w.wizard(other).expect("a wizard").casting().is_none(),
            "{name}"
        );
        assert!(
            w.player(p).expect("a player").treasury().mana <= before - HalfInt::from_int(paid),
            "{name}: the blast cost the caster nothing"
        );
    }
}

#[test]
fn spell_blast_is_refused_when_the_caster_cannot_match_the_mana() {
    for (name, mut w, p, other) in rivals() {
        let spell = SpellId::new(79 /* time_stop */);
        w.cheat_learn_spell(other, spell);
        w.scenario_casting(other, spell, 1);
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(1);
        let events = cast_at(&mut w, p, 57, Target::Player(other), 0);
        assert!(refusal(&events).is_some(), "{name}: {events:?}");
        assert!(
            w.wizard(other).expect("a wizard").casting().is_some(),
            "{name}: the cast was ended"
        );
    }
}

#[test]
fn a_spell_gives_way_to_the_stronger_ones_it_is_not_cumulative_with_and_not_the_other_way() {
    let (_, base) = worlds().remove(0);
    let snapshot = Snapshot::from_text(&text(&base)).expect("reads");
    let wizards: Vec<PlayerId> = base
        .player_ids()
        .into_iter()
        .filter(|&p| !base.is_neutral_player(p) && base.wizard(p).is_some())
        .collect();
    let (p, other) = (wizards[0], wizards[1]);
    let unit_target = |t: SpellTarget| {
        matches!(
            t,
            SpellTarget::OwnUnit | SpellTarget::AnyUnit | SpellTarget::EnemyUnit
        )
    };
    let mut pairs = Vec::new();
    for def in base.content().rules.spells.defs() {
        if !def.contexts.contains(&CastContext::Overland) || !unit_target(def.target) {
            continue;
        }
        for &with in &def.not_with {
            pairs.push((SpellId::new(def.num), with));
        }
    }
    let (mut refused, mut free) = (0, 0);
    for (newer, held) in pairs {
        let (new_def, held_def) = (
            base.content().rules.spells.get(newer).clone(),
            base.content().rules.spells.get(held).clone(),
        );
        let kind = if new_def.target == SpellTarget::EnemyUnit {
            Kind::EnemyUnit
        } else {
            Kind::OwnUnit
        };
        let mut w = restored(&snapshot, &base);
        let Some(target) = target_of(&w, p, other, kind) else {
            continue;
        };
        let Target::Unit(unit) = target else { continue };
        w.cheat_learn_spell(p, newer);
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
        // What it must give way to: on the unit, or among the caster's global enchantments.
        if unit_target(held_def.target) {
            w.scenario_enchant_unit(unit, held, p);
        } else if held_def.target == SpellTarget::None {
            w.scenario_add_global(p, held);
        } else {
            continue;
        }
        w.scenario_casting(p, newer, 0);
        let events = w.apply(Command::ResolveCast { player: p, target });
        match refusal(&events) {
            Some(Rejection::Magic(MagicError::NotCumulative)) => refused += 1,
            // The unit may not be the kind the spell takes at all: the matrix's business.
            Some(Rejection::Magic(MagicError::Target(_))) => {}
            other => panic!(
                "{} over {}: not refused for being not cumulative: {other:?}",
                new_def.id, held_def.id
            ),
        }
        // The other way round: the stronger spell goes on over the weaker one, unless it too names it.
        if unit_target(held_def.target) && !held_def.not_with.contains(&newer) {
            let mut w = restored(&snapshot, &base);
            let Some(Target::Unit(unit)) = target_of(&w, p, other, kind) else {
                continue;
            };
            w.cheat_learn_spell(p, held);
            w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
            w.scenario_enchant_unit(unit, newer, p);
            w.scenario_casting(p, held, 0);
            let events = w.apply(Command::ResolveCast {
                player: p,
                target: Target::Unit(unit),
            });
            assert_ne!(
                refusal(&events),
                Some(Rejection::Magic(MagicError::NotCumulative)),
                "{} over {}: refused both ways",
                held_def.id,
                new_def.id
            );
            free += 1;
        }
    }
    assert!(refused > 0 && free > 0, "{refused} refused, {free} free");
}

/// A computer wizard's turn keeps what units are made of between its commands; the rules that run
/// inside a command must not read what was kept before it.
#[test]
fn a_unit_alive_only_by_a_spell_dies_when_it_is_turned_off_in_a_computer_wizards_turn() {
    let (_, mut w) = worlds().remove(0);
    let p = w.wizards()[0];
    // A lasting spell of the content that gives an own unit more hit points.
    let adds_hits = |r: &EffectRule| {
        r.when == Trigger::Passive
            && matches!(
                r.effect,
                Effect::Modify {
                    stat: Stat::MaxHp,
                    op: ModOp::Add,
                    ..
                }
            )
    };
    let spell = w
        .content()
        .rules
        .spells
        .iter()
        .find(|(_, d)| d.target == SpellTarget::OwnUnit && d.effects.iter().any(adds_hits))
        .map(|(id, _)| id)
        .expect("a spell that adds hit points");
    let pos = w.economy().cities_of(p)[0].1;
    w.apply(Command::CreateUnit {
        owner: p,
        pos,
        unit: UnitId::new(104 /* high_men_spearmen */),
    });
    let unit = *w.units().all_units().last().expect("the new unit");
    let (_, without) = w.units().unit_hits(unit);
    w.scenario_enchant_unit(unit, spell, p);
    let (_, with) = w.units().unit_hits(unit);
    assert!(with > without, "the spell adds no hit points");
    // All the hits it has of its own are taken: it lives by the spell's.
    w.scenario_set_hurt(unit, without);
    w.keep_for_turn(p);
    assert_eq!(w.units().unit_hits(unit), (with - without, with));
    w.apply(Command::TurnOffUnitSpell {
        player: p,
        unit,
        spell,
    });
    let standing = w.units().all_units().contains(&unit);
    w.drop_kept();
    assert!(!standing, "a unit with no hit points still stands");
}

#[test]
fn the_strength_against_a_global_spell_is_the_mana_times_the_spells_factor_and_a_runemasters() {
    for (name, mut w, p, _) in rivals() {
        for spell in [
            SpellId::new(209 /* disjunction */),
            SpellId::new(60 /* disjunction_true */),
            SpellId::new(75 /* spell_binding */),
        ] {
            let def = w.content().rules.spells.get(spell);
            let (effect, factor) = CounterEffect::of(def).expect("an attack on a spell");
            let (extra, cost) = (10, def.cost);
            let plain = (cost + extra) * factor.max(1);
            let runemaster = Retort::new(14 /* runemaster */);
            w.cheat_set_retort(p, runemaster, false);
            assert_eq!(
                w.global_attack_strength(p, spell, extra),
                Some(plain),
                "{name}"
            );
            w.cheat_set_retort(p, runemaster, true);
            // Spell Binding is no dispel: the retort does not strengthen it.
            let power = match effect {
                CounterEffect::SpellBinding => 1,
                _ => w.dispel_power(p),
            };
            assert_eq!(
                w.global_attack_strength(p, spell, extra),
                Some(plain * power),
                "{name}"
            );
        }
        let dispel = SpellId::new(201 /* dispel_magic */);
        assert_eq!(w.global_attack_strength(p, dispel, 0), None, "{name}");
    }
}

#[test]
fn the_facts_of_a_spell_agree_with_what_casting_it_asks() {
    for (name, w, p, _) in rivals() {
        for (id, def) in w.content().rules.spells.iter() {
            let at = format!("{name}: {}", def.id);
            let facts = w.spell_facts(p, id).expect("a wizard");
            assert_eq!((facts.realm, facts.rarity), (def.realm, def.rarity), "{at}");
            let on_map = def.contexts.contains(&CastContext::Overland);
            let in_battle = def.contexts.contains(&CastContext::Battle);
            assert_eq!(
                facts.priced_by_item,
                Craft::from_spell(id).is_some(),
                "{at}"
            );
            assert_eq!(
                facts.overland_cost,
                (on_map && !facts.priced_by_item).then(|| w.casting_cost(p, id, false)),
                "{at}"
            );
            assert_eq!(
                facts.battle_cost,
                in_battle.then(|| w.casting_cost(p, id, true)),
                "{at}"
            );
            assert_eq!(facts.kind == SpellKind::Summon, w.spell_summons(id), "{at}");
            assert_eq!(
                facts.kind == SpellKind::Battle,
                !on_map && !w.spell_summons(id),
                "{at}"
            );
            match facts.kind {
                SpellKind::OverlandAndBattle => assert!(on_map && in_battle, "{at}"),
                SpellKind::Overland => assert!(on_map && !in_battle, "{at}"),
                SpellKind::Summon | SpellKind::Enchantment | SpellKind::Battle => {}
            }
            if facts.aimed_at == SpellAimedAt::SummoningCircle {
                assert!(facts.kind == SpellKind::Summon && on_map, "{at}");
            }
            assert_eq!(
                facts.research_cost,
                w.wizard(p)
                    .expect("a wizard")
                    .research_cost(w.content(), id),
                "{at}"
            );
        }
    }
}

#[test]
fn the_facts_name_the_kind_and_the_target_of_a_spell() {
    let (_, w, p, _) = rivals().remove(0);
    let of = |n: u16| w.spell_facts(p, SpellId::new(n)).expect("a wizard");
    let said = |n: u16| (of(n).kind, of(n).aimed_at);
    let target = SpellAimedAt::Target;
    let circle = SpellAimedAt::SummoningCircle;
    assert_eq!(said(5 /* war_bears */), (SpellKind::Summon, circle));
    assert_eq!(said(132 /* resurrection */), (SpellKind::Summon, circle));
    assert_eq!(said(207 /* summon_hero */), (SpellKind::Summon, circle));
    assert_eq!(
        said(44 /* phantom_warriors */),
        (SpellKind::Summon, target(SpellTarget::Tile))
    );
    assert_eq!(
        said(82 /* fire_bolt */),
        (SpellKind::Battle, target(SpellTarget::EnemyUnit))
    );
    assert_eq!(
        said(6 /* stone_skin */),
        (SpellKind::Enchantment, target(SpellTarget::OwnUnit))
    );
    assert_eq!(
        said(162 /* dark_rituals */),
        (SpellKind::Enchantment, target(SpellTarget::OwnCity))
    );
    assert_eq!(
        said(2 /* wall_of_stone */),
        (SpellKind::OverlandAndBattle, target(SpellTarget::OwnCity))
    );
    assert_eq!(
        said(9 /* earth_lore */),
        (SpellKind::Overland, target(SpellTarget::Tile))
    );
}

#[test]
fn the_upkeep_in_the_facts_is_what_the_wizard_pays_a_turn() {
    let (_, mut w, p, _) = rivals().remove(0);
    let (skin, bears) = (
        SpellId::new(6 /* stone_skin */),
        SpellId::new(5 /* war_bears */),
    );
    let (channeler, conjurer) = (
        Retort::new(8 /* channeler */),
        Retort::new(15 /* conjurer */),
    );
    w.cheat_set_retort(p, channeler, false);
    w.cheat_set_retort(p, conjurer, false);
    let listed = w.content().rules.spells.get(skin).upkeep as i32;
    let creature: i32 = w
        .content()
        .rules
        .spells
        .get(bears)
        .effects
        .iter()
        .filter_map(|r| match r.effect {
            Effect::Summon { unit, count } => {
                Some(w.content().rules.units.get(unit).upkeep.mana as i32 * i32::from(count))
            }
            _ => None,
        })
        .sum();
    let paid = |w: &Table| {
        let of = |s| w.spell_facts(p, s).expect("a wizard");
        (of(skin).upkeep, of(bears).creature_upkeep, of(bears).upkeep)
    };
    let whole = |mana| Some(HalfInt::from_int(mana));
    assert_eq!(paid(&w), (whole(listed), whole(creature), None));
    w.cheat_set_retort(p, channeler, true);
    w.cheat_set_retort(p, conjurer, true);
    let sheet = w.wizard(p).expect("a wizard");
    let (spell_percent, unit_percent) = (
        sheet.upkeep_percent(&w.content().rules),
        sheet.unit_upkeep_percent(&w.content().rules),
    );
    assert!(spell_percent < 100 && unit_percent < 100);
    let discounted = (creature * unit_percent + 99) / 100;
    assert_eq!(
        paid(&w),
        (
            Some(HalfInt::from_int(listed).percent(spell_percent)),
            Some(HalfInt::from_int(discounted).percent(spell_percent)),
            None
        )
    );
}

#[test]
fn the_facts_say_how_the_wizard_can_come_by_a_spell() {
    for (name, mut w, p, _) in rivals() {
        let realm = Realm::Nature;
        let most = w.settings().wizards.max_books_per_realm;
        let mut seen = std::collections::BTreeMap::new();
        for books in 0..=most {
            w.cheat_set_books(p, realm, books);
            let spells: Vec<SpellId> = w
                .content()
                .rules
                .spells
                .iter()
                .filter(|(_, d)| d.realm == realm)
                .map(|(id, _)| id)
                .collect();
            for id in spells {
                let at = format!("{name}: {books} books, spell {id:?}");
                let learn = w.spell_facts(p, id).expect("a wizard").learn;
                let sheet = w.wizard(p).expect("a wizard");
                let allowed = sheet.books_allow(w.content().rules.spells.get(id));
                match learn {
                    SpellLearn::Known => assert!(sheet.knows(id), "{at}"),
                    SpellLearn::Research => assert!(sheet.can_research(id), "{at}"),
                    SpellLearn::FindOnly => assert!(allowed, "{at}"),
                    SpellLearn::NoBooks => assert!(books == 0 && !allowed, "{at}"),
                    SpellLearn::TooFewBooks => assert!(books > 0 && !allowed, "{at}"),
                    SpellLearn::Mastery | SpellLearn::NotInGame => panic!("{at}: {learn:?}"),
                }
                *seen.entry(format!("{learn:?}")).or_insert(0) += 1;
            }
        }
        for learn in ["FindOnly", "NoBooks", "TooFewBooks"] {
            assert!(
                seen.contains_key(learn),
                "{name}: no spell was {learn}: {seen:?}"
            );
        }

        // The same spell as the wizard comes to have it.
        let (id, _) = w
            .content()
            .rules
            .spells
            .iter()
            .find(|&(id, d)| d.realm == realm && !w.wizard(p).expect("a wizard").knows(id))
            .expect("a spell to learn");
        w.cheat_learn_spell(p, id);
        assert_eq!(
            w.spell_facts(p, id).expect("a wizard").learn,
            SpellLearn::Known,
            "{name}"
        );
        w.cheat_forget_spell(p, id);
        assert_eq!(
            w.spell_facts(p, id).expect("a wizard").learn,
            SpellLearn::Research,
            "{name}: a forgotten spell the books allow can be researched"
        );

        let mastery = SpellId::new(212 /* spell_of_mastery */);
        w.cheat_forget_spell(p, mastery);
        let want = if w.mastery_open_to(p) {
            SpellLearn::Mastery
        } else {
            SpellLearn::NotInGame
        };
        let learn = w.spell_facts(p, mastery).expect("a wizard").learn;
        assert!(
            learn == want || learn == SpellLearn::Research,
            "{name}: {learn:?}"
        );
    }
}

/// The lasting spells a city's economy may read (task 875): on a city, or kept by a wizard.
fn lasting_city_and_global_spells() -> Vec<(SpellId, bool)> {
    content()
        .rules
        .spells
        .iter()
        .filter(|(_, d)| {
            d.contexts.contains(&CastContext::Overland)
                && d.duration == f4x_def::rules::Duration::Permanent
        })
        .filter_map(|(s, d)| match d.target {
            SpellTarget::OwnCity | SpellTarget::EnemyCity => Some((s, true)),
            SpellTarget::None | SpellTarget::Wizard => Some((s, false)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_preview_of_a_lasting_spell_is_the_city_as_it_is_once_the_spell_is_cast() {
    use f4x_core::city::economy::Supposed;
    let spells = lasting_city_and_global_spells();
    assert!(!spells.is_empty());
    let content = content();
    for (name, base) in worlds() {
        let snapshot = base.snapshot();
        let wizards = base.wizards();
        let (owner, other) = (wizards[0], wizards[1]);
        let city = base.economy().cities_of(owner)[0].0;
        let now = base.economy().city_economy(city);
        // How many spells change the city, on it and kept by a wizard.
        let (mut by_city, mut by_global) = (0, 0);
        for &(spell, on_city) in &spells {
            let def = content.rules.spells.get(spell);
            // A curse on a city is cast by another; a global by either (Armageddon falls on the
            // cities of the others).
            let casters = if !on_city {
                vec![owner, other]
            } else if def.target == SpellTarget::EnemyCity {
                vec![other]
            } else {
                vec![owner]
            };
            for caster in casters {
                let supposed = if on_city {
                    Supposed::City(city, spell, caster)
                } else {
                    Supposed::Global(caster, spell)
                };
                let preview = base.city_economy_supposing(city, supposed);
                // The preview leaves the world as it was.
                assert_eq!(base.economy().city_economy(city), now, "{name}: {}", def.id);
                let mut cast = restored(&snapshot, &base);
                let there = cast.economy().cities_of(owner)[0].0;
                if on_city {
                    cast.scenario_enchant_city(there, spell, caster);
                } else {
                    cast.scenario_add_global(caster, spell);
                }
                assert_eq!(
                    preview,
                    cast.economy().city_economy(there),
                    "{name}: {} by {caster:?}",
                    def.id
                );
                if preview != now {
                    *(if on_city {
                        &mut by_city
                    } else {
                        &mut by_global
                    }) += 1;
                }
            }
        }
        // Not a test of nothing: spells of both sorts change what the city makes.
        assert!(
            by_city > 0 && by_global > 0,
            "{name}: {by_city} {by_global}"
        );
    }
}

#[test]
fn a_spell_already_on_the_city_changes_nothing_in_its_preview() {
    use f4x_core::city::economy::Supposed;
    for (name, mut w) in worlds() {
        let owner = w.wizards()[0];
        let city = w.economy().cities_of(owner)[0].0;
        for (spell, _) in lasting_city_and_global_spells()
            .into_iter()
            .filter(|&(_, on_city)| on_city)
        {
            w.scenario_enchant_city(city, spell, owner);
            let now = w.economy().city_economy(city);
            let again = w.city_economy_supposing(city, Supposed::City(city, spell, owner));
            assert_eq!(
                again,
                now,
                "{name}: {}",
                content().rules.spells.get(spell).id
            );
        }
    }
}

/// A lasting spell supposed lifted (task 892, what a dispel would end) gives the city as it was
/// before the spell: on the city, and kept on the world by another wizard.
#[test]
fn a_spell_supposed_lifted_gives_the_city_as_it_was_before() {
    use f4x_core::city::economy::Supposed;
    for (spell, on_city) in lasting_city_and_global_spells() {
        for (name, mut w) in worlds() {
            let wizards = w.wizards();
            let (owner, other) = (wizards[0], wizards[1]);
            let city = w.economy().cities_of(owner)[0].0;
            let before = w.economy().city_economy(city);
            let lifted = if on_city {
                w.scenario_enchant_city(city, spell, other);
                Supposed::LiftedCity(city, spell)
            } else {
                w.scenario_add_global(other, spell);
                Supposed::LiftedGlobal(other, spell)
            };
            assert_eq!(
                w.city_economy_supposing(city, lifted),
                before,
                "{name}: {}",
                content().rules.spells.get(spell).id
            );
        }
    }
}

#[test]
fn a_wizard_previews_only_its_own_cities() {
    use f4x_core::player::view::PlayerView;
    for (name, w) in worlds() {
        let wizards = w.wizards();
        let (me, other) = (wizards[0], wizards[1]);
        let mine = w.economy().cities_of(me)[0].0;
        let theirs = w.economy().cities_of(other)[0].0;
        let view = PlayerView::new(&w, me);
        for (spell, _) in lasting_city_and_global_spells() {
            assert!(
                view.city_economy_with_spell(mine, spell).is_some(),
                "{name}"
            );
            assert!(
                view.city_economy_with_spell(theirs, spell).is_none(),
                "{name}"
            );
        }
    }
}

#[test]
fn the_preview_of_a_city_spell_gives_the_experience_its_recruits_start_with_once_cast() {
    use f4x_core::city::economy::Supposed;
    let content = content();
    for (name, base) in worlds() {
        let snapshot = base.snapshot();
        let owner = base.wizards()[0];
        let city = base.economy().cities_of(owner)[0].0;
        let now = base.economy().city_starting_xp(city);
        let mut raised = 0;
        for (spell, _) in lasting_city_and_global_spells()
            .into_iter()
            .filter(|&(_, on_city)| on_city)
        {
            let preview = base.city_starting_xp_supposing(city, Supposed::City(city, spell, owner));
            let mut cast = restored(&snapshot, &base);
            let there = cast.economy().cities_of(owner)[0].0;
            cast.scenario_enchant_city(there, spell, owner);
            let id = &content.rules.spells.get(spell).id;
            assert_eq!(
                preview,
                cast.economy().city_starting_xp(there),
                "{name}: {id}"
            );
            raised += usize::from(preview > now);
        }
        assert!(raised > 0, "{name}: no city spell trains recruits");
    }
}

/// How often a plain Disenchant Area (spell 203, no extra mana) of `p` takes `spell` of `other` off its city,
/// in `casts` tries.
fn dispel_rate(w: &mut Table, p: PlayerId, other: PlayerId, spell: SpellId, casts: u32) -> f32 {
    use f4x_core::spell::instance::SpellTarget as On;
    let (city, at) = w.economy().cities_of(other)[0];
    let mut removed = 0;
    for _ in 0..casts {
        if !w.spells().has(On::City(city), spell) {
            w.scenario_enchant_city(city, spell, other);
        }
        let events = cast_at(w, p, 203 /* disenchant_area */, Target::Tile(at), 0);
        assert_eq!(refusal(&events), None, "{events:?}");
        removed += u32::from(!w.spells().has(On::City(city), spell));
    }
    removed as f32 / casts as f32
}

#[test]
fn a_dispel_succeeds_as_often_as_its_odds_say_and_the_retorts_move_them() {
    let (name, mut w, p, other) = rivals().remove(0);
    let spell = city_spells(&w, 1)[0];
    let (archmage, runemaster) = (
        Retort::new(10 /* archmage */),
        Retort::new(14 /* runemaster */),
    );
    for (who, retort) in [(other, archmage), (p, runemaster)] {
        w.cheat_set_retort(who, retort, false);
    }
    let dispel = SpellId::new(203 /* disenchant_area */);
    let casts = 400;
    // Each rate within a margin of its odds that a fair draw leaves only once in many thousand runs.
    let margin = 4.0 * (0.25 / casts as f32).sqrt();
    let mut measured = Vec::new();
    for (who, retort) in [
        (None, archmage),
        (Some(other), archmage),
        (Some(p), runemaster),
    ] {
        if let Some(who) = who {
            w.cheat_set_retort(who, retort, true);
        }
        let odds = w.dispel_odds(p, dispel, spell, other);
        let rate = dispel_rate(&mut w, p, other, spell, casts);
        assert!(
            (rate - odds).abs() < margin,
            "{name}: {retort:?} on {who:?}: dispelled {rate} of the times, odds {odds}"
        );
        measured.push(odds);
        if let Some(who) = who {
            w.cheat_set_retort(who, retort, false);
        }
    }
    // The holder's Archmage makes the spell harder to dispel, the caster's Runemaster easier.
    assert!(
        measured[1] < measured[0] && measured[0] < measured[2],
        "{name}: odds plain, against an archmage, by a runemaster: {measured:?}"
    );
}

#[test]
fn a_wizard_short_of_mana_gives_up_what_they_choose_at_once_and_nothing_they_do_not_pay_for() {
    use f4x_core::spell::cast::UpkeepKind;
    let (name, mut w, p, other) = rivals().remove(0);
    // The lasting global spells of the content that cost upkeep, and a creature of a summoning spell
    // (spell 5, war_bears).
    let held: Vec<SpellId> = w
        .content()
        .rules
        .spells
        .defs()
        .iter()
        .filter(|d| {
            d.contexts.contains(&CastContext::Overland)
                && d.target == SpellTarget::None
                && d.upkeep > 0
                && d.num != 79 /* time_stop */
                && d.duration == f4x_def::rules::Duration::Permanent
        })
        .map(|d| SpellId::new(d.num))
        .collect();
    for &s in &held {
        w.scenario_add_global(p, s);
    }
    let bears = w
        .content()
        .rules
        .spells
        .get(SpellId::new(5))
        .effects
        .iter()
        .find_map(|r| match r.effect {
            Effect::Summon { unit, .. } => Some(unit),
            _ => None,
        })
        .expect("war bears summon a unit");
    let home = w.economy().cities_of(p)[0].1;
    let events = w.apply(Command::CreateUnit {
        owner: p,
        pos: home,
        unit: bears,
    });
    let creature = events
        .iter()
        .find_map(|e| match e {
            Event::UnitCreated { unit, .. } => Some(*unit),
            _ => None,
        })
        .expect("the creature");
    w.treasury_mut(p).expect("a treasury").mana = HalfInt::ZERO;
    let short = w.upkeep_shortfall(p).expect("short of mana");
    let line = |kind| short.lines.iter().find(|l| l.kind == kind).map(|l| l.mana);
    let creature_upkeep = line(UpkeepKind::Unit(creature)).expect("the creature costs upkeep");
    assert!(creature_upkeep > HalfInt::ZERO, "{name}");
    // A spell the turn change would not give up first: the wizard's choice, not the default.
    let default = short.default_release();
    let chosen = held
        .iter()
        .map(|&s| UpkeepKind::Global(s))
        .find(|k| line(*k).is_some() && default.first() != Some(k))
        .expect("a spell the turn change would not give up first");

    // Something the wizard does not pay for: refused, nothing given up.
    let theirs = w.units().player_units(other)[0];
    let before = state(&w);
    let events = w.apply(Command::ReleaseUpkeep {
        player: p,
        items: vec![UpkeepKind::Unit(theirs)],
    });
    assert_eq!(
        refusal(&events),
        Some(Rejection::Magic(MagicError::NotAvailable)),
        "{name}: {events:?}"
    );
    assert_eq!(
        state(&w),
        before,
        "{name}: a refused release changed the game"
    );

    let events = w.apply(Command::ReleaseUpkeep {
        player: p,
        items: vec![UpkeepKind::Unit(creature), chosen],
    });
    assert_eq!(refusal(&events), None, "{name}: {events:?}");
    assert!(
        w.units().unit_def(creature).is_none(),
        "{name}: the creature stayed"
    );
    let UpkeepKind::Global(gone) = chosen else {
        unreachable!("chosen among the globals")
    };
    assert!(!w.has_global(p, gone), "{name}: the chosen spell stayed");
    let kept = held
        .iter()
        .filter(|&&s| s != gone && w.has_global(p, s))
        .count();
    let had = short
        .lines
        .iter()
        .filter(|l| matches!(l.kind, UpkeepKind::Global(_)))
        .count();
    assert_eq!(kept, had - 1, "{name}: more than the choice was given up");
    let owed = w
        .upkeep_shortfall(p)
        .expect("still short with the rest kept")
        .owed;
    assert_eq!(
        owed,
        short.owed - creature_upkeep - line(chosen).expect("a line"),
        "{name}"
    );
}

/// A spell the content makes free (Caster of Magic's Summoning Circle) is cast at once with an empty
/// reserve, and takes mana from nobody.
#[test]
fn a_spell_that_costs_nothing_takes_effect_at_once_without_mana() {
    use crate::support::with_mod;
    let mut contents = vec![f4x_def::testdir::shipped_base().clone()];
    for name in [
        "original_1_3",
        "community_patch",
        "caster_of_magic",
        "warlord",
    ] {
        contents.push(with_mod(name));
    }
    let mut seen = 0;
    for content in contents {
        let free: Vec<SpellId> = content
            .rules
            .spells
            .defs()
            .iter()
            .filter(|d| d.cost == 0 && d.contexts.contains(&CastContext::Overland))
            .map(|d| SpellId::new(d.num))
            .collect();
        let content = std::sync::Arc::new(content);
        for spell in free {
            let (_, mut w) = crate::support::worlds().remove(0);
            w.set_content(content.clone());
            let (p, _, second, _) = two_cities(&mut w);
            w.cheat_learn_spell(p, spell);
            w.treasury_mut(p).expect("a treasury").mana = HalfInt::ZERO;
            assert_eq!(w.casting_cost(p, spell, false), 0, "{spell:?}");
            let target = (content.rules.spells.get(spell).target == SpellTarget::OwnCity)
                .then_some(f4x_core::rules::exec::Target::City(second));
            w.start_cast(p, spell, target)
                .unwrap_or_else(|e| panic!("{spell:?}: {e:?}"));
            assert_eq!(w.treasury_mut(p).expect("a treasury").mana, HalfInt::ZERO);
            seen += 1;
        }
    }
    assert!(seen > 0, "no version has a free spell");
}
