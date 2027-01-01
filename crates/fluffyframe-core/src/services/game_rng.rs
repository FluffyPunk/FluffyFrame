//! The game's seeded random generator (after browse.wf's oracle). What the game
//! derives from a seed (invigorations, bounties) comes out the same here only if
//! every draw is made in the game's order.

/// A 64-bit LCG; draws use its high 32 bits.
pub(crate) struct Rng(pub u64);

impl Rng {
    fn step(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        (self.0 >> 32) as u32
    }

    /// Moves past `draws` values without using them.
    pub fn skip(&mut self, draws: u32) {
        for _ in 0..draws {
            self.step();
        }
    }

    /// A float in `lo..hi`, computed in f32 as the game does.
    pub fn float(&mut self, lo: f32, hi: f32) -> f32 {
        let high = self.step();
        let (lo, hi) = if lo > hi { (hi, lo) } else { (lo, hi) };
        ((high >> 6) & 0xFF_FFFF) as f32 * 0.000_000_059_604_645_f32 * (hi - lo) + lo
    }

    /// An integer in `lo..=hi`; a range of one value draws nothing.
    pub fn int(&mut self, lo: u64, hi: u64) -> u64 {
        if hi == lo {
            return lo;
        }
        lo + u64::from(self.step() & 0x3FFF_FFFF) % (hi - lo + 1)
    }

    /// One of `items`; `None` when there are none.
    pub fn choose<T: Copy>(&mut self, items: &[T]) -> Option<T> {
        let last = items.len().checked_sub(1)?;
        Some(items[self.int(0, last as u64) as usize])
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            items.swap(self.int(0, last as u64) as usize, last);
        }
    }
}
