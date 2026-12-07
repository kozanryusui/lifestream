//! Authors common casting appearances from fixed mesh and sprite samples.
//!
//! Definitions select assets, reflected draws, palettes and birth ages. Samples
//! use dimensionless scales and Bevy battle world displacements. Each appearance
//! is an [`Appearance`] behavior executed through the ordinary mesh and sprite owners.

use super::{AppearanceEntry, AppearanceKind};
use crate::color;
use crate::effect::{
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe,
        MeshSample, RadialSample, SoundPlacement, SoundRecipe, SpriteAngle, SpriteAssetId,
        SpriteChoice, SpriteRecipe, SpriteSample, SpriteTrack, TrackPlane,
    },
    schema::{EffectDefinition, EffectEntry},
};
use lifestream_fixed::{Angle, Q12};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use std::{f32::consts::PI, sync::Arc};

/// Defines appearance-owned zero-based atlas palette rows for orbiting sprite variants.
pub(super) const PALETTES: [u8; 5] = [2, 7, 9, 13, 14];

/// Plays an appearance's sound, its four reflected mesh layers and optional orbiting sprites.
///
/// Mesh layers start at ages 0, 4, 8 and 12. Orbiting sprites start every tick
/// from age 0 through 22 with cycling palettes. The root returns after the last birth.
#[derive(Clone)]
struct Appearance {
    /// One-based sound played at actor slot 0 on the first tick.
    sound: u16,
    /// Definition-local mesh identity of the layers.
    mesh: usize,
    /// Fixed samples of the four X/Z reflections.
    samples: Vec<Arc<[MeshSample]>>,
    /// Orbiting sprite samples; absence omits the sprites.
    track: Option<Arc<SpriteTrack>>,
}

impl EffectBehavior for Appearance {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut effect = context.branch(None, 0);
        if age == 0 {
            effect.start(EffectOperation::sound(SoundRecipe {
                sound: self.sound,
                placement: SoundPlacement::Actors {
                    actors: vec![ActorSlot(0)],
                },
            }))?;
        }
        if [0, 4, 8, 12].contains(&age) {
            for samples in &self.samples {
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(self.mesh),
                    anchor: EffectAnchor::INVOCATION.ground(),
                    animation: MeshAnimation::Samples(samples.clone()),
                    ..MeshRecipe::DEFAULT
                }))?;
            }
        }
        if let Some(track) = &self.track {
            if age < 23 {
                let palette = *PALETTES
                    .get(((age + 1) % 5) as usize)
                    .context("appearance sprite palette is absent")?;
                effect.start(EffectOperation::Sprite(SpriteRecipe {
                    assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                    palettes: SpriteChoice::Fixed(palette),
                    track: Some(track.clone()),
                    ..SpriteRecipe::DEFAULT
                }))?;
            }
        }
        let last = if self.track.is_some() { 22 } else { 12 };
        Ok(if age >= last {
            Flow::Return
        } else {
            Flow::Running
        })
    }
}

/// Authors four appearance entries with sounds and finite visual tails.
pub(super) fn prepare() -> Result<Vec<AppearanceEntry>> {
    let mut entries = Vec::new();
    for (kind, name, sound, mesh) in [
        (AppearanceKind::Expanding, "expanding", 0x0d, 1),
        (AppearanceKind::Rising, "rising", 0x24, 0),
        (AppearanceKind::Contracting, "contracting", 0x1f0, 2),
        (AppearanceKind::Orbiting, "orbiting", 0x1e9, 1),
    ] {
        let samples = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
            .into_iter()
            .map(|signs| mesh_samples(&kind, signs))
            .collect();
        let track = (kind == AppearanceKind::Orbiting).then(|| {
            Arc::new(SpriteTrack {
                plane: TrackPlane::Camera,
                orientation: SpriteAngle::Random,
                samples: (0..8)
                    .map(|age| {
                        // Q12 weight starts at 0x1000 and loses 0x200 per 15 Hz sample.
                        let q = Q12(4096 - age * 512).to_f32();
                        SpriteSample {
                            // Native 200-unit radius and twice-radius perpendicular become 2 and 4 world units.
                            offset: Vec2::new(2.0 * q, 4.0 * (PI * q).sin()),
                            scale: Vec2::splat(0.625 - 0.3125 * q),
                            roll: 0.0,
                            radial: RadialSample::CameraDepth {
                                depth: 5.12,
                                factor: q,
                            },
                        }
                    })
                    .collect::<Vec<_>>()
                    .into(),
            })
        });
        entries.push(AppearanceEntry {
            kind,
            definition: EffectDefinition::new(
                format!("common-appearance-{name}"),
                vec![EffectEntry {
                    name: "start",
                    behavior: Arc::new(Appearance {
                        sound,
                        mesh,
                        samples,
                        track,
                    }),
                }],
            )?,
        });
    }
    Ok(entries)
}

/// Authors 16 fixed mesh samples with reflected X/Z scales and black interpolation.
fn mesh_samples(kind: &AppearanceKind, signs: (f32, f32)) -> Arc<[MeshSample]> {
    (0..16)
        .map(|age| {
            let contracting = *kind == AppearanceKind::Contracting;
            let phase = if contracting { 14 - age } else { age };
            // Native basis scales divide by 0x1000; sine phase units divide by a 0x1000 turn.
            let (xz, y) = if *kind == AppearanceKind::Rising {
                (
                    age as f32 * 1536.0 / 4096.0,
                    age.min(8) as f32 * 3072.0 / 4096.0,
                )
            } else {
                (
                    phase as f32 * 1024.0 / 4096.0,
                    (phase as f32 * 128.0 * Angle::RADIANS_PER_UNIT).sin() + 1.0,
                )
            };
            let fade = if age < 8 {
                if contracting {
                    4096 - age * 512
                } else {
                    0
                }
            } else {
                (age - 8) * 512
            };
            // The Q12 fade becomes an eight-bit control before vertex RGB interpolation.
            MeshSample {
                transform: Transform {
                    scale: Vec3::new(xz * signs.0, y, xz * signs.1),
                    ..default()
                },
                display_mix: color::keep(color::inverse_level(fade)),
                radial: 0.0,
                shape: 0.0,
                phase: 0.0,
                opacity: 1.0,
                linear: Mat3::IDENTITY,
                texture_offset: if contracting {
                    Vec2::new(0.5, 0.0)
                } else {
                    Vec2::ZERO
                },
            }
        })
        .collect::<Vec<_>>()
        .into()
}
