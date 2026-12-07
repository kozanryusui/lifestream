//! Owns terrain image handles and scene material playback.
//!
//! The boot catalog retains image handles. Each scene owns material handles
//! and an independent animation clock.

use super::{clock::TextureClock, TextureSlot};
use crate::render::{WorldTerrainMaterial, WorldTerrainUniform};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;

/// Owns material slots and animation state for a terrain scene.
pub(crate) struct TerrainTextures {
    /// Material handles indexed by terrain texture ID, retained until scene teardown.
    pub materials: Vec<Handle<WorldTerrainMaterial>>,
    /// Slot origins and image handles in catalog order.
    pub slots: Vec<TextureSlot>,
    /// Scene-owned elapsed-time clock, advanced once per active presentation frame.
    pub clock: TextureClock,
    /// Last bound sequence frame per slot; avoids unchanged material writes.
    bound: Vec<usize>,
}

/// Retains terrain image handles and slot definitions for all world entries.
#[derive(Clone)]
pub(crate) struct TerrainTextureCatalog {
    /// Texture-slot descriptions in catalog order.
    pub(crate) slots: Vec<TextureSlot>,
}

impl TerrainTextures {
    /// Creates scene materials and animation state from boot image handles.
    pub fn register(
        data: &TerrainTextureCatalog,
        materials: &mut Assets<WorldTerrainMaterial>,
    ) -> Self {
        let mut handles = Vec::with_capacity(data.slots.len());
        for slot in &data.slots {
            let (image, scale) = &slot.first;
            handles.push(materials.add(WorldTerrainMaterial {
                uniform: WorldTerrainUniform {
                    curvature_cutoff: -1.0,
                    curvature_scale: 64.0,
                    underwater: 0.0,
                    light: Vec4::ZERO,
                    uv_scale: Vec4::new(scale.x, scale.y, 0.0, 0.0),
                },
                image: image.clone(),
            }));
        }
        Self {
            bound: vec![0; handles.len()],
            materials: handles,
            slots: data.slots.clone(),
            clock: TextureClock::new(),
        }
    }

    /// Updates changed material bindings after the scene clock advances.
    pub fn update(&mut self, materials: &mut Assets<WorldTerrainMaterial>) -> Result<()> {
        for ((slot, handle), bound) in self.slots.iter().zip(&self.materials).zip(&mut self.bound) {
            let index = self.clock.frame(&slot.divisor, slot.following.len());
            if index == *bound {
                continue;
            }
            let (image, scale) = if index == 0 {
                &slot.first
            } else {
                slot.following
                    .get(index - 1)
                    .context("terrain animation frame is missing")?
            };
            let mut material = materials
                .get_mut(handle)
                .context("terrain animation material is missing")?;
            material.image = image.clone();
            material.uniform.uv_scale = Vec4::new(scale.x, scale.y, 0.0, 0.0);
            *bound = index;
        }
        Ok(())
    }
}
