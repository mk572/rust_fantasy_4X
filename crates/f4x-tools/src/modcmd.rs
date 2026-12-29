//! Tools for mod makers: `validate` and `mod new` (`docs/modding.md`).

use f4x_ai::setting::Layer;
use std::path::{Path, PathBuf};

use f4x_def::modding::{untested, ModList, Part, GAME_VERSION, MANIFEST};

pub fn parse_validate(args: &[String]) -> Result<(Option<String>, Vec<PathBuf>, bool), String> {
    let mut content = None;
    let mut mods = Vec::new();
    let mut anyway = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--mod" {
            let dir = it.next().ok_or("--mod needs a folder")?;
            mods.push(PathBuf::from(dir));
        } else if a == "--mods-anyway" {
            anyway = true;
        } else if content.is_none() && !a.starts_with("--") {
            content = Some(a.clone());
        } else {
            return Err(format!("validate: unexpected argument {a:?}"));
        }
    }
    Ok((content, mods, anyway))
}

/// The game's content with a folder over it: a mod's `content/` (the AI's settings of the mod count too), or a folder of
/// changed files, the AI's among them.
pub fn content_with(dir: &Path) -> Result<f4x_def::content::Content, f4x_def::issue::ContentError> {
    f4x_ai::setting::load_game(&[dir, Path::new(f4x_def::SHIPPED_CONTENT)], &ai_layers(dir))
}

/// Where the AI's settings of a content folder are, the first on top.
pub fn ai_layers(content: &Path) -> Vec<Layer> {
    let of_mod = content.parent().and_then(Path::file_name);
    match of_mod.filter(|_| content.ends_with("content")) {
        Some(id) => {
            let brought = content.with_file_name("ai");
            let brought = if brought.is_dir() { &brought } else { content };
            vec![
                Layer::folder(brought),
                Layer::Own(id.to_string_lossy().into_owned()),
            ]
        }
        None => vec![Layer::folder(content)],
    }
}

pub fn validate_mods(
    content: Option<&str>,
    mods: &[PathBuf],
    anyway: bool,
) -> Result<String, String> {
    let accepted = if anyway { untested(mods) } else { Vec::new() };
    let list = ModList::load_accepting(mods, GAME_VERSION, &accepted).map_err(|e| e.to_string())?;
    let base = content.map_or_else(|| PathBuf::from(f4x_def::SHIPPED_CONTENT), PathBuf::from);
    let layers = list.layers(Part::Content);
    let dirs: Vec<&Path> = layers
        .iter()
        .map(PathBuf::as_path)
        .chain([base.as_path()])
        .collect();
    let c = f4x_ai::setting::load_game(&dirs, &f4x_ai::setting::layers(&list))
        .map_err(|e| e.to_string())?;
    let mut out = String::new();
    for m in list.mods() {
        out.push_str(&format!("mod {} {}: ok\n", m.id(), m.version));
    }
    let r = &c.rules;
    out.push_str(&format!(
        "content: ok ({} races, {} units, {} abilities, {} buildings, {} spells, {} items)\n",
        r.races.len(),
        r.units.len(),
        r.abilities.len(),
        r.buildings.len(),
        r.spells.len(),
        r.items.len()
    ));
    for n in &c.notes {
        let who = |path: &str| {
            list.owner_of(path)
                .map_or_else(|| "the game".to_string(), |m| m.id().to_string())
        };
        out.push_str(&format!(
            "note: {} {} is set by {} and by {}, which wins\n",
            n.file,
            n.at,
            who(&n.earlier),
            who(&n.later)
        ));
    }
    Ok(out)
}

pub fn hooks() -> String {
    use f4x_core::hook::CUSTOM_HOOKS;
    let mut out = String::new();
    for h in CUSTOM_HOOKS {
        let args = match (h.args.is_empty(), h.several) {
            (true, _) => "no arguments".to_string(),
            (false, true) => format!("one or more of: {}", h.args.join(", ")),
            (false, false) => format!("one of: {}", h.args.join(", ")),
        };
        let number = if h.number { ", then a number" } else { "" };
        out.push_str(&format!("{}: {args}{number}\n", h.name));
    }
    out
}

pub fn new_mod(root: &Path, id: &str) -> Result<PathBuf, String> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err(format!(
            "mod new: the id {id:?} must be letters a to z, digits and _"
        ));
    }
    let dir = root.join(id);
    if dir.exists() {
        return Err(format!("mod new: {} is there already", dir.display()));
    }
    std::fs::create_dir_all(dir.join("content")).map_err(|e| format!("{}: {e}", dir.display()))?;
    let manifest = format!(
        "(\n    id: \"{id}\",\n    name: \"{id}\",\n    version: \"0.1.0\",\n    game: \">={GAME_VERSION}\",\n    author: \"\",\n    description: \"\",\n)\n"
    );
    let path = dir.join(MANIFEST);
    std::fs::write(&path, manifest).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::{TestDir, TestResult};

    fn shipped_mod(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../mods")
            .join(name)
    }

    #[test]
    fn the_arguments_are_a_content_folder_and_mods_in_order() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let (content, mods, _) =
            parse_validate(&args(&["c", "--mod", "a", "--mod", "b"])).expect("ok");
        assert_eq!(content.as_deref(), Some("c"));
        assert_eq!(mods, [PathBuf::from("a"), PathBuf::from("b")]);
        assert!(parse_validate(&args(&["--mod"])).is_err());
        assert!(parse_validate(&args(&["--what"])).is_err());
        assert_eq!(parse_validate(&[]), Ok((None, Vec::new(), false)));
    }

    #[test]
    fn the_shipped_mods_validate_together_over_the_shipped_content() -> TestResult {
        let base = f4x_def::testdir::shipped_dir();
        let mods = [
            shipped_mod("half_upkeep"),
            shipped_mod("cavalry_halberdier_abilities"),
        ];
        let said = validate_mods(base.to_str(), &mods, true)?;
        assert!(said.contains("mod half_upkeep"), "{said}");
        assert!(said.contains("content: ok"), "{said}");
        Ok(())
    }

    #[test]
    fn a_mod_with_problems_is_refused_with_all_of_them() -> TestResult {
        let root = TestDir::new("tools_mod_bad");
        let dir = new_mod(root.as_ref(), "bad")?;
        std::fs::write(
            dir.join("content").join("units.ron"),
            "(change: [(id: \"no_such_unit\")])",
        )?;
        std::fs::write(dir.join(MANIFEST), "(id:")?;
        let base = f4x_def::testdir::shipped_dir();
        assert!(validate_mods(base.to_str(), &[dir], false).is_err());
        Ok(())
    }

    #[test]
    fn the_hooks_are_listed_with_their_arguments() {
        let said = hooks();
        assert_eq!(said.lines().count(), f4x_core::hook::CUSTOM_HOOKS.len());
        assert!(said.lines().all(|l| l.contains(": ")), "{said}");
    }

    #[test]
    fn a_new_mod_has_a_manifest_that_loads_and_an_id_is_never_taken_twice() -> TestResult {
        let root = TestDir::new("tools_mod_new");
        let dir = new_mod(root.as_ref(), "my_mod_2")?;
        let base = f4x_def::testdir::shipped_dir();
        let said = validate_mods(base.to_str(), &[dir], false)?;
        assert!(said.contains("mod my_mod_2 0.1.0: ok"), "{said}");
        assert!(new_mod(root.as_ref(), "my_mod_2").is_err(), "it is there");
        for bad in ["", "My", "a-b", "a b", "../x"] {
            assert!(new_mod(root.as_ref(), bad).is_err(), "{bad}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod reference_tests {
    use super::*;

    #[test]
    fn the_modders_reference_lists_the_hooks_as_the_code_does() {
        let doc = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../docs/modding-reference.md"),
        )
        .expect("the reference");
        assert!(
            doc.contains(&hooks()),
            "docs/modding-reference.md lists other hooks than f4x-tools mod hooks prints"
        );
    }
}
