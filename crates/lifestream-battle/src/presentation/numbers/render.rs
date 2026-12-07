//! Spawns result glyphs and projects their sampled anchors each rendered frame.
//!
//! Fixed spawning consumes requests after model-point publication. Projection
//! runs after scene transform propagation and before visibility checks, publishing
//! glyph world transforms in the common UI camera's logical coordinate space.

use super::{
    layout,
    state::{NumberDisplay, BOUNCE},
};
use crate::art::BattleResultGlyphs;
use crate::{
    actor::{ActorAttachments, ModelPoints},
    presentation::{
        self,
        action::{ActionPlayback, PlaybackFault},
        reveal::NumberRequest,
    },
};
use lifestream_render::layer::{SceneLayer, UiPlane};
use lifestream_ui::{
    camera::{UiFrame, UI_HEIGHT},
    canvas::UiCanvas,
    LifestreamUi, UiPointLowRes,
};

use crate::clock::BattleTime;
use anyhow::{ensure, Context as ContextExt, Result};

use bevy::{camera::visibility::RenderLayers, prelude::*};
use log::error;

/// Samples attachments and creates number glyphs in [`FixedUpdate`] after model points publish.
///
/// Missing attachments or invalid amounts retain the request and fault its action.
/// The sampled anchor stays fixed while subsequent camera movement changes projection.
pub(crate) fn spawn(
    mut commands: Commands,
    mut ui: LifestreamUi,
    glyphs: Res<BattleResultGlyphs>,
    requests: Query<(Entity, &NumberRequest, &ChildOf)>,
    actors: Query<(&ActorAttachments, &ModelPoints)>,
    scopes: Query<(&ActionPlayback, &ChildOf)>,
    faults: Query<&PlaybackFault>,
) {
    for (entity, request, parent) in &requests {
        let Ok((action, root)) = scopes.get(parent.parent()) else {
            commands.entity(entity).despawn();
            continue;
        };
        if faults.get(root.parent()).is_ok() {
            continue;
        }
        let prepared = (|| -> Result<_> {
            let placements = layout::prepare(&request.outcome, &glyphs)?;
            let (attachments, points) = actors
                .get(request.target)
                .context("number recipient attachment state is absent")?;
            let index = attachments
                .selectors
                .first()
                .and_then(|index| *index)
                .context("number attachment has a negative selector")?;
            let anchor = points
                .fixed
                .as_ref()
                .and_then(|points| points.get(index))
                .context("number attachment exceeds the published model points")?
                .translation();
            ensure!(anchor.is_finite(), "number attachment is not finite");
            Ok((placements, anchor))
        })();
        let (placements, anchor) = match prepared {
            Ok(prepared) => prepared,
            Err(failure) => {
                let description = format!("number display failed: {failure:#}");
                error!("{description}");
                commands.entity(root.parent()).insert(PlaybackFault {
                    action: action.resolved.id,
                    description,
                });
                continue;
            }
        };
        if !placements.is_empty() {
            let number = commands
                .spawn((
                    NumberDisplay {
                        result: request.result.clone(),
                        anchor,
                        age: 0,
                    },
                    Transform::default(),
                    Visibility::Hidden,
                    ChildOf(parent.parent()),
                ))
                .id();
            let canvas =
                UiCanvas::new_child(RenderLayers::layer(UiPlane::Battle.id()), UI_HEIGHT, number);
            for placement in placements {
                ui.atlas_sprite(
                    &mut commands,
                    &canvas,
                    &placement.sprite,
                    UiPointLowRes::new(placement.position.x, placement.position.y),
                    UiPlane::CONTENT_Z,
                );
            }
        }
        commands.entity(entity).despawn();
    }
}

/// Projects numbers after transform propagation and before visibility propagation in [`PostUpdate`].
///
/// Screen positions use logical UI pixels. Glyph transforms are published here
/// after scene propagation so camera movement and interpolated bounce appear in
/// the same frame. Projection failure hides the frame without changing logic age.
pub(crate) fn project(
    time: BattleTime,
    cameras: Query<(&Camera, &GlobalTransform, &RenderLayers), With<Camera3d>>,
    mut numbers: Query<
        (
            &NumberDisplay,
            &mut Transform,
            &mut GlobalTransform,
            &mut Visibility,
            &Children,
        ),
        Without<Camera3d>,
    >,
    mut glyphs: Query<
        (&Transform, &mut GlobalTransform),
        (Without<NumberDisplay>, Without<Camera3d>),
    >,
) {
    let battle_layer = RenderLayers::layer(SceneLayer::Battle.id());
    let camera = cameras
        .iter()
        .find(|(camera, _, layers)| camera.is_active && layers.intersects(&battle_layer));
    for (number, mut transform, mut global, mut visibility, children) in &mut numbers {
        let placed = 'place: {
            if number.age == 0 {
                break 'place false;
            }
            let Some((camera, camera_transform, _)) = camera else {
                break 'place false;
            };
            let affine = camera_transform.affine();
            let determinant = affine.matrix3.determinant();
            if !affine.is_finite()
                || !determinant.is_finite()
                || determinant.abs() <= f32::EPSILON
                || !camera.clip_from_view().is_finite()
            {
                break 'place false;
            }
            let Some(viewport) = camera.logical_viewport_rect() else {
                break 'place false;
            };
            let size = viewport.size();
            if !size.is_finite() || size.x <= 0.0 || size.y <= 0.0 || !number.anchor.is_finite() {
                break 'place false;
            }
            let Ok(position) = camera.world_to_viewport(camera_transform, number.anchor) else {
                break 'place false;
            };
            let Some(frame) = UiFrame::new(size) else {
                break 'place false;
            };
            let position = frame.to_frame(position - viewport.min);
            if !position.is_finite() {
                break 'place false;
            }
            let index = usize::from(number.age.saturating_sub(1));
            let Some(current) = BOUNCE.get(index) else {
                break 'place false;
            };
            let Some(previous) = BOUNCE.get(index.saturating_sub(1)) else {
                break 'place false;
            };
            let bounce = previous + (current - previous) * time.overstep_fraction();
            // The clamp keeps the digits 24 columns and 16 rows inside the visible
            // window area, which is the 320 by 240 screen at a 4:3 aspect ratio.
            let x = position
                .x
                .clamp(frame.left() + 24.0, frame.left() + frame.size.x - 24.0);
            let y = (position.y - bounce).clamp(16.0, frame.size.y - 16.0);
            // Glyph-local Y already includes the canvas height; the root supplies its negative screen offset.
            transform.translation = Vec3::new(x, -y, 0.0);
            *global = GlobalTransform::from(*transform);
            for child in children.iter() {
                if let Ok((local, mut glyph_global)) = glyphs.get_mut(child) {
                    *glyph_global = global.mul_transform(*local);
                }
            }
            true
        };
        visibility.set_if_neq(presentation::shown(placed));
    }
}
