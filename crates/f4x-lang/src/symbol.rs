//! The game's symbols in text: a message writes `{@gold}` (or the character itself) and the loader
//! puts in the symbol's character, the Unicode character closest in meaning (🪙 for gold), which the
//! client's symbol font draws in the game's own picture
//! (`docs/fonts.md`, "The symbol font"). The pictures of the characters are the client's
//! (`f4x_extract::symbol_font`); this table only names them.

use f4x_def::rules::{Realm, Resource};

/// A symbol's name in the markup and its character: a resource's is [`Resource::symbol`] (power
/// and casting skill have none of their own, they are drawn with mana's), a realm's [`Realm::symbol`], each named by its
/// alias.
pub const SYMBOLS: &[(&str, char)] = &[
    ("food", Resource::Food.symbol()),
    ("production", Resource::Production.symbol()),
    ("gold", Resource::Gold.symbol()),
    ("mana", Resource::Mana.symbol()),
    ("research", Resource::Research.symbol()),
    ("food10", Resource::Food.symbol_ten()),
    ("production10", Resource::Production.symbol_ten()),
    ("gold10", Resource::Gold.symbol_ten()),
    ("mana10", Resource::Mana.symbol_ten()),
    ("research10", Resource::Research.symbol_ten()),
    ("gold_upkeep", Resource::GOLD_UPKEEP_SYMBOL),
    ("gold_upkeep10", Resource::GOLD_UPKEEP_SYMBOL_TEN),
    ("nature", Realm::Nature.symbol()),
    ("sorcery", Realm::Sorcery.symbol()),
    ("chaos", Realm::Chaos.symbol()),
    ("life", Realm::Life.symbol()),
    ("death", Realm::Death.symbol()),
    ("arcane", Realm::Arcane.symbol()),
];

/// The character of the symbol called `name`.
pub fn symbol(name: &str) -> Option<char> {
    SYMBOLS.iter().find(|(n, _)| *n == name).map(|&(_, c)| c)
}

/// Whether `c` is one of the symbols.
pub fn is_symbol(c: char) -> bool {
    SYMBOLS.iter().any(|&(_, s)| s == c)
}

/// `text` with every `{@name}` replaced by the symbol's character. An unknown name is an error, so
/// a misspelt symbol stops the load instead of showing as text. A symbol written as itself stays.
pub fn expand(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("{@") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let end = after
            .find('}')
            .ok_or_else(|| format!("an unclosed symbol: {}", &rest[at..]))?;
        let name = &after[..end];
        out.push(symbol(name).ok_or_else(|| format!("an unknown symbol: {{@{name}}}"))?);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(without_selectors(&out))
}

/// `text` without the emoji presentation selector (U+FE0F) after a symbol: an editor adds it to a
/// typed ⛏ or ☥, and the font draws the symbol in one way only.
fn without_selectors(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut after_symbol = false;
    for c in text.chars() {
        if !(after_symbol && c == '\u{FE0F}') {
            out.push(c);
        }
        after_symbol = is_symbol(c);
    }
    out
}

/// The help with every `{@name}` of its titles and texts replaced (the help is read by `f4x-def`,
/// which knows no symbols).
pub fn expand_help(mut help: f4x_def::help::Help) -> Result<f4x_def::help::Help, String> {
    for topic in &mut help.topics {
        let index = topic.index;
        let at = |e: String| format!("help topic {index}: {e}");
        topic.title = expand(&topic.title).map_err(at)?;
        topic.text = expand(&topic.text).map_err(at)?;
    }
    Ok(help)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_symbol_in_markup_becomes_its_character_and_the_rest_stays() {
        assert_eq!(
            expand("+{n} {@gold} and {@nature}").as_deref(),
            Ok("+{n} \u{1FA99} and \u{1F333}")
        );
        assert_eq!(
            expand("no symbols {{here}}").as_deref(),
            Ok("no symbols {{here}}")
        );
    }

    #[test]
    fn a_symbol_written_as_itself_stays_and_loses_its_presentation_selector() {
        assert_eq!(expand("\u{26CF}\u{FE0F} 2").as_deref(), Ok("\u{26CF} 2"));
        assert_eq!(expand("a\u{FE0F}").as_deref(), Ok("a\u{FE0F}"));
    }

    #[test]
    fn an_unknown_or_unclosed_symbol_is_an_error() {
        assert!(expand("{@silver}").is_err());
        assert!(expand("{@gold").is_err());
    }

    #[test]
    fn names_and_characters_are_each_used_once_and_none_is_ascii() {
        for (i, &(name, c)) in SYMBOLS.iter().enumerate() {
            assert!(!c.is_ascii(), "{name}");
            assert!(
                SYMBOLS[i + 1..].iter().all(|&(n, s)| n != name && s != c),
                "{name} twice"
            );
        }
        for realm in Realm::ALL {
            assert_eq!(symbol(realm.alias()), Some(realm.symbol()), "{realm:?}");
        }
        for resource in Resource::ALL {
            assert!(is_symbol(resource.symbol()), "{resource:?}");
            assert!(is_symbol(resource.symbol_ten()), "{resource:?}");
            if !matches!(resource, Resource::Power | Resource::Skill) {
                assert_eq!(
                    symbol(resource.alias()),
                    Some(resource.symbol()),
                    "{resource:?}"
                );
                let ten = format!("{}10", resource.alias());
                assert_eq!(symbol(&ten), Some(resource.symbol_ten()), "{resource:?}");
            }
        }
    }
}
