//! `f4x-tools spell-values --from SAVE...`: every overland spell as each AI wizard of a saved game
//! weighs it now (task 879): its kind for the AI, whether the wizard knows it, the score the AI
//! ranks it by (its value over its lifetime mana, times the wizard's affinity) and that lifetime
//! mana. One tab-separated line a spell and wizard, for the table of `docs/overland-spell-ai.md`.
//!
//! Tests: none; it prints what `f4x_ai::spell_weights` returns.

use std::path::PathBuf;

use f4x_core::player::PlayerId;

pub const USAGE: &str = "usage: f4x-tools spell-values --from SAVE [--from SAVE ...]";

/// Print the weights of every wizard of each save.
pub fn run(args: &[String]) -> Result<(), String> {
    let mut saves: Vec<PathBuf> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--from" => saves.push(it.next().ok_or("--from needs a value")?.into()),
            other => return Err(format!("unknown option {other:?}\n{USAGE}")),
        }
    }
    if saves.is_empty() {
        return Err(USAGE.to_string());
    }
    println!("save\tplayer\tspell\tid\tkind\tknown\tscore\tlifetime_mana\tvalue");
    for path in saves {
        let content =
            f4x_def::load::load_content_layers(&[std::path::Path::new(f4x_def::SHIPPED_CONTENT)])
                .map_err(|e| e.to_string())?;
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
