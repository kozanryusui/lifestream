//! Parses world terrain, events, messages, and auxiliary resource tables.
//!
//! Resources own decoded data in native units. Callers link external resource
//! identities and apply runtime policies. Readers and packed layouts stay internal.

pub mod angle;
pub mod animation_frames;
pub mod encounter;
pub mod events;
pub mod field_destination;
pub mod messages;
pub mod model_registry;
mod read;
pub mod snapshot;
pub mod terrain;
pub mod terrain_textures;
pub mod texture_animation;

pub use angle::WorldAngleTable;
pub use animation_frames::WorldTextureAnimationFile;
pub use encounter::WorldEncounters;
pub use events::WorldEvents;
pub use field_destination::{
    FieldEntrySelection, WorldFieldDestination, WorldFieldDestinations, WorldFieldPlacement,
};
pub use messages::WorldMessages;
pub use terrain::{WorldTerrainBootstrap, WorldTerrainMap};
pub use texture_animation::WorldTextureAnimations;
