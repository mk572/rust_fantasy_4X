//! The message of a random event: the client composes it from the game's sentences
//! (`text/<lang>/message/event_texts.ron`) and the notice the game sends.
//! A count of nothing reads "no", the people lost are given in thousands, and the plural ending
//! is dropped for exactly one.

use std::path::Path;

use crate::names::Names;
use crate::text::{Args, Texts};
use f4x_core::world_event::EventNotice;

/// One sentence of `event_texts.ron`: the event, its voice (see [`Voice`](f4x_core::world_event::Voice))
/// and the text with `{city}`, `{size}`, `{player}`, `{number}`, `{ore}`, `{item}`, `{units}`,
/// `{people}`, `{buildings}` and the plural endings `{units_s}` and `{buildings_s}`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct EventText {
    pub event: u32,
    pub voice: u32,
    pub text: String,
}

/// The event sentences (`event_texts.ron`) of a folder. A folder without
/// them yields none, and the events are told without words.
pub fn load(dir: &Path) -> Result<Vec<EventText>, String> {
    let path = dir.join("event_texts.ron");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    ron::from_str(&text).map_err(|e| format!("event_texts.ron: {e}"))
}

/// The event sentences of the text layers, the winner first (the mods', then the game's): each
/// layer's `text/<lang>/message/event_texts.ron` is read, the player's language where some layer has
/// it, else English. A sentence of a higher layer replaces the one with the same `(event, voice)`, a
/// new one is added after the others.
pub fn load_layers(layers: &[&Path], lang: &str) -> Result<Vec<EventText>, String> {
    let file = |code: &str, dir: &Path| dir.join("text").join(code).join("message");
    let code = [lang, "en"]
        .into_iter()
        .find(|c| {
            layers
                .iter()
                .any(|d| file(c, d).join("event_texts.ron").exists())
        })
        .unwrap_or("en");
    let mut out: Vec<EventText> = Vec::new();
    for dir in layers.iter().rev() {
        for t in load(&file(code, dir))? {
            match out
                .iter_mut()
                .find(|o| (o.event, o.voice) == (t.event, t.voice))
            {
                Some(o) => *o = t,
                None => out.push(t),
            }
        }
    }
    Ok(out)
}

/// The words (`name/word.ron`) of the city size classes, outpost to capital.
pub(crate) const CITY_SIZE_WORDS: &[&str] = &[
    "city_size.outpost",
    "city_size.hamlet",
    "city_size.village",
    "city_size.town",
    "city_size.city",
    "city_size.capital",
];

/// The minerals an event can put on the map: the feature number and the word (`name/word.ron`)
/// for it, as in "{ore:a} deposit".
const ORE_WORDS: &[(u16, &str)] = &[
    (11 /* iron_ore */, "ore.iron_ore"),
    (5 /* coal */, "ore.coal"),
    (19 /* silver_ore */, "ore.silver_ore"),
    (10 /* gold_ore */, "ore.gold_ore"),
    (9 /* gem */, "ore.gem"),
    (12 /* mithril_ore */, "ore.mithril_ore"),
    (2 /* adamantium_ore */, "ore.adamantium_ore"),
    (17 /* quork_crystal */, "ore.quork_crystal"),
    (6 /* crysx_crystal */, "ore.crysx_crystal"),
];

/// The message of a notice, if the lines have one for it; `item` is the name of the gift.
pub fn compose(
    lines: &[EventText],
    words: &Texts,
    names: &Names,
    notice: &EventNotice,
    item: &str,
) -> Option<String> {
    let line = lines
        .iter()
        .find(|t| t.event == notice.kind.number() && t.voice == notice.voice as u32)?;
    let count = |n: u32, key: &str| {
        if n == 0 {
            words.get("event.none", &Args::new())
        } else {
            words.get(key, &Args::new().count("n", n as i32))
        }
    };
    let ore = notice
        .ore
        .and_then(|num| ORE_WORDS.iter().find(|&&(n, _)| n == num))
        .map(|&(_, key)| names.word(key))
        .unwrap_or_default();
    let lang = words.language();
    let plural = |n: u32| words.get("event.plural_ending", &Args::new().count("n", n as i32));
    Some(
        line.text
            .replace("{city}", &notice.city_name)
            .replace(
                "{size}",
                &names
                    .word(CITY_SIZE_WORDS[notice.city_size.min(5) as usize])
                    .text,
            )
            .replace("{player}", &notice.player_name)
            .replace("{number}", &notice.number.to_string())
            .replace("{ore:a}", &ore.render_form("a", lang))
            .replace("{ore:A}", &ore.render_form("A", lang))
            .replace("{ore}", &ore.text)
            .replace("{item}", item)
            .replace("{units}", &count(notice.lost_units, "event.number"))
            .replace("{people}", &count(notice.lost_population, "event.thousand"))
            .replace("{buildings}", &count(notice.lost_buildings, "event.number"))
            .replace("{units_s}", &plural(notice.lost_units))
            .replace("{buildings_s}", &plural(notice.lost_buildings)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_core::world_event::{EventKind, Voice};
    use f4x_def::testdir::TestResult;

    /// The words the messages are filled with, as `content/text/en/event.ron` has them.
    fn words() -> Texts {
        let entries: std::collections::HashMap<String, crate::text::Entry> = ron::from_str(
            r#"{
                "event.none": "no",
                "event.number": "{n}",
                "event.thousand": "{n} thousand",
                "event.plural_ending": (count: "n", one: "", other: "s"),
            }"#,
        )
        .expect("value succeeds");
        Texts::new("en", entries, "en", Default::default())
    }

    fn text(event: u32, voice: u32, text: &str) -> EventText {
        EventText {
            event,
            voice,
            text: text.into(),
        }
    }

    #[test]
    fn a_message_fills_in_the_names_and_counts() -> TestResult {
        let texts = [text(
            1,
            0,
            "Hit {city} killing {people} townsfolk and {units} unit{units_s}, destroying {buildings} building{buildings_s}.",
        )];
        let mut n = EventNotice::new(EventKind::GreatMeteor, Voice::Started);
        n.city_name = "Rome".into();
        n.lost_population = 3;
        n.lost_units = 1;
        n.lost_buildings = 0;
        assert_eq!(
            compose(&texts, &words(), crate::test_app::shipped::names(), &n, "")
                .ok_or("compose is missing")?,
            "Hit Rome killing 3 thousand townsfolk and 1 unit, destroying no buildings."
        );
        n.lost_units = 4;
        n.lost_buildings = 1;
        assert_eq!(
            compose(&texts, &words(), crate::test_app::shipped::names(), &n, "")
                .ok_or("compose is missing")?,
            "Hit Rome killing 3 thousand townsfolk and 4 units, destroying 1 building."
        );
        Ok(())
    }

    #[test]
    fn an_ore_takes_the_article_its_word_needs() -> TestResult {
        let texts = [text(
            11,
            0,
            "{ore:A} deposit, and {ore:a} mine, of the {size}.",
        )];
        let mut n = EventNotice::new(EventKind::NewMinerals, Voice::Started);
        n.city_size = 3;
        n.ore = Some(11 /* iron_ore */);
        let names = crate::test_app::shipped::names();
        let say = |n: &EventNotice| compose(&texts, &words(), names, n, "");
        assert_eq!(
            say(&n).ok_or("compose is missing")?,
            "An iron deposit, and an iron mine, of the Town."
        );
        n.ore = Some(5 /* coal */);
        assert_eq!(
            say(&n).ok_or("compose is missing")?,
            "A coal deposit, and a coal mine, of the Town."
        );
        Ok(())
    }

    #[test]
    fn the_message_is_the_one_of_the_events_voice() -> TestResult {
        let texts = [
            text(7, 0, "yours {size} of {city}"),
            text(7, 1, "over in {city}"),
            text(7, 4, "{player}'s"),
        ];
        let mut n = EventNotice::new(EventKind::Plague, Voice::Ended);
        n.city_name = "Oslo".into();
        assert_eq!(
            compose(&texts, &words(), crate::test_app::shipped::names(), &n, "")
                .ok_or("compose is missing")?,
            "over in Oslo"
        );
        n.voice = Voice::Elsewhere;
        n.player_name = "Rjak".into();
        assert_eq!(
            compose(&texts, &words(), crate::test_app::shipped::names(), &n, "")
                .ok_or("compose is missing")?,
            "Rjak's"
        );
        n.voice = Voice::Happened;
        assert_eq!(
            compose(&texts, &words(), crate::test_app::shipped::names(), &n, ""),
            None
        );
        Ok(())
    }

    /// The shipped English sentences give every notice the game can send a message, and use only
    /// the placeholders `compose` fills in.
    #[test]
    fn the_shipped_sentences_cover_every_notice() -> TestResult {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../f4x-lang/content/text/en/message");
        let lines = load(&dir)?;
        assert!(!lines.is_empty(), "the shipped event sentences are missing");
        let known = [
            "city",
            "size",
            "player",
            "number",
            "ore",
            "ore:a",
            "ore:A",
            "item",
            "units",
            "people",
            "buildings",
            "units_s",
            "buildings_s",
        ];
        for kind in EventKind::all() {
            // The voices the game gives each kind: see `world_event::world`.
            let voices: &[Voice] = if kind == EventKind::Disjunction {
                &[Voice::Happened]
            } else if kind.is_world() {
                &[Voice::Happened, Voice::Ended]
            } else if kind.lasts() {
                &[Voice::Started, Voice::Ended, Voice::Elsewhere]
            } else {
                &[Voice::Started, Voice::Elsewhere]
            };
            for &voice in voices {
                let n = lines
                    .iter()
                    .filter(|t| t.event == kind.number() && t.voice == voice as u32)
                    .count();
                assert_eq!(n, 1, "{kind:?} {voice:?}: one sentence expected, found {n}");
            }
        }
        for t in &lines {
            let mut rest = t.text.as_str();
            while let Some(open) = rest.find('{') {
                let close = rest[open..].find('}').ok_or("an unclosed placeholder")? + open;
                let name = &rest[open + 1..close];
                assert!(
                    known.contains(&name),
                    "event {}: unknown {{{name}}}",
                    t.event
                );
                rest = &rest[close + 1..];
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod layer_tests {
    use super::*;
    use f4x_def::testdir::{TestDir, TestResult};

    fn put(dir: &Path, lang: &str, text: &str) -> TestResult {
        let at = dir.join("text").join(lang).join("message");
        std::fs::create_dir_all(&at)?;
        std::fs::write(at.join("event_texts.ron"), text)?;
        Ok(())
    }

    #[test]
    fn a_mods_sentence_replaces_the_one_of_the_same_event_and_voice_and_new_ones_are_added(
    ) -> TestResult {
        let game = TestDir::new("event_game");
        let own = TestDir::new("event_mod");
        put(
            game.as_ref(),
            "en",
            "[(event: 1, voice: 0, text: \"a\"), (event: 2, voice: 0, text: \"b\")]",
        )?;
        put(
            own.as_ref(),
            "en",
            "[(event: 2, voice: 0, text: \"mine\"), (event: 3, voice: 1, text: \"new\")]",
        )?;
        let layers = [own.as_ref(), game.as_ref()];
        let got = load_layers(&layers, "en")?;
        let texts: Vec<_> = got.iter().map(|t| (t.event, t.text.as_str())).collect();
        assert_eq!(texts, [(1, "a"), (2, "mine"), (3, "new")]);
        // A language no layer has the file for falls back to English; one a mod has wins alone.
        assert_eq!(load_layers(&layers, "xx")?, got);
        put(own.as_ref(), "xx", "[(event: 9, voice: 0, text: \"x\")]")?;
        assert_eq!(load_layers(&layers, "xx")?.len(), 1);
        Ok(())
    }
}
