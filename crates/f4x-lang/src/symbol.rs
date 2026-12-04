//! The game's symbols in text: a message writes `{@gold}` (or the character itself) and the loader
//! puts in the symbol's character, the Unicode character closest in meaning (🪙 for gold), which the
//! client's symbol font draws in the game's own picture
//! (`docs/fonts.md`, "The symbol font"). The pictures of the characters are the client's
//! (`f4x_extract::symbol_font`); this table only names them.

/// A symbol's name in the markup and its character.
pub const SYMBOLS: &[(&str, char)] = &[
    ("food", '\u{1F35E}'),
    ("production", '\u{26CF}'),
    ("gold", '\u{1FA99}'),
    ("mana", '\u{2728}'),
    ("research", '\u{1F4D5}'),
    ("food10", '\u{1F956}'),
    ("production10", '\u{1F3ED}'),
    ("gold10", '\u{1F4B0}'),
    ("mana10", '\u{1F4A5}'),
    ("research10", '\u{1F4D6}'),
    ("gold_upkeep", '\u{26AB}'),
    ("gold_upkeep10", '\u{1F4B8}'),
    ("nature", '\u{1F333}'),
    ("sorcery", '\u{1F4A7}'),
    ("chaos", '\u{1F525}'),
    ("life", '\u{2625}'),
    ("death", '\u{1F480}'),
    ("arcane", '\u{25C9}'),
];

/// The character of the symbol called `name`.
pub fn symbol(name: &str) -> Option<char> {
    SYMBOLS.iter().find(|(n, _)| *n == name).map(|&(_, c)| c)
}

/// The realm symbol of the realm numbered `num` in `realms.ron` (nature 0 to arcane 5).
pub fn realm_symbol(num: u16) -> Option<char> {
    const REALMS: [&str; 6] = ["nature", "sorcery", "chaos", "life", "death", "arcane"];
    REALMS.get(usize::from(num)).and_then(|name| symbol(name))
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
        assert_eq!(realm_symbol(5), symbol("arcane"));
        assert_eq!(realm_symbol(6), None);
    }
}
