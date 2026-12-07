//! Builds one-frame sprite and mesh draws at native world points for definitions that simulate their children.
//!
//! Definitions that keep the original's child records in their behavior draw
//! each record once per battle frame. [`world_frame`] captures a world-axis
//! frame at the origin on age 0; [`SpriteDraw`] and [`MeshDraw`] place their
//! draws at native points in that frame, converted to Bevy as
//! `(x, -y, -z) * 0.01`.
//!
//! Callers convert the original's raw request values to the draw factors with
//! [`color::modulation`] (sprite RGB bytes and mesh control words) and
//! [`color::inverse_level`] (mesh inverse control words).
//!
//! Mesh factors scale the mesh's RGB and keep its alpha. They hold for the black
//! packed tint that every battle frame starts with; the original draws a
//! black tint as no tint.

use crate::native::world;

use lifestream_battle::authoring::{
    color,
    recipe::{
        AnchorRadial, ContinuityKey, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ParticleRecipe, SpriteAngle,
        SpriteAssetId, SpriteChoice, SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe,
        SpriteRotation, SpriteScale,
    },
    BATTLE_SCALE,
};

use bevy::prelude::*;
use std::sync::Arc;

/// Identifies the world-axis frame slot that [`world_frame`] captures.
pub(crate) const WORLD: usize = 0;

/// Captures the world-axis frame at the world origin in slot [`WORLD`].
///
/// Definitions start it on age 0, before the first draw of the tick.
pub(crate) fn world_frame() -> EffectOperation {
    EffectOperation::CaptureFrame(FrameRecipe {
        slot: FrameSlot(WORLD),
        origin: EffectAnchor::INVOCATION,
        // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
        axes: Vec3::ZERO,
        heading: FrameHeading::Direction(Vec3::Z),
        offset: Vec3::ZERO,
        reach: None,
        floor: false,
    })
}

/// Marks a sprite, particle or mesh clip draw as a draw of the object that `key` names.
///
/// The draw continues the previous frame's draw with the same key, so an object
/// that the effect redraws on every frame moves smoothly between battle frames.
/// A sprite becomes a still particle, which carries the key. Other operations
/// stay unchanged.
pub(crate) fn continued(operation: EffectOperation, key: u16) -> EffectOperation {
    match operation {
        EffectOperation::Sprite(sprite) => EffectOperation::ParticleBurst(ParticleRecipe {
            sprite,
            continuity: Some(ContinuityKey(key)),
            ..ParticleRecipe::DEFAULT
        }),
        EffectOperation::ParticleBurst(mut recipe) => {
            recipe.continuity = Some(ContinuityKey(key));
            EffectOperation::ParticleBurst(recipe)
        }
        EffectOperation::Mesh(mut recipe) => {
            recipe.continuity = Some(ContinuityKey(key));
            EffectOperation::Mesh(recipe)
        }
        operation => operation,
    }
}

/// Describes a sprite group drawn for one battle frame.
pub(crate) struct SpriteDraw {
    /// Sprite bank.
    pub bank: SpriteAssetId,
    /// Palette row that the bank binds.
    pub palette: u8,
    /// Zero-based group of the bank.
    pub group: usize,
    /// Native world point.
    pub point: IVec3,
    /// Dimensionless quad X/Y scale (Q12 / `0x1000`); negative values reflect.
    pub scale: Vec2,
    /// Display gray in `0..=1`.
    pub gray: f32,
    /// Quad orientation.
    pub orientation: SpriteOrientation,
    /// Quad-local Z roll in radians.
    pub roll: f32,
}

impl SpriteDraw {
    /// Builds a camera-facing draw without roll.
    pub(crate) fn facing(
        bank: SpriteAssetId,
        palette: u8,
        group: usize,
        point: IVec3,
        scale: f32,
        gray: f32,
    ) -> Self {
        Self {
            bank,
            palette,
            group,
            point,
            scale: Vec2::splat(scale),
            gray,
            orientation: SpriteOrientation::Camera,
            roll: 0.0,
        }
    }

    /// Builds the sprite operation.
    pub(crate) fn operation(self) -> EffectOperation {
        EffectOperation::Sprite(SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world(self.point)).unshifted(),
            assets: SpriteChoice::Fixed(self.bank),
            palettes: SpriteChoice::Fixed(self.palette),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(self.group),
                ticks: 1,
            },
            color: SpriteColor::gray(self.gray),
            scale: SpriteScale::Fixed { scale: self.scale },
            rotation: SpriteRotation {
                phase: SpriteAngle::Fixed { angle: self.roll },
                speed: 0.0,
            },
            orientation: self.orientation,
            ..SpriteRecipe::DEFAULT
        })
    }

    /// Builds the sprite operation moved along the camera ray by a native distance.
    ///
    /// Negative distances move toward the camera. Native units convert to Bevy
    /// world units at 0.01.
    pub(crate) fn operation_toward(self, radial: i32) -> EffectOperation {
        let mut operation = self.operation();
        if let EffectOperation::Sprite(recipe) = &mut operation {
            recipe.anchor.radial = AnchorRadial::Fixed {
                distance: radial as f32 * BATTLE_SCALE,
            };
        }
        operation
    }
}

/// Describes a mesh drawn for one battle frame.
pub(crate) struct MeshDraw {
    /// Mesh asset.
    pub mesh: MeshAssetId,
    /// Native world point.
    pub point: IVec3,
    /// Bevy rotation of the mesh.
    pub rotation: Quat,
    /// Dimensionless scale per mesh-local axis (Q12 / `0x1000`).
    pub scale: Vec3,
    /// RGB factor in `0..=1`.
    pub factor: f32,
}

impl MeshDraw {
    /// Builds the mesh operation.
    pub(crate) fn operation(self) -> EffectOperation {
        let sample = MeshSample {
            transform: Transform {
                rotation: self.rotation,
                scale: self.scale,
                ..Transform::IDENTITY
            },
            display_mix: color::keep(self.factor),
            ..MeshSample::IDENTITY
        };
        EffectOperation::Mesh(MeshRecipe {
            anchor: EffectAnchor::frame(WORLD, world(self.point)).unshifted(),
            mesh: self.mesh,
            animation: MeshAnimation::Samples(Arc::new([sample])),
            ..MeshRecipe::DEFAULT
        })
    }
}
