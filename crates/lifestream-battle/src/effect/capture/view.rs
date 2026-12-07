//! Freezes capture camera poses and logical viewport crops at image birth.
//!
//! Invocation binding supplies an anchor position in world units. The scene's
//! fixed camera supplies projection and placement. Isolated source rendering
//! retains the resulting view through its finite capture lifetime.

use crate::{
    camera::scene::{CameraPose, CameraRig},
    catalog::BATTLE_SCALE,
    effect::recipe::{CaptureView, HISTORY_SIZE},
};

use anyhow::{bail, ensure, Result};
use bevy::{
    camera::{CameraProjection, SubCameraView},
    prelude::*,
};
use std::f32::consts::PI;

/// Holds a birth-frozen camera view for isolated source rendering.
pub(super) struct CaptureViewSample {
    /// Birth-owned camera pose in Bevy world coordinates.
    pub pose: Transform,
    /// Birth-owned camera projection whose image dimensions set viewport aspect.
    pub projection: Projection,
    /// Birth-owned logical viewport crop; absence renders the full frozen view.
    pub sub_view: Option<SubCameraView>,
}

/// Projects a world point to logical viewport pixels, X right and Y down.
///
/// `translation` and `rotation` are the camera's world pose. The perspective
/// aspect ratio sets the horizontal pixel scale, so a projection with the
/// live viewport aspect matches screen meshes placed by that projection.
/// Points behind the camera return an error.
pub(crate) fn viewport_point(
    translation: Vec3,
    rotation: Quat,
    perspective: &PerspectiveProjection,
    point: Vec3,
) -> Result<Vec2> {
    let local = rotation.inverse() * (point - translation);
    let clip = perspective.get_clip_from_view() * local.extend(1.0);
    ensure!(
        clip.is_finite() && clip.w > 0.0,
        "viewport point is behind the camera or non-finite"
    );
    let ndc = clip.truncate() / clip.w;
    // Clip Y points up; logical viewport Y points down from its top edge.
    let center = Vec2::new(ndc.x + 1.0, 1.0 - ndc.y) * HISTORY_SIZE.as_vec2() * 0.5;
    ensure!(center.is_finite(), "viewport point is non-finite");
    Ok(center)
}

/// Samples a fixed camera view or an anchor-centered logical pixel crop.
///
/// `origin` is the birth-bound world anchor. `size` is the positive output image
/// extent in logical pixels, checked by the capture recipe. `shown` is the
/// fixed-tick view that the screen shows in Bevy world units, a word camera's
/// view when one owns the scene; viewport crops use it so that the image
/// matches the screen. Viewport projection
/// requires a point in front of the camera and finite perspective parameters.
pub(super) fn sample(
    rig: &CameraRig,
    mut projection: Projection,
    shown: &CameraPose,
    view: &CaptureView,
    origin: Vec3,
    size: UVec2,
) -> Result<CaptureViewSample> {
    let mut sub_view = None;
    let pose = match view {
        CaptureView::Scene => rig.pose.transform()?,
        CaptureView::LookAt {
            eye,
            focus,
            up,
            fov,
            ..
        } => {
            let eye = origin + eye;
            let focus = origin + focus;
            ensure!(
                eye.is_finite()
                    && focus.is_finite()
                    && (focus - eye)
                        .try_normalize()
                        .is_some_and(|axis| axis.cross(*up).try_normalize().is_some()),
                "capture source placement is invalid"
            );
            let Projection::Perspective(perspective) = &mut projection else {
                bail!("explicit capture view requires a perspective scene projection");
            };
            perspective.fov = *fov;
            Transform::from_translation(eye).looking_at(focus, *up)
        }
        CaptureView::Native {
            matrix,
            translation,
            fov,
            ..
        } => {
            // Native view = matrix * native offset + translation. With native
            // (x, y, z) = 100 * Bevy (x, -y, -z), the Bevy view is
            // flip * matrix * flip * (world - origin) + flip * translation * 0.01.
            let flip = Mat3::from_diagonal(Vec3::new(1.0, -1.0, -1.0));
            let view = flip * *matrix * flip;
            ensure!(
                view.determinant().abs() > f32::EPSILON,
                "capture native view is singular"
            );
            let inverse = view.inverse();
            let camera = Mat4::from_cols(
                inverse.x_axis.extend(0.0),
                inverse.y_axis.extend(0.0),
                inverse.z_axis.extend(0.0),
                (origin - inverse * (flip * *translation * BATTLE_SCALE)).extend(1.0),
            );
            let pose = Transform::from_matrix(camera);
            // Mutually orthogonal rows make the inverse a rotation after a scale.
            ensure!(
                pose.is_finite()
                    && pose.to_matrix().abs_diff_eq(
                        camera,
                        0.001
                            * camera
                                .to_cols_array()
                                .into_iter()
                                .fold(1.0, |largest: f32, value| largest.max(value.abs()))
                    ),
                "capture native view is not a scaled rotation"
            );
            let Projection::Perspective(perspective) = &mut projection else {
                bail!("native capture view requires a perspective scene projection");
            };
            perspective.fov = *fov;
            pose
        }
        CaptureView::Viewport { .. } => {
            let pose = shown.transform()?;
            let Projection::Perspective(perspective) = &mut projection else {
                bail!("viewport capture requires a perspective scene projection");
            };
            ensure!(
                perspective.fov.is_finite()
                    && perspective.fov > 0.0
                    && perspective.fov < PI
                    && perspective.near.is_finite()
                    && perspective.near > 0.0,
                "viewport capture projection is invalid"
            );
            perspective.aspect_ratio = HISTORY_SIZE.x as f32 / HISTORY_SIZE.y as f32;
            let center = viewport_point(pose.translation, pose.rotation, perspective, origin)?;
            sub_view = Some(SubCameraView {
                full_size: HISTORY_SIZE,
                offset: center - size.as_vec2() * 0.5,
                size,
            });
            pose
        }
    };
    Ok(CaptureViewSample {
        pose,
        projection,
        sub_view,
    })
}
