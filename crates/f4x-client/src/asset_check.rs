//! The client's asset tables (`crates/f4x-client/content/spell_art.ron`, `unit_art.ron`, `sound.ron`) and their check
//! against the rules: every id they name must be a spell, unit or realm the rules have.
//!
//! The tables themselves, and their checks that need no rules, live in `f4x-extract`, which the
//! extractor shares; only this check needs the game's rules, so it is the client's.

use std::collections::BTreeSet;
use std::path::Path;

use f4x_def::content::Content;
use f4x_def::rules::Rules;
use f4x_extract::sound::{self, SoundTable};
use f4x_extract::spell_art::{self, Role, SpellArt};
use f4x_extract::unit_art::{self, UnitArt};
use f4x_extract::wizard_art::{self, WizardArt};

use crate::icon_art::{self, IconArt};
use crate::names::Names;

/// The asset tables of the client.
pub struct Tables {
    pub spells: SpellArt,
    pub units: Vec<UnitArt>,
    pub wizards: Vec<WizardArt>,
    pub sounds: SoundTable,
    pub icons: IconArt,
    pub names: Names,
}

/// The tables from the first of `dirs` that has each, checked against `rules`.
pub fn load_tables(
    dirs: &[&Path],
    lang_dirs: &[&Path],
    content: &Content,
    language: &str,
) -> Result<Tables, String> {
    let rules = &content.rules;
    let spells = spell_art::load_spell_art(dirs)?;
    let units = unit_art::load_unit_art(dirs)?;
    let wizards = wizard_art::load_wizard_art(dirs)?;
    let sounds = sound::load_sound(dirs)?;
    let icons = icon_art::load_icon_art(dirs)?;
    let names = Names::load_with(lang_dirs, language, &f4x_lang::names::Keys::of(content))?;
    let mut problems = check_spell_art(&spells, rules);
    problems.extend(check_unit_art(&units, rules));
    problems.extend(check_wizard_art(&wizards, rules));
    problems.extend(check_sound(&sounds, rules));
    problems.extend(check_icon_art(&icons, rules));
    problems.extend(names.problems(content));
    if problems.is_empty() {
        Ok(Tables {
            spells,
            units,
            wizards,
            sounds,
            icons,
            names,
        })
    } else {
        Err(format!("\n  - {}", problems.join("\n  - ")))
    }
}

/// What the rows that the mods add or change in `unit_art.ron`, `spell_art.ron` and `sound.ron` name
/// and no layer has: a picture of the mods' `assets/art` or the player's tree, a sound of the mods'
/// `assets/audio` or `audio_dir`. Each is an issue of the mod's file that plays on without it
/// (`Element::Asset`); sounds are not looked for when no sound file is found at all (a silent game).
pub fn missing_assets(
    mods: &f4x_def::modding::ModList,
    art: &crate::art::Art,
    audio_dir: &Path,
) -> Vec<f4x_def::load::ContentIssue> {
    use crate::audio::{melee_sound, spell_sound, step_sound, Audio};
    use f4x_def::load::{ContentIssue, IssueKind};
    use f4x_def::modding::Part;
    use std::path::PathBuf;
    let art_dirs: Vec<PathBuf> = mods
        .layers(Part::Assets)
        .iter()
        .map(|d| d.join("art"))
        .collect();
    let audio_dirs: Vec<PathBuf> = mods
        .layers(Part::Assets)
        .iter()
        .map(|d| d.join("audio"))
        .chain([audio_dir.to_path_buf()])
        .collect();
    let sounds = Audio::scan(&audio_dirs, SoundTable::default());
    let mut issues = Vec::new();
    let mut missing = |file: &Path, at: String, what: String| {
        issues.push(
            ContentIssue::new(file.display().to_string(), at, IssueKind::Missing)
                .with([what])
                .degrading(f4x_def::issue::Element::Asset),
        );
    };
    for m in mods.mods() {
        let client = m.part_dir(Part::Client);
        let dirs = [client.as_path()];
        let picture = |lbx: &str, entry: usize| {
            (!art.has_picture_in(&art_dirs, lbx, entry))
                .then(|| art.picture_file(lbx, entry).display().to_string())
        };
        for (file, text) in f4x_extract::layer::read(&dirs, "unit_art.ron").unwrap_or_default() {
            for u in unit_art::parse_unit_art(&text).unwrap_or_default() {
                let at = format!("unit {}", u.id);
                let mut wanted: Vec<(&str, usize)> =
                    u.art.iter().map(|(l, e)| (l.as_str(), *e)).collect();
                wanted.extend(u.portrait.map(|p| ("portrait", p)));
                for (lbx, entry) in wanted {
                    if let Some(what) = picture(lbx, entry) {
                        missing(&file, at.clone(), what);
                    }
                }
            }
        }
        for (file, text) in f4x_extract::layer::read(&dirs, "spell_art.ron").unwrap_or_default() {
            let Ok(table) = spell_art::parse_spell_art(&text) else {
                continue;
            };
            let pictures = table
                .spells
                .iter()
                .flat_map(|(id, ps)| ps.iter().map(move |p| (format!("spell {id}"), p)))
                .chain(table.shared.iter().map(|p| ("shared".to_string(), p)));
            for (at, p) in pictures {
                if let Some(what) = picture(&p.lbx, p.entry) {
                    missing(&file, at, what);
                }
            }
        }
        if !sounds.has_files() {
            continue;
        }
        for (file, text) in f4x_extract::layer::read(&dirs, "sound.ron").unwrap_or_default() {
            let Ok(table) = sound::parse_sound(&text) else {
                continue;
            };
            let mut keys = Vec::new();
            for (id, n) in &table.spells {
                keys.extend(spell_sound(*n).map(|k| (format!("spell {id}"), k)));
            }
            for (id, s) in &table.units {
                let at = format!("unit {id}");
                keys.extend(step_sound(s.r#move).map(|k| (at.clone(), k)));
                keys.extend(melee_sound(s.melee).map(|k| (at.clone(), k)));
            }
            for (at, key) in keys {
                if !sounds.has_sound(key) {
                    missing(&file, at, crate::audio::sound_name(key));
                }
            }
        }
    }
    issues
}

/// A spell or a realm of the table that the rules do not have.
pub fn check_spell_art(art: &SpellArt, rules: &Rules) -> Vec<String> {
    let mut problems = Vec::new();
    for id in art
        .spells
        .keys()
        .filter(|id| crate::alias::id_of(&rules.spells, id).is_none())
    {
        problems.push(format!("spell_art: unknown spell \"{id}\""));
    }
    for p in &art.shared {
        if let Role::Realm(realm) = &p.role {
            if f4x_core::rules::Realm::from_alias(realm).is_none() {
                problems.push(format!("spell_art: unknown realm \"{realm}\""));
            }
        }
    }
    problems
}

/// A unit the rules do not have, or a rules unit with no entry; a hero needs a portrait.
pub fn check_unit_art(units: &[UnitArt], rules: &Rules) -> Vec<String> {
    let mut problems = Vec::new();
    let named: BTreeSet<&str> = units.iter().map(|u| u.id.as_str()).collect();
    for u in units
        .iter()
        .filter(|u| crate::alias::id_of(&rules.units, &u.id).is_none())
    {
        problems.push(format!("unit_art: unknown unit \"{}\"", u.id));
    }
    for def in rules.units.defs() {
        if !named.contains(def.id.as_str()) {
            problems.push(format!("unit_art: no entry for unit \"{}\"", def.id));
        }
        let has_portrait = units.iter().any(|u| u.id == def.id && u.portrait.is_some());
        if def.hero.is_some() && !has_portrait {
            problems.push(format!("unit_art: hero \"{}\" has no portrait", def.id));
        }
    }
    problems
}

/// The table lists the ready-made wizards of the rules, in their order and with a slot for each
/// portrait the game keeps.
pub fn check_wizard_art(wizards: &[WizardArt], rules: &Rules) -> Vec<String> {
    let mut problems = Vec::new();
    let ids: Vec<&str> = rules.wizards.defs().iter().map(|w| w.id.as_str()).collect();
    let table: Vec<&str> = wizards.iter().map(|w| w.id.as_str()).collect();
    if ids != table {
        problems.push(format!(
            "wizard_art: the wizards are {table:?}, the rules have {ids:?}"
        ));
    }
    if wizards.len() != usize::from(f4x_core::player::PORTRAITS) {
        problems.push(format!(
            "wizard_art: {} wizards, the game keeps {} portraits",
            wizards.len(),
            f4x_core::player::PORTRAITS
        ));
    }
    problems
}

/// The items of the table are the rules' items, in the rules' order, each with a picture of its
/// type; the battle information lines are lines the window has.
pub fn check_icon_art(art: &IconArt, rules: &Rules) -> Vec<String> {
    let mut problems = Vec::new();
    let ids: Vec<&str> = rules.items.defs().iter().map(|i| i.id.as_str()).collect();
    let table: Vec<&str> = art.items.iter().map(|i| i.id.as_str()).collect();
    if ids != table {
        problems.push(format!(
            "icon_art: {} items, the rules have {} (or not in the same order)",
            table.len(),
            ids.len()
        ));
        return problems;
    }
    for (def, item) in rules.items.defs().iter().zip(&art.items) {
        let (first, last) = def.kind.icon_range();
        if def.id != "white_lightning_i" && !(first..=last).contains(&item.icon) {
            problems.push(format!(
                "icon_art: {} ({:?}) has picture {}, its type has {first} to {last}",
                def.id, def.kind, item.icon
            ));
        }
    }
    let keys: Vec<&str> = f4x_core::battle::info::ALL.iter().map(|i| i.key).collect();
    for key in art
        .battle_info
        .keys()
        .filter(|k| !keys.contains(&k.as_str()))
    {
        problems.push(format!(
            "icon_art: unknown battle information line \"{key}\""
        ));
    }
    problems
}

/// A spell or unit of the table that the rules do not have.
pub fn check_sound(table: &SoundTable, rules: &Rules) -> Vec<String> {
    let mut problems = Vec::new();
    for id in table.spells.keys().chain(table.global_music.keys()) {
        if crate::alias::id_of(&rules.spells, id).is_none() {
            problems.push(format!("sound: unknown spell \"{id}\""));
        }
    }
    for id in table.units.keys() {
        if crate::alias::id_of(&rules.units, id).is_none() {
            problems.push(format!("sound: unknown unit \"{id}\""));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_app::shipped;
    use f4x_def::testdir::TestResult;

    #[test]
    fn the_shipped_tables_agree_with_the_shipped_rules() -> TestResult {
        let content = shipped::content();
        let rules = &content.rules;
        let tables = load_tables(
            &[Path::new(crate::test_app::CLIENT_CONTENT)],
            &[Path::new(crate::test_app::LANG_CONTENT)],
            content,
            "en",
        )?;
        assert_eq!(tables.icons.items.len(), rules.items.len());
        // Every line of the table names a line of the battle information (the check above).
        assert!(!tables.icons.battle_info.is_empty());
        assert_eq!(tables.sounds.units.len(), rules.units.len());
        assert_eq!(tables.units.len(), rules.units.len());
        assert_eq!(tables.wizards.len(), rules.wizards.len());
        Ok(())
    }

    #[test]
    fn an_unknown_spell_unit_or_realm_is_reported() -> TestResult {
        let rules = &shipped::content().rules;
        let spells = spell_art::parse_spell_art(
            r#"(shared: [(lbx: "specfx", entry: 1, role: Realm("no_realm"))],
                spells: {"no_such_spell": [(lbx: "specfx", entry: 0, role: Cast)]})"#,
        )?;
        assert_eq!(check_spell_art(&spells, rules).len(), 2);
        let sounds = sound::parse_sound(
            r#"(spells: {"no_such_spell": 1}, units: {"nobody": (move: 1, melee: 1)})"#,
        )?;
        assert_eq!(check_sound(&sounds, rules).len(), 2);
        let units = unit_art::parse_unit_art(r#"[(id: "nobody", art: None, portrait: None)]"#)?;
        assert!(check_unit_art(&units, rules)
            .iter()
            .any(|p| p.contains("unknown unit")));
        let wizards = wizard_art::parse_wizard_art(r#"[(id: "nobody", pictures: ())]"#)?;
        assert_eq!(check_wizard_art(&wizards, rules).len(), 2);
        let icons =
            icon_art::parse_icon_art(r#"(items: [], battle_info: {"battle_info.nothing": 42})"#)?;
        assert_eq!(check_icon_art(&icons, rules).len(), 1);
        Ok(())
    }
}

#[cfg(test)]
mod asset_tests {
    use super::*;
    use f4x_def::modding::{ModList, GAME_VERSION, MANIFEST};
    use f4x_def::testdir::{TestDir, TestResult};
    use std::path::PathBuf;

    fn write(dir: &Path, relative: &str, bytes: &[u8]) -> TestResult {
        let at = dir.join(relative);
        std::fs::create_dir_all(at.parent().unwrap_or(dir))?;
        std::fs::write(at, bytes)?;
        Ok(())
    }

    #[test]
    fn a_picture_or_sound_a_mods_row_names_and_no_layer_has_is_an_issue_of_the_mod() -> TestResult {
        let root = TestDir::new("missing_assets");
        let m = root.join("m");
        write(
            &m,
            MANIFEST,
            br#"(id: "m", name: "M", version: "1.0.0", game: ">=0.0.1")"#,
        )?;
        write(
            &m,
            "client/unit_art.ron",
            br#"[(id: "a", art: Some(("units1", 0)), portrait: Some(3))]"#,
        )?;
        write(&m, "client/sound.ron", br#"(spells: {"x": 5, "y": 6})"#)?;
        // The picture of the unit is the mod's; the portrait and one sound are nobody's.
        let png = f4x_extract::pack_build::encode_png(1, 1, &[1, 0, 0, 255], None)?;
        write(&m, "assets/art/units1/000_00.png", &png)?;
        let audio = root.join("audio");
        write(&audio, "soundfx/005_cast.ogg", b"x")?;
        let mods = ModList::load(std::slice::from_ref(&m), GAME_VERSION)?;
        let art = crate::App::for_test().art;
        let issues = missing_assets(&mods, &art, &audio);
        let found: Vec<_> = issues
            .iter()
            .map(|i| (i.at.as_str(), i.detail[0].as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("unit a", "portrait/003_00.png"),
                ("spell y", "soundfx/006")
            ]
        );
        assert!(issues.iter().all(|i| {
            i.file.starts_with(&m.display().to_string())
                && i.outcome == f4x_def::issue::Outcome::Degrade(f4x_def::issue::Element::Asset)
        }));
        // With no sound file anywhere the game is silent and no sound is missed.
        let silent = missing_assets(&mods, &art, &root.join("none"));
        assert_eq!(silent.len(), 1, "{silent:?}");
        Ok(())
    }

    #[test]
    fn the_example_mod_brings_a_unit_with_a_picture_a_sound_and_a_name_in_two_languages(
    ) -> TestResult {
        use f4x_def::modding::Part;
        let example = f4x_def::testdir::example_mod_dir();
        let mods = ModList::load(std::slice::from_ref(&example), GAME_VERSION)?;
        let content_layers = mods.layers(Part::Content);
        let shipped = Path::new(crate::test_app::CONTENT);
        let dirs: Vec<&Path> = content_layers
            .iter()
            .map(PathBuf::as_path)
            .chain([shipped])
            .collect();
        let content = f4x_def::load::load_content_layers(&dirs)?;
        let client = example.join("client");
        let tables = |lang: &str| {
            load_tables(
                &[client.as_path(), Path::new(crate::test_app::CLIENT_CONTENT)],
                &[example.as_path(), Path::new(crate::test_app::LANG_CONTENT)],
                &content,
                lang,
            )
        };
        let (en, de) = (tables("en")?, tables("de")?);
        let num = content
            .rules
            .units
            .defs()
            .iter()
            .find(|u| u.id == "dwarven_slingers")
            .ok_or("no slingers")?
            .num;
        assert_eq!(en.names.unit(num), "Dwarven Slingers");
        assert_eq!(de.names.unit(num), "Zwergische Schleuderer");
        assert!(en.units.iter().any(|u| u.id == "dwarven_slingers"));
        assert!(en.sounds.units.contains_key("dwarven_slingers"));
        // The picture is the mod's own file: nothing is missing, and the art folder of the player is not needed.
        let art = crate::App::for_test().art;
        let missing = missing_assets(&mods, &art, &example.join("no_audio"));
        assert!(missing.is_empty(), "{missing:?}");
        Ok(())
    }
}
