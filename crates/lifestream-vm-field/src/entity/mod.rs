//! Entity-related types used by the field VM.

mod context;
mod definition;
mod index;
mod position;
mod runtime;
mod slot;

pub use index::EntityIndex;
pub use position::{EntityPose, EntityPoses, EntityPosition};
pub(crate) use runtime::{
    DEFAULT_ANIMATION_SPEED_BASE, DEFAULT_TALK_RADIUS, FIELD_ENTRY_PLAYABLE_COLLISION_RADIUS,
    FIELD_ENTRY_PLAYABLE_MOVEMENT_SPEED,
};
pub(crate) use slot::EntitySlot;
