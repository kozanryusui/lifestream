//! Presents effect-owned screen markers beside projected actor points.
//!
//! Effect execution spawns [`ScreenMarker`] quads beneath the invocation. Fixed
//! updates count their lifetime; rendering projects the followed actor point
//! each frame and fits the quad to its logical viewport rectangle just beyond
//! the camera near plane. Quads disable depth, so they draw over scene
//! geometry. Lifetime expiry or effect cancellation removes them.

use crate::effect::runtime::result::LastSample;
use crate::{
    actor::{ModelPoints, PointPose},
    effect::recipe::MarkerRecipe,
    turn::clock::TimerHolds,
};
use lifestream_render::layer::SceneLayer;
use lifestream_render::model::ModelMaterial;
use lifestream_ui::camera::{UI_HEIGHT, UI_WIDTH};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::RenderLayers,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

/// Follows an actor point with a fixed-size screen quad while its effect-owned lifetime remains active.
///
/// Effect execution creates this beneath the invocation. [`advance`] owns the
/// clock; [`present`] fits the quad each rendered frame.
#[derive(Component)]
pub(crate) struct ScreenMarker {
    /// Scene-owned root supplying pause state.
    pub root: Entity,
    /// Birth-selected combat or auxiliary entity whose point the marker follows.
    pub actor: Entity,
    /// Birth-selected point on that entity.
    pub point: PointPose,
    /// Definition-owned top-left offset from the projected point in logical viewport pixels, Y down.
    pub offset: Vec2,
    /// Definition-owned positive quad size in logical viewport pixels.
    pub size: Vec2,
    /// Definition-owned lifetime in battle frames.
    pub ticks: u16,
    /// Marker-owned elapsed eligible updates at 15 Hz, starting at zero on birth.
    pub age: u16,
}

/// Retains the birth inputs of a screen marker between binding and submission.
pub(crate) struct MarkerBirth {
    /// Birth-selected entity whose point the marker follows.
    pub actor: Entity,
    /// Birth-selected point on that entity.
    pub point: PointPose,
    /// Definition-owned image handle from the script's texture declaration.
    pub image: Handle<Image>,
    /// Normalized texture coordinates of the left, top, right and bottom quad edges.
    pub uv: Rect,
    /// Definition-owned recipe supplying screen geometry, blending and lifetime.
    pub recipe: MarkerRecipe,
}

/// Creates a hidden marker quad beneath `owner`; [`present`] shows it once a projection succeeds.
pub(crate) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
    root: Entity,
    owner: Entity,
    birth: MarkerBirth,
) {
    let MarkerBirth {
        actor,
        point,
        image,
        uv,
        recipe,
    } = birth;
    // The unit quad spans -0.5..0.5 with Y up; its top edge samples the rectangle's minimum V.
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-0.5_f32, 0.5, 0.0],
            [0.5, 0.5, 0.0],
            [0.5, -0.5, 0.0],
            [-0.5, -0.5, 0.0],
        ],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0_f32, 0.0, 1.0]; 4]);
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![
            [uv.min.x, uv.min.y],
            [uv.max.x, uv.min.y],
            [uv.max.x, uv.max.y],
            [uv.min.x, uv.max.y],
        ],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0_f32; 4]; 4]);
    mesh.insert_indices(Indices::U16(vec![0, 3, 2, 0, 2, 1]));
    let mut material = recipe.blend.material(Some(image), &recipe.depth);
    material.set_alpha(material.alpha() * recipe.alpha);
    commands.spawn((
        ScreenMarker {
            root,
            actor,
            point,
            offset: recipe.offset,
            size: recipe.size,
            ticks: recipe.ticks,
            age: 0,
        },
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(material)),
        Transform::default(),
        Visibility::Hidden,
        RenderLayers::layer(SceneLayer::Battle.id()),
        ChildOf(owner),
    ));
}

/// Advances marker lifetimes before effect births in [`FixedUpdate`].
///
/// Pause holds the clock. A missing root or the end of the lifetime removes the marker.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<Option<&TimerHolds>>,
    mut markers: Query<(Entity, &mut ScreenMarker)>,
) {
    for (entity, mut marker) in &mut markers {
        let Ok(holds) = roots.get(marker.root) else {
            commands.entity(entity).despawn();
            continue;
        };
        if holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        marker.age = marker.age.saturating_add(1);
        if marker.age >= marker.ticks {
            commands.entity(entity).despawn();
        }
    }
}

/// Fits markers to their projected actor points after point publication in [`PostUpdate`].
///
/// Runs before visibility checks. The quad sits just beyond the battle camera's
/// near plane. A missing camera, actor point or projection hides the marker for
/// the frame.
pub(crate) fn present(
    cameras: Query<
        (&Camera, &GlobalTransform, &Projection, &RenderLayers),
        (With<Camera3d>, Without<ScreenMarker>),
    >,
    actors: Query<(&ModelPoints, &GlobalTransform), Without<ScreenMarker>>,
    parents: Query<&GlobalTransform, (Without<ScreenMarker>, Without<Camera3d>)>,
    mut markers: Query<(
        &ScreenMarker,
        &ChildOf,
        &mut Transform,
        &mut GlobalTransform,
        &mut Visibility,
    )>,
) {
    let battle_layer = RenderLayers::layer(SceneLayer::Battle.id());
    let camera = cameras
        .iter()
        .find(|(camera, _, _, layers)| camera.is_active && layers.intersects(&battle_layer));
    for (marker, parent, mut local, mut global, mut visibility) in &mut markers {
        *visibility = Visibility::Hidden;
        let world = (|| {
            let (camera, view, Projection::Perspective(projection), _) = camera? else {
                return None;
            };
            let (points, placement) = actors.get(marker.actor).ok()?;
            let anchor = match &marker.point {
                PointPose::Joint(index) => points.presented.as_ref()?.get(*index)?.translation(),
                PointPose::Weapon => points.weapon_presented.as_ref()?.translation(),
                PointPose::Placement => placement.translation(),
            };
            let viewport = camera.logical_viewport_rect()?;
            let size = viewport.size();
            if !anchor.is_finite() || !size.is_finite() || size.min_element() <= 0.0 {
                return None;
            }
            let projected = camera.world_to_viewport(view, anchor).ok()?;
            // Viewport pixels convert to the 320 by 240 logical view.
            let logical = Vec2::new(UI_WIDTH, UI_HEIGHT);
            let point = (projected - viewport.min) / size * logical;
            let center = point + marker.offset + marker.size * 0.5;
            let distance = projection.near * 1.001;
            let height = 2.0 * distance * (projection.fov * 0.5).tan();
            let width = height * projection.aspect_ratio;
            // Logical X grows right and Y grows down; camera space uses Y up and looks along -Z.
            let local = Transform {
                translation: Vec3::new(
                    (center.x / logical.x - 0.5) * width,
                    (0.5 - center.y / logical.y) * height,
                    -distance,
                ),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(
                    marker.size.x / logical.x * width,
                    marker.size.y / logical.y * height,
                    1.0,
                ),
            };
            let world = view.mul_transform(local);
            world.affine().is_finite().then_some(world)
        })();
        let Some(world) = world else {
            continue;
        };
        let Ok(parent) = parents.get(parent.parent()) else {
            continue;
        };
        let determinant = parent.affine().matrix3.determinant();
        if !determinant.is_finite() || determinant.abs() <= f32::EPSILON {
            continue;
        }
        let relative = world.reparented_to(parent);
        if !relative.translation.is_finite()
            || !relative.rotation.is_finite()
            || !relative.scale.is_finite()
        {
            continue;
        }
        // Culling follows this publication, so the camera-relative world pose is written here.
        *local = relative;
        *global = world;
        *visibility = Visibility::Inherited;
    }
}

impl LastSample for ScreenMarker {
    fn last_sample(&self) -> bool {
        self.age.saturating_add(1) >= self.ticks
    }
}
