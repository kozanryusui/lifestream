//! Resolves the terrain texture registry of a map family with the `wm.ta` timing.
//!
//! The registry entries come from [`terrain_textures`]. Boot resolves cadence;
//! presentation owns playback and UVs.

use crate::WorldMapKind;

use anyhow::{ensure, Context, Result};
use lifestream_formats::world::terrain_textures::{
    self, TerrainTextureEntry, TerrainTextureSource,
};
use lifestream_formats::world::WorldTextureAnimations;
use std::num::NonZeroU8;

/// Defines source frames and UV origin for a terrain texture ID.
#[derive(Debug)]
pub struct TerrainTexture {
    /// Image source selected by the world catalog.
    pub source: TerrainTextureSource,
    /// Native U/V origin in source-page texels, before signed subtraction.
    pub origin: [u16; 2],
    /// Timer callbacks per frame from `wm.ta`; static textures use one.
    pub divisor: NonZeroU8,
}

/// Resolves texture descriptions and animation timing in numeric texture-ID order.
/// Every `wm.ta` record must match exactly one surface texture and its frame count.
pub fn catalog(
    family: &WorldMapKind,
    metadata: &WorldTextureAnimations,
) -> Result<Vec<TerrainTexture>> {
    let parts: &[&[TerrainTextureEntry]] = match family {
        WorldMapKind::Surface => terrain_textures::SURFACE,
        WorldMapKind::Underwater => terrain_textures::UNDERWATER,
        WorldMapKind::Glacier => terrain_textures::GLACIER,
    };
    let mut seen = vec![false; metadata.entries.len()];
    let textures = parts
        .iter()
        .flat_map(|part| part.iter())
        .map(|(source, origin)| {
            let divisor = match source {
                TerrainTextureSource::Static(_) => NonZeroU8::MIN,
                TerrainTextureSource::Animated {
                    timing_index,
                    frames,
                } => {
                    let entry = metadata.entries.get(*timing_index).with_context(|| {
                        format!("wm.ta sequence {timing_index} has no timing record")
                    })?;
                    let used = seen
                        .get_mut(*timing_index)
                        .context("animation timing index outside record table")?;
                    ensure!(
                        !*used,
                        "wm.ta sequence {timing_index} has multiple textures"
                    );
                    ensure!(
                        usize::from(entry.frame_count.get()) == frames.len(),
                        "wm.ta sequence {timing_index} frame count differs from catalog"
                    );
                    *used = true;
                    entry.clock_divisor
                }
            };
            Ok(TerrainTexture {
                source: source.clone(),
                origin: *origin,
                divisor,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    if *family == WorldMapKind::Surface {
        ensure!(
            seen.iter().all(|used| *used),
            "wm.ta has an animation without a terrain texture"
        );
    }
    Ok(textures)
}
