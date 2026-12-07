//! Holds the kernel-backed gameplay catalogs as Bevy resources.
//!
//! [`lifestream_state::catalog`] builds the catalogs; this module re-exports its
//! types and wraps the three catalogs that systems read as resources. The boot
//! loader inserts the wrappers once the kernel data has loaded. They stay
//! present for the rest of the run, and each wrapper dereferences to its
//! catalog.

pub use lifestream_state::catalog::*;

use lifestream_state::catalog;

use bevy::prelude::*;

/// Item, materia and equipment definitions, inserted at boot.
#[derive(Resource, Deref)]
pub struct ItemCatalog(pub catalog::ItemCatalog);

/// Character growth curves and bonus buckets, inserted at boot.
#[derive(Resource, Deref)]
pub struct GrowthCatalog(pub catalog::GrowthCatalog);

/// Encoded kernel text for runtime substitution, inserted at boot.
#[derive(Resource, Deref)]
pub struct KernelText(pub catalog::KernelText);
