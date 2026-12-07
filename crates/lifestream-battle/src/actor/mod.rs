//! Constructs battle actor presentation and drives selected model motions.
//!
//! Actor preparation finishes before scene acceptance. Scene-owned skeletons and
//! mesh handles retire with the battle root. Fixed playback emits joint samples;
//! battle presentation interpolates the hierarchy before transform propagation.

mod animation;
pub(crate) mod appearance;
pub(super) mod assets;
pub(crate) mod auxiliary;
mod geometry;
mod instance;
mod limit_banks;
mod model;
pub(super) mod motion;
mod palette;
pub(super) mod placement;
mod points;
pub(super) mod pose;
mod prepare;
pub(super) mod program;
pub(crate) mod replace;
mod spawn;
pub(crate) mod staging;
pub(crate) mod substream;
pub(super) mod tracks;
pub(super) mod weapon;

pub(super) use assets::{ActorModels, ModelAssets};
pub(super) use motion::{advance, ActorMotion, MotionJoint, MotionPlayback};
/// Supplies actor point entities for fixed geometry snapshot bindings.
pub(crate) use points::PointBindings;
/// Supplies the actor pose identities selected by effect births.
pub use points::PointPose;
pub(super) use points::{publish_fixed, publish_presented, ActorAttachments, ModelPoints};
pub(super) use prepare::{prepare, prepare_models, preview, PreparedActors};
pub(super) use spawn::{append, spawn};
