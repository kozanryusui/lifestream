//! Fixed-tick values that render updates draw between two ticks.
//!
//! Fixed systems advance an [`Interpolated`] value once per tick and set its
//! new value; render systems sample it with the fixed-time overstep fraction.

use bevy::math::StableInterpolate;

/// Holds a quantity after the last two fixed ticks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Interpolated<T> {
    /// Value after the previous fixed tick.
    pub previous: T,
    /// Value after the latest fixed tick.
    pub current: T,
}

impl<T: Clone> Interpolated<T> {
    /// Returns a value that draws as `value` until it changes.
    pub fn new(value: T) -> Self {
        Self {
            previous: value.clone(),
            current: value,
        }
    }

    /// Starts a fixed tick: the latest value becomes the previous one.
    pub fn advance(&mut self) {
        self.previous = self.current.clone();
    }

    /// Sets both values, so the change draws without interpolation.
    pub fn snap(&mut self, value: T) {
        self.previous = value.clone();
        self.current = value;
    }
}

impl<T: StableInterpolate> Interpolated<T> {
    /// Returns the value `fraction` of the way from the previous to the current tick.
    pub fn sample(&self, fraction: f32) -> T {
        self.previous.interpolate_stable(&self.current, fraction)
    }
}
