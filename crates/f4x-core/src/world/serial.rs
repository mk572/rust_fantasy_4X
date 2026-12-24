//! Creation numbers: a stable order, unlike `hecs` ids.

use crate::world::World;

pub use f4x_def::id::Serial;

impl World {
    pub(crate) fn take_serial(&mut self) -> Serial {
        let s = Serial(self.next_serial);
        self.next_serial += 1;
        s
    }
}
