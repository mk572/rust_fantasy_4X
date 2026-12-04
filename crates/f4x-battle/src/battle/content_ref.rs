//! The handle a battle keeps to the game content, shared with the game that started it.

use f4x_def::content::Content;
use std::sync::Arc;

/// The content of the game, read by the battle where it needs a definition. It is not saved with
/// the battle (the game that loads the battle attaches its own), and it does not count in
/// the battle's equality: two battles are equal when their state is.
#[derive(Clone, Default)]
pub struct ContentRef(Arc<Content>);

impl ContentRef {
    pub fn new(content: Arc<Content>) -> ContentRef {
        ContentRef(content)
    }

    /// The shared content, for the units that read it.
    pub fn arc(&self) -> Arc<Content> {
        Arc::clone(&self.0)
    }
}

impl std::ops::Deref for ContentRef {
    type Target = Content;

    fn deref(&self) -> &Content {
        &self.0
    }
}

impl std::fmt::Debug for ContentRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ContentRef")
    }
}

impl PartialEq for ContentRef {
    fn eq(&self, _other: &ContentRef) -> bool {
        true
    }
}

impl Eq for ContentRef {}
