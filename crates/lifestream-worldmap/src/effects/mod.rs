//! Defines world particle effects and owns their scene state.
//!
//! [`EffectKind`] selects clips in [`clips`] and motion in [`bursts`]. The host
//! accepts requests synchronously. Fixed updates advance particles and emitters;
//! rendering reads their display samples.

mod bursts;
mod clips;
mod emission;
mod particle;
mod plugin;
mod render;
pub(crate) mod shadow;
mod walking;

pub(crate) use bursts::{plan_burst, EffectSpawn};
/// Scene-owned particle and emitter state.
pub(crate) use emission::WorldEffects;
pub(crate) use plugin::WorldEffectsPlugin;
pub(crate) use render::{EffectAssets, PaletteMaterials};
pub(crate) use shadow::ShadowAssets;

use crate::{model::WorldModel, render::WorldBlend};
use lifestream_vm_world::host::presentation::effect::{EmitterSlot, ScriptEffect};
use std::num::NonZeroU8;

/// Carries script effect changes to the particle owner after a VM pass.
pub(crate) enum EffectCommand {
    /// Emits particles from positions and random headings resolved by the VM host.
    Burst(Vec<EffectSpawn>),
    /// Configures a recurring emitter for a logical model.
    Repeat {
        /// Script-addressed emitter slot.
        slot: EmitterSlot,
        /// Named burst pattern.
        effect: ScriptEffect,
        /// Positive interval in 30 Hz ticks; absence disables the slot.
        period: Option<NonZeroU8>,
        /// Logical model whose current position drives each emission.
        model: WorldModel,
    },
    /// Disables an emitter without removing live particles.
    Stop(EmitterSlot),
}

/// Names particle effects used by the world scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EffectKind {
    /// Type 2: Emits the left footprint on terrain 10.
    FootstepLeft,
    /// Type 3: Emits the right footprint on terrain 10.
    FootstepRight,
    /// Type 4: Emits a running chocobo's footprint on terrain 10.
    ChocoboFootprint,
    /// Type 5: Emits snow kicked back by a running chocobo on terrain 10.
    ChocoboSnow,
    /// Type 6: Emits dust kicked back by a running chocobo.
    ChocoboDust,
    /// Type 7: Emits a rising sprite for script burst 6.
    RisingSpark,
    /// Type 8: Emits a puff over terrain 8, 24, or 28.
    TerrainPuff,
    /// Type 9: Emits a water wake beside a moving Tiny Bronco.
    BroncoWake,
    /// Type 10: water sprite emitted while moving over terrain 1 or 25.
    ForestSprite,
    /// Type 12: Emits a trail over terrain 7.
    DustTrail,
    /// Type 13: Emits a water splash behind a running chocobo.
    ChocoboSplash,
    /// Type 14: Emits a sprite above a moving Buggy in forest terrain 1 or 25.
    BuggyForest,
    /// Type 15: Emits a splash beside a moving Buggy on terrain 4.
    BuggySplash,
    /// Type 16: Emits dust beside a moving Buggy on other terrain.
    BuggyDust,
    /// Type 17: Emits a rising bubble behind a moving underwater Submarine.
    SubmarineBubble,
    /// Type 18: Emits the water wake behind a moving Warship.
    ShipWake,
    /// Type 20: Displays the first airborne script sprite.
    ScriptAirA,
    /// Type 21: Displays the second airborne script sprite.
    ScriptAirB,
    /// Type 22: Displays the third airborne script sprite.
    ScriptAirC,
    /// Type 23: Displays the fourth airborne script sprite.
    ScriptAirD,
    /// Type 28: Displays the north radial burst sprite.
    RadialNorth,
    /// Type 29: Displays the northwest radial burst sprite.
    RadialNorthWest,
    /// Type 30: Displays the west radial burst sprite.
    RadialWest,
    /// Type 31: Displays the southwest radial burst sprite.
    RadialSouthWest,
    /// Type 32: Displays the south radial burst sprite.
    RadialSouth,
    /// Type 33: Displays the southeast radial burst sprite.
    RadialSouthEast,
    /// Type 34: Displays the east radial burst sprite.
    RadialEast,
    /// Type 35: Displays the northeast radial burst sprite.
    RadialNorthEast,
    /// Type 36: Emits a straight booster flame of phase 0.
    BoosterStraight0,
    /// Type 37: Emits a straight booster flame of phase 1.
    BoosterStraight1,
    /// Type 38: Emits a straight booster flame of phase 2.
    BoosterStraight2,
    /// Type 39: Emits a mirrored booster flame of phase 0.
    BoosterMirrored0,
    /// Type 40: Emits a mirrored booster flame of phase 1.
    BoosterMirrored1,
    /// Type 41: Emits a mirrored booster flame of phase 2.
    BoosterMirrored2,
    /// Type 42: Emits a rear booster flame of phase 0.
    BoosterRear0,
    /// Type 43: Emits a rear booster flame of phase 1.
    BoosterRear1,
    /// Type 44: Emits a rear booster flame of phase 2.
    BoosterRear2,
    /// Type 45: Emits a surface Submarine wake of phase 0.
    SubmarineWake0,
    /// Type 46: Emits a surface Submarine wake of phase 1.
    SubmarineWake1,
    /// Type 47: Emits a surface Submarine wake of phase 2.
    SubmarineWake2,
    /// Type 48: Emits a surface Submarine wake of phase 3.
    SubmarineWake3,
    /// Type 49: Emits smoke for script burst 2.
    RisingSmoke,
    /// Type 56: Emits a trail for script burst 3.
    FallingTrail,
    /// Type 50: Emits a booster glow of phase 0.
    BoosterGlow0,
    /// Type 51: Emits a booster glow of phase 1.
    BoosterGlow1,
    /// Type 52: Emits a booster glow of phase 2.
    BoosterGlow2,
    /// Type 53: Emits a booster glow of phase 3.
    BoosterGlow3,
    /// Type 54: Emits a booster glow of phase 4.
    BoosterGlow4,
    /// Type 55: Emits a booster glow of phase 5.
    BoosterGlow5,
    /// Type 57: Displays the first repeating script sprite.
    ScriptBurstA,
    /// Type 58: Displays the second repeating script sprite.
    ScriptBurstB,
}

/// Selects whether a quad lies on the ground or faces the camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EffectPlane {
    /// X/Z ground plane in world axes.
    Ground,
    /// Camera-facing display plane.
    Billboard,
}

/// Selects the per-tick change applied while a frame is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EffectBehavior {
    /// Keep size, color, and velocity unchanged.
    Still,
    /// Fade grayscale while enlarging the quad.
    FadeExpand,
    /// Rise from black, then fade grayscale.
    Pulse,
    /// Fade grayscale by sixteen display units per tick.
    FadeFast,
    /// Fade grayscale by eight display units per tick.
    FadeSlow,
    /// Cycle the mutable width and repeat the clip.
    SizeCycle,
    /// Reduce black alpha by a display unit per tick.
    ErodeDark,
}

/// Names the DFX atlas palette rows used by active world effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum EffectPalette {
    /// Footprint row 1.
    Footprint = 1,
    /// Chocobo footprint row 2.
    ChocoboFootprint = 2,
    /// Chocobo snow row 3.
    ChocoboSnow = 3,
    /// Chocobo dust row 4.
    ChocoboDust = 4,
    /// Terrain puff row 6.
    TerrainPuff = 6,
    /// Tiny Bronco wake row 7.
    BroncoWake = 7,
    /// Forest sprite row 8.
    ForestSprite = 8,
    /// Dust trail row 9.
    DustTrail = 9,
    /// Chocobo splash row 10.
    ChocoboSplash = 10,
    /// Buggy forest row 11.
    BuggyForest = 11,
    /// Buggy splash row 12.
    BuggySplash = 12,
    /// Buggy dust row 13.
    BuggyDust = 13,
    /// Submarine bubble row 14.
    SubmarineBubble = 14,
    /// Ship wake row 15.
    ShipWake = 15,
    /// Script air row 16.
    ScriptAir = 16,
    /// Radial burst row 17.
    Radial = 17,
    /// Rising smoke row 19.
    Smoke = 19,
    /// Booster glow row 20.
    BoosterGlow = 20,
    /// Falling trail row 21.
    Trail = 21,
    /// First repeating sprite row 22.
    BurstA = 22,
    /// Second repeating sprite row 23.
    BurstB = 23,
    /// Booster flame and Submarine wake row 24.
    Booster = 24,
    /// Rising spark row 25.
    Spark = 25,
}

impl From<&EffectPalette> for usize {
    /// Selects the source palette row when binding a render material.
    fn from(palette: &EffectPalette) -> Self {
        *palette as usize
    }
}

/// Defines an atlas sample and its active duration.
struct EffectFrame {
    /// Duration in 30 Hz world ticks.
    pub ticks: u8,
    /// Source atlas rectangle as U0, V0, U1, V1 in pixels.
    pub uv: [u8; 4],
    /// DFX palette row selected when the scene registers materials.
    pub palette: EffectPalette,
    /// Material contribution for this frame.
    pub blend: WorldBlend,
    /// Mutation applied while this frame is active.
    pub behavior: EffectBehavior,
}

/// Defines a particle's display plane, size, and ordered frames.
struct EffectDefinition {
    /// Quad plane in world or camera space.
    pub plane: EffectPlane,
    /// Initial half-extents in world units.
    pub initial_size: [f32; 2],
    /// Whether the clip restarts after its final frame.
    pub repeats: bool,
    /// Frame active when the particle is emitted.
    pub initial: EffectFrame,
    /// Frames after `initial` in playback order.
    pub following: &'static [EffectFrame],
}
