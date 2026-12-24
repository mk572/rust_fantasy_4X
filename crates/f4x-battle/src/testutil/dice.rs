//! A generator that hands out chosen values.

use std::collections::VecDeque;
use std::convert::Infallible;

use rand::TryRng;

#[derive(Debug, Clone, Default)]
pub struct ScriptedRng {
    values: VecDeque<u64>,
    drawn: usize,
}

impl ScriptedRng {
    pub fn faces(sides: i32, faces: &[i32]) -> ScriptedRng {
        let mut rng = ScriptedRng::default();
        rng.push_faces(sides, faces);
        rng
    }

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

    pub fn push_raw(&mut self, values: &[u64]) {
        self.values.extend(values);
    }

    pub fn drawn(&self) -> usize {
        self.drawn
    }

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
