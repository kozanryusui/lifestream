//! Retains captured images and their frozen logical viewport centers.
//!
//! Capture births replace recipient-local slots. Mesh births clone image handles
//! and latch viewport centers; owner removal releases the binding storage.

use crate::effect::{asset::script::EffectTexture, recipe::CaptureSlot};

use bevy::prelude::*;
use std::collections::BTreeMap;

/// Retains captured pixels and their logical viewport center.
pub(crate) struct CaptureImage {
    /// Birth-owned image and dimensions, retained by the invocation binding.
    pub texture: EffectTexture,
    /// Birth-frozen logical viewport center, X right and Y down; absent for uncropped geometry views.
    pub center: Option<Vec2>,
}

/// Retains image bindings through the lifetime of an invocation owner.
///
/// Capture births replace a branch's slot. Mesh births clone the current image
/// handle; replacement preserves images used by existing receivers. Invocation
/// startup inserts this storage, and owner teardown releases its handles.
#[derive(Component, Default)]
pub(crate) struct CaptureBindings {
    /// Birth-owned images keyed by recipient occurrence and definition slot.
    pub images: BTreeMap<(Option<usize>, CaptureSlot), CaptureImage>,
}
