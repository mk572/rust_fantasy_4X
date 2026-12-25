//! `f4x-tools spell-values`: how each AI wizard of a save weighs every overland spell
//! (`docs/ai-design.md` 14).

use std::path::PathBuf;

use f4x_core::player::PlayerId;

pub const USAGE: &str =
    "usage: f4x-tools spell-values [--rules NAME] --from SAVE [--from SAVE ...]";

pub fn run(args: &[String]) -> Result<(), String> {
    let mut saves: Vec<PathBuf> = Vec::new();
    let mut options = crate::soak::Options::parse(&[], USAGE)?;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--from" => saves.push(it.next().ok_or("--from needs a value")?.into()),
            "--rules" => options.rules = it.next().ok_or("--rules needs a value")?.clone(),
            other => return Err(format!("unknown option {other:?}\n{USAGE}")),
        }
    }
    if saves.is_empty() {
        return Err(USAGE.to_string());
    }
    println!("save\tplayer\tspell\tid\tkind\tknown\tscore\tlifetime_mana\tvalue");
    for path in saves {
        let content = options.load_content()?;
        let world =
            f4x_master::load_game(&path, content, f4x_core::world::save::ContentCheck::Strict)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .game;
        let players: Vec<PlayerId> = world
            .player_ids()
            .into_iter()
            .filter(|&p| world.is_wizard(p) && world.player(p).is_some_and(|x| !x.is_defeated()))
            .collect();
        for p in players {
            for w in f4x_ai::spell_weights(&f4x_core::player::view::PlayerView::new(&world, p)) {
                let def = world.content().rules.spells.get(w.spell);
                println!(
                    "{}\t{}\t{}\t{}\t{}\t{}\t{:.5}\t{:.0}\t{:.3}",
                    path.display(),
                    p.0,
                    def.num,
                    def.id,
                    w.kind,
                    w.known,
                    w.score,
                    w.lifetime_mana,
                    w.score * w.lifetime_mana,
                );
            }
        }
    }
    Ok(())
}
