//! The mods the game ships (`mods/`, task 1009): each loads over the shipped content without an issue, changes
//! what it says it changes and nothing else, and the ones that change units work together. The two mods
//! are what the settings `half_upkeep` and `cavalry_halberdier_abilities` were.

use std::path::PathBuf;

use f4x_def::content::Content;
use f4x_def::load::load_content_layers;
use f4x_def::modding::{ModList, Part, GAME_VERSION};
use f4x_def::rules::{AbilityDef, UnitDef, UnitKind};
use f4x_def::testdir::{mods_dir, shipped, shipped_dir};

const HALF_UPKEEP: &str = "half_upkeep";
const ABILITIES: &str = "cavalry_halberdier_abilities";

/// The shipped content with these mods (ids) on, in this order.
fn with(ids: &[&str]) -> Content {
    let dirs: Vec<PathBuf> = ids.iter().map(|id| mods_dir().join(id)).collect();
    let list = ModList::load(&dirs, GAME_VERSION).unwrap_or_else(|e| panic!("{e}"));
    let content = list.layers(Part::Content);
    let shipped = shipped_dir();
    // A game is played with one version mod: the shipped game's, unless one of these is another.
    let a_version = ids.iter().any(|id| {
        std::fs::read_to_string(mods_dir().join(id).join("mod.ron"))
            .is_ok_and(|t| t.contains("version_of: Some"))
    });
    let version = f4x_def::testdir::shipped_version_dir();
    let mut all: Vec<&std::path::Path> = content.iter().map(PathBuf::as_path).collect();
    if !a_version {
        all.push(&version);
    }
    all.push(&shipped);
    let loaded = load_content_layers(&all).unwrap_or_else(|e| panic!("{e}"));
    // A version mod states the version's values; a mod over it that sets the same field wins by design.
    let notes: Vec<_> = loaded
        .notes
        .iter()
        .filter(|n| !n.earlier.starts_with(&*version.to_string_lossy()))
        .collect();
    assert!(notes.is_empty(), "{notes:?}");
    loaded
}

fn ability(c: &Content, alias: &str) -> u16 {
    let a: &AbilityDef = c
        .rules
        .abilities
        .defs()
        .iter()
        .find(|a| a.id == alias)
        .unwrap_or_else(|| panic!("no ability {alias}"));
    a.num
}

fn basic_troop(u: &UnitDef) -> bool {
    u.kind == UnitKind::Normal && (u.id.ends_with("_spearmen") || u.id.ends_with("_swordsmen"))
}

/// Every unit of `after` that differs from the shipped one, with the shipped one.
fn changed(after: &Content) -> Vec<(&UnitDef, &UnitDef)> {
    after
        .rules
        .units
        .defs()
        .iter()
        .zip(shipped().rules.units.defs())
        .filter(|(a, b)| a != b)
        .collect()
}

#[test]
fn every_mod_of_the_game_is_a_valid_mod_that_loads() {
    let mut found = 0;
    for entry in std::fs::read_dir(mods_dir()).expect("the mods folder") {
        let dir = entry.expect("an entry").path();
        if !dir.is_dir() {
            continue;
        }
        let id = dir
            .file_name()
            .and_then(|n| n.to_str())
            .expect("a name")
            .to_string();
        let _ = with(&[&id]);
        found += 1;
    }
    assert!(found >= 2, "the game ships its mods");
}

#[test]
fn half_upkeep_halves_the_basic_troops_and_changes_nothing_else() {
    let after = with(&[HALF_UPKEEP]);
    let mut halved = 0;
    for (now, before) in after
        .rules
        .units
        .defs()
        .iter()
        .zip(shipped().rules.units.defs())
    {
        if basic_troop(before) {
            assert_eq!(now.upkeep.food, before.upkeep.food.half(), "{}", now.id);
            assert_eq!(now.upkeep.gold, before.upkeep.gold.half(), "{}", now.id);
            let mut same = now.clone();
            same.upkeep = before.upkeep;
            assert_eq!(&same, before, "{}: only the upkeep changes", now.id);
            halved += 1;
        } else {
            assert_eq!(now, before, "{}", now.id);
        }
    }
    assert!(halved >= 20, "{halved} basic troops halved");
    // Everything but the units is as shipped.
    assert_eq!(after.rules.buildings, shipped().rules.buildings);
    assert_eq!(after.settings, shipped().settings);
}

#[test]
fn the_ability_mod_gives_every_cavalry_first_strike_and_every_halberdier_negate_first_strike() {
    let after = with(&[ABILITIES]);
    let first_strike = ability(&after, "first_strike");
    let negate = ability(&after, "negate_first_strike");
    let (mut riders, mut pikes) = (0, 0);
    for (now, before) in after
        .rules
        .units
        .defs()
        .iter()
        .zip(shipped().rules.units.defs())
    {
        let has = |u: &UnitDef, n: u16| u.abilities.iter().any(|a| a.num() == n);
        if now.kind == UnitKind::Normal && now.id.ends_with("_cavalry") {
            assert!(has(now, first_strike), "{}", now.id);
            riders += 1;
        }
        if now.kind == UnitKind::Normal && now.id.ends_with("_halberdiers") {
            assert!(has(now, negate), "{}", now.id);
            pikes += 1;
        }
        // The ability is added and none taken away, at the end of the list.
        assert!(now.abilities.starts_with(&before.abilities), "{}", now.id);
        let mut same = now.clone();
        same.abilities = before.abilities.clone();
        assert_eq!(&same, before, "{}: only the abilities change", now.id);
    }
    assert!(
        riders >= 5 && pikes >= 10,
        "{riders} riders, {pikes} halberdiers"
    );
    assert!(!changed(&after).is_empty());
}

#[test]
fn the_mods_together_do_what_each_does_in_either_order() {
    let a = with(&[HALF_UPKEEP, ABILITIES]);
    let b = with(&[ABILITIES, HALF_UPKEEP]);
    assert_eq!(a.rules, b.rules);
    let (only_upkeep, only_abilities) = (with(&[HALF_UPKEEP]), with(&[ABILITIES]));
    for ((both, up), ab) in a
        .rules
        .units
        .defs()
        .iter()
        .zip(only_upkeep.rules.units.defs())
        .zip(only_abilities.rules.units.defs())
    {
        assert_eq!(both.upkeep, up.upkeep, "{}", both.id);
        assert_eq!(both.abilities, ab.abilities, "{}", both.id);
    }
}

#[test]
fn the_large_walls_mod_moves_the_walls_out_and_keeps_the_gate_in_its_row() {
    let after = with(&["large_city_walls"]);
    let (mod_wall, base) = (after.rules.battle.city_wall, &shipped().rules);
    let base_wall = base.battle.city_wall;
    assert!(mod_wall.ring > base_wall.ring);
    // The gate is counted from the corner of the walls, which moved out with them.
    let out = i32::from(mod_wall.ring - base_wall.ring);
    assert_eq!(mod_wall.gate, (base_wall.gate.0, base_wall.gate.1 + out));
    assert!(changed(&after).is_empty(), "no unit changes");
}

#[test]
fn the_warlord_item_powers_give_hit_points_and_their_abilities() {
    use f4x_def::rules::PowerBonus;
    let after = with(&["warlord"]);
    let by_id = |id: &str| {
        let power = after.rules.item_powers.iter().find(|(_, p)| p.id == id);
        power.unwrap_or_else(|| panic!("no power {id}")).1
    };
    // Each health power gives more than the one below it, and costs more.
    let health: Vec<_> = (1..=6).map(|n| by_id(&format!("health_{n}"))).collect();
    for pair in health.windows(2) {
        let (Some((PowerBonus::Health, less)), Some((PowerBonus::Health, more))) =
            (pair[0].bonus, pair[1].bonus)
        else {
            panic!("a health power without a health bonus");
        };
        assert!(less < more && pair[0].cost < pair[1].cost);
    }
    for id in ["zeal", "mystic_power", "insulation", "immolation"] {
        assert!(!by_id(id).abilities.is_empty(), "{id} gives nothing");
    }
}

/// Install Trap (task 1120): the units that cast it and the ones the trap does not spring on are the
/// Warlord mod's; the spell is the one the mod gives them, and every one of them is trap immune.
#[test]
fn the_warlord_units_that_set_traps_are_immune_to_them() {
    let after = with(&["warlord"]);
    let rules = &after.rules;
    let immune = |u: &f4x_def::rules::UnitDef| {
        u.abilities
            .iter()
            .any(|&a| rules.abilities.get(a).trap_immune)
    };
    let trappers: Vec<_> = rules
        .units
        .iter()
        .filter(|(id, _)| rules.units.is_on(id.num()))
        .filter(|(_, u)| {
            u.cast.is_some_and(|c| {
                rules.spells.get(c.spell).effects.iter().any(|r| {
                    matches!(&r.effect, f4x_def::rules::effects::Effect::Custom { args, .. }
                        if args.first().is_some_and(|a| a == "install_trap"))
                })
            })
        })
        .map(|(_, u)| u)
        .collect();
    // The Huntress, the Ranger, the High Elf Rangers, the Gnoll Hunters and the Goblin Tricksters.
    let numbers: Vec<u16> = trappers.iter().map(|u| u.num).collect();
    for num in [8, 16, 210, 220, 316] {
        assert!(numbers.contains(&num), "unit {num} sets no traps");
    }
    for u in &trappers {
        assert!(immune(u), "unit {} springs its own trap", u.num);
        assert_eq!(u.cast.map(|c| c.charges), Some(1));
    }
    let nomad_rangers = rules.units.by_num(135).expect("Nomad Rangers");
    assert!(immune(nomad_rangers));
    // No other version has the spell on any unit.
    let original = with(&["original_1_3"]);
    assert!(original.rules.units.iter().all(|(_, u)| u.cast.is_none_or(
        |c| !original.rules.spells.get(c.spell).effects.iter().any(|r| matches!(
            &r.effect,
            f4x_def::rules::effects::Effect::Custom { args, .. } if args.first().is_some_and(|a| a == "install_trap")
        ))
    )));
}

#[test]
fn warlords_lightning_resistance_keeps_the_defence_against_piercing_lightning() {
    use f4x_def::rules::damage_type::{DamageType, DamageTypes};
    use f4x_def::rules::immunity::{effective_defense, Immunities};
    let after = with(&["warlord"]);
    let rules = &after.rules;
    let (id, _) = rules
        .abilities
        .iter()
        .find(|(_, a)| a.id == "lightning_resistance")
        .expect("the mod's ability");
    let (resisting, plain) = (
        Immunities::of(&[id], &[], rules),
        Immunities::of(&[], &[], rules),
    );
    let lightning = DamageTypes::of(&[DamageType::Lightning]);
    let fire = DamageTypes::of(&[DamageType::Fire]);
    let against = |unit, types| effective_defense(8, unit, types, true, &rules.battle);
    assert_eq!(against(&resisting, lightning), Some(8));
    assert!(against(&plain, lightning) < Some(8));
    assert_eq!(against(&resisting, fire), against(&plain, fire));
}

#[test]
fn warlord_says_power_by_power_what_needs_create_artifact() {
    let after = with(&["warlord"]);
    let powers = after.rules.item_powers.iter().map(|(_, p)| p);
    let (artifact, either): (Vec<_>, Vec<_>) = powers.partition(|p| p.artifact_only);
    assert!(!artifact.is_empty() && !either.is_empty());
    // Cost decides nothing: the limit of Enchant Item is above every power.
    let limit = after.rules.config.item.enchant_max_power_cost;
    assert!(either.iter().all(|p| p.cost <= limit));
}

// ---- the versions of the original game (docs/mod-versions.md) ----

/// The ids of the mods that are a version of the original game.
fn version_mods() -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(mods_dir())
        .expect("the mods folder")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|d| d.is_dir())
        .filter(|d| {
            let text = std::fs::read_to_string(d.join("mod.ron")).expect("a manifest");
            ron::from_str::<f4x_def::modding::ModManifest>(&text)
                .expect("reads")
                .version_of
                .is_some()
        })
        .filter_map(|d| d.file_name().and_then(|n| n.to_str()).map(str::to_string))
        .collect();
    ids.sort();
    ids
}

#[test]
fn the_versions_of_the_original_game_are_mods_that_load_and_exclude_each_other() {
    let versions = version_mods();
    assert!(versions.len() >= 2, "the game ships its versions");
    for id in &versions {
        let _ = with(&[id]);
    }
    for (i, a) in versions.iter().enumerate() {
        for b in &versions[i + 1..] {
            let dirs = [mods_dir().join(a), mods_dir().join(b)];
            assert!(ModList::load(&dirs, GAME_VERSION).is_err(), "{a} and {b}");
        }
    }
}

/// The version mods that give the game's rule set (their `rules_settings.ron` sets `setting_sets`).
fn rule_set_mods() -> Vec<String> {
    version_mods()
        .into_iter()
        .filter(|id| {
            std::fs::read_to_string(mods_dir().join(id).join("content/rules_settings.ron"))
                .is_ok_and(|t| t.contains("setting_sets"))
        })
        .collect()
}

#[test]
fn a_version_mod_that_sets_the_rules_is_the_only_set_on_offer_and_the_base_has_none() {
    assert!(
        f4x_def::testdir::shipped_base()
            .settings
            .setting_sets
            .is_empty(),
        "the base game is every version at once; the sets come with the version mods"
    );
    let sets = rule_set_mods();
    assert!(
        sets.len() >= 2,
        "the 1.3 and the community patch are rule sets"
    );
    for id in sets {
        let after = with(&[&id]);
        assert_eq!(after.settings.setting_sets.len(), 1, "{id}");
        // A game with it starts with it, and it is valid at every level.
        let set = after.settings.base_set();
        assert_eq!(set.validate(), Vec::new(), "{id}");
        // It goes with the small mods.
        let dirs = [mods_dir().join(&id), mods_dir().join(HALF_UPKEEP)];
        let list = ModList::load(&dirs, GAME_VERSION);
        assert!(list.is_ok(), "{id}: {:?}", list.err());
    }
}

#[test]
fn a_version_has_the_minerals_it_has_and_switches_the_others_off() {
    let base = f4x_def::testdir::shipped_base();
    let mut seen = Vec::new();
    for id in version_mods() {
        let c = with(&[&id]);
        // The base holds every version's features: each is on or off, none is lost.
        assert_eq!(
            c.features.len() + c.features.off_nums().count(),
            base.features.len(),
            "{id}"
        );
        seen.push((id, c.features.len()));
    }
    // The versions do not all have the same features (Caster of Magic has one more).
    assert!(seen.iter().any(|(_, n)| *n != seen[0].1), "{seen:?}");
}

/// A unit that states its own caster mana (`Stat::CasterMana`) has that mana, whatever its caster
/// abilities give, in every version; and a unit without the stat has what the abilities give.
#[test]
fn a_casters_own_mana_replaces_the_abilitys() {
    use f4x_def::rules::weapon::{caster_mana_of, caster_mana_with};
    use f4x_def::rules::Stat;
    let mut own = 0;
    for ids in [vec![], vec!["caster_of_magic"], vec!["warlord"]] {
        let c = with(&ids);
        for u in c.rules.units.defs() {
            let stat = u.stats.get(&Stat::CasterMana).map_or(0, |v| v.floor());
            let by_ability = caster_mana_of(&u.abilities, &c.rules);
            let got = caster_mana_with(&u.abilities, stat, &c.rules);
            if stat > 0 {
                own += 1;
                assert!(
                    by_ability > 0,
                    "{} has a caster mana and no caster ability",
                    u.id
                );
                assert_eq!(got, stat, "{} (mods {ids:?})", u.id);
            } else {
                assert_eq!(got, by_ability, "{} (mods {ids:?})", u.id);
            }
        }
    }
    assert!(own > 0, "no unit states its own caster mana");
}

/// Caster of Magic's Golem is made with Resist Elements on it: its ability gives what the spell of
/// that name gives, in the mod's numbers.
#[test]
fn the_golem_resists_elements_as_the_spell_does() {
    let c = with(&["caster_of_magic"]);
    let ability = c
        .rules
        .abilities
        .defs()
        .iter()
        .find(|a| a.id == "resist_elements")
        .expect("the ability");
    let spell = c
        .rules
        .spells
        .defs()
        .iter()
        .find(|s| s.id == "resist_elements")
        .expect("the spell");
    assert!(!ability.defence.is_empty());
    assert_eq!(ability.defence, spell.defence);
    let golems: Vec<&UnitDef> = c
        .rules
        .units
        .defs()
        .iter()
        .filter(|u| {
            u.abilities
                .iter()
                .any(|&a| c.rules.abilities.get(a).num == ability.num)
        })
        .collect();
    assert!(!golems.is_empty(), "no unit has it");
    // The shipped game has no unit with it.
    let base = with(&[]);
    assert!(base
        .rules
        .units
        .defs()
        .iter()
        .all(|u| u
            .abilities
            .iter()
            .all(|&a| base.rules.abilities.get(a).id != "resist_elements")));
}

/// Every version offers its land sizes and levels of magic power smallest and weakest first, ids once, and
/// a new game starts at a size and a level it offers.
#[test]
fn a_version_offers_land_sizes_and_magic_levels_in_order_and_starts_at_one_of_them() {
    let mut ids = version_mods();
    ids.push(String::new());
    for id in ids {
        let c = if id.is_empty() {
            f4x_def::testdir::shipped_base().clone()
        } else {
            with(&[&id])
        };
        let sizes = &c.settings.land_sizes;
        assert!(
            sizes
                .windows(2)
                .all(|w| w[0].land_percent < w[1].land_percent),
            "{id}: {sizes:?}"
        );
        assert!(
            sizes
                .iter()
                .any(|s| s.land_percent == c.settings.new_game.land_percent),
            "{id}: a new game starts at a size that is on offer"
        );
        let levels = &c.rules.config.magic_levels;
        assert!(!levels.is_empty(), "{id}");
        assert!(
            levels.windows(2).all(|w| w[0].percent < w[1].percent),
            "{id}: {levels:?}"
        );
        let mut names: Vec<_> = levels.iter().map(|l| &l.id).collect();
        names.dedup();
        assert_eq!(names.len(), levels.len(), "{id}");
        assert!(
            usize::from(c.settings.new_game.magic_strength) < levels.len(),
            "{id}: a new game starts at a level that is on offer"
        );
    }
}

/// Caster of Magic's lair tiers (task 1084): the turn limit of a young game falls by one step of
/// months with each level past the first few, and the failed rewards pay more for more picks.
#[test]
fn the_lair_tiers_of_a_young_game_fall_with_the_level() {
    let c = with(&["caster_of_magic"]);
    let l = &c.rules.lairs;
    let young = l.young_game.expect("the mod sets the tiers");
    let flat = young.limit(0);
    assert_eq!(
        young.limit(young.level_from),
        flat,
        "no change up to the level"
    );
    assert_eq!(
        young.limit(young.level_from + 2),
        flat - 2 * young.limit_months,
        "one step of months a level"
    );
    let failed = l
        .failed_reward
        .expect("the mod sets what a failed reward pays");
    assert!(failed.special_item[1] > failed.special_item[0]);
    assert!(l.found_book_limit.is_some());
    assert!(
        l.life_death_books_mix,
        "the program's treasure has no Life against Death check"
    );
    // The retorts the treasure names are retorts of the game, and a pair it checks is one the retort rows hold.
    let known = |n: u16| {
        c.rules
            .retorts
            .try_get(f4x_def::rules::Id::new(n))
            .is_some()
    };
    assert!(!l.retort_never.is_empty() && l.retort_never.iter().all(|&n| known(n)));
    let pairs = l.retort_clashes.as_ref().expect("the mod names the pairs");
    for &(a, b) in pairs {
        assert!(known(a) && known(b));
        let (ra, rb) = (
            c.rules.retorts.get(f4x_def::rules::Id::new(a)),
            c.rules.retorts.get(f4x_def::rules::Id::new(b)),
        );
        assert!(
            ra.excludes.contains(&b) || rb.excludes.contains(&a),
            "a pair of the treasure is a pair the retorts exclude"
        );
    }
}

/// What Caster of Magic switches off (retorts and buildings of the program's lists that its own took the place of)
/// is not wanted by anything that stays: no ready-made wizard holds such a retort, no building that stays needs
/// or replaces one, no race's neutral city lists one, and the lair treasure does not name one.
#[test]
fn what_the_caster_of_magic_mod_switches_off_nothing_that_stays_asks_for() {
    let c = with(&["caster_of_magic"]);
    let r = &c.rules;
    assert!(r.retorts.off_nums().next().is_some() && r.buildings.off_nums().next().is_some());
    for (_, wizard) in r.wizards.iter() {
        for retort in &wizard.retorts {
            assert!(
                r.retorts.is_on(retort.num()),
                "wizard {} holds retort {} that is off",
                wizard.num,
                retort.num()
            );
        }
    }
    for (_, building) in r.buildings.iter() {
        for need in building.requires.iter().chain(building.replaces.iter()) {
            assert!(
                r.buildings.is_on(need.num()),
                "building {} needs {} that is off",
                building.num,
                need.num()
            );
        }
    }
    for (_, race) in r.races.iter() {
        for (_, building) in &race.neutral_buildings {
            assert!(
                r.buildings.is_on(building.num()),
                "race {} builds {} in a neutral city, which is off",
                race.num,
                building.num()
            );
        }
    }
    for &retort in &r.lairs.retort_never {
        assert!(r.retorts.try_get(f4x_def::rules::Id::new(retort)).is_some());
    }
}

/// Warlord is on top of Caster of Magic (`docs/warlord.md`): what Caster of Magic's files set and
/// Warlord's own tables do not decide is the same in both, so a rule or a lever added to one is
/// added to the other. What Warlord decides itself is listed here: the units, buildings and races of
/// its tables, their item powers, the neutral cities, the racial unrest and the limit of an item.
#[test]
fn warlord_has_what_caster_of_magic_has_but_what_its_own_tables_decide() {
    let com = with(&["caster_of_magic"]);
    let war = with(&["warlord"]);
    // Warlord's difficulty gives the computer wizards a cut of what their units cost.
    let mut settings = com.settings.clone();
    for (level, own) in settings.levels.iter_mut().zip(&war.settings.levels) {
        level.ai.unit_cost_cut_percent = own.ai.unit_cost_cut_percent;
    }
    // The spells a retort starts a wizard with are Warlord's own (`EnterGame.CAS`).
    settings.spell_library.retort_known = war.settings.spell_library.retort_known.clone();
    assert_eq!(format!("{settings:?}"), format!("{:?}", war.settings));
    assert_eq!(format!("{:?}", com.features), format!("{:?}", war.features));
    // Warlord's own `TERRAIN.INI` sets the mountains and the sorcery node (task 1242).
    let rest = |t: &f4x_def::map::Terrains| {
        let keep = |d: &&f4x_def::map::TerrainDef| ![6, 9].contains(&d.num);
        format!("{:?}", t.defs().iter().filter(keep).collect::<Vec<_>>())
    };
    assert_eq!(rest(&com.terrains), rest(&war.terrains));
    // The rules but for the three parts Warlord's own tables set.
    let mut config = com.rules.config.clone();
    config.city.neutral = war.rules.config.city.neutral;
    config.racial_unrest = war.rules.config.racial_unrest.clone();
    // What a unit costs: the floors of the cuts and the settlers' cut for each city.
    config.city.unit_cost_floor_percent = war.rules.config.city.unit_cost_floor_percent;
    config.city.unit_cost_floor_ai_percent = war.rules.config.city.unit_cost_floor_ai_percent;
    config.city.unit_cost_least_percent = war.rules.config.city.unit_cost_least_percent;
    config.city.settler_cut_per_city_percent = war.rules.config.city.settler_cut_per_city_percent;
    config.city.distance_penalty = war.rules.config.city.distance_penalty;
    // `ore.ini`'s volcano: Warlord's mineral comes one time in ten (task 1242).
    config.spell_effects.mineral_percent = war.rules.config.spell_effects.mineral_percent;
    config.item.enchant_max_power_cost = war.rules.config.item.enchant_max_power_cost;
    // Warlord weakens AEther Flux and the moons (its manual's change list).
    config.events.flux_cost_cut = war.rules.config.events.flux_cost_cut;
    config.events.moon_gain_percent = war.rules.config.events.moon_gain_percent;
    config.events.moon_loss_percent = war.rules.config.events.moon_loss_percent;
    // A year of Warlord's calendar is twelve turns (an Astrologer's node gains by the year).
    config.node.node_power_step = war.rules.config.node.node_power_step;
    // Warlord picks the retorts of a computer wizard by its own table (`airetort.ini`).
    for (own, war) in [
        (
            &mut config.scratch_wizards.focused,
            &war.rules.config.scratch_wizards.focused,
        ),
        (
            &mut config.scratch_wizards.paired,
            &war.rules.config.scratch_wizards.paired,
        ),
    ] {
        own.first_percent = war.first_percent;
        own.options = war.options.clone();
    }
    // Warlord has the Outlander wizard (task 1207).
    config.wizard.outlander = war.rules.config.wizard.outlander;
    // Warlord's hero abilities are its own to draw (`heroabil.ini`).
    config.hero_picks = war.rules.config.hero_picks.clone();
    assert_eq!(format!("{config:?}"), format!("{:?}", war.rules.config));
    // Each of these tables is the same row by row: the rows both versions switch on, but for the ones named.
    fn same<T: std::fmt::Debug>(
        what: &str,
        a: &[T],
        b: &[T],
        num: impl Fn(&T) -> u16,
        except: &[u16],
    ) {
        let mut compared = 0;
        for row in a {
            let n = num(row);
            if except.contains(&n) {
                continue;
            }
            if let Some(other) = b.iter().find(|r| num(r) == n) {
                compared += 1;
                assert_eq!(format!("{row:?}"), format!("{other:?}"), "{what} {n}");
            }
        }
        assert!(compared > 0, "{what}: nothing compared");
    }
    let (c, w) = (&com.rules, &war.rules);
    let num_of = |s: &str, defs: &[f4x_def::rules::SpellDef]| {
        defs.iter().find(|d| d.id == s).map(|d| d.num).expect(s)
    };
    // Warlord's Tree of Knowledge has no counterpart; Invisibility gives Stealth in Warlord.
    let invisibility = ability(&com, "invisibility");
    same(
        "ability",
        c.abilities.defs(),
        w.abilities.defs(),
        |d| d.num,
        &[invisibility],
    );
    let tree = num_of("tree_of_knowledge", w.spells.defs());
    // What a spell gives the units trained afterwards, or a unit's spell charges (task 1126), is
    // Warlord's own to add to a spell Caster of Magic has: the rows are compared without it. So is
    // the Enchanter's Tattoo Magic, which makes some of them permanent (`sealable`, task 1181).
    let plain = |defs: &[f4x_def::rules::SpellDef]| -> Vec<f4x_def::rules::SpellDef> {
        defs.iter()
            .cloned()
            .map(|mut d| {
                d.trained.clear();
                d.sealable = false;
                d.effects.retain(|e| {
                    !matches!(
                        e.effect,
                        f4x_def::rules::effects::Effect::Modify {
                            stat: f4x_def::rules::Stat::Charges,
                            ..
                        }
                    )
                });
                d
            })
            .collect()
    };
    same(
        "spell",
        &plain(c.spells.defs()),
        &plain(w.spells.defs()),
        |d| d.num,
        &[tree],
    );
    // Warlord sets the pick costs and values of these retorts itself (`retorts.ini`, its manual; task 1178).
    let own: Vec<u16> = [
        "alchemy",
        "sage_master",
        "channeler",
        "famous",
        "charismatic",
        "artificer",
        "runemaster",
        "cult_leader",
        "spellweaver",
        "astrologer",
        "tactician",
    ]
    .iter()
    .map(|id| {
        c.retorts
            .defs()
            .iter()
            .find(|d| d.id == *id)
            .map(|d| d.num)
            .expect(id)
    })
    .collect();
    same(
        "retort",
        c.retorts.defs(),
        w.retorts.defs(),
        |d| d.num,
        &own,
    );
    same(
        "level path",
        c.level_paths.defs(),
        w.level_paths.defs(),
        |d| d.num,
        &[],
    );
    // The ready-made wizards are Warlord's own (`wizards.ini`): the same portraits and help, other books and retorts.
    let portraits = |wizards: &[f4x_def::rules::WizardDef]| -> Vec<String> {
        wizards
            .iter()
            .map(|d| format!("{} {} {:?} {:?}", d.num, d.id, d.help, d.gender))
            .collect()
    };
    assert_eq!(portraits(c.wizards.defs()), portraits(w.wizards.defs()));
    same("item", c.items.defs(), w.items.defs(), |d| d.num, &[]);
    // Heroes and summoned creatures are not in Warlord's unit tables yet, but for the spells
    // Warlord's tables give them to cast and the abilities only Warlord's creatures carry (Ignore
    // Pact, Mariner, Echo of the Deep, Lord of Storm, Counter Immunity).
    let ignore: Vec<f4x_def::rules::Ability> = w
        .abilities
        .iter()
        .filter(|(_, d)| {
            d.ignores_pact
                || d.uncounterable
                || d.trap_immune
                || d.on_ground.is_some()
                || d.id == "lord_of_storm"
        })
        .map(|(id, _)| id)
        .collect();
    let thrown_abilities: Vec<_> = c
        .abilities
        .iter()
        .filter(|(_, d)| d.thrown_attack.is_some())
        .map(|(id, _)| id)
        .collect();
    let creatures = |defs: &[UnitDef]| -> Vec<UnitDef> {
        let wanted = |u: &&UnitDef| matches!(u.kind, UnitKind::Hero | UnitKind::Summoned);
        let mut found: Vec<UnitDef> = defs.iter().filter(wanted).cloned().collect();
        for u in &mut found {
            // A hero that shoots and also throws (Warlord's `Thrown`, task 1130) is as the other version's
            // but for the thrown attack.
            // Warlord's to-defend percents (task 1131) are its own.
            u.stats.remove(&f4x_def::rules::Stat::BlockPercent);
            // Warlord's casting pools are its own (`Caster` of `UNITS.INI`, task 1247).
            u.stats.remove(&f4x_def::rules::Stat::CasterMana);
            if u.stat(f4x_def::rules::Stat::Thrown) > 0.0
                && u.stat(f4x_def::rules::Stat::Ranged) > 0.0
            {
                u.stats.remove(&f4x_def::rules::Stat::Thrown);
                u.abilities.retain(|a| !thrown_abilities.contains(a));
            }
            u.cast = None;
            // Warlord's own equipment slots (`EquipSlot1` to `3` of `herodata.ini`).
            if let Some(h) = &mut u.hero {
                h.slots = None;
            }
            u.abilities.retain(|a| !ignore.contains(a));
        }
        found
    };
    same(
        "unit",
        &creatures(c.units.defs()),
        &creatures(w.units.defs()),
        |d| d.num,
        &[],
    );
}

/// Warlord's `EquipSlot1` to `3` (`herodata.ini`) are the heroes' own slots: a hero it gives none of the kind's slots has them, the
/// others keep what their kind says.
#[test]
fn warlords_heroes_have_slots_of_their_own() {
    let war = with(&["warlord"]);
    let with_own: Vec<_> = war
        .rules
        .units
        .defs()
        .iter()
        .filter_map(|u| u.hero.as_ref().map(|h| (u, h)))
        .filter(|(_, h)| h.slots.is_some())
        .collect();
    assert!(
        !with_own.is_empty(),
        "Warlord gives some hero slots of his own"
    );
    for (u, h) in with_own {
        assert_ne!(
            h.slots(),
            h.kind.slots(),
            "{}: the slots are the kind's, say nothing",
            u.id
        );
    }
    let keeps = war
        .rules
        .units
        .defs()
        .iter()
        .filter_map(|u| u.hero.as_ref())
        .any(|h| h.slots.is_none());
    assert!(keeps, "the heroes of the kind's slots stay");
}
