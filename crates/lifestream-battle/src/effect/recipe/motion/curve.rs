//! Supplies phase-local scalar curves for effect motion.
//!
//! Definitions own polynomial coefficients in the consuming property's units.
//! Motion adapters evaluate bounded tick ages and check their resulting poses.

/// Evaluates a scalar from phase-local age measured in battle frames.
#[derive(Clone, Copy, Debug)]
pub struct ScalarCurve {
    /// Definition-owned value at phase age zero, in the consuming property's units.
    pub start: f32,
    /// Definition-owned linear coefficient in property units per tick.
    pub linear: f32,
    /// Definition-owned quadratic coefficient in property units per tick squared.
    pub quadratic: f32,
}

impl ScalarCurve {
    /// Supplies a definition-default zero curve in the consuming property's units.
    pub const ZERO: Self = Self {
        start: 0.0,
        linear: 0.0,
        quadratic: 0.0,
    };

    /// Evaluates the polynomial at phase-local tick age in `0..=4095`.
    ///
    /// Callers check finite coefficients and output before presentation.
    pub fn sample(&self, age: u16) -> f32 {
        let age = f32::from(age);
        self.start + age * (self.linear + age * self.quadratic)
    }
}
