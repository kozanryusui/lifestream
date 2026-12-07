//! Owns indexed action effect catalogs and recipient-bound startup.
//!
//! Static scripts contain asset sources and animation entries. The scene root
//! caches files loaded by runtime requests. Fixed startup binds action occurrences;
//! the effect executor owns playback and releases failed requests.
//!
//! # Definition lookup
//!
//! The battle crate declares no indexed effect definitions. An app inserts
//! [`EffectDefinitions`] at startup, through the plugin of the crate that owns
//! the definitions. Without the resource, startup logs an error once and plays
//! [`PLACEHOLDER`] for every key. Startup logs a warning each time it
//! substitutes the placeholder for a key without a definition.

pub(crate) mod assets;
mod binding;
mod startup;
pub(crate) mod visual;

/// Installs the scene's runtime asset cache.
pub(crate) use assets::{poll, register};
/// Consumes indexed action loading and startup after fixed model-point publication.
pub(crate) use startup::advance;

use self::assets::AssetState;
use crate::effect::{
    behavior::{EffectBehavior, EffectContext, Flow},
    schema::{EffectScript, EffectScriptEntry},
};
use crate::presentation::selection::EffectFamily;

use anyhow::Result;
use bevy::prelude::*;
use std::collections::BTreeMap;

/// Identifies an indexed effect within its command dispatch family.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EffectKey {
    /// Action-owned dispatch family retained through loading and startup.
    pub family: EffectFamily,
    /// Definition-owned zero-based selector within that family's table.
    pub selector: u8,
}

/// Retains indexed dispatch entries throughout a battle scene.
///
/// Scene creation inserts an empty cache on the root. Fixed action startup loads
/// entries and borrows their assets; scene teardown cancels tasks and releases handles.
#[derive(Component)]
pub(crate) struct IndexedCatalog {
    /// Scene-owned loading states keyed by script names, which must be unique.
    pub(crate) entries: BTreeMap<&'static str, AssetState>,
}

/// Resolves indexed effect keys to their static scripts.
///
/// The definition crate's plugin inserts the resource at startup; it stays
/// constant for the app's lifetime. Fixed startup and strike visual requests
/// read it each time they resolve a key.
#[derive(Resource)]
pub struct EffectDefinitions {
    /// Returns the ordinary script of a key, or `None` when the key has no definition.
    pub find: fn(&EffectKey) -> Option<&'static EffectScript>,
    /// Returns the grouped script that replaces the ordinary script when a cast binds more than one result row.
    ///
    /// Keys without a grouped script return `None` and play their ordinary
    /// script for every cast.
    pub find_grouped: fn(&EffectKey) -> Option<&'static EffectScript>,
}

/// Declares the stand-in script for keys without a definition.
///
/// It shows nothing. It reveals every result recipient on its first tick and
/// returns, so the action's mechanics and presentation complete while the
/// original visual is missing.
pub(crate) static PLACEHOLDER: EffectScript = EffectScript {
    name: "placeholder",
    assets: &[],
    entries: &EffectScriptEntry::start(&Placeholder),
};

/// Reveals every result recipient at once.
#[derive(Clone, Copy)]
struct Placeholder;

impl EffectBehavior for Placeholder {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        context.reveal_recipients()?;
        Ok(Flow::Return)
    }
}
