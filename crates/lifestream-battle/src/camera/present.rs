//! Presents scene and effect camera views with eye and focus offsets, view rotations and focal length.
//!
//! The scene rig owns unit-rotation endpoints and focus distance. Presentation
//! interpolates its view, effect word cameras and finite offset tracks before hierarchy propagation.
//! Track world rotations roll the composed view after all offsets.
//! Pause holds current samples. Both render passes receive the same composition.
//!
//! # Projection
//!
//! The vertical field of view is `2 * atan(120 / focal)`: the focal length is
//! in pixels at the 240-pixel viewport height. A focal track overrides the word
//! camera's latched focal length, which overrides the battle default `0x200`.
//! Focal length changes take effect on the next render without interpolation.

use super::{
    modifier::{focal::CameraFocal, pan::CameraPan, CameraModifier},
    scene::{BattleCamera, CameraPose, CameraRig},
    words::WordCamera,
};
use crate::turn::clock::TimerHolds;

use crate::clock::BattleTime;

use bevy::prelude::*;
use log::error;

/// Supplies the battle focal length `0x200` in pixels at the 240-pixel viewport height.
const DEFAULT_FOCAL: f32 = 512.0;

/// Publishes interpolated camera transforms in [`Update`] before propagation.
///
/// Effect-owned [`WordCamera`] controllers replace the scene view, except for
/// yielding lanes, before
/// [`CameraModifier`] tracks add world-space eye and focus offsets. Their
/// world rotations then compose in track iteration order and roll the view: the
/// eye and the focus keep their place and the camera aims with the turned world
/// up. Removal of a track restores the unrolled view. [`CameraFocal`] tracks
/// and the word camera's focal length set the perspective field of view;
/// without either the battle default applies.
/// The base view retains its translation and rotation interpolation; its sampled
/// focus distance locates the look-at point. Invalid contributions log and retire
/// their controller. Removing a scope removes its contribution on this render.
pub(crate) fn advance(
    mut commands: Commands,
    time: BattleTime,
    rigs: Query<(Entity, &CameraRig, Option<&TimerHolds>)>,
    modifiers: Query<(Entity, &CameraModifier)>,
    word_cameras: Query<(Entity, &WordCamera)>,
    focals: Query<&CameraFocal>,
    pans: Query<&CameraPan>,
    mut cameras: Query<(&mut Transform, &mut Projection, &ChildOf), With<BattleCamera>>,
) {
    for (root, rig, holds) in &rigs {
        let fraction = if holds.is_some_and(|holds| holds.paused) {
            1.0
        } else {
            time.overstep_fraction()
        };
        let mut base = if fraction == 1.0 {
            rig.samples.current
        } else {
            rig.samples.interpolated(fraction)
        };
        let distance = rig.previous_distance * (1.0 - fraction)
            + rig.pose.eye.distance(rig.pose.focus) * fraction;
        let mut focus = base.translation + base.rotation * Vec3::NEG_Z * distance;
        let mut focal = word_cameras
            .iter()
            .filter(|(_, camera)| camera.root == root)
            .find_map(|(_, camera)| camera.focal)
            .unwrap_or(DEFAULT_FOCAL);
        for track in &focals {
            if track.root == root {
                focal = track.recipe.sample(track.age);
            }
        }
        let count = word_cameras
            .iter()
            .filter(|(_, camera)| camera.root == root)
            .count();
        if count > 1 {
            error!("Battle word cameras aborted: multiple controllers own the scene view");
            for (entity, camera) in &word_cameras {
                if camera.root == root {
                    commands.entity(entity).despawn();
                }
            }
        } else if let Some((entity, camera)) = word_cameras
            .iter()
            .find(|(_, camera)| camera.root == root)
            .filter(|(_, camera)| !(camera.eye_yields && camera.focus_yields))
        {
            if camera.eye_yields || camera.focus_yields {
                // The scene view supplies the yielding endpoint; the other lane interpolates.
                let pose = CameraPose {
                    eye: if camera.eye_yields {
                        base.translation
                    } else {
                        camera.previous.eye.lerp(camera.current.eye, fraction)
                    },
                    focus: if camera.focus_yields {
                        focus
                    } else {
                        camera.previous.focus.lerp(camera.current.focus, fraction)
                    },
                };
                match pose.transform() {
                    Ok(view) => {
                        base = view;
                        focus = pose.focus;
                    }
                    Err(failure) => {
                        error!("Battle word camera aborted: {failure:#}");
                        commands.entity(entity).despawn();
                    }
                }
            } else {
                let endpoints = camera.previous.transform().and_then(|previous| {
                    camera
                        .current
                        .transform()
                        .map(|current| (previous, current))
                });
                match endpoints {
                    Ok((previous, current)) => {
                        base.translation = previous.translation.lerp(current.translation, fraction);
                        base.rotation = previous.rotation.slerp(current.rotation, fraction);
                        let distance = camera.previous.eye.distance(camera.previous.focus)
                            * (1.0 - fraction)
                            + camera.current.eye.distance(camera.current.focus) * fraction;
                        focus = base.translation + base.rotation * Vec3::NEG_Z * distance;
                    }
                    Err(failure) => {
                        error!("Battle word camera aborted: {failure:#}");
                        commands.entity(entity).despawn();
                    }
                }
            }
        }
        let mut eye_offset = Vec3::ZERO;
        let mut focus_offset = Vec3::ZERO;
        let mut view = base;
        let mut turn = Quat::IDENTITY;
        for (entity, modifier) in &modifiers {
            if modifier.root != root {
                continue;
            }
            let count = modifier.recipe.samples.len();
            if count == 0 || modifier.age >= usize::from(modifier.recipe.ticks) {
                error!("Battle camera offset aborted: display age or sample count is invalid");
                commands.entity(entity).despawn();
                continue;
            }
            let endpoints = modifier
                .recipe
                .samples
                .get(modifier.age.saturating_sub(1) % count)
                .zip(modifier.recipe.samples.get(modifier.age % count));
            let Some((previous, current)) = endpoints else {
                error!("Battle camera offset aborted: display sample is absent");
                commands.entity(entity).despawn();
                continue;
            };
            let sample_turn = previous.turn.slerp(current.turn, fraction);
            let eye = eye_offset + previous.eye * (1.0 - fraction) + current.eye * fraction;
            let look = focus_offset + previous.focus * (1.0 - fraction) + current.focus * fraction;
            let candidate = if eye == Vec3::ZERO && look == Vec3::ZERO {
                Ok(base)
            } else {
                CameraPose {
                    eye: base.translation + eye,
                    focus: focus + look,
                }
                .transform()
            };
            match candidate {
                Ok(candidate) => {
                    view = candidate;
                    eye_offset = eye;
                    focus_offset = look;
                    turn = sample_turn * turn;
                }
                Err(failure) => {
                    error!("Battle camera offset aborted: {failure:#}");
                    commands.entity(entity).despawn();
                }
            }
        }
        if turn != Quat::IDENTITY {
            // Turning the world, the eye and the focus together and aiming with
            // world up shows the same picture as the unturned eye and focus aimed
            // with up `turn⁻¹ * Y`. The pivot of the world turn cancels out.
            let forward = turn * (view.rotation * Vec3::NEG_Z);
            let aimed = Transform::IDENTITY.looking_to(forward, Vec3::Y).rotation;
            view.rotation = (turn.inverse() * aimed).normalize();
        }
        // A scene rotation `p` in camera axes about the eye shows the same picture
        // as the view turned by `p⁻¹` in its own axes.
        for pan in &pans {
            if pan.root == root {
                let rotation = pan.recipe.sample(usize::from(pan.age), fraction);
                view.rotation = (view.rotation * rotation.inverse()).normalize();
            }
        }
        // Focal length is in pixels at the 240-pixel viewport height, so half the
        // height (120) over the focal length is the tangent of half the vertical view angle.
        let fov = 2.0 * (120.0 / focal).atan();
        for (mut transform, mut projection, parent) in &mut cameras {
            if parent.parent() != root {
                continue;
            }
            *transform = view;
            if let Projection::Perspective(perspective) = projection.as_ref() {
                // Rewrites only on change, so unchanged views keep their projection unchanged.
                if perspective.fov != fov {
                    if let Projection::Perspective(perspective) = projection.as_mut() {
                        perspective.fov = fov;
                    }
                }
            }
        }
    }
}
