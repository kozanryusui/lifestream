//! Ages screen layers and draws their quads in the battle background pass.
//!
//! Effect operations spawn a [`ScreenLayer`] beneath the invocation owner. On
//! each battle frame [`advance`] ages the layer. [`present`] places the current
//! frame's quads in front of the background camera: it converts logical
//! viewport pixels to camera-local Bevy units on a plane near the camera. The
//! material's [`sort_bias`] orders layers and backdrop meshes by raw depth.
//! The background pass draws before the battle pass, so the stage, actors and
//! effects draw over every layer. Parent removal cancels the layer; the layer
//! despawns after its last frame.

use crate::effect::runtime::result::LastSample;
use lifestream_fixed::Angle;

use crate::{
    catalog::BATTLE_SCALE,
    effect::recipe::{
        PolygonBlend, ScreenLayerRecipe, ScreenPlacement, ScreenScroll, HISTORY_SIZE,
    },
    presentation::action::PlaybackFault,
    turn::clock::TimerHolds,
};
use lifestream_render::layer::SceneLayer;
use lifestream_render::model::{ModelDepth, ModelLightingMode, ModelMaterial};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    mesh::PrimitiveTopology,
    prelude::*,
};
use log::error;

/// Defines the transparent sort offset per unit of raw screen depth in the background pass.
///
/// The offset lies far beyond any view distance and stays below the stage's
/// sort offset, so background stage parts draw first and larger raw depths draw
/// before smaller ones.
const DEPTH_SORT: f32 = 1.0e6;

/// Returns the transparent sort bias of background geometry at a raw screen depth in `0..1`.
///
/// Screen layers and backdrop meshes draw without depth in the background
/// pass; this bias orders them by raw depth, larger depths first.
pub(crate) fn sort_bias(depth: f32) -> f32 {
    -DEPTH_SORT * depth
}

/// Converts native axes (X right, Y down, Z forward) to Bevy axes and back: `(x, -y, -z)`.
const NATIVE: Vec3 = Vec3::new(1.0, -1.0, -1.0);

/// Retains the birth-sampled anchor of an angle or row placement.
pub(crate) struct ScreenAnchor {
    /// Birth-sampled anchor origin in Bevy world units.
    pub origin: Vec3,
    /// Birth-sampled unit rotation from anchor axes to Bevy world axes.
    pub rotation: Quat,
}

/// Retains the birth inputs of a screen layer between binding and submission.
pub(crate) struct ScreenLayerBirth {
    /// Definition-owned frames, blend, depth and placement.
    pub recipe: ScreenLayerRecipe,
    /// Birth-sampled anchor; present for angle and row placements.
    pub anchor: Option<ScreenAnchor>,
    /// Definition-owned image and its size in texels; absent for flat layers.
    pub texture: Option<(Handle<Image>, Vec2)>,
}

/// Draws a finite screen layer until its last battle frame.
///
/// [`spawn`] creates it beneath the effect owner. [`advance`] owns `age`;
/// [`present`] writes the mesh. The age pauses with the battle scene.
#[derive(Component)]
pub(crate) struct ScreenLayer {
    /// Scene-owned root supplying pause and cancellation state.
    root: Entity,
    /// Birth-owned recipe, anchor and texture size.
    birth: ScreenLayerBirth,
    /// Controller-owned age in battle frames, zero at birth.
    age: u16,
}

/// Starts a bound screen layer that draws from the next render.
///
/// Callers supply a checked recipe. The controller owns its mesh and material
/// handles, which expire with parent cancellation.
pub(crate) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
    root: Entity,
    owner: Entity,
    birth: ScreenLayerBirth,
) {
    let alpha = match &birth.recipe.blend {
        PolygonBlend::Additive => AlphaMode::Add,
        // Opaque quads blend with full vertex alpha, so they sort with the other layers by depth.
        PolygonBlend::Opaque => AlphaMode::Blend,
    };
    let image = birth.texture.as_ref().map(|(image, _)| image.clone());
    let mut material = ModelMaterial::new(alpha, 1.0, sort_bias(birth.recipe.depth), image);
    material.depth = ModelDepth::Disabled;
    material.set_lighting_mode(ModelLightingMode::Unlit);
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
    commands.spawn((
        ScreenLayer {
            root,
            birth,
            age: 0,
        },
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(material)),
        Transform::IDENTITY,
        Visibility::Hidden,
        // Vertices follow the camera on each render, so a birth-time bound cannot cull this mesh.
        NoFrustumCulling,
        RenderLayers::layer(SceneLayer::BattleBackground.id()),
        ChildOf(owner),
    ));
}

/// Ages screen layers on battle frames before effect births.
///
/// Pause and pending action cancellation hold the age. The layer despawns
/// after its last frame.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>)>,
    mut layers: Query<(Entity, &mut ScreenLayer)>,
) {
    for (entity, mut layer) in &mut layers {
        let Ok((holds, fault)) = roots.get(layer.root) else {
            commands.entity(entity).despawn();
            continue;
        };
        if fault.is_some() || holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        layer.age = layer.age.saturating_add(1);
        if layer.age >= layer.birth.recipe.ticks() {
            commands.entity(entity).despawn();
        }
    }
}

/// Writes screen layer quads after propagation and before visibility checks.
///
/// The quads face the active background camera. Invalid geometry or a missing
/// mesh logs and removes the layer; a missing camera hides it for the render.
pub(crate) fn present(
    mut commands: Commands,
    cameras: Query<(&Camera, &GlobalTransform, &Projection, &RenderLayers), With<Camera3d>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut layers: Query<
        (
            Entity,
            &ScreenLayer,
            &Mesh3d,
            &mut GlobalTransform,
            &mut Visibility,
        ),
        Without<Camera3d>,
    >,
) {
    let background = RenderLayers::layer(SceneLayer::BattleBackground.id());
    let camera = cameras
        .iter()
        .find(|(camera, _, _, layers)| camera.is_active && layers.intersects(&background));
    for (entity, layer, mesh, mut global, mut visibility) in &mut layers {
        *visibility = Visibility::Hidden;
        let Some((_, view, Projection::Perspective(projection), _)) = camera else {
            continue;
        };
        let Some(mut mesh) = meshes.get_mut(&mesh.0) else {
            error!("Battle screen layer aborted: mesh is absent");
            commands.entity(entity).despawn();
            continue;
        };
        match write(&mut mesh, layer, view, projection) {
            Ok(Some(pose)) => {
                *global = pose;
                *visibility = Visibility::Inherited;
            }
            Ok(None) => {}
            Err(error) => {
                error!("Battle screen layer aborted: {error:#}");
                commands.entity(entity).despawn();
            }
        }
    }
}

/// Replaces mesh attributes with the current frame's quads and returns the layer pose.
///
/// Returns `None` when the frame draws nothing.
fn write(
    mesh: &mut Mesh,
    layer: &ScreenLayer,
    view: &GlobalTransform,
    projection: &PerspectiveProjection,
) -> Result<Option<GlobalTransform>> {
    let recipe = &layer.birth.recipe;
    let Some(quads) = recipe.frames.get(usize::from(layer.age)) else {
        return Ok(None);
    };
    if quads.is_empty() {
        return Ok(None);
    }
    // The material's sort bias orders layers by raw depth; the plane lies four
    // near-plane distances from the camera, inside the view range.
    let distance = projection.near * 4.0;
    let height = 2.0 * distance * (projection.fov * 0.5).tan();
    let width = height * projection.aspect_ratio;
    ensure!(
        distance.is_finite() && height.is_finite() && width.is_finite() && height > 0.0,
        "screen layer projection is invalid"
    );
    let logical = HISTORY_SIZE.as_vec2();
    // Logical pixels grow right and down from the top-left corner; camera
    // space uses Y up around the view center.
    let local = |pixel: Vec2| -> Vec3 {
        Vec3::new(
            (pixel.x / logical.x - 0.5) * width,
            (0.5 - pixel.y / logical.y) * height,
            0.0,
        )
    };
    let placement = Placement::resolve(layer, view, projection)?;
    let Some(placement) = placement else {
        return Ok(None);
    };
    let size = layer.birth.texture.as_ref().map(|(_, size)| *size);
    let mut positions = Vec::with_capacity(quads.len() * 6);
    let mut colors = Vec::with_capacity(quads.len() * 6);
    let mut uvs = Vec::with_capacity(quads.len() * 6);
    for quad in quads {
        let offset = match (&placement, &quad.scroll) {
            (Placement::Angles(angles), Some(scroll)) => scrolled(scroll, angles),
            _ => Vec2::ZERO,
        };
        for corner in [0, 1, 2, 1, 3, 2] {
            let Some(corner) = quad.corners.get(corner) else {
                continue;
            };
            let mut pixel = corner.position + offset;
            if let (Placement::Rows(rows), Some(row)) = (&placement, corner.row) {
                pixel.y = *rows.get(row).context("screen layer row is absent")?;
            }
            let position = local(pixel);
            ensure!(position.is_finite(), "screen layer geometry is non-finite");
            positions.push(position.to_array());
            colors.push(corner.color.extend(1.0).to_array());
            let uv = match &size {
                Some(size) => corner.texel / *size,
                None => Vec2::ZERO,
            };
            uvs.push(uv.to_array());
        }
    }
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0, 0.0, 1.0]; positions.len()],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    // The layer plane faces the camera at its distance; the camera looks along -Z.
    let pose = view.mul_transform(Transform::from_xyz(0.0, 0.0, -distance));
    ensure!(pose.affine().is_finite(), "screen layer pose is non-finite");
    Ok(Some(pose))
}

/// Holds the per-render inputs of a layer's placement.
enum Placement {
    /// Draws corners as given.
    Fixed,
    /// Holds the yaw and pitch in half Q12 turns.
    Angles(IVec2),
    /// Holds the projected row Y values in logical viewport pixels.
    Rows(Vec<f32>),
}

impl Placement {
    /// Computes the placement inputs from the rendered camera; `None` hides the layer for the render.
    fn resolve(
        layer: &ScreenLayer,
        view: &GlobalTransform,
        projection: &PerspectiveProjection,
    ) -> Result<Option<Self>> {
        let anchor = || {
            layer
                .birth
                .anchor
                .as_ref()
                .context("screen layer anchor is absent")
        };
        match &layer.birth.recipe.placement {
            ScreenPlacement::Fixed => Ok(Some(Self::Fixed)),
            ScreenPlacement::ViewAngles { .. } => {
                let anchor = anchor()?;
                let axes = view.rotation().inverse() * anchor.rotation;
                // The anchor's native X and Z axes in native view axes; native X
                // is Bevy X and native Z is Bevy -Z in both frames.
                let x = axes * Vec3::X * NATIVE;
                let z = axes * Vec3::NEG_Z * NATIVE;
                ensure!(
                    x.is_finite() && z.is_finite(),
                    "screen layer view angles are non-finite"
                );
                // The angles truncate toward zero to whole native units.
                let yaw = Angle::units_from_radians(x.x.atan2(-x.z)) as i32;
                let pitch = Angle::units_from_radians(z.y.atan2(z.x.hypot(z.z))) as i32;
                // Halving shifts toward negative infinity.
                Ok(Some(Self::Angles(IVec2::new(yaw >> 1, pitch >> 1))))
            }
            ScreenPlacement::UprightRows { points, .. } => {
                let anchor = anchor()?;
                let camera = view.rotation();
                let axes = camera.inverse() * anchor.rotation;
                // The anchor's native Y axis is Bevy -Y; its image in native view axes.
                let down = (axes * Vec3::NEG_Y * NATIVE).normalize_or_zero();
                let right = Vec3::new(down.y, -down.x, 0.0).normalize_or_zero();
                let depth = right.cross(down).normalize_or_zero();
                if down == Vec3::ZERO || right == Vec3::ZERO || depth == Vec3::ZERO {
                    return Ok(None);
                }
                // The anchor origin in native view units: camera-local Bevy axes
                // flip Y and Z, and native units are Bevy units divided by 0.01.
                let origin =
                    camera.inverse() * (anchor.origin - view.translation()) * NATIVE / BATTLE_SCALE;
                // The focal length in pixels at the 240-pixel view height.
                let focal = 120.0 / (projection.fov * 0.5).tan();
                let mut rows = Vec::with_capacity(points.len());
                for point in points.iter() {
                    let position = origin + right * point.x + down * point.y + depth * point.z;
                    // A point behind the eye, or a NaN depth, cancels the layer.
                    if position.z <= 0.0 || position.z.is_nan() {
                        return Ok(None);
                    }
                    let row = 120.0 + focal * position.y / position.z;
                    ensure!(row.is_finite(), "screen layer row is non-finite");
                    rows.push(row);
                }
                Ok(Some(Self::Rows(rows)))
            }
        }
    }
}

/// Returns a quad's scroll offset in logical viewport pixels for yaw and pitch in half Q12 turns.
fn scrolled(scroll: &ScreenScroll, angles: &IVec2) -> Vec2 {
    let wrapped = scroll
        .origin
        .wrapping_add(scroll.rate.wrapping_mul(*angles))
        .rem_euclid(scroll.period);
    scroll
        .scale
        .wrapping_mul(wrapped.wrapping_add(scroll.bias))
        .as_vec2()
}

impl LastSample for ScreenLayer {
    fn last_sample(&self) -> bool {
        self.age.saturating_add(1) >= self.birth.recipe.ticks()
    }
}
