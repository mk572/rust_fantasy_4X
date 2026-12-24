//! Where `f4x-extract art` puts each picture under `assets-local/`.

use std::collections::{BTreeMap, HashMap};

use crate::spell_art::{self, SpellArt};
use crate::unit_art::UnitArt;
use crate::wizard_art::WizardArt;

const TABLE: &str = include_str!("../screens.tsv");
const UNUSED: &str = include_str!("../unused.tsv");
pub const UNUSED_FOLDER: &str = "../assets-unused";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub lbx: String,
    pub first: usize,
    pub last: usize,
    pub screen: String,
    pub label: Option<String>,
}

pub fn placement(rules: &[Rule], lbx: &str, entry: usize) -> Option<String> {
    let rule = rules
        .iter()
        .find(|r| r.lbx == lbx && (r.first..=r.last).contains(&entry))?;
    let name = match (&rule.label, rule.first == rule.last) {
        (Some(label), true) => label.clone(),
        _ => format!("{lbx}_{entry:03}"),
    };
    Some(format!("{}/{name}", rule.screen))
}

const SPECIAL2_FIRST_ICON: usize = 111;
const ABILITY_ICONS_IN_SPECIAL2: usize = 34;

pub struct Placer {
    rules: Vec<Rule>,
    types: HashMap<usize, String>,
    portraits: HashMap<usize, String>,
    map_sprites: HashMap<usize, String>,
    spells: BTreeMap<(String, usize), String>,
    wizards: HashMap<(String, usize), String>,
    unused: Vec<(String, usize)>,
}

impl Placer {
    pub fn new(
        rules: Vec<Rule>,
        units: &[UnitArt],
        spell_art: &SpellArt,
        wizards: &[WizardArt],
    ) -> Self {
        let mut types = HashMap::new();
        let mut portraits = HashMap::new();
        for u in units {
            if let Some((lbx, entry)) = &u.art {
                match lbx.as_str() {
                    "units1" => types.insert(*entry, u.folder.clone()),
                    "units2" => types.insert(120 + entry, u.folder.clone()),
                    _ => None,
                };
            }
            if let Some(p) = u.portrait {
                portraits.insert(p, u.folder.clone());
            }
        }
        let mut wizard_files = HashMap::new();
        for w in wizards {
            for (lbx, entry, name) in w.pictures.files() {
                wizard_files.insert(
                    (lbx.to_string(), entry),
                    format!("art/wizards/{}/{name}", w.folder),
                );
            }
        }
        let map_sprites = crate::map_art::catalog_names()
            .into_iter()
            .map(|(name, entry)| (entry, name))
            .collect();
        Self {
            rules,
            types,
            portraits,
            map_sprites,
            spells: spell_art.folders(),
            wizards: wizard_files,
            unused: unused().unwrap_or_default(),
        }
    }

    pub fn is_unused(&self, lbx: &str, entry: usize) -> bool {
        self.unused.iter().any(|(l, e)| l == lbx && *e == entry)
    }

    pub fn place(&self, lbx: &str, entry: usize) -> Option<String> {
        let place = self.place_used(lbx, entry);
        if self.unused.iter().any(|(l, e)| l == lbx && *e == entry) {
            let place = place.unwrap_or_else(|| format!("art/{lbx}/{entry:03}"));
            return Some(format!("{UNUSED_FOLDER}/{place}"));
        }
        place
    }

    fn place_used(&self, lbx: &str, entry: usize) -> Option<String> {
        if lbx == "spells" {
            return Some(format!("art/spells/{}/{lbx}_{entry:03}", spell_art::BOOK));
        }
        if lbx == "itemisc" {
            return Some(format!("art/items/itemisc_{entry:03}"));
        }
        if lbx == "monster" {
            return Some(format!("screens/wizlab/summon_figure_{entry:03}"));
        }
        match lbx {
            "special" => return Some(format!("screens/unit_statistics/ability_{entry:03}")),
            "special2" if entry < ABILITY_ICONS_IN_SPECIAL2 => {
                return Some(format!(
                    "screens/unit_statistics/ability_{:03}",
                    entry + SPECIAL2_FIRST_ICON
                ));
            }
            _ => {}
        }
        if let Some(folder) = self.spells.get(&(lbx.to_string(), entry)) {
            return Some(format!("art/spells/{folder}/{lbx}_{entry:03}"));
        }
        if let Some(place) = self.wizards.get(&(lbx.to_string(), entry)) {
            return Some(place.clone());
        }
        if let Some(place) = placement(&self.rules, lbx, entry) {
            return Some(format!("screens/{place}"));
        }
        let terrain = match lbx {
            "cmbgrass" | "cmbgrasc" => Some("grassland"),
            "cmbdesrt" | "cmbdesrc" | "desert" => Some("desert"),
            "cmbmount" | "cmbmounc" => Some("mountains"),
            "cmbtundr" | "cmbtundc" | "tundra" => Some("tundra"),
            _ => None,
        };
        if let Some(terrain) = terrain {
            return Some(format!("art/battle/tiles/{terrain}/{lbx}_{entry:03}"));
        }
        let unit = |ty: usize, name: String| {
            self.types
                .get(&ty)
                .map(|id| format!("art/units/{id}/{name}"))
        };
        match lbx {
            "units1" => unit(entry, "picture".into()),
            "units2" => unit(120 + entry, "picture".into()),
            "mapback" => self
                .map_sprites
                .get(&entry)
                .map(|name| format!("art/map/{}/{name}", crate::map_art::folder(name))),
            "portrait" => self
                .portraits
                .get(&entry)
                .map(|id| format!("art/units/{id}/portrait")),
            _ => {
                let n: usize = lbx
                    .strip_prefix("figures")
                    .or_else(|| lbx.strip_prefix("figure"))?
                    .parse()
                    .ok()?;
                unit((n - 1) * 15 + entry / 8, format!("figure_{}", entry % 8))
            }
        }
    }
}

pub fn parse(text: &str) -> Result<Vec<Rule>, String> {
    let mut rules = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        let bad = |what: &str| format!("screens.tsv line {}: {what}", n + 1);
        if f.len() < 4 {
            return Err(bad("needs lbx, first, last and screen"));
        }
        let first: usize = f[1].parse().map_err(|_| bad("first is not a number"))?;
        let last: usize = f[2].parse().map_err(|_| bad("last is not a number"))?;
        if first > last {
            return Err(bad("first is after last"));
        }
        rules.push(Rule {
            lbx: f[0].to_string(),
            first,
            last,
            screen: f[3].to_string(),
            label: f.get(4).filter(|l| !l.is_empty()).map(|l| l.to_string()),
        });
    }
    Ok(rules)
}

pub fn unused() -> Result<Vec<(String, usize)>, String> {
    let mut list = Vec::new();
    for (n, line) in UNUSED.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        let bad = |what: &str| format!("unused.tsv line {}: {what}", n + 1);
        let number = |i: usize| {
            f.get(i)
                .and_then(|v| v.parse::<usize>().ok())
                .ok_or_else(|| bad("needs lbx, first and last"))
        };
        let (first, last) = (number(1)?, number(2)?);
        list.extend((first..=last).map(|e| (f[0].to_string(), e)));
    }
    Ok(list)
}

pub fn rules() -> Result<Vec<Rule>, String> {
    parse(TABLE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TestResult;

    #[test]
    fn unit_art_goes_to_the_units_folder() -> TestResult {
        let units = [
            UnitArt {
                num: 0, /* dwarf */
                folder: "dwarf".into(),
                art: Some(("units1".into(), 0)),
                portrait: Some(10),
            },
            UnitArt {
                num: 1,
                folder: "djinn".into(),
                art: Some(("units2".into(), 75)),
                portrait: None,
            },
        ];
        let p = Placer::new(rules()?, &units, &SpellArt::default(), &[]);
        assert_eq!(
            p.place("units1", 0).as_deref(),
            Some("art/units/dwarf/picture")
        );
        assert_eq!(
            p.place("portrait", 10).as_deref(),
            Some("art/units/dwarf/portrait")
        );
        assert_eq!(
            p.place("units2", 75).as_deref(),
            Some("art/units/djinn/picture")
        );
        assert_eq!(
            p.place("figures1", 3).as_deref(),
            Some("art/units/dwarf/figure_3")
        );
        assert_eq!(p.place("figures1", 8), None);
        assert_eq!(
            p.place("main", 8).as_deref(),
            Some("../assets-unused/screens/main_screen/button_done")
        );
        assert_eq!(
            p.place("main", 24).as_deref(),
            Some("screens/main_screen/main_024")
        );
        assert_eq!(p.place("terrain", 0), None);
        assert_eq!(
            p.place("mapback", 71).as_deref(),
            Some("art/map/locations/site_cave")
        );
        assert_eq!(
            p.place("mapback", 78).as_deref(),
            Some("art/map/overlays/resources/mineral_coal")
        );
        assert_eq!(p.place("mapback", 150), None);
        assert_eq!(
            p.place("citywall", 3).as_deref(),
            Some("screens/combat/walls/citywall_003")
        );
        assert_eq!(
            p.place("cityscap", 5).as_deref(),
            Some("screens/city_screen/cityscape/cityscap_005")
        );
        assert_eq!(
            p.place("compix", 4).as_deref(),
            Some("../assets-unused/screens/combat/interface/button_auto")
        );
        assert_eq!(
            p.place("cmbdesrc", 7).as_deref(),
            Some("art/battle/tiles/desert/cmbdesrc_007")
        );
        assert_eq!(
            p.place("tundra", 50).as_deref(),
            Some("../assets-unused/art/battle/tiles/tundra/tundra_050")
        );
        assert_eq!(
            p.place("cmbtwall", 1).as_deref(),
            Some("../assets-unused/screens/combat/cmbtwall_unknown/cmbtwall_001")
        );
        Ok(())
    }

    #[test]
    fn the_unused_table_names_pictures_the_screens_table_places() -> TestResult {
        let p = Placer::new(rules()?, &[], &SpellArt::default(), &[]);
        let list = unused()?;
        assert!(!list.is_empty());
        for (lbx, entry) in list {
            let place = p.place(&lbx, entry).unwrap_or_default();
            assert!(
                place.starts_with("../assets-unused/"),
                "{lbx} {entry}: {place}"
            );
        }
        Ok(())
    }

    #[test]
    fn spell_art_goes_to_the_spell_folder_or_the_shared_one() -> TestResult {
        let art = crate::spell_art::parse_spell_art(
            r#"(
                shared: [(lbx: "specfx", entry: 49, role: Sparkle)],
                spells: {
                    1: (folder: "fire_bolt", pictures: [(lbx: "cmbtfx", entry: 0, role: Cast)]),
                    2: (folder: "petrify", pictures: [(lbx: "specfx", entry: 12, role: Cast)]),
                    3: (folder: "call_the_void", pictures: [(lbx: "specfx", entry: 12, role: Cast)]),
                },
            )"#,
        )?;
        let p = Placer::new(rules()?, &[], &art, &[]);
        assert_eq!(
            p.place("cmbtfx", 0).as_deref(),
            Some("art/spells/fire_bolt/cmbtfx_000")
        );
        assert_eq!(
            p.place("specfx", 12).as_deref(),
            Some("art/spells/_shared/specfx_012")
        );
        assert_eq!(
            p.place("specfx", 49).as_deref(),
            Some("art/spells/_shared/specfx_049")
        );
        assert_eq!(
            p.place("spells", 3).as_deref(),
            Some("art/spells/_book/spells_003")
        );
        assert_eq!(p.place("specfx", 100), None);
        Ok(())
    }

    #[test]
    fn the_summoned_creatures_pictures_go_to_the_summoning_folder() -> TestResult {
        let p = Placer::new(
            rules()?,
            &[],
            &crate::spell_art::parse_spell_art("(shared: [], spells: {})")?,
            &[],
        );
        assert_eq!(
            p.place("itemisc", 25).as_deref(),
            Some("art/items/itemisc_025")
        );
        assert_eq!(
            p.place("monster", 10).as_deref(),
            Some("screens/wizlab/summon_figure_010")
        );
        Ok(())
    }

    #[test]
    fn the_ability_icons_of_both_special_files_share_one_folder() -> TestResult {
        let p = Placer::new(
            rules()?,
            &[],
            &crate::spell_art::parse_spell_art("(shared: [], spells: {})")?,
            &[],
        );
        assert_eq!(
            p.place("special", 5).as_deref(),
            Some("screens/unit_statistics/ability_005")
        );
        assert_eq!(
            p.place("special2", 0).as_deref(),
            Some("screens/unit_statistics/ability_111")
        );
        assert_eq!(
            p.place("special2", 33).as_deref(),
            Some("screens/unit_statistics/ability_144")
        );
        assert_eq!(p.place("special2", 34), None);
        Ok(())
    }

    #[test]
    fn no_spell_picture_is_also_claimed_by_a_screen() -> TestResult {
        let art = crate::spell_art::shipped()?;
        let rules = rules()?;
        for (lbx, entry) in art.folders().keys() {
            assert_eq!(
                placement(&rules, lbx, *entry),
                None,
                "{lbx} {entry} is in screens.tsv and in spell_art.ron"
            );
        }
        Ok(())
    }

    #[test]
    fn the_table_parses_and_no_entry_is_claimed_twice() -> TestResult {
        let rules = rules()?;
        assert!(rules.len() > 50);
        for (i, a) in rules.iter().enumerate() {
            assert!(
                a.screen
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c == '_' || c == '/'),
                "{a:?}"
            );
            for b in &rules[i + 1..] {
                let overlap = a.lbx == b.lbx && a.first <= b.last && b.first <= a.last;
                assert!(!overlap, "{a:?} overlaps {b:?}");
            }
        }
        Ok(())
    }

    #[test]
    fn a_labelled_single_entry_is_named_and_a_range_numbered() -> TestResult {
        let rules = rules()?;
        assert_eq!(
            placement(&rules, "main", 8).as_deref(),
            Some("main_screen/button_done")
        );
        assert_eq!(
            placement(&rules, "main", 16).as_deref(),
            Some("main_screen/main_016")
        );
        assert_eq!(
            placement(&rules, "main", 45).as_deref(),
            Some("road_build/background")
        );
        assert_eq!(
            placement(&rules, "backgrnd", 24).as_deref(),
            Some("shared/button_red")
        );
        assert_eq!(placement(&rules, "backgrnd", 100), None);
        assert_eq!(placement(&rules, "load", 8), None);
        assert_eq!(
            placement(&rules, "armylist", 1).as_deref(),
            Some("city_list/button_up")
        );
        assert_eq!(
            placement(&rules, "load", 4).as_deref(),
            Some("load_save/button_ok")
        );
        assert_eq!(placement(&rules, "terrain", 0), None);
        Ok(())
    }

    #[test]
    fn bad_rows_are_refused() -> TestResult {
        assert!(parse("main\t1\n").is_err());
        assert!(parse("main\t9\t1\tx\n").is_err());
        assert!(parse("main\ta\t1\tx\n").is_err());
        Ok(())
    }

    #[test]
    fn a_wizards_mirror_face_and_fade_in_go_to_its_folder_and_the_finished_gems_are_unused(
    ) -> TestResult {
        let wizards = crate::wizard_art::parse_wizard_art(
            r#"[(num: 0, folder: "merlin", pictures: (mirror: 0, face: 18, appear: 38)), (num: 1, folder: "raven", pictures: (mirror: 1, face: 19, appear: 39))]"#,
        )?;
        let p = Placer::new(rules()?, &[], &SpellArt::default(), &wizards);
        assert_eq!(
            p.place("moodwiz", 1).as_deref(),
            Some("art/wizards/raven/mirror")
        );
        assert_eq!(
            p.place("magic", 18).as_deref(),
            Some("art/wizards/merlin/face")
        );
        assert_eq!(
            p.place("diplomac", 39).as_deref(),
            Some("art/wizards/raven/appear")
        );
        assert_eq!(
            p.place("diplomac", 2).as_deref(),
            Some("screens/diplomacy/icons/diplomac_002")
        );
        assert_eq!(
            p.place("magic", 60).as_deref(),
            Some("screens/diplomacy/icons/magic_060")
        );
        assert!(p.is_unused("lilwiz", 3) && p.is_unused("lilwiz", 107));
        assert_eq!(
            p.place("lilwiz", 3).as_deref(),
            Some("../assets-unused/art/lilwiz/003")
        );
        assert_eq!(
            p.place("magic", 3).as_deref(),
            Some("../assets-unused/art/magic/003")
        );
        assert!(!p.is_unused("magic", 18));
        Ok(())
    }

    #[test]
    fn every_picture_of_a_wizard_goes_to_its_folder() -> TestResult {
        let wizards = crate::wizard_art::parse_wizard_art(
            r#"[(num: 0, folder: "merlin", pictures: (portrait: 0, lab: 0, talk: 24, sphere: 0, sphere_figure: 14, stand: 0, pieces: 18, seize: 33, hands: 17))]"#,
        )?;
        let p = Placer::new(rules()?, &[], &SpellArt::default(), &wizards);
        let place = |lbx, entry| p.place(lbx, entry);
        assert_eq!(
            place("wizards", 0).as_deref(),
            Some("art/wizards/merlin/portrait")
        );
        assert_eq!(
            place("wizlab", 0).as_deref(),
            Some("art/wizards/merlin/lab")
        );
        assert_eq!(
            place("diplomac", 24).as_deref(),
            Some("art/wizards/merlin/talk")
        );
        assert_eq!(
            place("spellose", 0).as_deref(),
            Some("art/wizards/merlin/sphere")
        );
        assert_eq!(
            place("conquest", 0).as_deref(),
            Some("art/wizards/merlin/stand")
        );
        assert_eq!(place("win", 17).as_deref(), Some("screens/win/win_017"));
        Ok(())
    }

    #[test]
    fn a_wizards_pictures_win_over_a_screens_catch_all_rule() -> TestResult {
        let wizards = crate::wizard_art::shipped()?;
        let p = Placer::new(rules()?, &[], &SpellArt::default(), &wizards);
        for w in &wizards {
            for (lbx, entry, name) in w.pictures.files() {
                assert_eq!(
                    p.place(lbx, entry),
                    Some(format!("art/wizards/{}/{name}", w.folder)),
                    "{lbx} {entry}"
                );
            }
        }
        Ok(())
    }
}
