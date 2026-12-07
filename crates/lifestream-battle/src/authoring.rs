//! Exposes the effect script API that effect definition crates build against.
//!
//! Definition crates declare [`schema::EffectScript`] values in static storage.
//! Each script lists its assets ([`asset`], [`table`]) and entry behaviors
//! ([`behavior`]) that start [`recipe`] operations from tick code. An app
//! installs the definition lookup as the [`EffectDefinitions`] resource; indexed
//! dispatch resolves [`EffectKey`] values through it.
//!
//! The battle crate keeps the runtime that binds, runs and presents the
//! operations. This module re-exports the declaration types only.

/// Identifies the pip count of a rolled die that behaviors read.
pub use crate::action::DiceFace;
/// Describes a published actor model point.
pub use crate::actor::PointPose;
/// Describes the battle camera pose that behaviors read.
pub use crate::camera::scene::CameraPose;
/// Counts battle frames per second, the clock of per-frame native rates.
pub use crate::catalog::BATTLE_RATE;
/// Scales native battle units to Bevy units.
pub use crate::catalog::BATTLE_SCALE;
/// Converts raw color bytes and fade words to display factors.
pub use crate::color;
/// Declares effect assets: sprite banks, meshes, models, textures and joints.
pub use crate::effect::asset::script as asset;
/// Declares mesh and sprite tables that only the game executable holds.
pub use crate::effect::asset::table;
/// Runs entry behaviors as tick code that starts operations.
pub use crate::effect::behavior;
/// Identifies indexed effects and installs their definition lookup.
pub use crate::effect::dispatch::{EffectDefinitions, EffectKey};
/// Declares vertex wave shapes for quad and radial meshes.
pub use crate::effect::geometry::wave;
/// Declares the operations that behaviors start.
pub use crate::effect::recipe;
/// Declares scripts and their named entries.
pub use crate::effect::schema;
/// Selects the command family of an effect key.
pub use crate::presentation::selection::EffectFamily;
/// Converts native angles and effect rotation builders to Bevy rotations.
pub use crate::rotation;
