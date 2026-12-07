//! Owns common casting appearance definitions and their scene asset catalog.
//!
//! Preparation loads descriptor meshes and the stage-host sprite atlas before
//! battle acceptance. Registration retains definitions and asset bindings on the
//! scene root. Actor requests capture placement and start finite behaviors; the
//! effect executor owns their clocks and visual tails.

mod assets;
mod definitions;
mod request;

/// Prepares and retains common appearance definitions and scene asset bindings.
pub(crate) use assets::{prepare, register, AppearanceCatalog, PreparedAppearance};
/// Queues actor appearances and owns their fixed startup and terminal retirement.
pub(crate) use request::{advance, retire, schedule};

use crate::effect::schema::EffectDefinition;

/// Selects the common appearance requested by an acting actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AppearanceKind {
    /// Mode 0 expands JO_P02 around the captured ground point.
    Expanding,
    /// Mode 1 raises JO_P01 around the captured ground point.
    Rising,
    /// Mode 2 contracts JO_P03 and offsets its texture coordinates.
    Contracting,
    /// Mode 3 combines expanding meshes with camera-plane sprite paths.
    Orbiting,
}

/// Retains a named definition for an actor appearance throughout the scene.
pub(crate) struct AppearanceEntry {
    /// Definition-owned semantic style selected by the actor request.
    pub kind: AppearanceKind,
    /// Definition-owned birth schedule and asset requirements.
    pub definition: EffectDefinition,
}
