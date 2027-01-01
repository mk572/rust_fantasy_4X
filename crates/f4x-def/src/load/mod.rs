//! Loading and validation of game content files.

pub mod limit;
mod patch;
pub mod rules;

pub use patch::ContentNote;

use std::collections::HashSet;
use std::path::Path;

use crate::content::Content;
use crate::feature::{FeatureDef, FeatureKind, Features};
use crate::issue::Issues;
use crate::map::Plane;
use crate::map::{TerrainClass, TerrainDef, Terrains, REQUIRED_CLASSES};
use crate::settings::SettingsDef;

pub use crate::issue::{ContentError, ContentIssue, Element, IssueKind, Outcome};

pub fn parse_terrains(src: &str) -> Result<Terrains, ContentError> {
    let defs: Vec<TerrainDef> =
        ron::from_str(src).map_err(|e| ContentError::parse("terrain.ron", src, &e))?;
    let problems = validate_terrains(&defs);
    if problems.is_empty() {
        Ok(Terrains::new(defs))
    } else {
        Err(ContentError::new(problems))
    }
}

pub fn validate_terrains(defs: &[TerrainDef]) -> Vec<ContentIssue> {
    const F: &str = "terrain.ron";
    let mut problems = Issues::new();
    let mut seen = HashSet::new();
    let mut nums = HashSet::new();
    for d in defs {
        let at = format!("terrain {:?}", d.id);
        problems.extend_opt(id_problem(F, "terrain", &d.id));
        if !seen.insert(d.id.as_str()) {
            problems.duplicate(F, &at, "the id", format!("{:?}", d.id));
        }
        if !nums.insert(d.num) {
            problems.duplicate(F, &at, "the number", d.num);
        }
        if d.planes.is_empty() {
            problems.missing(F, &at, "planes (it is available on no plane)");
        }
        match (d.class == TerrainClass::Ocean, d.walkable) {
            (true, true) => problems.conflict(F, &at, "an ocean terrain must not be walkable"),
            (false, false) => problems.conflict(F, &at, "a land terrain must be walkable"),
            _ => {}
        }
        if d.walkable && d.move_cost == 0 {
            problems.out_of_range(F, &at, "move_cost", 0, "at least 1 for a walkable terrain");
        }
    }
    for plane in Plane::all() {
        for &class in REQUIRED_CLASSES {
            if !defs
                .iter()
                .any(|d| d.class == class && d.planes.contains(&plane))
            {
                problems.missing(F, "", &format!("a {class:?} terrain for {plane:?}"));
            }
        }
    }
    problems.into_vec()
}

pub(crate) fn id_problem(file: &str, kind: &str, id: &str) -> Option<ContentIssue> {
    let ok = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    (!ok).then(|| {
        ContentIssue::new(file, format!("{kind} {id:?}"), IssueKind::OutOfRange).with([
            "the id".to_string(),
            format!("{id:?}"),
            "lowercase [a-z0-9_] and not empty".to_string(),
        ])
    })
}

pub fn parse_features(src: &str) -> Result<Features, ContentError> {
    parse_features_with_off(src, &[])
}

pub fn parse_features_with_off(src: &str, off: &[u16]) -> Result<Features, ContentError> {
    let mut defs: Vec<FeatureDef> =
        ron::from_str(src).map_err(|e| ContentError::parse("features.ron", src, &e))?;
    let problems = validate_features(&defs);
    if problems.is_empty() {
        defs.sort_by_key(|d| d.num);
        Features::try_new_with_off(defs, |n| off.contains(&n)).map_err(|e| {
            ContentError::new(vec![ContentIssue::new(
                "features.ron",
                "rows",
                IssueKind::Conflict,
            )
            .with([e])])
        })
    } else {
        Err(ContentError::new(problems))
    }
}

pub fn validate_features(defs: &[FeatureDef]) -> Vec<ContentIssue> {
    const F: &str = "features.ron";
    let mut problems = Issues::new();
    let mut seen = HashSet::new();
    let mut nums = HashSet::new();
    for d in defs {
        let at = format!("feature {:?}", d.id);
        problems.extend_opt(id_problem(F, "feature", &d.id));
        if !seen.insert(d.id.as_str()) {
            problems.duplicate(F, &at, "the id", format!("{:?}", d.id));
        }
        if !nums.insert(d.num) {
            problems.duplicate(F, &at, "the number", d.num);
        }
        if d.kind != FeatureKind::Tower && d.spawn.is_empty() {
            problems.missing(
                F,
                &at,
                &format!("spawn rules (a {:?} feature needs some)", d.kind),
            );
        }
        for (i, r) in d.spawn.iter().enumerate() {
            let at = format!("feature {:?} spawn rule {i}", d.id);
            if r.planes.is_empty() || r.terrain.is_empty() {
                problems.missing(F, &at, "a terrain class and a plane (at least one of each)");
            }
            if r.terrain.contains(&TerrainClass::Ocean) {
                problems.conflict(F, &at, "features cannot spawn on Ocean");
            }
        }
    }
    if !defs.iter().any(|d| d.kind == FeatureKind::Tower) {
        problems.missing(F, "", "a Tower feature");
    }
    for plane in Plane::all() {
        for kind in [
            FeatureKind::Mineral,
            FeatureKind::Encounter,
            FeatureKind::Node,
        ] {
            let any = defs
                .iter()
                .any(|d| d.kind == kind && d.spawn.iter().any(|r| r.planes.contains(&plane)));
            if !any {
                problems.missing(
                    F,
                    "",
                    &format!("a {kind:?} feature that can spawn on {plane:?}"),
                );
            }
        }
    }
    problems.into_vec()
}

/// The help text is ours; the original's is never a fallback.
pub fn load_help_checked(
    dirs: &[&Path],
    lang: &str,
) -> Result<(crate::help::Help, Vec<ContentIssue>), ContentError> {
    use crate::text::FALLBACK_LANGUAGE;
    let layers = |name: &str| -> Vec<std::path::PathBuf> {
        dirs.iter()
            .rev()
            .map(|d| d.join(name))
            .filter(|p| rules::is_there(p))
            .collect()
    };
    // Folder by folder from the bottom up, and in each the English topics below those of the language: a topic
    // the language lacks shows in English, and a mod's English topic still stands over the base's German one.
    let mut topic_files: Vec<std::path::PathBuf> = Vec::new();
    for dir in dirs.iter().rev() {
        let mut languages = vec![FALLBACK_LANGUAGE];
        if lang != FALLBACK_LANGUAGE {
            languages.push(lang);
        }
        for language in languages {
            let file = dir.join(format!("text/{language}/help/help.ron"));
            if rules::is_there(&file) {
                topic_files.push(file);
            }
        }
    }
    let mut topics: Vec<crate::help::HelpTopic> = Vec::new();
    for file in &topic_files {
        let below = topics.len();
        for t in read_list::<crate::help::HelpTopic>(Some(file))? {
            match topics[..below].iter().position(|b| b.index == t.index) {
                Some(at) => topics[at] = t,
                None => topics.push(t),
            }
        }
    }
    let mut screens: Vec<crate::help::HelpScreen> = Vec::new();
    for file in &layers("help_screens.ron") {
        let below = screens.len();
        for t in read_list::<crate::help::HelpScreen>(Some(file))? {
            match screens[..below].iter().position(|b| b.id == t.id) {
                Some(at) => screens[at] = t,
                None => screens.push(t),
            }
        }
    }
    let help = crate::help::Help { topics, screens };
    Ok(help.repaired())
}

pub fn load_help(dirs: &[&Path], lang: &str) -> Result<crate::help::Help, ContentError> {
    load_help_checked(dirs, lang).map(|(help, _)| help)
}

fn read_list<T: serde::de::DeserializeOwned>(path: Option<&Path>) -> Result<Vec<T>, ContentError> {
    let Some(path) = path else {
        return Ok(Vec::new());
    };
    let text = std::fs::read_to_string(path).map_err(|e| ContentError::io(path, &e))?;
    ron::from_str(&text).map_err(|e| ContentError::parse(&path.display().to_string(), &text, &e))
}

/// What lies over a record file of a crate above this one.
#[derive(Debug, Clone)]
pub enum RecordLayer<'a> {
    /// A folder that may have the file.
    Folder(&'a Path),
    /// A text built into the program, and the file it came from.
    BuiltIn(std::path::PathBuf, &'a str),
}

/// Reads a record file of a crate above this one: `base` is the game's own text, and the layers (the first on top)
/// may each patch it or replace it. Adds a note for each field two of them set.
pub fn read_over<T: serde::de::DeserializeOwned>(
    base: &str,
    layers: &[RecordLayer],
    name: &str,
    notes: &mut Vec<ContentNote>,
) -> Result<T, ContentError> {
    let layers: Vec<(std::path::PathBuf, Option<&str>)> = layers
        .iter()
        .rev()
        .filter_map(|layer| match layer {
            RecordLayer::Folder(d) => {
                Some((d.join(name), None)).filter(|(p, _)| rules::is_there(p))
            }
            RecordLayer::BuiltIn(file, text) => Some((file.clone(), Some(*text))),
        })
        .collect();
    patch::clear_notes();
    let check = |t: &str| ron::from_str::<T>(t).map(|_| ());
    let text = patch::lay_over(base.to_string(), &layers, name, check, ContentError::parse)?;
    notes.extend(patch::take_notes());
    ron::from_str(&text).map_err(|e| ContentError::parse(name, &text, &e))
}

fn step_of<T>(r: Result<T, ContentError>, issues: &mut crate::issue::Issues) -> Option<T> {
    match r {
        Ok(v) => Some(v),
        Err(e) => {
            issues.extend_error(e);
            None
        }
    }
}

pub fn load_content(dir: &Path) -> Result<Content, ContentError> {
    load_content_layers(&[dir])
}

pub fn load_content_layers(dirs: &[&Path]) -> Result<Content, ContentError> {
    patch::clear_notes();
    let mut issues = crate::issue::Issues::new();
    let terrains = step_of(
        patch::read_table::<TerrainDef>(dirs, "terrain.ron").and_then(|t| parse_terrains(&t)),
        &mut issues,
    );
    let features = step_of(
        patch::read_table_with_off::<FeatureDef>(dirs, "features.ron")
            .and_then(|(t, off)| parse_features_with_off(&t, &off)),
        &mut issues,
    );
    let settings = step_of(load_settings(dirs), &mut issues);
    let rules = step_of(rules::load_rules(dirs), &mut issues);
    let (Some(terrains), Some(features), Some(settings), Some(rules)) =
        (terrains, features, settings, rules)
    else {
        return Err(ContentError::new(issues.into_vec()));
    };
    let (mut features, mut rules) = (features, rules);
    cascade_features(&mut features, &mut rules);
    check_feature_references(&features, &rules)?;
    let mut settings = settings;
    cascade_spell_library(&mut settings, &rules);
    check_spell_library(&settings, &rules)?;
    let content = Content {
        terrains,
        features,
        rules,
        settings,
        fingerprint: crate::content_hash::fingerprint_of(dirs),
        mods: Vec::new(),
        notes: patch::take_notes(),
        removed: patch::take_removed(),
        attached: Vec::new(),
        loaded: None,
    };
    let outside = limit::Limits::shipped().problems(&content);
    if outside.is_empty() {
        Ok(content)
    } else {
        Err(ContentError::new(outside))
    }
}

fn cascade_features(features: &mut Features, rules: &mut crate::rules::Rules) {
    let off: Vec<u16> = features.off_nums().collect();
    if off.is_empty() {
        return;
    }
    let nums: Vec<u16> = features.defs().iter().map(|f| f.num).collect();
    for n in nums {
        if let Some(f) = features
            .by_num_mut(n)
            .filter(|f| f.transmute.is_some_and(|t| off.contains(&t)))
        {
            f.transmute = None;
        }
    }
    rules.config.event_ores.retain(|n| !off.contains(n));
    rules
        .config
        .mineral_bonus
        .retain(|b| !off.contains(&b.feature));
}

fn check_feature_references(
    features: &Features,
    rules: &crate::rules::Rules,
) -> Result<(), ContentError> {
    let has_feature = |num: u16| features.defs().iter().any(|f| f.num == num);
    let mut problems = Issues::new();
    for f in features.defs() {
        let at = format!("feature {:?}", f.id);
        if let Some(n) = f.transmute.filter(|n| !has_feature(*n)) {
            problems.dangling("features.ron", &at, "transmute", "feature", n);
        }
    }
    for &n in rules.config.event_ores.iter().filter(|n| !has_feature(**n)) {
        problems.dangling("rules.ron", "", "event_ores", "feature", n);
    }
    let config = &rules.config;
    let levels = config.mineral_level_count();
    let amounts = config.mineral_amount_percent.len();
    if amounts > 1 && amounts != 3 {
        let field = "mineral_amount_percent";
        problems.out_of_range("rules.ron", "", field, amounts, "none, one or three levels");
    }
    let climates = config.climate_level_count();
    let named = (config.land_changes.iter().map(|c| &c.climates))
        .chain(config.climate_curses.iter().map(|c| &c.climates))
        .flatten();
    for &l in named.filter(|&&l| usize::from(l) >= climates) {
        problems.out_of_range("rules.ron", "", "climates", l, "a climate of the list");
    }
    for f in features.defs() {
        for (i, r) in f.spawn.iter().enumerate() {
            if let Some(&l) = r.levels.iter().find(|&&l| usize::from(l) >= levels) {
                let at = format!("feature {:?} spawn rule {i}", f.id);
                problems.out_of_range(
                    "features.ron",
                    &at,
                    "levels",
                    l,
                    "a level of the mineral setting",
                );
            }
        }
    }
    for (i, b) in config.mineral_bonus.iter().enumerate() {
        let at = format!("mineral_bonus {i}");
        match features.defs().iter().find(|f| f.num == b.feature) {
            None => problems.dangling("rules.ron", &at, "feature", "feature", b.feature),
            Some(f) if f.kind != FeatureKind::Mineral => {
                problems.conflict("rules.ron", &at, "the feature is not a mineral");
            }
            Some(_) => {}
        }
        if b.one_in.len() != levels {
            problems.out_of_range(
                "rules.ron",
                &at,
                "one_in",
                b.one_in.len(),
                "one number for each level of the mineral setting",
            );
        }
    }
    if let Some(ore) = &config.ore_blocks {
        for (field, n) in [("wild_game", ore.wild_game), ("nightshade", ore.nightshade)] {
            if !features.defs().iter().any(|f| f.num == n) {
                problems.dangling("rules.ron", "ore_blocks", field, "feature", n);
            }
        }
        if ore.rolls.len() != 2 || ore.rolls.iter().any(|r| r.len() != levels) {
            problems.out_of_range(
                "rules.ron",
                "ore_blocks",
                "rolls",
                ore.rolls.len(),
                "a row for each plane with a number for each level of the mineral setting",
            );
        }
        for (field, list) in [("grassland", &ore.grassland), ("bare", &ore.bare)] {
            if list.iter().map(|&(_, w)| w).sum::<u32>() == 0 {
                problems.out_of_range("rules.ron", "ore_blocks", field, 0, "a weight above 0");
            }
        }
    }
    problems.into_result(())
}

fn cascade_spell_library(settings: &mut SettingsDef, rules: &crate::rules::Rules) {
    let library = &mut settings.spell_library;
    let on = |s: &crate::rules::SpellId| !rules.spells.off_nums().any(|n| n == s.num());
    library.always_known.retain(on);
    library.arcane_closed.retain(on);
    library
        .retort_known
        .retain(|r, _| !rules.retorts.off_nums().any(|n| n == r.num()));
    for spells in library.retort_known.values_mut() {
        spells.retain(on);
    }
    library.ai_main_realm_known.retain(|_, s| on(s));
    library.ai_main_realm_researchable.retain(|_, s| on(s));
}

fn check_spell_library(
    settings: &crate::settings::SettingsDef,
    rules: &crate::rules::Rules,
) -> Result<(), ContentError> {
    const F: &str = "rules_settings.ron";
    let library = &settings.spell_library;
    let mut problems = Issues::new();
    let mut caps = vec![("spell_library".to_string(), library.arcane_candidate_cap)];
    for d in 0..settings.levels.len() as u8 {
        let level = crate::settings::GameSettings::for_difficulty(settings, d);
        caps.push((format!("level {d}"), level.rules.arcane_candidate_cap));
    }
    for set in &settings.setting_sets {
        let made = set.settings(settings, settings.new_game.difficulty);
        caps.push((
            format!("setting set {:?}", set.id),
            made.rules.arcane_candidate_cap,
        ));
    }
    for (at, cap) in caps {
        if let Some(p) = crate::settings::arcane_cap_problem(cap, rules, F, &at) {
            problems.push(p);
        }
    }
    let spells = library
        .always_known
        .iter()
        .chain(library.retort_known.values().flatten())
        .chain(&library.arcane_closed)
        .chain(library.ai_main_realm_known.values())
        .chain(library.ai_main_realm_researchable.values());
    for spell in spells {
        if rules.spells.try_get(*spell).is_none() {
            problems.dangling(F, "spell_library", "spells", "spell", spell.num());
        }
    }
    for retort in library.retort_known.keys() {
        if rules.retorts.try_get(*retort).is_none() {
            problems.dangling(F, "spell_library", "retort_known", "retort", retort.num());
        }
    }
    problems.into_result(())
}

pub fn load_settings(dirs: &[&Path]) -> Result<SettingsDef, ContentError> {
    if !dirs
        .iter()
        .any(|d| rules::is_there(&d.join("rules_settings.ron")))
    {
        return Err(ContentError::new(vec![ContentIssue::new(
            "rules_settings.ron",
            "",
            IssueKind::Missing,
        )
        .with(["the file"])]));
    }
    let text = patch::read_record(
        dirs,
        "rules_settings.ron",
        |t| {
            crate::settings::collecting_gaps(|| ron::from_str::<SettingsDef>(t))
                .0
                .map(|_| ())
        },
        ContentError::parse,
    )?;
    let (read, gaps) = crate::settings::collecting_gaps(|| ron::from_str::<SettingsDef>(&text));
    let mut settings = read.map_err(|e| ContentError::parse("rules_settings.ron", &text, &e))?;
    if !gaps.is_empty() {
        return Err(ContentError::new(
            gaps.into_iter()
                .map(|name| {
                    ContentIssue::new("rules_settings.ron", name, IssueKind::Missing).with([name])
                })
                .collect(),
        ));
    }
    let unknown = unknown_keys(&text, &settings);
    if !unknown.is_empty() {
        return Err(ContentError::new(
            unknown
                .into_iter()
                .map(|k| {
                    ContentIssue::new("rules_settings.ron", k.clone(), IssueKind::UnknownKey)
                        .with([k])
                })
                .collect(),
        ));
    }
    settings.place_score_options();
    let problems = settings.validate();
    if problems.is_empty() {
        Ok(settings)
    } else {
        Err(ContentError::new(problems))
    }
}

fn unknown_keys<T: serde::Serialize>(text: &str, read: &T) -> Vec<String> {
    use ron::Value;
    let (Ok(file), Ok(written)) = (
        ron::from_str::<Value>(text),
        ron::to_string(read)
            .map_err(|_| ())
            .and_then(|t| ron::from_str::<Value>(&t).map_err(|_| ())),
    ) else {
        return Vec::new();
    };
    fn walk(file: &Value, kept: &Value, path: &str, out: &mut Vec<String>) {
        match (file, kept) {
            (Value::Map(f), Value::Map(k)) => {
                for (key, value) in f.iter() {
                    let name = match key {
                        Value::String(s) => s.clone(),
                        other => format!("{other:?}"),
                    };
                    let at = if path.is_empty() {
                        name
                    } else {
                        format!("{path}.{name}")
                    };
                    match k.iter().find(|(name, _)| *name == key) {
                        Some((_, kept)) => walk(value, kept, &at, out),
                        None => out.push(at),
                    }
                }
            }
            (Value::Seq(f), Value::Seq(k)) => {
                for (i, (f, k)) in f.iter().zip(k).enumerate() {
                    walk(f, k, &format!("{path}[{i}]"), out);
                }
            }
            (Value::Option(Some(f)), Value::Option(Some(k))) => walk(f, k, path, out),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(&file, &written, "", &mut out);
    out
}
