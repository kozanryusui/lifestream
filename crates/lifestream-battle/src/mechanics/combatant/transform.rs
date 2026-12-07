//! Marks a party member that a Limit has transformed until death ends it.
//!
//! Resolution of a transformation Limit inserts [`Transformation`] on the acting
//! member together with automatic control, stat percentages and a raised maximum
//! HP. The status transition pass removes it when the member enters Death and
//! restores the saved values.

use super::status::StatusSet;

use bevy::prelude::*;

/// Lists the per-form changes as `(lane mask, percentage)` pairs and the maximum HP
/// factor as `(numerator, denominator)`, indexed by form.
///
/// | Form | Changes | Maximum HP |
/// | --- | --- | --- |
/// | 0 Galian Beast | evasion +20, dexterity +50 | × 13/10 |
/// | 1 Death Gigas | defense +50, magical defense -70, dexterity -20 | × 2 |
/// | 2 Hellmasker | defense +50, evasion +50 | × 1 |
/// | 3 Chaos | defense +100, magical defense +100 | × 1 |
pub(crate) const FORMS: [(&[(u8, i16)], (u32, u32)); 4] = [
    (&[(0x10, 20), (0x20, 50)], (13, 10)),
    (&[(0x04, 50), (0x08, -70), (0x20, -20)], (2, 1)),
    (&[(0x04, 50), (0x10, 50)], (1, 1)),
    (&[(0x04, 100), (0x08, 100)], (1, 1)),
];

/// Retains the values a transformation replaced until the member enters Death.
#[derive(Component, Clone, Debug)]
pub(crate) struct Transformation {
    /// Maximum HP before the transformation, in HP points.
    pub hp_max: u32,
    /// Statuses that the transformation added to the member's base protection.
    pub protection: StatusSet,
}
