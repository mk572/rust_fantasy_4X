//! The client's asset tables (`crates/f4x-client/content/spell_art.ron`, `unit_art.ron`, `sound.ron`) and their check
//! against the rules: every id they name must be a spell, unit or realm the rules have.
//!
//! The tables themselves, and their checks that need no rules, live in `f4x-extract`, which the
//! extractor shares; only this check needs the game's rules, so it is the client's.

use std::path::Path;

use crate::spell_art::{self, Role, SpellArt};
use crate::unit_art::{self, UnitArt};
use crate::wizard_art::{self, WizardArt};
use f4x_def::content::Content;
use f4x_def::rules::Rules;
use f4x_extract::sound::{self, SoundTable};

use crate::icon_art::{self, IconArt};
use crate::names::Names;
use crate::race_art::{self, RaceArt};

/// The asset tables of the client.
pub struct Tables {
    pub spells: SpellArt,
    pub units: Vec<UnitArt>,
    pub wizards: Vec<WizardArt>,
    pub sounds: SoundTable,
    pub icons: IconArt,
    pub races: Vec<RaceArt>,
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
    let races = race_art::load_race_art(dirs)?;
    let names = Names::load(lang_dirs, language)?;
    let mut problems = check_spell_art(&spells, rules);
    problems.extend(check_unit_art(&units, rules));
    problems.extend(check_wizard_art(&wizards, rules));
    problems.extend(check_sound(&sounds, rules));
    problems.extend(check_icon_art(&icons, rules));
    problems.extend(check_race_art(&races, rules));
    problems.extend(names.problems(content));
    if problems.is_empty() {
        Ok(Tables {
            spells,
            units,
            wizards,
            sounds,
            icons,
            races,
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
    use crate::audio::Audio;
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
        let client = m.dir.join("client");
        let dirs = [client.as_path()];
        for (file, text) in f4x_extract::layer::read(&dirs, "unit_art.ron").unwrap_or_default() {
            for u in unit_art::parse_unit_art(&text).unwrap_or_default() {
                let at = format!("unit {}", u.num);
                for name in u.picture.iter().chain(&u.portrait) {
                    if !art.has_file_in(&art_dirs, name) {
                        missing(&file, at.clone(), format!("{name}_00.png"));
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
                if !art.has_file_in(&art_dirs, &p.file) {
                    missing(&file, at, format!("{}_00.png", p.file));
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
            for (id, name) in &table.spells {
                keys.push((format!("spell {id}"), name.as_str()));
            }
            for (id, name) in &table.global_music {
                keys.push((format!("global spell {id}"), name.as_str()));
            }
            for (id, s) in &table.units {
                let at = format!("unit {id}");
                keys.extend(
                    s.step()
                        .into_iter()
                        .chain(s.blow())
                        .map(|k| (at.clone(), k)),
                );
            }
            for (at, key) in keys {
                if !sounds.has_sound(key) {
                    missing(&file, at, key.to_string());
                }
            }
        }
    }
    issues
}

/// A spell or a realm of the table that the rules do not have.
pub fn check_spell_art(art: &SpellArt, rules: &Rules) -> Vec<String> {
    let mut problems = Vec::new();
    let spell = |num: &u16| rules.spells.id_numbered(*num).is_some();
    let named = art
        .spells
        .keys()
        .copied()
        .chain(art.city.iter().map(|c| c.spell))
        .chain(art.glow.iter().map(|g| g.spell))
        .chain(art.curses.iter().copied())
        .chain(art.play.keys().copied());
    for num in named.filter(|n| !spell(n)) {
        problems.push(format!("spell_art: unknown spell {num}"));
    }
    for g in &art.glow {
        if f4x_core::rules::Realm::from_alias(&g.realm).is_none() {
            problems.push(format!("spell_art: unknown realm \"{}\"", g.realm));
        }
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
    for u in units
        .iter()
        .filter(|u| rules.units.id_numbered(u.num).is_none())
    {
        problems.push(format!("unit_art: unknown unit {}", u.num));
    }
    for def in rules.units.defs() {
        let row = units.iter().find(|u| u.num == def.num);
        if row.is_none() {
            problems.push(format!("unit_art: no entry for unit \"{}\"", def.id));
        }
        if def.hero.is_some() && row.is_none_or(|u| u.portrait.is_none()) {
            problems.push(format!("unit_art: hero \"{}\" has no portrait", def.id));
        }
    }
    problems
}

/// Every race of the rules has its pictures. (A row of a race a mod removed is left unused.)
pub fn check_race_art(races: &[RaceArt], rules: &Rules) -> Vec<String> {
    let mut problems = Vec::new();
    for def in rules.races.defs() {
        if !races.iter().any(|r| r.num == def.num) {
            problems.push(format!("race_art: no entry for race \"{}\"", def.id));
        }
    }
    problems
}

/// The table has a row for each ready-made wizard of the rules, and no other.
pub fn check_wizard_art(wizards: &[WizardArt], rules: &Rules) -> Vec<String> {
    let mut problems = Vec::new();
    for w in wizards {
        if rules.wizards.id_numbered(w.num).is_none() {
            problems.push(format!("wizard_art: unknown wizard {}", w.num));
        }
    }
    for def in rules.wizards.defs() {
        if !wizards.iter().any(|w| w.num == def.num) {
            problems.push(format!("wizard_art: no entry for wizard \"{}\"", def.id));
        }
    }
    problems
}

/// The items of the table are the rules' items, the battle information lines are lines the window
/// has, and every ability is one the rules have. (A row of a building a mod removed is left unused.)
pub fn check_icon_art(art: &IconArt, rules: &Rules) -> Vec<String> {
    let mut problems = Vec::new();
    for i in &art.items {
        if rules.items.id_numbered(i.num).is_none() {
            problems.push(format!("icon_art: unknown item {}", i.num));
        }
    }
    for def in rules.items.defs() {
        if art.item(def.num).is_none() {
            problems.push(format!("icon_art: no picture of item \"{}\"", def.id));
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
    let abilities = art
        .abilities
        .keys()
        .copied()
        .chain(art.missiles.iter().map(|m| m.ability));
    for num in abilities.filter(|&n| rules.abilities.id_numbered(n).is_none()) {
        problems.push(format!("icon_art: unknown ability {num}"));
    }
    problems
}

/// A spell or unit of the table that the rules do not have.
pub fn check_sound(table: &SoundTable, rules: &Rules) -> Vec<String> {
    let mut problems = Vec::new();
    for &num in table.spells.keys().chain(table.global_music.keys()) {
        if rules.spells.id_numbered(num).is_none() {
            problems.push(format!("sound: unknown spell {num}"));
        }
    }
    for &num in table.units.keys() {
        if rules.units.id_numbered(num).is_none() {
            problems.push(format!("sound: unknown unit {num}"));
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
        // The tables hold the rows the game version has switched off as well (the base is the union).
        assert_eq!(
            tables.icons.items.len(),
            rules.items.len() + rules.items.off_nums().count()
        );
        // Every line of the table names a line of the battle information (the check above).
        assert!(!tables.icons.battle_info.is_empty());
        let units = rules.units.len() + rules.units.off_nums().count();
        // A unit that makes no sound has no row.
        assert!(!tables.sounds.units.is_empty() && tables.sounds.units.len() <= rules.units.len());
        assert_eq!(tables.units.len(), units);
        assert_eq!(tables.wizards.len(), rules.wizards.len());
        Ok(())
    }

    #[test]
    fn an_unknown_spell_unit_or_realm_is_reported() -> TestResult {
        let rules = &shipped::content().rules;
        let spells = spell_art::parse_spell_art(
            r#"(shared: [(file: "p", role: Realm("no_realm"))],
                spells: {60000: [(file: "q", role: Cast)]})"#,
        )?;
        assert_eq!(check_spell_art(&spells, rules).len(), 2);
        let sounds = sound::parse_sound(
            r#"(spells: {60000: "soundfx/001"}, units: {60000: (move: "soundfx/001", melee: "cmbtsnd/001")})"#,
        )?;
        assert_eq!(check_sound(&sounds, rules).len(), 2);
        let units = unit_art::parse_unit_art(
            r#"[(num: 60000, picture: None, figure: None, portrait: None)]"#,
        )?;
        assert!(check_unit_art(&units, rules)
            .iter()
            .any(|p| p.contains("unknown unit")));
        let wizards = wizard_art::parse_wizard_art(r#"[(num: 60000, pictures: ())]"#)?;
        assert_eq!(
            check_wizard_art(&wizards, rules).len(),
            1 + rules.wizards.len()
        );
        let icons =
            icon_art::parse_icon_art(r#"(items: [], battle_info: {"battle_info.nothing": "p"})"#)?;
        assert_eq!(check_icon_art(&icons, rules).len(), 1 + rules.items.len());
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
            br#"[(num: 1, picture: Some("art/units/a/picture"), figure: None, portrait: Some("art/units/a/portrait"))]"#,
        )?;
        write(
            &m,
            "client/sound.ron",
            br#"(spells: {1: "soundfx/005", 2: "soundfx/006"})"#,
        )?;
        // The picture of the unit is the mod's; the portrait and one sound are nobody's.
        let png = f4x_extract::pack_build::encode_png(1, 1, &[1, 0, 0, 255], None)?;
        write(&m, "assets/art/units/a/picture_00.png", &png)?;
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
                ("unit 1", "art/units/a/portrait_00.png"),
                ("spell 2", "soundfx/006")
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
    fn the_sound_table_of_every_shipped_mod_names_only_spells_and_units_of_its_own_content(
    ) -> TestResult {
        use f4x_def::load::load_content_layers;
        use f4x_def::modding::Part;
        use f4x_def::testdir::{mods_dir, shipped_dir};
        let mut seen = 0;
        for entry in std::fs::read_dir(mods_dir())? {
            let dir = entry?.path();
            let Ok(text) = std::fs::read_to_string(dir.join("client/sound.ron")) else {
                continue;
            };
            let table = sound::parse_sound(&text)?;
            assert!(
                f4x_extract::sound::validate_sound(&table).is_empty(),
                "{}",
                dir.display()
            );
            let list = ModList::load(std::slice::from_ref(&dir), GAME_VERSION)?;
            let layers = list.layers(Part::Content);
            let shipped = shipped_dir();
            let dirs: Vec<&Path> = layers
                .iter()
                .map(|p| p.as_path())
                .chain([shipped.as_path()])
                .collect();
            let content = load_content_layers(&dirs)?;
            assert_eq!(check_sound(&table, &content.rules), Vec::<String>::new());
            // A global enchantment's piece is for a spell that is one.
            for num in table.global_music.keys() {
                let spell = content.rules.spells.id_numbered(*num);
                assert!(spell.is_some(), "{}: spell {num}", dir.display());
            }
            seen += 1;
        }
        assert!(seen > 0, "a shipped mod with a sound table");
        Ok(())
    }

    #[test]
    fn a_sound_of_the_mods_own_is_found_by_its_path() -> TestResult {
        let root = TestDir::new("own_sound");
        let m = root.join("m");
        write(
            &m,
            MANIFEST,
            br#"(id: "m", name: "M", version: "1.0.0", game: ">=0.0.1")"#,
        )?;
        write(
            &m,
            "client/sound.ron",
            br#"(spells: {1: "m/zap", 2: "m/gone"})"#,
        )?;
        write(&m, "assets/audio/m/zap.ogg", b"x")?;
        let mods = ModList::load(std::slice::from_ref(&m), GAME_VERSION)?;
        let art = crate::App::for_test().art;
        let issues = missing_assets(&mods, &art, &root.join("none"));
        let found: Vec<_> = issues
            .iter()
            .map(|i| (i.at.as_str(), i.detail[0].as_str()))
            .collect();
        assert_eq!(found, [("spell 2", "m/gone")]);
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
        assert!(en.units.iter().any(|u| u.num == num));
        assert!(en.sounds.units.contains_key(&num));
        // The picture is the mod's own file: nothing is missing, and the art folder of the player is not needed.
        let art = crate::App::for_test().art;
        let missing = missing_assets(&mods, &art, &example.join("no_audio"));
        assert!(missing.is_empty(), "{missing:?}");
        Ok(())
    }
}
