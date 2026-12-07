//! Follows mesh endpoints and point frames on the fixed clock and orients render poses.
//!
//! Invocation binding supplies positions and reference geometry at birth.
//! Endpoint updates follow actor publication. Mesh clips own the age and lifetime;
//! presentation interpolates endpoints and applies camera roll each render.

use super::{MeshPlacement, MeshSequence};
use crate::{
    actor::ModelPoints,
    catalog::BATTLE_SCALE,
    effect::{
        position::PositionBinding,
        recipe::{MeshBackdrop, SpanRecipe, SpanRoll},
    },
    presentation::action::PlaybackFault,
    turn::clock::TimerHolds,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use log::error;
use std::f32::consts::PI;

/// Follows a camera-facing mesh's source until its clip retires.
pub(crate) struct MeshCamera {
    /// Birth-bound source sampled after fixed actor publication.
    pub source: PositionBinding,
    /// Controller-owned previous source in Bevy world units.
    pub previous: Vec3,
    /// Controller-owned current source in Bevy world units.
    pub current: Vec3,
    /// Definition-owned positive forward view depth in Bevy world units; absence keeps the source depth.
    pub depth: Option<f32>,
    /// Definition-owned choice to place the clip at the camera position; the source is then unused.
    pub eye: bool,
    /// Definition-owned choice to measure local X from the visible area's left edge ([`MeshMotion::EyeLeft`](crate::effect::recipe::MeshMotion::EyeLeft)).
    pub left: bool,
    /// Birth-captured unit rotation from anchor axes to Bevy world axes for local rotation and scale.
    ///
    /// Absence uses the rendered camera's axes. Present axes keep local
    /// translations in camera axes.
    pub axes: Option<Quat>,
    /// Definition-owned background depth and projection; present clips draw behind the stage and every model.
    pub backdrop: Option<MeshBackdrop>,
    /// Definition-owned choice to turn the camera basis so local Z points from the source back along its camera ray.
    pub ray: bool,
}

/// Binds mesh endpoints until the owning clip retires or its parent cancels.
///
/// Effect births insert this through [`MeshPlacement`]. [`advance`]
/// follows fixed sources; [`MeshSpan::pose`] interpolates their world placement.
pub(crate) struct MeshSpan {
    /// Birth-bound source read throughout clip playback.
    pub source: PositionBinding,
    /// Birth-bound destination read throughout clip playback.
    pub target: PositionBinding,
    /// Definition-owned local axis, length and destination offset.
    pub recipe: SpanRecipe,
    /// Definition-owned world-axis placement offset in Bevy world units of an aimed clip; absence stretches the span.
    pub aim: Option<Vec3>,
    /// Controller-owned previous source and destination in Bevy world units.
    pub previous: [Vec3; 2],
    /// Controller-owned current source and destination in Bevy world units.
    pub current: [Vec3; 2],
}

impl MeshSpan {
    /// Supplies interpolated world placement or hides a zero-length span.
    pub(super) fn pose(
        &self,
        fraction: f32,
        camera: Option<&GlobalTransform>,
    ) -> Result<Option<Transform>> {
        let source = self.previous[0].lerp(self.current[0], fraction);
        let target = self.previous[1].lerp(self.current[1], fraction) + self.recipe.offset;
        let displacement = target - source;
        let distance = displacement.length();
        ensure!(
            source.is_finite() && target.is_finite() && distance.is_finite(),
            "effect mesh span endpoints are non-finite"
        );
        let Some(direction) = displacement.try_normalize() else {
            return Ok(None);
        };
        let axis = self.recipe.axis.direction();
        let mut rotation = Quat::from_rotation_arc(axis, direction);
        if let SpanRoll::Eye = &self.recipe.roll {
            let eye = camera
                .context("effect mesh span camera is absent")?
                .translation();
            rotation = eye_rotation(axis, source, target, eye);
        }
        if let SpanRoll::Camera { normal } = &self.recipe.roll {
            let view = camera
                .context("effect mesh span camera is absent")?
                .translation()
                - (source * 0.5 + target * 0.5);
            ensure!(view.is_finite(), "effect mesh span view is non-finite");
            let projected = view - direction * view.dot(direction);
            if let Some(facing) = projected.try_normalize() {
                let normal = rotation * normal.direction();
                let angle = direction
                    .dot(normal.cross(facing))
                    .atan2(normal.dot(facing));
                rotation = Quat::from_axis_angle(direction, angle) * rotation;
            }
        }
        if let Some(offset) = self.aim {
            return Ok(Some(Transform {
                translation: source + offset,
                rotation,
                scale: Vec3::ONE,
            }));
        }
        // Only the selected local axis stretches; clip scale controls growth and thickness.
        let scale = Vec3::ONE + axis.abs() * (distance / self.recipe.length - 1.0);
        Ok(Some(Transform {
            translation: source,
            rotation,
            scale,
        }))
    }
}

/// Returns the [`SpanRoll::Eye`] rotation for a span from `source` to `target` seen from `eye`.
///
/// Positions use Bevy world units; the rule runs in native axes, which convert
/// to Bevy axes by a half turn about X on both sides. Degenerate directions keep
/// the identity for the affected turn.
fn eye_rotation(axis: Vec3, source: Vec3, target: Vec3, eye: Vec3) -> Quat {
    // Bevy world (x, y, z) is native (x, -y, -z) / 0.01; local axes flip the same way.
    let native = |point: Vec3| Vec3::new(point.x, -point.y, -point.z) / BATTLE_SCALE;
    let (start, end, eye) = (native(source), native(target), native(eye));
    let local = Vec3::new(axis.x, -axis.y, -axis.z);
    let span = end - start;
    let horizontal = Vec3::new(span.x, 0.0, span.z).try_normalize();
    let first = horizontal.map_or(Quat::IDENTITY, |horizontal| {
        Quat::from_rotation_arc(local, horizontal)
    });
    let direction = span.try_normalize();
    let second = horizontal
        .zip(direction)
        .map_or(Quat::IDENTITY, |(horizontal, direction)| {
            Quat::from_rotation_arc(horizontal, direction)
        });
    let roll = direction
        .and_then(|direction| {
            // The projection uses the unnormalized span and a Q12 shift.
            let point = start + direction * (span.dot(eye - start) / 4096.0);
            let view = (eye - point).try_normalize()?;
            // Native (0, -1, 0) points up in the world.
            let up = Vec3::NEG_Y;
            let angle = up.cross(view).length().atan2(up.dot(view));
            Some(if direction.cross(view).y > 0.0 {
                -angle
            } else {
                angle
            })
        })
        .unwrap_or(0.0);
    let flip = Quat::from_rotation_x(PI);
    flip * second * first * Quat::from_rotation_x(roll) * flip
}

/// Updates bound mesh endpoints and live point frames after fixed actor publication and before effect births.
///
/// Mesh age has advanced before this pass. Pause holds endpoints; missing sources
/// log and retire the clip, allowing effect completion to drain.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>)>,
    actors: Query<&ModelPoints>,
    mut spans: Query<(Entity, &MeshSequence, &mut MeshPlacement)>,
) {
    for (entity, sequence, mut placement) in &mut spans {
        let Ok((holds, fault)) = roots.get(sequence.root) else {
            continue;
        };
        if fault.is_some() || holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        let update = (|| -> Result<()> {
            match &mut *placement {
                MeshPlacement::Span(span) => {
                    let positions = [
                        span.source.sample(sequence.frame, &actors)?,
                        span.target.sample(sequence.frame, &actors)?,
                    ];
                    span.previous = span.current;
                    span.current = positions;
                }
                MeshPlacement::Camera(camera) => {
                    let position = camera.source.sample(sequence.frame, &actors)?;
                    camera.previous = camera.current;
                    camera.current = position;
                }
                MeshPlacement::Point(point) => {
                    if let Some(source) = &point.source {
                        let frame = source
                            .frame(&actors)?
                            .context("effect mesh point source is not a model point")?;
                        point.previous = point.current;
                        point.current = frame;
                    }
                }
                MeshPlacement::Screen(..) => {}
            }
            Ok(())
        })();
        if let Err(error) = update {
            error!("Battle mesh placement aborted: {error:#}");
            commands.entity(entity).despawn();
        }
    }
}
