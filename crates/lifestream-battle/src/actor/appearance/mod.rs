//! Owns actor display controls, tint samples and presentation motion offsets.
//!
//! Model construction selects disappearance behavior. Fixed presentation workers
//! replace tint and motion offsets; rendering updates instance-owned materials.
//! Tint changes preserve vertex alpha and leave geometry assets unchanged.
//! Displayed statuses supply a separate pulsing tint beneath appearance workers;
//! effect fade leases draw over both.

mod display;
pub(crate) mod fade;
mod motion;
mod render;
mod state;
pub(crate) mod status;

pub(crate) use display::{apply as apply_display, publish as publish_display, ActorDisplay};
pub(crate) use motion::{publish as publish_motion, ActorMotionOffset};
pub(crate) use render::present;
pub(crate) use state::{
    begin_tick, ActorTint, AdditiveRestore, DisappearanceMode, ModelAppearance, TintPass,
};
