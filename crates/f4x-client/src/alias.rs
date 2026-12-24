//! The alias of a definition (the `id` of its entry in the rules files) back to its number, for the
//! client's own tables and developer flags that are written by hand with the alias.

use f4x_def::rules::ids::Id;
use f4x_def::rules::{Def, Registry};

pub fn id_of<T: Def>(registry: &Registry<T>, alias: &str) -> Option<Id<T>> {
    registry
        .iter()
        .find(|(_, d)| d.id() == alias)
        .map(|(id, _)| id)
}
