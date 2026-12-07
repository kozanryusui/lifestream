//! Plays finite mesh clips with interpolated transforms, vertex colors and UV displacement.
//!
//! Catalog bindings own geometry and material templates. Each birth captures its
//! world anchor or binds position sources and owns material instances beneath
//! the effect scope. Fixed updates select samples and endpoints; render updates
//! publish interpolated world transforms.
//! Exhaustion and faults retire the controller and every part.

pub(crate) mod fragment;
pub(crate) mod point;
mod screen;
pub(crate) mod span;

use crate::effect::runtime::result::LastSample;
use point::MeshPoint;
use span::{MeshCamera, MeshSpan};

use crate::camera::frame;
use crate::{
    effect::{
        geometry::{MeshInstance, ShapeGeometry},
        recipe::MeshSample,
        screen_layer,
    },
    presentation::action::PlaybackFault,
    turn::clock::TimerHolds,
};
use lifestream_render::layer::SceneLayer;
use lifestream_render::model::{ModelDepth, ModelMaterial};

use crate::clock::BattleTime;
use anyhow::{bail, ensure, Context as ContextExt, Result};

use bevy::{
    camera::visibility::{NoFrustumCulling, RenderLayers},
    math::Affine3A,
    mesh::{PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use log::error;
use std::{ops::Range, sync::Arc};

/// Binds static geometry to the material cloned for each mesh birth.
pub(crate) struct MeshPart {
    /// Catalog-owned geometry in mesh-local Bevy world units or logical pixels, selected by placement.
    pub mesh: Handle<Mesh>,
    /// Catalog-owned material template retaining texture, blend and depth settings.
    pub material: ModelMaterial,
    /// Asset-owned shape inputs; absence keeps geometry immutable during playback.
    pub shape: Option<Arc<ShapeGeometry>>,
}

/// Retains a finite mesh clip until exhaustion or parent cancellation.
///
/// [`spawn`] produces this component. [`advance`] selects fixed samples;
/// [`present`] interpolates them each render. The parent hierarchy owns cancellation.
#[derive(Component)]
pub(crate) struct MeshSequence {
    /// Scene-owned root supplying pause and cancellation state during the clip.
    pub root: Entity,
    /// Birth-captured origin in Bevy world units or local pixel displacement for screen placement.
    pub anchor: Vec3,
    /// Definition-owned samples in 15 Hz display order.
    pub samples: Arc<[MeshSample]>,
    /// Sequence-owned zero-based current sample, beginning at zero on birth.
    pub frame: usize,
    /// Predecessor's last sample relative to `anchor`, interpolated toward the first sample.
    ///
    /// Absence holds the first sample for the first presented interval.
    pub lead: Option<MeshSample>,
}

/// Multiplies the eye distance of backdrop geometry so that it passes the near clipping plane.
///
/// [`present`] scales backdrop poses about the eye by this factor. The
/// projection does not change, because it divides by depth.
const BACKDROP_DISTANCE: f32 = 16.0;

/// Marks material-bound parts whose parent owns their mesh samples.
#[derive(Component)]
pub(crate) struct MeshVisual;

/// Scales a [`MeshSequence`] sized to the 320 by 240 view to the visible area.
///
/// Invocation application inserts it beside the sequence for covering and
/// widening recipes. [`present`] scales the camera-local X, and for
/// [`ViewCover::Zoom`] also Y, of the published pose about the view axis, so
/// the screen image scales about the view center and depth order does not change.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) enum ViewCover {
    /// Zooms both axes until the image fills the visible area
    /// ([`crate::effect::recipe::ScreenOrigin::Cover`] and
    /// [`crate::effect::recipe::MeshSizing::Cover`]).
    Zoom,
    /// Stretches X by the visible width ratio
    /// ([`crate::effect::recipe::MeshSizing::Widen`]).
    Widen,
}

/// Binds an alternate image to a mesh birth for a range of clip ages.
///
/// Invocation binding resolves [`crate::effect::recipe::MeshAlternate`] into
/// this value before [`spawn`].
#[derive(Clone)]
pub(crate) struct MeshAlternateBinding {
    /// Definition-owned image sampled on the alternate ages.
    pub image: Handle<Image>,
    /// Definition-owned nonempty clip ages in battle frames, ending within the clip.
    pub ages: Range<usize>,
}

/// Retains a part's birth and alternate textures and geometry.
///
/// [`spawn`] inserts this beside the part's material; [`present`] selects the
/// alternate image and flat-shaded geometry on the listed sample indices and
/// the birth image and geometry on the other indices.
#[derive(Component)]
pub(crate) struct MeshAlternatePart {
    /// Birth-owned texture of the part's material; absence draws untextured.
    ordinary_image: Option<Handle<Image>>,
    /// Birth-owned geometry with interpolated corner colors.
    ordinary_mesh: Handle<Mesh>,
    /// Definition-owned image sampled on the alternate ages.
    image: Handle<Image>,
    /// Birth-owned copy of the geometry whose triangles take their first corner's color.
    mesh: Handle<Mesh>,
    /// Definition-owned sample indices that draw the alternate.
    ages: Range<usize>,
}

/// Retains the birth material's normalized alpha and cutout mode for mesh-curve opacity.
///
/// [`spawn`] captures these values; [`present`] multiplies the alpha by the
/// interpolated sample until the owning clip retires. A cutout material cannot
/// show partial opacity, so [`present`] blends it by alpha while the sample
/// opacity is below 1 and restores the cutout at full opacity.
#[derive(Component)]
pub(crate) struct MeshAlpha {
    /// Birth-owned alpha in `0..=1`, before the animation's opacity multiplier.
    pub alpha: f32,
    /// Birth-owned cutout mode; `None` for materials that blend or draw opaque.
    pub cutout: Option<AlphaMode>,
}

/// Selects view-dependent placement throughout a mesh clip's lifetime.
///
/// Effect births insert this beside [`MeshSequence`]. Fixed publication updates
/// span endpoints; [`present`] applies the current view and interpolated pose.
#[derive(Component)]
pub(crate) enum MeshPlacement {
    /// Follows endpoints and stretches the mesh between them.
    Span(
        /// Controller-owned endpoint bindings and fixed samples.
        MeshSpan,
    ),
    /// Uses the current camera basis, or a basis that follows the camera ray, at the clip's bound world source or on its camera ray.
    Camera(
        /// Controller-owned source binding and fixed positions.
        MeshCamera,
    ),
    /// Applies the local pose in a live or birth-sampled model point frame.
    Point(
        /// Controller-owned point source and fixed frames.
        MeshPoint,
    ),
    /// Places mesh-local logical pixels at a viewport origin.
    Screen(
        /// Controller-owned fixed or projected origin.
        ScreenCenter,
        /// Controller-owned native view units per logical pixel; the plane then lies at that many focal lengths. Absence keeps the default plane distance.
        Option<f32>,
    ),
}

/// Selects the logical viewport origin of a screen-placed clip.
pub(crate) enum ScreenCenter {
    /// Uses a fixed origin in logical viewport pixels, X right and Y down.
    Fixed(
        /// Birth-bound origin.
        Vec2,
    ),
    /// Projects a world point through the live battle camera on every rendered frame.
    ///
    /// The origin is `c + (clamp(p, bounds) - c) * follow` with the viewport
    /// center `c = (160, 120)` and the projected point `p` in logical viewport pixels.
    Projected {
        /// Birth-bound world point in Bevy world units.
        position: Vec3,
        /// Definition-owned inclusive clamp range in logical viewport pixels, X right and Y down.
        bounds: Rect,
        /// Definition-owned fraction of the clamped offset from the viewport center.
        follow: f32,
    },
}

/// Starts a finite mesh clip after this tick's [`advance`] barrier.
///
/// Callers check nonempty geometry and sample bindings before submission. Material
/// instances belong to this birth so simultaneous clips can animate different colors.
/// The returned controller accepts optional endpoint placement before commands flush.
/// Shape inputs clone geometry per birth. Missing templates or shape bindings return
/// an error before entity creation. A raw screen `backdrop` depth draws every part
/// in the battle background pass without depth, ordered with screen layers.
/// An `alternate` binding builds a flat-shaded copy of every part's geometry;
/// it requires parts without shape inputs.
pub(crate) fn spawn(
    commands: &mut Commands,
    materials: &mut Assets<ModelMaterial>,
    meshes: &mut Assets<Mesh>,
    root: Entity,
    owner: Entity,
    anchor: Vec3,
    samples: Arc<[MeshSample]>,
    parts: &[MeshPart],
    backdrop: Option<f32>,
    alternate: Option<&MeshAlternateBinding>,
    lead: Option<MeshSample>,
) -> Result<Entity> {
    ensure!(
        samples.iter().all(|sample| sample.shape == 0.0)
            || parts.iter().any(|part| part.shape.is_some()),
        "mesh clip uses shape weights without shape inputs"
    );
    ensure!(
        alternate.is_none() || parts.iter().all(|part| part.shape.is_none()),
        "mesh clip alternate requires parts without shape inputs"
    );
    let mut flat = Vec::new();
    if alternate.is_some() {
        for part in parts {
            let source = meshes
                .get(&part.mesh)
                .context("mesh alternate template is absent")?;
            flat.push(meshes.add(flat_shaded(source)?));
        }
    }
    let mut geometry = Vec::with_capacity(parts.len());
    for part in parts {
        let mesh = if part.shape.is_some() {
            let mesh = meshes
                .get(&part.mesh)
                .context("mesh shape template is absent")?
                .clone();
            meshes.add(mesh)
        } else {
            part.mesh.clone()
        };
        geometry.push(mesh);
    }
    let controller = commands
        .spawn((
            MeshSequence {
                root,
                anchor,
                samples,
                frame: 0,
                lead,
            },
            Transform::default(),
            Visibility::Inherited,
            ChildOf(owner),
        ))
        .id();
    for (index, (part, mesh)) in parts.iter().zip(geometry).enumerate() {
        let mut material = part.material.clone();
        let layer = match backdrop {
            Some(depth) => {
                // Background parts sort with screen layers by raw depth and draw without depth.
                material.depth = ModelDepth::Disabled;
                material.depth_bias = screen_layer::sort_bias(depth);
                SceneLayer::BattleBackground
            }
            None => SceneLayer::Battle,
        };
        let mut visual = commands.spawn((
            MeshVisual,
            MeshAlpha {
                alpha: part.material.alpha(),
                cutout: matches!(part.material.alpha_mode, AlphaMode::Mask(_))
                    .then(|| part.material.alpha_mode),
            },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(materials.add(material)),
            Transform::default(),
            Visibility::Hidden,
            RenderLayers::layer(layer.id()),
            ChildOf(controller),
        ));
        if let (Some(alternate), Some(flat)) = (alternate, flat.get(index)) {
            visual.insert(MeshAlternatePart {
                ordinary_image: part.material.base_color_texture.clone(),
                ordinary_mesh: mesh.clone(),
                image: alternate.image.clone(),
                mesh: flat.clone(),
                ages: alternate.ages.clone(),
            });
        }
        if let Some(shape) = &part.shape {
            // Deformed vertices can leave the template bounds between render updates.
            visual.insert((
                MeshInstance {
                    mesh,
                    shape: shape.clone(),
                    written: None,
                },
                NoFrustumCulling,
            ));
        }
    }
    Ok(controller)
}

/// Copies triangle-list geometry so that each triangle takes its first corner's color.
///
/// Shared vertices are split first, so neighboring triangles keep their own colors.
fn flat_shaded(source: &Mesh) -> Result<Mesh> {
    ensure!(
        source.primitive_topology() == PrimitiveTopology::TriangleList,
        "mesh alternate requires triangle lists"
    );
    let mut mesh = source.clone();
    mesh.try_duplicate_vertices()
        .context("mesh alternate geometry is not accessible")?;
    let colors = mesh
        .try_attribute_mut_option(Mesh::ATTRIBUTE_COLOR)
        .context("mesh alternate colors are not accessible")?;
    // Geometry without vertex colors draws white on every corner, so it is already flat.
    match colors {
        Some(VertexAttributeValues::Float32x4(colors)) => {
            for triangle in colors.chunks_mut(3) {
                if let Some(first) = triangle.first().copied() {
                    triangle.fill(first);
                }
            }
        }
        Some(_) => bail!("mesh alternate colors are not normalized RGBA"),
        None => {}
    }
    Ok(mesh)
}

/// Advances existing mesh clips before births in [`FixedUpdate`].
///
/// Pause and pending scene cancellation hold age. Missing roots and exhausted
/// samples retire the clip so completion waits can drain. Missing geometry
/// aborts the controller even when rendering has stopped.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>)>,
    meshes: Res<Assets<Mesh>>,
    parts: Query<&Mesh3d, With<MeshVisual>>,
    mut sequences: Query<(Entity, &mut MeshSequence, &Children)>,
) {
    for (entity, mut sequence, children) in &mut sequences {
        if children
            .iter()
            .any(|child| parts.get(child).is_ok_and(|mesh| !meshes.contains(&mesh.0)))
        {
            error!("Battle mesh clip aborted: geometry is absent");
            commands.entity(entity).despawn();
            continue;
        }
        let Ok((holds, fault)) = roots.get(sequence.root) else {
            commands.entity(entity).despawn();
            continue;
        };
        if fault.is_some() || holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        match sequence.frame.checked_add(1) {
            Some(next) if next < sequence.samples.len() => sequence.frame = next,
            _ => {
                commands.entity(entity).despawn();
            }
        }
    }
}

/// Publishes interpolated mesh poses after propagation and before visibility checks.
///
/// Scene pause holds the current sample. Invalid poses or material
/// handles log and abort the clip, allowing its effect's completion to drain.
/// Collapsed scale axes hide the sample while the fixed clock continues.
/// Effect world placement stays authoritative regardless of parent transforms.
pub(crate) fn present(
    mut commands: Commands,
    time: BattleTime,
    holds: Query<&TimerHolds>,
    sequences: Query<(&MeshSequence, Option<&MeshPlacement>, Option<&ViewCover>)>,
    cameras: Query<
        (&Camera, &GlobalTransform, &RenderLayers, &Projection),
        (With<Camera3d>, Without<MeshVisual>),
    >,
    mut materials: ResMut<Assets<ModelMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut parts: Query<
        (
            &ChildOf,
            &MeshMaterial3d<ModelMaterial>,
            &MeshAlpha,
            Option<&mut MeshInstance>,
            Option<&MeshAlternatePart>,
            &mut Mesh3d,
            &mut GlobalTransform,
            &mut Visibility,
        ),
        With<MeshVisual>,
    >,
) {
    let layer = RenderLayers::layer(SceneLayer::Battle.id());
    let view = cameras
        .iter()
        .find(|(camera, _, layers, _)| camera.is_active && layers.intersects(&layer));
    let camera = view.map(|(_, pose, _, _)| pose);
    for (parent, material, alpha, instance, alternate, mut geometry, mut global, mut visibility) in
        &mut parts
    {
        *visibility = Visibility::Hidden;
        let entity = parent.parent();
        let Ok((sequence, placement, cover)) = sequences.get(entity) else {
            continue;
        };
        let current = sequence.samples.get(sequence.frame);
        let previous = match (&sequence.lead, sequence.frame) {
            (Some(lead), 0) => Some(lead),
            _ => sequence.samples.get(sequence.frame.saturating_sub(1)),
        };
        let (Some(current), Some(previous)) = (current, previous) else {
            error!("Battle mesh clip aborted: sample is absent");
            commands.entity(entity).despawn();
            continue;
        };
        let fraction = if holds.get(sequence.root).is_ok_and(|holds| holds.paused) {
            1.0
        } else {
            time.overstep_fraction()
        };
        let mut world = Transform {
            translation: previous
                .transform
                .translation
                .lerp(current.transform.translation, fraction),
            rotation: previous
                .transform
                .rotation
                .slerp(current.transform.rotation, fraction),
            scale: previous
                .transform
                .scale
                .lerp(current.transform.scale, fraction),
        };
        let backdrop = match placement {
            Some(MeshPlacement::Camera(source)) => source.backdrop.as_ref(),
            _ => None,
        };
        let projection = backdrop.and_then(|backdrop| backdrop.projection);
        let backdrop = backdrop.is_some();
        let placement = match placement {
            Some(MeshPlacement::Span(span)) => match span.pose(fraction, camera) {
                Ok(Some(mut placement)) => {
                    let radial = previous.radial * (1.0 - fraction) + current.radial * fraction;
                    if radial != 0.0 {
                        // Moves the whole span along the camera ray through its source.
                        let ray = camera.and_then(|camera| {
                            (placement.translation - camera.translation()).try_normalize()
                        });
                        let Some(ray) = ray else {
                            error!("Battle mesh span aborted: camera ray is unavailable");
                            commands.entity(entity).despawn();
                            continue;
                        };
                        placement.translation += ray * radial;
                    }
                    Some(placement)
                }
                Ok(None) => continue,
                Err(error) => {
                    error!("Battle mesh span aborted: {error:#}");
                    commands.entity(entity).despawn();
                    continue;
                }
            },
            Some(MeshPlacement::Camera(source)) => {
                let Some(camera) = camera else {
                    error!("Battle camera mesh aborted: battle camera is absent");
                    commands.entity(entity).despawn();
                    continue;
                };
                // A wider window adds columns at the left; the 4:3 frame's half width at
                // camera-local depth d is d * tan(fov_y / 2) * 4 / 3, and the visible
                // area is wider by the ratio of the window width to the frame width.
                if source.left {
                    if let Some((view_camera, _, _, Projection::Perspective(perspective))) = view {
                        let ratio = frame::visible_ratio(view_camera).x;
                        let depth = -world.translation.z;
                        world.translation.x -= depth
                            * (perspective.fov * 0.5).tan()
                            * (4.0 / 3.0)
                            * (ratio - 1.0).max(0.0);
                    }
                }
                let mut position = if source.eye {
                    camera.translation()
                } else {
                    source.previous.lerp(source.current, fraction)
                };
                if let Some(depth) = source.depth {
                    // Moves the source along its camera ray to the fixed forward view depth.
                    let ray = position - camera.translation();
                    let forward = ray.dot(camera.forward().as_vec3());
                    if !(forward > 0.0 && forward.is_finite()) {
                        continue;
                    }
                    position = camera.translation() + ray * (depth / forward);
                }
                let radial = previous.radial * (1.0 - fraction) + current.radial * fraction;
                if radial != 0.0 {
                    let Some(ray) = (position - camera.translation()).try_normalize() else {
                        error!("Battle camera mesh aborted: camera ray is degenerate");
                        commands.entity(entity).despawn();
                        continue;
                    };
                    position += ray * radial;
                }
                match &source.axes {
                    // Anchor axes keep the local translation in camera axes.
                    Some(axes) => {
                        let offset = camera.rotation() * world.translation;
                        world.translation = Vec3::ZERO;
                        Some(Transform {
                            translation: position + offset,
                            rotation: *axes,
                            scale: Vec3::ONE,
                        })
                    }
                    None => {
                        let mut rotation = camera.rotation();
                        if source.ray {
                            // The ray basis is built in native view axes (X right, Y down,
                            // Z forward), which are the camera-local Bevy axes with Y and Z negated.
                            let local = rotation.inverse() * (position - camera.translation());
                            let Some(direction) =
                                Vec3::new(local.x, -local.y, -local.z).try_normalize()
                            else {
                                continue;
                            };
                            let Some(side) =
                                Vec3::new(direction.z, 0.0, -direction.x).try_normalize()
                            else {
                                continue;
                            };
                            let Some(up) = direction.cross(side).try_normalize() else {
                                continue;
                            };
                            // Converting the native basis B to Bevy axes is C * B * C with
                            // C = diag(1, -1, -1), which negates rows 1 and 2 and columns 1 and 2.
                            let bevy = |column: Vec3| Vec3::new(column.x, -column.y, -column.z);
                            let basis = Mat3::from_cols(bevy(side), -bevy(up), -bevy(direction));
                            rotation *= Quat::from_mat3(&basis);
                        }
                        Some(Transform {
                            translation: position,
                            rotation,
                            scale: Vec3::ONE,
                        })
                    }
                }
            }
            Some(MeshPlacement::Point(point)) => Some(point.pose(fraction)),
            Some(MeshPlacement::Screen(origin, units)) => {
                world.translation += sequence.anchor;
                let result = view.context("battle camera is absent").and_then(
                    |(_, camera, _, projection)| screen::pose(origin, *units, camera, projection),
                );
                match result {
                    Ok(pose) => Some(pose),
                    Err(error) => {
                        error!("Battle screen mesh aborted: {error:#}");
                        commands.entity(entity).despawn();
                        continue;
                    }
                }
            }
            None => {
                world.translation += sequence.anchor;
                None
            }
        };
        let mix = previous.display_mix.lerp(current.display_mix, fraction);
        let linear = previous.linear * (1.0 - fraction) + current.linear * fraction;
        let texture_offset = previous
            .texture_offset
            .lerp(current.texture_offset, fraction);
        // Affine composition preserves local rotation beneath nonuniform span stretching.
        let mut global_pose = match placement {
            Some(placement) => GlobalTransform::from(placement).mul_transform(world),
            None => GlobalTransform::from(world),
        };
        if linear != Mat3::IDENTITY {
            // The sample's linear map acts on mesh-local axes before the sample transform.
            global_pose = GlobalTransform::from(global_pose.affine() * Affine3A::from_mat3(linear));
        }
        if let (Some(projection), Some((_, camera, _, Projection::Perspective(perspective)))) =
            (&projection, view)
        {
            // The battle projection shows camera-local `c` at `(160, 120) + F * v.xy / v.z`
            // with native view `v = (c.x, -c.y, -c.z)` and `F = 120 / tan(fov / 2)`. Scaling
            // X and Y by `f / F` and shearing them by the center offset over `F` shows `c`
            // at `center + f * v.xy / v.z` instead.
            let battle = 120.0 / (perspective.fov * 0.5).tan();
            let scale = projection.focal / battle;
            let shear = Affine3A::from_mat3(Mat3::from_cols(
                Vec3::new(scale, 0.0, 0.0),
                Vec3::new(0.0, scale, 0.0),
                Vec3::new(
                    -(projection.center.x - 160.0) / battle,
                    (projection.center.y - 120.0) / battle,
                    1.0,
                ),
            ));
            let camera = camera.affine();
            global_pose =
                GlobalTransform::from(camera * shear * camera.inverse() * global_pose.affine());
        }
        if let (true, Some((_, camera, _, _))) = (backdrop, view) {
            // Backdrops draw without depth, so the distance from the eye only matters for
            // the near clipping plane at native 250. Scaling camera-local geometry about
            // the eye keeps every projected point and moves geometry at native depth
            // 250 / 16, about 16, to the plane. Nearer geometry projects more than
            // 160 * 256 / 16 = 2560 pixels from the view center for the radius-160
            // tubes, outside any window. The farthest backdrop, a tube end near native
            // 2718, moves to about 43500, inside the far plane at native 64000.
            let camera = camera.affine();
            let scale = Affine3A::from_scale(Vec3::splat(BACKDROP_DISTANCE));
            global_pose =
                GlobalTransform::from(camera * scale * camera.inverse() * global_pose.affine());
        }
        if let (Some(cover), Some((view_camera, camera, _, _))) = (cover, view) {
            // The visible area is `ratio * (320, 240)` and adds rows only below the
            // view, which centers on row 120: the bottom edge lies
            // `(2 * ratio.y - 1) * 120` rows below the center. Columns are added
            // at both sides, so stretching X by `ratio.x` moves the view's side
            // edges to the window edges.
            let ratio = frame::visible_ratio(view_camera);
            let scale = match cover {
                ViewCover::Zoom => {
                    let zoom = ratio.x.max(2.0 * ratio.y - 1.0);
                    Vec3::new(zoom, zoom, 1.0)
                }
                ViewCover::Widen => Vec3::new(ratio.x, 1.0, 1.0),
            };
            if scale.x > 1.0 && scale.is_finite() {
                let camera = camera.affine();
                let scale = Affine3A::from_scale(scale);
                global_pose =
                    GlobalTransform::from(camera * scale * camera.inverse() * global_pose.affine());
            }
        }
        let affine = global_pose.affine();
        if !world.translation.is_finite()
            || !world.rotation.is_finite()
            || !world.scale.is_finite()
            || !mix.is_finite()
            || !linear.is_finite()
            || !texture_offset.is_finite()
            || !affine.is_finite()
            || !affine.matrix3.determinant().is_finite()
        {
            error!("Battle mesh clip aborted: presentation pose is invalid");
            commands.entity(entity).despawn();
            continue;
        }
        // Collapsed axes have no drawable volume and cannot supply an invertible normal basis.
        if world.scale.abs().cmple(Vec3::splat(f32::EPSILON)).any()
            || linear.determinant().abs() <= f32::EPSILON
        {
            continue;
        }
        if affine.matrix3.determinant() == 0.0 {
            error!("Battle mesh clip aborted: transform basis is degenerate");
            commands.entity(entity).despawn();
            continue;
        }
        // Writes go through change checks, because every write re-prepares the
        // material for rendering.
        let Some(mut material) = materials.get_mut(&material.0) else {
            error!("Battle mesh clip aborted: material is absent");
            commands.entity(entity).despawn();
            continue;
        };
        if material.uniform.display_mix != mix {
            material.uniform.display_mix = mix;
        }
        if material.uniform.texture_offset != texture_offset {
            material.uniform.texture_offset = texture_offset;
        }
        if let Some(alternate) = alternate {
            let (image, mesh) = if alternate.ages.contains(&sequence.frame) {
                (Some(&alternate.image), &alternate.mesh)
            } else {
                (alternate.ordinary_image.as_ref(), &alternate.ordinary_mesh)
            };
            if material.base_color_texture.as_ref() != image {
                material.set_texture(image.cloned());
            }
            if geometry.0 != *mesh {
                geometry.0 = mesh.clone();
            }
        }
        let opacity =
            alpha.alpha * (previous.opacity * (1.0 - fraction) + current.opacity * fraction);
        if let Some(cutout) = &alpha.cutout {
            let mode = if opacity < 1.0 {
                AlphaMode::Blend
            } else {
                *cutout
            };
            if material.alpha_mode != mode {
                material.set_alpha_mode(mode);
            }
        }
        if material.alpha() != opacity {
            material.set_alpha(opacity);
        }
        let shape = instance.and_then(|instance| {
            let weight = previous.shape * (1.0 - fraction) + current.shape * fraction;
            let phase = previous.phase * (1.0 - fraction) + current.phase * fraction;
            // Unchanged inputs give the same vertices, so the upload is skipped.
            (instance.written != Some((weight, phase))).then_some((instance, weight, phase))
        });
        if let Some((mut instance, weight, phase)) = shape {
            instance.written = Some((weight, phase));
            let result = meshes
                .get_mut(&instance.mesh)
                .context("mesh shape instance is absent")
                .and_then(|mut mesh| instance.shape.write(&mut mesh, weight, phase));
            if let Err(error) = result {
                error!("Battle mesh shape aborted: {error:#}");
                commands.entity(entity).despawn();
                continue;
            }
        }
        // Visibility and rendering consume the interpolated pose after hierarchy propagation.
        *global = global_pose;
        *visibility = Visibility::Inherited;
    }
}

impl LastSample for MeshSequence {
    fn last_sample(&self) -> bool {
        self.frame.saturating_add(1) >= self.samples.len()
    }
}
