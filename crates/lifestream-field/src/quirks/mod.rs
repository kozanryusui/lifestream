//! Field-specific compatibility quirks live here.
//!
//! The field implementation keeps hardcoded original-game behavior in this
//! module instead of scattering checks through renderer, VM, movement, or
//! entity systems. Call sites import [`crate::quirks`] and use explicit
//! paths such as [`farm::uses_chocobo_ambient_floor`] so exceptions remain
//! visible where they affect normal data flow.

use bevy::prelude::*;

pub(crate) mod background;
pub(crate) mod camera;
pub(crate) mod chocobo_text;
pub mod fade;
pub mod farm;
pub(crate) mod line;
pub(crate) mod model_scale;
pub(crate) mod model_visibility;
pub(crate) mod movement;
pub mod mtcrl_3;
pub(crate) mod music;
pub(crate) mod rain_lines;
pub(crate) mod render_offsets;
pub mod tutorial;
pub mod ujunon1;
pub mod water_splash;

/// Registers field compatibility-quirk systems.
pub struct FieldQuirksPlugin;

impl Plugin for FieldQuirksPlugin {
    fn build(&self, app: &mut App) {
        model_visibility::plugin(app);
        rain_lines::plugin(app);
        music::plugin(app);
    }
}
