//! Advances live particles through predefined frames and behavior.
//!
//! The particle holds its current frame and remaining frame slice. Definitions
//! own immutable atlas data; the scene owns position, size, color, and lifetime.

use super::{EffectBehavior, EffectDefinition, EffectFrame};
use bevy::prelude::*;

/// Initial neutral channel value for particle color in display-byte units.
const NEUTRAL_CHANNEL: u8 = 128;
/// Display-byte intensity where a pulse begins descending.
const PULSE_PEAK: i16 = 127;
/// World units represented by one authored size unit.
const SIZE_UNIT: f32 = 8.0;
/// Width threshold for the repeating size-cycle effect in authored size units.
const SIZE_CYCLE_LIMIT: f32 = 32.0 * SIZE_UNIT;
/// Number of authored size values in a size-cycle interval.
const SIZE_CYCLE_PERIOD: i32 = 16;
/// Grayscale display-byte decrease per expanding tick.
const FADE_EXPAND_STEP: i16 = 12;
/// World half-extent growth per expanding tick.
const EXPAND_STEP: f32 = 16.0;
/// Grayscale display-byte change per pulse tick.
const PULSE_STEP: i16 = 8;
/// Grayscale display-byte decrease per fast-fade tick.
const FADE_FAST_STEP: i16 = 16;
/// Grayscale display-byte decrease per slow-fade tick.
const FADE_SLOW_STEP: i16 = 8;
/// Authored size units added while the size cycle grows.
const SIZE_CYCLE_GROW: f32 = 3.0;
/// Authored size units removed when the size cycle resets.
const SIZE_CYCLE_RESET: f32 = 5.0;
/// Display-byte alpha decrease per dark erosion tick.
const DARK_ALPHA_STEP: u8 = 1;

/// Retains a particle's mutable motion, color, and display sample.
pub(super) struct Particle {
    /// Scene-local identity used by render reconciliation.
    pub id: u64,
    /// Immutable effect selected at emission.
    pub definition: &'static EffectDefinition,
    /// Frame active during the current fixed tick.
    frame: &'static EffectFrame,
    /// Frames remaining after the current frame.
    following: &'static [EffectFrame],
    /// Remaining duration in 30 Hz world ticks.
    ticks_left: u8,
    /// Position in X/Y/Z world units.
    pub position: Vec3,
    /// Displacement in world units per fixed tick.
    velocity: Vec3,
    /// Downward Y acceleration in world units per fixed tick.
    gravity: f32,
    /// Ground-plane yaw in radians.
    pub heading: f32,
    /// Mutable half-extents in world units.
    pub size: [f32; 2],
    /// Grayscale intensity in display-byte units.
    intensity: i16,
    /// RGBA channels in display-byte units.
    color: [u8; 4],
    /// Position sampled before the current fixed tick.
    pub display_position: Vec3,
    /// Frame sampled before the current fixed tick.
    pub display_frame: &'static EffectFrame,
    /// Half-extents sampled before the current fixed tick.
    pub display_size: [f32; 2],
    /// RGBA channels sampled before the current fixed tick.
    pub display_color: [u8; 4],
    /// Whether the particle has reached a fixed service pass since emission.
    pub visible: bool,
    /// Whether the record expires after its current display sample.
    pub retired: bool,
    /// Whether a pulsing frame has passed its brightness peak.
    descending: bool,
}

impl Particle {
    /// Creates a particle from a predefined effect and an accepted world pose.
    pub(super) fn new(
        id: u64,
        definition: &'static EffectDefinition,
        position: Vec3,
        velocity: Vec3,
        gravity: f32,
        heading: f32,
    ) -> Self {
        let pulse = definition.initial.behavior == EffectBehavior::Pulse;
        let color = if pulse {
            [0, 0, 0, NEUTRAL_CHANNEL]
        } else {
            [NEUTRAL_CHANNEL; 4]
        };
        Self {
            id,
            definition,
            frame: &definition.initial,
            following: definition.following,
            ticks_left: definition.initial.ticks,
            position,
            velocity,
            gravity,
            heading,
            size: definition.initial_size,
            intensity: if pulse { 0 } else { i16::from(NEUTRAL_CHANNEL) },
            color,
            display_position: position,
            display_frame: &definition.initial,
            display_size: definition.initial_size,
            display_color: color,
            visible: true,
            retired: false,
            descending: false,
        }
    }

    /// Advances motion and the active frame once per 30 Hz world tick.
    pub(super) fn advance(&mut self) -> bool {
        self.display_position = self.position;
        self.display_frame = self.frame;
        self.display_size = self.size;
        self.display_color = self.color;
        self.visible = true;
        self.position += self.velocity;
        self.velocity.y -= self.gravity;
        match self.frame.behavior {
            EffectBehavior::Still => {}
            EffectBehavior::FadeExpand => {
                self.fade(FADE_EXPAND_STEP);
                self.size[0] += EXPAND_STEP;
                self.size[1] += EXPAND_STEP;
            }
            EffectBehavior::Pulse => {
                if self.descending {
                    self.fade(PULSE_STEP);
                } else {
                    self.intensity = self.intensity.saturating_add(PULSE_STEP);
                    self.descending = self.intensity > PULSE_PEAK;
                }
            }
            EffectBehavior::FadeFast => self.fade(FADE_FAST_STEP),
            EffectBehavior::FadeSlow => self.fade(FADE_SLOW_STEP),
            EffectBehavior::SizeCycle if self.size[0] < SIZE_CYCLE_LIMIT => {
                let authored = (self.size[0] / SIZE_UNIT) as i32;
                let step = if authored.rem_euclid(SIZE_CYCLE_PERIOD) != 0 {
                    SIZE_CYCLE_GROW
                } else {
                    -SIZE_CYCLE_RESET
                };
                self.size[0] = (self.size[0] + step * SIZE_UNIT).max(0.0);
                self.size[1] = (self.size[1] + step * SIZE_UNIT).max(0.0);
            }
            EffectBehavior::SizeCycle => {}
            EffectBehavior::ErodeDark => {
                self.intensity = self
                    .intensity
                    .saturating_sub(i16::from(DARK_ALPHA_STEP))
                    .max(0);
                self.color = [0, 0, 0, self.color[3].saturating_sub(DARK_ALPHA_STEP)];
            }
        }
        if self.ticks_left > 1 {
            self.ticks_left -= 1;
            return true;
        }
        if let Some((next, rest)) = self.following.split_first() {
            self.frame = next;
            self.following = rest;
        } else if self.definition.repeats {
            self.frame = &self.definition.initial;
            self.following = self.definition.following;
        } else {
            return false;
        }
        self.ticks_left = self.frame.ticks;
        self.ticks_left > 0
    }

    /// Decreases grayscale color intensity by display-byte units.
    fn fade(&mut self, amount: i16) {
        self.intensity = self.intensity.saturating_sub(amount).max(0);
        self.color[..3].fill(self.intensity as u8);
    }
}
