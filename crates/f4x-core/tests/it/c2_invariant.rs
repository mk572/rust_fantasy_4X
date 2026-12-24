//! Class 2: what must hold in every world.

use crate::support::worlds;
use f4x_core::check::world_problems;

#[test]
fn a_fresh_world_holds_together() {
    for (name, w) in worlds() {
        assert_eq!(world_problems(&w), Vec::<String>::new(), "{name}");
    }
}
