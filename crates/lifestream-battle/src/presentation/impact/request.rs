//! Starts common impact timelines from delivered recipient requests.
//!
//! Fixed execution samples recipient attachments after actor pose publication.
//! Action bindings select horizontal reflection from projected actor positions.
//! Successful preparation transfers ownership to the action scope; failures retain
//! the request and record a scene fault.

use super::timeline;
use crate::{
    actor::{placement::ActorExtent, ActorAttachments, ModelPoints},
    effect::{common::impacts::ImpactCatalog, sprite::Billboard},
    presentation::{
        action::{ActionPlayback, PlaybackBindings, PlaybackFault},
        reveal::ResultImpact,
    },
};
use lifestream_render::layer::SceneLayer;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::{camera::visibility::RenderLayers, prelude::*};
use log::error;

/// Samples an actor's first fixed attachment and negative radial extent.
///
/// The returned position and distance use Bevy battle world units. Negative
/// selectors, absent fixed poses and non-finite values report preparation errors.
pub(super) fn sample(
    attachments: &ActorAttachments,
    points: &ModelPoints,
    extent: &ActorExtent,
) -> Result<(Vec3, f32)> {
    let index = attachments
        .selectors
        .first()
        .and_then(|index| *index)
        .context("common impact attachment has a negative selector")?;
    let anchor = points
        .fixed
        .as_ref()
        .and_then(|points| points.get(index))
        .context("common impact attachment exceeds the model points")?
        .translation();
    ensure!(anchor.is_finite(), "common impact attachment is non-finite");
    ensure!(
        extent.distance.is_finite(),
        "common impact radial distance is non-finite"
    );
    Ok((anchor, -extent.distance))
}

/// Transfers result impact requests to sampled timelines after fixed model-point publication.
///
/// Reflection compares acting and recipient projected X in the fixed camera pose.
/// Radial placement uses the recipient's negative model extent. Invalid dependencies
/// retain the request and fault the action before any sprite is emitted.
pub(crate) fn spawn(
    mut commands: Commands,
    requests: Query<(Entity, &ResultImpact, &ChildOf)>,
    scopes: Query<(&ActionPlayback, &PlaybackBindings, &ChildOf)>,
    roots: Query<(&ImpactCatalog, &Transform, Option<&PlaybackFault>)>,
    actors: Query<(&ActorAttachments, &ModelPoints, &ActorExtent)>,
    cameras: Query<(&Camera, &Projection, &Transform, &RenderLayers), With<Camera3d>>,
) {
    let battle_layer = RenderLayers::layer(SceneLayer::Battle.id());
    let camera = cameras
        .iter()
        .find(|(camera, _, _, layers)| camera.is_active && layers.intersects(&battle_layer));
    for (entity, request, parent) in &requests {
        let Ok((action, bindings, root)) = scopes.get(parent.parent()) else {
            commands.entity(entity).despawn();
            continue;
        };
        let prepared = (|| -> Result<_> {
            let (catalog, root_transform, fault) = roots
                .get(root.parent())
                .context("common impact scene assets are absent")?;
            if fault.is_some() {
                return Ok(None);
            }
            let sample_actor = |actor| -> Result<_> {
                let (attachments, points, extent) = actors
                    .get(actor)
                    .context("common impact actor attachment state is absent")?;
                sample(attachments, points, extent)
            };
            let (acting, _) = sample_actor(bindings.acting)?;
            let (anchor, radial) = sample_actor(request.target)?;
            let (_, projection, camera_transform, _) =
                camera.context("common impact camera is absent")?;
            let camera = GlobalTransform::from(*root_transform).mul_transform(*camera_transform);
            let affine = camera.affine();
            let determinant = affine.matrix3.determinant();
            ensure!(
                affine.is_finite() && determinant.is_finite() && determinant.abs() > f32::EPSILON,
                "common impact camera is singular"
            );
            let clip_from_world = projection.get_clip_from_view() * camera.to_matrix().inverse();
            let project_x = |point: Vec3| -> Result<f32> {
                let projected = clip_from_world * point.extend(1.0);
                ensure!(
                    projected.is_finite() && projected.w.abs() > f32::EPSILON,
                    "common impact actor projection is invalid"
                );
                Ok(projected.x / projected.w)
            };
            let mirrored = project_x(acting)? < project_x(anchor)?;
            timeline::start(
                &mut commands,
                root.parent(),
                parent.parent(),
                request.impact,
                catalog,
                Billboard {
                    anchor,
                    radial,
                    offset: Vec3::ZERO,
                    roll: 0.0,
                    scale: Vec2::new(if mirrored { -1.0 } else { 1.0 }, 1.0),
                },
            )
            .map(Some)
        })();
        match prepared {
            Ok(Some(_)) => {
                commands.entity(entity).despawn();
            }
            Ok(None) => {}
            Err(failure) => {
                let description = format!("common impact failed: {failure:#}");
                error!("{description}");
                commands.entity(root.parent()).insert(PlaybackFault {
                    action: action.resolved.id,
                    description,
                });
            }
        }
    }
}
