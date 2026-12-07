//! Advances result-number lifetimes on the fixed battle clock.
//!
//! Number spawning samples a world attachment once. Fixed updates advance display
//! age; render projection consumes the age until the number retires with its glyphs.

use crate::action::result::ResultId;

use bevy::prelude::*;

/// Logical UI bounce offsets converted from the source's eleven drawing samples.
/// Raw output offsets are twice these values; the canonical 640 by 480 output uses a scale of two.
pub(super) const BOUNCE: [f32; 11] = [0.0, 2.0, 4.0, 6.0, 7.0, 8.0, 8.0, 7.0, 6.0, 4.0, 2.0];

/// Retains a sampled result anchor and its fixed-clock display age.
#[cfg_attr(not(feature = "dev-tools"), allow(dead_code))]
#[derive(Component)]
pub(crate) struct NumberDisplay {
    /// Resolution-owned occurrence retained through the visual tail.
    pub result: ResultId,
    /// Sampled attachment in Bevy battle world units, authoritative until retirement.
    pub anchor: Vec3,
    /// Number-owned 15 Hz age; zero initializes and ages one through eleven display glyphs.
    pub age: u8,
}

/// Advances number ages in [`FixedUpdate`] before new numbers spawn.
///
/// Age zero retains the attachment initialization update. Eleven subsequent updates
/// display bounce samples; the following update retires the number and its glyphs.
/// Projection failure hides the current frame while the fixed lifetime continues.
pub(crate) fn advance(mut commands: Commands, mut numbers: Query<(Entity, &mut NumberDisplay)>) {
    for (entity, mut number) in &mut numbers {
        if number.age >= 11 {
            commands.entity(entity).despawn();
        } else {
            number.age += 1;
        }
    }
}
