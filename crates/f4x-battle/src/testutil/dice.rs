//! A generator that hands out chosen values, to roll chosen faces of a die
//! (`docs/f4x-battle-test-design.md`, class 7: the thresholds as a rule).

use std::collections::VecDeque;
use std::convert::Infallible;

use rand::TryRng;

/// Hands out the values it was given, in order. Running out is a mistake of the test: it panics,
/// naming how many values were drawn.
#[derive(Debug, Clone, Default)]
pub struct ScriptedRng {
    values: VecDeque<u64>,
    drawn: usize,
}

impl ScriptedRng {
    /// The rolls `faces` (each from 1) of a die of `sides` sides drawn as `rng.random_range(1..=sides)`
    /// draws an `i32`: the value whose widening multiply by the range lands on the face, with no
    /// rejection.
    pub fn faces(sides: i32, faces: &[i32]) -> ScriptedRng {
        let mut rng = ScriptedRng::default();
        rng.push_faces(sides, faces);
        rng
    }

    /// More rolls of a die, after those already given.
    pub fn push_faces(&mut self, sides: i32, faces: &[i32]) {
        let range = u64::from(sides.max(1) as u32);
        for &f in faces {
            assert!(
                (1..=sides).contains(&f),
                "a face of a die of {sides} is from 1 to {sides}, not {f}"
            );
            let want = (f as u64 - 1) << 32;
            self.values.push_back(want.div_ceil(range));
        }
    }

    /// Raw values for `next_u64` (a dispel's roll is the value modulo the die).
    pub fn push_raw(&mut self, values: &[u64]) {
        self.values.extend(values);
    }

    /// Values drawn so far.
    pub fn drawn(&self) -> usize {
        self.drawn
    }

    /// Values given and not drawn.
    pub fn left(&self) -> usize {
        self.values.len()
    }

    fn next(&mut self) -> u64 {
        self.drawn += 1;
        let drawn = self.drawn;
        self.values
            .pop_front()
            .unwrap_or_else(|| panic!("the scripted dice ran out at draw {drawn}"))
    }
}

impl TryRng for ScriptedRng {
    type Error = Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Infallible> {
        Ok(self.next() as u32)
    }

    fn try_next_u64(&mut self) -> Result<u64, Infallible> {
        Ok(self.next())
    }

    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), Infallible> {
        for chunk in dest.chunks_mut(8) {
            let v = self.next().to_le_bytes();
            chunk.copy_from_slice(&v[..chunk.len()]);
        }
        Ok(())
    }
}
