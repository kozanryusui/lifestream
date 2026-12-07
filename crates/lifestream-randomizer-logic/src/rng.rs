//! Draws reproducible random numbers for seed generation.
//!
//! The generator is SplitMix64, written out here so that a seed gives the
//! same placement in every build, independent of other crates. Shared seeds
//! depend on this: changing the algorithm changes every placement.

/// Holds the state of the generator.
#[derive(Clone, Debug)]
pub struct SeedRng {
    /// SplitMix64 state, advanced by the golden ratio constant per draw.
    state: u64,
}

impl SeedRng {
    /// Returns a generator for the seed.
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Returns the next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        value ^ (value >> 31)
    }

    /// Returns a number below `bound`; `bound` 0 returns 0.
    pub fn below(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        // The modulo bias is below 2^-40 for the list sizes of a definition.
        (self.next_u64() % bound as u64) as usize
    }

    /// Shuffles `values` in place (Fisher-Yates).
    pub fn shuffle<T>(&mut self, values: &mut [T]) {
        for index in (1..values.len()).rev() {
            let other = self.below(index + 1);
            values.swap(index, other);
        }
    }
}
