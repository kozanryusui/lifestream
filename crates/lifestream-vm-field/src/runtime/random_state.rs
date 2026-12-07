//! Internal pseudo-random state used by field arithmetic opcodes.
//!
//! The host seeds it on every field load from its application generator.

/// Stores the pseudo-random state of a field VM.
#[derive(Debug)]
pub struct RandomState {
    state: u32,
}

impl RandomState {
    /// Builds an RNG state from `seed`.
    pub fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    /// Replaces the low byte of the RNG state.
    pub fn seed_low_byte(&mut self, seed: u8) {
        self.state = (self.state & 0xFFFF_FF00) | u32::from(seed);
    }

    /// Advances the generator and returns the next pseudo-random byte.
    pub fn next_u8(&mut self) -> u8 {
        self.state = self
            .state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        (self.state >> 24) as u8
    }
}
