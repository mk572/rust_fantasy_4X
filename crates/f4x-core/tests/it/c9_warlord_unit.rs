//! Class 9: what a unit has by what stands around it, what it grew into and what earlier battles left on it,
//! under the settings of Warlord.

use f4x_battle::battle::Battle;
use f4x_battle::battlemagic::field::Field;
use f4x_battle::unit::{BattleUnit, FieldBonus};
use f4x_battle::Side;
use f4x_core::battle::world::Roster;
use f4x_core::map::Position;
use f4x_core::player::PlayerId;
use f4x_core::rules::{Ability, SpellId, UnitDef, UnitId, UnitKind};
use f4x_core::world::rng::GameRng;
use f4x_core::world::save::Snapshot;
use f4x_core::world::testutil::Table;
use f4x_core::world::World;
use f4x_def::half_int::HalfInt;
use f4x_def::rules::global_effect::GlobalEffect;
use f4x_def::rules::mutation::Mutation;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::unit_effect::UnitEffect;

use crate::support::{mod_worlds, text};

struct Site {
    name: String,
    w: Table,
    p: PlayerId,
    foe: PlayerId,
    at: Position,
}

fn sites() -> Vec<Site> {
    let mut out = Vec::new();
    for (name, w) in mod_worlds("warlord") {
        let (p, foe) = (w.wizards()[0], w.wizards()[1]);
        let at = w.economy().cities_of(p)[0].1;
        out.push(Site {
            name,
            w,
            p,
            foe,
            at,
        });
    }
    assert!(!out.is_empty());
    out
}

fn unit_kind(w: &World, keep: impl Fn(&UnitDef) -> bool) -> UnitId {
    let mut all = w.content().rules.units.iter();
    let found = all.find(|(_, d)| d.is_fighter() && !d.is_settler() && keep(d));
    found.expect("a unit of the kind").0
}

fn regular(w: &World) -> UnitId {
    unit_kind(w, |d| d.kind == UnitKind::Normal && d.race.is_some())
}

fn global(w: &World, effect: GlobalEffect) -> SpellId {
    effect.spell_in(&w.content().rules).expect("the spell")
}

fn fight(w: &World, ours: &[hecs::Entity], theirs: &[hecs::Entity]) -> Battle {
    let facts = w.battle_facts(ours, theirs).expect("facts");
    Battle::from_facts(&facts).battle
}

fn first(b: &Battle, side: Side) -> &BattleUnit {
    let mut all = b.units.iter();
    all.find(|u| u.side == side).expect("a unit of the side")
}

fn bonus(b: &Battle, side: Side) -> FieldBonus {
    b.field_bonus_for(first(b, side))
}

#[test]
fn a_hero_has_all_its_abilities_have_grown_to_and_nothing_beyond() {
    let mut checked = 0;
    for Site { name, mut w, p, .. } in sites() {
        let content = w.content().clone();
        let mutation = &content.rules.config.abilities.mutation;
        w.treasury_mut(p).expect("a treasury").gold = HalfInt::from_int(100_000);
        let hero = w.hire_hero(p, 0).expect("hired");
        let growing: Vec<_> = content
            .rules
            .abilities
            .iter()
            .filter(|(_, d)| !d.grants_by_level.is_empty())
            .collect();
        for (ability, def) in growing {
            w.scenario_set_hero_abilities(hero, &[Ability::new(ability.num())]);
            for xp in [0, 100_000] {
                w.scenario_set_experience(hero, xp);
                let level = w.units().unit_level(hero);
                let value = def.per_level.expect("a growth").at(level);
                w.start_player_turn(p, 2);
                let spells = w.items().spells(hero);
                for g in &def.grants_by_level {
                    let who = format!("{name}: {} at {value}: {g:?}", def.id);
                    let reached = g.at <= value;
                    if let Some(s) = g.spell {
                        assert_eq!(spells.contains(&SpellId::new(s.num())), reached, "{who}");
                    }
                    if let Some(a) = g.ability.filter(|_| reached) {
                        assert!(
                            w.units().unit_has_ability(hero, Ability::new(a.num())),
                            "{who}"
                        );
                    }
                    let marker = |m: Mutation| Ability::new(m.marker(mutation).num());
                    if let Some(m) = g.mutation.filter(|_| reached) {
                        assert!(w.units().unit_has_ability(hero, marker(m)), "{who}");
                    }
                    // A change of chaos is for good, so what came before may rule.
                    let unchanged = !w.units().unit_is_mutated(hero);
                    if let Some(realm) = g.realm.filter(|_| unchanged) {
                        assert_eq!(w.units().unit_realm(hero) == Some(realm), reached, "{who}");
                    }
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 0);
}

#[test]
fn just_cause_helps_the_regular_units_while_a_hero_of_theirs_stands() {
    for Site {
        name,
        mut w,
        p,
        foe,
        at,
    } in sites()
    {
        let gives = w.content().rules.battle.fields.just_cause;
        let kind = regular(&w);
        let unit = w.spawn_unit(p, at, kind);
        let enemy = w.spawn_unit(foe, at, kind);
        w.treasury_mut(p).expect("a treasury").gold = HalfInt::from_int(100_000);
        let hero = w.hire_hero(p, 0).expect("hired");
        w.scenario_set_hero_abilities(hero, &[]);
        let before = fight(&w, &[unit, hero], &[enemy]);
        let plain = bonus(&before, Side::Attacker);
        let spell = global(&w, GlobalEffect::JustCause);
        w.scenario_add_global(p, spell);
        let mut battle = fight(&w, &[unit, hero], &[enemy]);
        let helped = bonus(&battle, Side::Attacker);
        assert_eq!(helped.defense - plain.defense, gives.defense, "{name}");
        assert_eq!(
            helped.resistance - plain.resistance,
            gives.resistance,
            "{name}"
        );
        let foes = bonus(&battle, Side::Defender);
        assert!(
            foes.defense < helped.defense || gives.defense == 0,
            "{name}"
        );
        let its_hero = battle
            .units
            .iter()
            .position(|u| u.is_hero(&w.content().rules))
            .expect("the hero");
        let own = |b: &Battle| b.field_bonus_for(&b.units[its_hero]);
        assert_eq!(own(&battle), own(&before), "{name}: the hero itself");
        battle.units[its_hero].status = f4x_battle::Status::Dead;
        assert_eq!(bonus(&battle, Side::Attacker), plain, "{name}: hero dead");
    }
}

#[test]
fn darkness_lifts_the_born_dead_more_under_eternal_night_and_also_once_they_are_of_chaos() {
    for Site {
        name,
        mut w,
        p,
        foe,
        at,
    } in sites()
    {
        let content = w.shared_content();
        let rules = &content.rules;
        let fields = &rules.battle.fields;
        let dead = unit_kind(&w, |d| {
            d.kind == UnitKind::Summoned && d.realm == Some(Realm::Death)
        });
        let kind = regular(&w);
        let enemy = w.spawn_unit(foe, at, kind);
        let (plain, turned) = (w.spawn_unit(p, at, dead), w.spawn_unit(p, at, dead));
        let (fury, _) = rules
            .spells
            .iter()
            .find(|(_, d)| d.turns_summoned_into.is_some_and(|r| r != Realm::Death))
            .expect("a spell that turns");
        w.scenario_enchant_unit(turned, fury, p);
        let lifted = |w: &World, unit| {
            let mut b = fight(w, &[unit], &[enemy]);
            let before = bonus(&b, Side::Attacker).defense;
            let any = SpellId::new(168 /* darkness */);
            b.raise_field(Side::Attacker, Field::Darkness, any);
            bonus(&b, Side::Attacker).defense - before
        };
        let once = fields.light_and_darkness;
        assert_eq!(lifted(&w, plain), once, "{name}");
        let born = if fields.darkness_knows_its_own {
            once
        } else {
            0
        };
        assert_eq!(lifted(&w, turned), born, "{name}: turned");
        let calm = bonus(&fight(&w, &[plain], &[enemy]), Side::Attacker).defense;
        let night = global(&w, GlobalEffect::EternalNight);
        w.scenario_add_global(p, night);
        let more = bonus(&fight(&w, &[plain], &[enemy]), Side::Attacker).defense - calm;
        assert_eq!(
            more,
            once + fields.eternal_darkness.defense,
            "{name}: night"
        );
    }
}

#[test]
fn a_prayer_beside_a_high_prayer_adds_what_the_settings_say() {
    for Site {
        name,
        mut w,
        p,
        foe,
        at,
    } in sites()
    {
        let fields = w.content().rules.battle.fields.clone();
        let kind = regular(&w);
        let (unit, enemy) = (w.spawn_unit(p, at, kind), w.spawn_unit(foe, at, kind));
        let mut b = fight(&w, &[unit], &[enemy]);
        let none = bonus(&b, Side::Attacker).resistance;
        b.raise_field(
            Side::Attacker,
            Field::HighPrayer,
            SpellId::new(150 /* high_prayer */),
        );
        let high = bonus(&b, Side::Attacker).resistance;
        assert_eq!(high - none, fields.high_prayer.resistance, "{name}");
        b.raise_field(
            Side::Attacker,
            Field::Prayer,
            SpellId::new(127 /* true_light */),
        );
        let both = bonus(&b, Side::Attacker).resistance;
        assert_eq!(
            both - high,
            fields.prayer_with_high_prayer.resistance,
            "{name}"
        );
    }
}

/// Every unit curse the settings let last, on a unit that goes home and fights again.
#[test]
fn a_curse_of_a_wizard_who_keeps_its_enchantment_outlasts_the_battle_and_every_dispel() {
    let mut checked = 0;
    for Site {
        name,
        mut w,
        p,
        foe,
        at,
    } in sites()
    {
        let content = w.shared_content();
        let curses: Vec<_> = (content.rules.spells.iter())
            .filter_map(|(s, d)| Some((s, d.clone(), d.lasting_under?)))
            .filter(|(_, d, _)| UnitEffect::of(d) != Some(UnitEffect::Confusion))
            .collect();
        let kind = regular(&w);
        for keeping in [false, true] {
            for (spell, def, keeper) in &curses {
                if keeping {
                    w.scenario_add_global(p, *keeper);
                }
                let cursed = w.spawn_unit(foe, at, kind);
                let caster = w.spawn_unit(p, at, kind);
                let who = format!("{name}: {} kept {keeping}", def.id);
                let mut b = fight(&w, &[caster], &[cursed]);
                let target = first(&b, Side::Defender).id;
                if UnitEffect::WarpCreature.is_in(def) {
                    b.warp_creature(*spell, def, target, p, None);
                } else {
                    b.enchant_unit(target, *spell, p, &[], &[]);
                }
                b.dispel_unit(target, 1_000_000, foe);
                let on = |b: &Battle| {
                    let u = first(b, Side::Defender);
                    (u.enchantments.contains(spell), u.warped.clone())
                };
                let stays = keeping || def.undispellable;
                assert_eq!(on(&b).0, stays, "{who}: after a dispel");
                let warps = on(&b).1;
                let me = first(&b, Side::Attacker).id;
                b.units[me].kill();
                b.winner = Some(Side::Defender);
                let outcome = b.outcome(&content.rules);
                let roster = Roster {
                    sources: vec![caster, cursed],
                    lair: None,
                    left_out: Vec::new(),
                    benched: Vec::new(),
                };
                w.apply_battle_outcome(&outcome, roster, &mut GameRng::new(1));
                let left = w.units().unit_curses(cursed);
                assert_eq!(left.contains(&(*spell, p)), keeping, "{who}: at home");
                if !keeping {
                    continue;
                }
                let serial = w.units().serial_of(cursed);
                let again = Snapshot::from_text(&text(&w))
                    .and_then(|s| s.restore(content.clone()))
                    .expect("loaded");
                let mut units = again.units().player_units(foe).into_iter();
                let loaded = units
                    .find(|&u| again.units().serial_of(u) == serial)
                    .expect("the unit");
                assert_eq!(again.units().unit_curses(loaded), left, "{who}: loaded");
                let next = w.spawn_unit(p, at, kind);
                let mut b = fight(&w, &[next], &[cursed]);
                b.dispel_unit(first(&b, Side::Defender).id, 1_000_000, foe);
                assert!(on(&b).0, "{who}: in the next battle");
                assert!(warps.iter().all(|k| on(&b).1.contains(k)), "{who}");
                checked += 1;
            }
        }
    }
    assert!(checked > 0);
}

#[test]
fn a_mutated_unit_counts_as_of_the_home_race_for_its_wizard_and_as_a_creature_for_the_others() {
    for Site {
        name,
        mut w,
        p,
        foe,
        at,
    } in sites()
    {
        let content = w.content().clone();
        let mutated = Ability::new(content.rules.config.abilities.mutation.mutated.num());
        let home = w.wizard(p).and_then(|m| m.capital_race());
        let stranger = unit_kind(&w, |d| {
            d.kind == UnitKind::Normal && d.race.is_some() && d.race != home
        });
        let kind = regular(&w);
        let enemy = w.spawn_unit(foe, at, kind);
        let unit = w.spawn_unit(p, at, stranger);
        let resists = |w: &World| {
            let b = fight(w, &[unit], &[enemy]);
            let u = first(&b, Side::Attacker);
            b.now(u.id).expect("the unit").resistance()
        };
        let plain = resists(&w);
        let by_id = |id: &str| {
            let mut all = content.rules.spells.iter();
            all.find(|(_, d)| d.id == id).expect("the spell").0
        };
        w.scenario_add_global(p, by_id("blood_and_iron"));
        assert!(resists(&w) < plain, "{name}: a stranger");
        w.grant_temp_ability(f4x_core::rules::exec::Target::Unit(unit), mutated);
        let lifted = resists(&w);
        assert!(lifted > plain, "{name}: mutated");
        w.scenario_add_global(foe, by_id("great_unbinding"));
        assert!(resists(&w) < lifted, "{name}: unbound");
        w.scenario_add_global(p, by_id("great_unbinding"));
        assert_eq!(resists(&w), lifted, "{name}: its wizard keeps it too");
    }
}

#[test]
fn a_guide_between_the_planes_takes_its_stack_along() {
    let mut checked = 0;
    for Site {
        name, mut w, p, at, ..
    } in sites()
    {
        let guide = {
            let mut all = w.content().rules.abilities.iter();
            let found = all.find(|(_, d)| d.carries_between_planes);
            Ability::new(found.expect("the ability").0.num())
        };
        let size = w.map().expect("a map").plane(at.plane).size();
        let kind = regular(&w);
        let open = (0..size.width)
            .flat_map(|x| (0..size.height).map(move |y| Position { x, y, ..at }))
            .find(|&pos| {
                w.units().units_at(pos).is_empty() && {
                    let walker = w.spawn_unit(p, pos, kind);
                    w.grant_temp_ability(f4x_core::rules::exec::Target::Unit(walker), guide);
                    let goes = w.economy().can_shift_plane(&[walker]).is_ok();
                    w.scenario_remove_unit(walker);
                    goes
                }
            });
        let Some(pos) = open else { continue };
        let (one, other) = (w.spawn_unit(p, pos, kind), w.spawn_unit(p, pos, kind));
        assert!(w.shift_plane(&[one, other]).is_err(), "{name}: no guide");
        w.grant_temp_ability(f4x_core::rules::exec::Target::Unit(one), guide);
        let to = w.shift_plane(&[one, other]).expect("both go");
        assert_eq!(w.units().unit_position(other), Some(to), "{name}");
        assert_ne!(to.plane, pos.plane, "{name}");
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn a_vial_teaches_a_hero_until_it_can_learn_no_more() {
    use f4x_core::item::armory::{ItemError, ItemSpot, Placed};
    use f4x_core::rules::{ItemKind, VialNeed};
    use f4x_core::world::{Command, Event, Rejection};
    use f4x_def::hero::HeroAbilities;
    let (mut learned, mut refused) = (0, 0);
    for Site { name, mut w, p, .. } in sites() {
        let content = w.content().clone();
        let vials = content.rules.config.item.vials.as_ref().expect("vials");
        w.treasury_mut(p).expect("a treasury").gold = HalfInt::from_int(1_000_000);
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(1_000_000);
        let heroes: Vec<_> = (0..content.rules.hero_templates.len())
            .filter_map(|k| w.cheat_hire_hero(p, k, None).ok())
            .collect();
        assert!(!heroes.is_empty(), "{name}: no hero");
        for hero in heroes {
            for row in &vials.teach {
                w.scenario_set_hero_abilities(hero, &[]);
                let who = format!("{name}: {:?}, {row:?}", w.units().hero_name(hero));
                let magic = f4x_core::battle::world::ranged_kind_of(
                    &w.units().unit_abilities(hero),
                    &content.rules,
                ) == f4x_def::rules::damage_type::RangedKind::Magic;
                let fit = row.needs.iter().all(|need| match need {
                    VialNeed::Ammo => w.units().unit_stat(hero, f4x_def::rules::Stat::Ammo) > 0,
                    VialNeed::Mana => w.units().hero_mana(hero) > 0,
                    VialNeed::MagicShots => magic,
                    VialNeed::NoMagicShots => !magic,
                });
                let doubled = HeroAbilities::doubled(row.ability);
                let steps = [Some(row.ability), doubled, None];
                for step in steps
                    .into_iter()
                    .take(if doubled.is_some() { 3 } else { 1 })
                {
                    let vial = f4x_core::item::Item {
                        name: String::new(),
                        kind: ItemKind::Vial,
                        cost: vials.cost,
                        icon: vials.icon,
                        bonus: Default::default(),
                        powers: Vec::new(),
                        charges: None,
                        prefab: None,
                        made: None,
                        teaches: Some(row.ability),
                    };
                    let Placed::Vault(i) = w.give_item(p, vial) else {
                        panic!("{who}: no vault")
                    };
                    let events = w.apply(Command::MoveItem {
                        player: p,
                        from: ItemSpot::Vault(i),
                        to: ItemSpot::Hero(hero, 0),
                        pay: true,
                    });
                    let left = w.items().armory(p).items().count();
                    match step.filter(|_| fit) {
                        Some(ability) => {
                            assert!(events.is_empty(), "{who}: {events:?}");
                            assert_eq!(left, 0, "{who}: the vial is used up");
                            assert!(w.units().unit_has_ability(hero, ability), "{who}");
                            learned += 1;
                        }
                        None => {
                            let no = Event::Rejected(Rejection::Item(ItemError::CannotLearn));
                            assert_eq!(events, [no], "{who}");
                            assert_eq!(left, 1, "{who}: the vial is kept");
                            w.scrap_item(p, f4x_core::item::armory::Spot::Vault(i))
                                .expect("scrapped");
                            refused += 1;
                        }
                    }
                }
            }
            w.scenario_remove_unit(hero);
        }
    }
    assert!(learned > 0 && refused > 0);
}

/// Mystic Surge under each set of settings that gives more with it than enchantments: what it gives for good
/// goes home with the unit, and the rest is gone with the battle.
#[test]
fn what_a_surge_gives_for_good_goes_home_with_the_unit() {
    use f4x_battle::unit::Kept;
    use f4x_def::rules::battle_number::SurgeGift;
    for m in ["warlord", "caster_of_magic_2"] {
        let (name, mut w) = mod_worlds(m).remove(0);
        let (p, foe) = (w.wizards()[0], w.wizards()[1]);
        let at = w.economy().cities_of(p)[0].1;
        let content = w.content().clone();
        let numbers = &content.rules.battle.spells.mystic_surge;
        let effect = UnitEffect::MysticSurge;
        let surge = effect.spell_in(&content.rules).expect("the spell");
        let kind = regular(&w);
        let enemy = w.spawn_unit(foe, at, kind);
        let mut seen: Vec<Kept> = Vec::new();
        for seed in 0..60 * u64::from(numbers.outcomes) {
            let unit = w.spawn_unit(p, at, kind);
            let mut b = fight(&w, &[unit], &[enemy]);
            b.rng = GameRng::new(seed);
            let id = first(&b, Side::Attacker).id;
            b.enchant_unit(id, surge, p, &[], &[]);
            assert_eq!(b.units[id].unhealable, !numbers.healable, "{name}");
            let kept = b.units[id].takes_home();
            if kept.iter().all(|k| seen.contains(k)) {
                w.scenario_remove_unit(unit);
                continue;
            }
            b.winner = Some(Side::Attacker);
            let outcome = b.outcome(&content.rules);
            let roster = Roster {
                sources: vec![unit, enemy],
                lair: None,
                left_out: Vec::new(),
                benched: Vec::new(),
            };
            w.apply_battle_outcome(&outcome, roster, &mut GameRng::new(1));
            let units = w.units();
            let mutation = &content.rules.config.abilities.mutation;
            for k in &kept {
                let has = match *k {
                    Kept::Weapons(q) => units.unit_weapon_quality(unit) >= q,
                    Kept::Armor(a) => units.unit_has_ability(unit, a),
                    Kept::Change(c) => units.unit_has_ability(unit, c.marker(mutation)),
                    Kept::Enchant(s, _) => units.unit_enchantments(unit).iter().any(|e| e.0 == s),
                };
                assert!(has, "{name}: {k:?}");
            }
            let laid = units.unit_enchantments(unit).len();
            let enchantments = kept.iter().filter(|k| matches!(k, Kept::Enchant(..)));
            assert_eq!(laid, enchantments.count(), "{name}: the others are gone");
            seen.extend(kept);
        }
        let lasting = numbers.gifts.iter().filter_map(|g| match *g {
            SurgeGift::Weapons(q) => Some(Kept::Weapons(q)),
            SurgeGift::Armor(a) => Some(Kept::Armor(a)),
            SurgeGift::Change(c) => Some(Kept::Change(c)),
            SurgeGift::Enchant { spell, .. } => Some(Kept::Enchant(spell, p)),
            SurgeGift::WarpResistance { .. } | SurgeGift::Animated => None,
        });
        for gift in lasting {
            assert!(seen.contains(&gift), "{name}: never drew {gift:?}");
        }
    }
}

#[test]
fn a_surge_under_doom_mastery_makes_one_change_all_three() {
    let mut checked = 0;
    for Site {
        name,
        mut w,
        p,
        foe,
        at,
    } in sites()
    {
        let content = w.content().clone();
        let mutation = &content.rules.config.abilities.mutation;
        let surge = UnitEffect::MysticSurge.spell_in(&content.rules);
        let surge = surge.expect("the spell");
        w.scenario_add_global(p, mutation.every_change_under.expect("the setting"));
        let kind = regular(&w);
        let (unit, enemy) = (w.spawn_unit(p, at, kind), w.spawn_unit(foe, at, kind));
        for seed in 0..200 {
            let mut b = fight(&w, &[unit], &[enemy]);
            b.rng = GameRng::new(seed);
            let id = first(&b, Side::Attacker).id;
            b.enchant_unit(id, surge, p, &[], &[]);
            let has = [Mutation::Armor, Mutation::Wings, Mutation::Breath]
                .map(|c| b.units[id].has(c.marker(mutation)));
            assert!(has == [true; 3] || has == [false; 3], "{name}: {has:?}");
            checked += usize::from(has[0]);
        }
    }
    assert!(checked > 0);
}
