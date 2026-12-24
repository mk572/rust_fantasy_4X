//! The setup's messages (`setup.ron`).

use std::path::Path;

use f4x_lang::text::{load_texts, Args, Texts};

const LANGUAGE: &str = "en";

pub struct Say {
    texts: Texts,
}

impl Say {
    pub fn load(game: &Path) -> Result<Say, String> {
        let content = game.join(f4x_lang::LANG_CONTENT);
        let texts = load_texts(&[content.as_path()], LANGUAGE)
            .map_err(|e| format!("cannot read the messages in {}: {e}", content.display()))?;
        Ok(Say { texts })
    }

    pub fn get(&self, key: &str, args: &Args) -> String {
        self.texts.get(key, args)
    }

    pub fn plain(&self, key: &str) -> String {
        self.texts.get(key, &Args::new())
    }

    pub fn names(&self, names: &[String]) -> String {
        const SHOWN: usize = 8;
        let shown: Vec<String> = names.iter().take(SHOWN).cloned().collect();
        let joined = self.texts.join(&shown);
        if names.len() > SHOWN {
            self.get(
                "setup.names_more",
                &Args::new()
                    .text("names", joined)
                    .count("n", names.len() - SHOWN),
            )
        } else {
            joined
        }
    }
}

#[cfg(test)]
pub(crate) fn test_say() -> Say {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    Say::load(&game).expect("the shipped messages load")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_joined_and_cut_with_a_count() {
        let say = test_say();
        let few: Vec<String> = ["A", "B", "C"].map(String::from).to_vec();
        assert_eq!(say.names(&few), "A, B and C");
        let many: Vec<String> = (0..11).map(|i| format!("F{i}")).collect();
        let text = say.names(&many);
        assert!(text.ends_with("and 3 more"), "{text}");
        assert!(text.contains("F7") && !text.contains("F8"), "{text}");
    }
}
