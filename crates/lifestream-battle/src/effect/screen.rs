//! Presents action-owned screen flashes over the battle viewport.
//!
//! Fixed effect workers create colored quads for the current 15 Hz interval.
//! Publication fits their geometry to the battle camera each rendered frame.
//! The next fixed update removes the quads; action teardown also removes them.
//! Actor streams and critical hits also start a delayed white flash. Actor
//! streams and the battle ending start a persistent darkening ramp, a
//! subtractive quad over the scene and the markers above the actors. Effects
//! raise and fade a white overlay that the scene shares between all effects,
//! and start a persistent whiteout that holds until scene teardown. Effects
//! also add a listed color on each battle frame through invocation-owned color
//! lists.

use crate::{color, effect::recipe::OverlayRamp, turn::clock::TimerHolds};
use lifestream_fixed::Q12;
use lifestream_render::layer::{SceneLayer, UiPlane};
use lifestream_render::model::{ModelDepth, ModelLightingMode, ModelMaterial};
use lifestream_ui::camera::{UI_HEIGHT, UI_WIDTH};
use lifestream_ui::color::UiColorMaterial;

use bevy::{camera::visibility::RenderLayers, prelude::*};
use std::{num::NonZeroU8, sync::Arc};

/// Display gray of the actor-stream white flash, `0xfa` of 255.
const WHITE_FLASH: f32 = color::flat(0xfa);

/// Ramp updates that draw gray 0 through 224 before the ramp holds full gray.
const RAMP_STEPS: u8 = 15;

/// Depth of the ramp in the UI pass: over the damage numbers and the status
/// markers, below the battle windows.
const RAMP_Z: f32 = UiPlane::WINDOW_Z - 5.0;

/// Delays a white screen flash under an action scope.
///
/// Actor execution and critical result reveals create it; [`advance_workers`]
/// counts it down on battle frames and replaces it with a flash once its delay
/// reaches zero.
#[derive(Component)]
pub(crate) struct DelayedScreenFlash {
    /// Battle frames left before the flash.
    pub remaining: u8,
}

/// Ramps the screen to black and keeps it black until scene teardown.
///
/// Actor execution and the battle ending create it under the scene root, and
/// [`advance_workers`] gives its entity the quad. Each update sets the gray that
/// the quad subtracts from the screen: 0 on the first update, 16 more on each
/// later update up to 224, and 255 from the sixteenth update on.
#[derive(Component, Default)]
pub(crate) struct ScreenRamp {
    /// Updates drawn so far, saturating at [`RAMP_STEPS`].
    pub step: u8,
}

/// Full overlay intensity in Q16, drawn as display gray `0xffff >> 8 = 255`.
const OVERLAY_FULL: i32 = 0xffff;

/// Holds the scene's white additive screen overlay on the scene root.
///
/// Effect operations create and steer it through [`request_overlay`].
/// [`advance_overlay`] owns the intensity and removes the component when the
/// intensity falls below one.
#[derive(Component)]
pub(crate) struct ScreenOverlay {
    /// Q16 intensity in `0..=0xffff`; the drawn display gray is `intensity >> 8`.
    intensity: i32,
    /// Signed Q16 intensity change per unpaused battle frame; zero holds.
    step: i32,
    /// Effect invocation that sent the latest request.
    owner: Entity,
}

/// Applies an effect's rise or reverse request to the scene overlay.
///
/// A rise restarts the overlay at zero with step `0x10000 / updates`. A reverse
/// sets the step to `-intensity / updates` and does nothing without an overlay.
/// Requests apply in command order, so a rise and a reverse in the same batch
/// compose.
pub(crate) fn request_overlay(
    commands: &mut Commands,
    root: Entity,
    owner: Entity,
    ramp: &OverlayRamp,
) {
    match ramp {
        OverlayRamp::Rise { updates } => {
            commands.entity(root).insert(ScreenOverlay {
                intensity: 0,
                step: 0x10000 / i32::from(updates.get()),
                owner,
            });
        }
        OverlayRamp::Reverse { updates } => {
            let updates = i32::from(updates.get());
            commands
                .entity(root)
                .entry::<ScreenOverlay>()
                .and_modify(move |mut overlay| {
                    overlay.step = -overlay.intensity / updates;
                    overlay.owner = owner;
                });
        }
    }
}

/// Advances and draws the scene overlay after effect submission on battle frames.
///
/// Unpaused frames add the step first. A result below one removes the overlay
/// without drawing; a result above full clamps and holds. Paused frames draw
/// the held intensity. An overlay held at a fixed intensity whose requesting
/// invocation no longer exists is removed, so canceled effects cannot leave it
/// lit.
pub(crate) fn advance_overlay(
    mut commands: Commands,
    mut roots: Query<(Entity, &mut ScreenOverlay, Option<&TimerHolds>)>,
    owners: Query<()>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) {
    for (root, mut overlay, holds) in &mut roots {
        if overlay.step == 0 && owners.get(overlay.owner).is_err() {
            commands.entity(root).remove::<ScreenOverlay>();
            continue;
        }
        if !holds.is_some_and(|holds| holds.paused) && overlay.step != 0 {
            overlay.intensity = overlay.intensity.saturating_add(overlay.step);
            if overlay.intensity < 1 {
                commands.entity(root).remove::<ScreenOverlay>();
                continue;
            }
            if overlay.intensity > OVERLAY_FULL {
                overlay.intensity = OVERLAY_FULL;
                overlay.step = 0;
            }
        }
        let gray = color::flat((overlay.intensity >> 8) & 0xff);
        spawn(
            &mut commands,
            root,
            Vec3::splat(gray),
            &mut meshes,
            &mut materials,
        );
    }
}

/// Holds the scene's persistent white additive screen overlay on the scene root.
///
/// [`EffectOperation::ScreenWhiteout`](crate::effect::recipe::EffectOperation::ScreenWhiteout)
/// inserts or restarts it. [`advance_whiteout`] draws it on every battle frame
/// until scene teardown; it does not follow its requesting effect's lifetime.
#[derive(Component)]
pub(crate) struct ScreenWhiteout {
    /// Unpaused battle frames drawn so far, saturating.
    age: u16,
    /// Rise duration in battle frames.
    updates: u16,
}

impl ScreenWhiteout {
    /// Starts a whiteout that rises over `updates` battle frames.
    pub(crate) fn new(updates: NonZeroU8) -> Self {
        Self {
            age: 0,
            updates: u16::from(updates.get()),
        }
    }
}

/// Draws the persistent whiteout after effect submission on battle frames.
///
/// Battle frame `a` draws gray `trunc(a * 0x1000 / updates) * 255 >> 12`
/// before the rise ends and 255 afterwards. Paused frames draw the held gray
/// and keep the age.
pub(crate) fn advance_whiteout(
    mut commands: Commands,
    mut roots: Query<(Entity, &mut ScreenWhiteout, Option<&TimerHolds>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) {
    for (root, mut whiteout, holds) in &mut roots {
        let age = i32::from(whiteout.age);
        let updates = i32::from(whiteout.updates);
        let gray = if age < updates {
            Q12::ratio(age, updates).mul(255)
        } else {
            255
        };
        spawn(
            &mut commands,
            root,
            Vec3::splat(color::flat(gray)),
            &mut meshes,
            &mut materials,
        );
        if !holds.is_some_and(|holds| holds.paused) {
            whiteout.age = whiteout.age.saturating_add(1);
        }
    }
}

/// Adds an effect's listed color to the screen on each battle frame.
///
/// [`EffectOperation::ScreenColors`](crate::effect::recipe::EffectOperation::ScreenColors)
/// creates it as a child of the requesting invocation, so cancellation removes
/// it with the invocation. [`advance_colors`] draws and advances it.
#[derive(Component)]
pub(crate) struct ScreenColors {
    /// Scene-owned root supplying pause state and owning the drawn quads.
    root: Entity,
    /// Definition-owned normalized display RGB, one per battle frame.
    colors: Arc<[Vec3]>,
    /// Unpaused battle frames drawn so far.
    age: usize,
}

impl ScreenColors {
    /// Starts a color list at its first entry under the scene `root`.
    pub(crate) fn new(root: Entity, colors: Arc<[Vec3]>) -> Self {
        Self {
            root,
            colors,
            age: 0,
        }
    }
}

/// Draws each color list's current entry after effect submission on battle frames.
///
/// Unpaused frames advance the age after the draw. A list whose age passed
/// its last entry, or whose root is gone, is removed without drawing.
pub(crate) fn advance_colors(
    mut commands: Commands,
    mut lists: Query<(Entity, &mut ScreenColors)>,
    roots: Query<Option<&TimerHolds>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) {
    for (entity, mut list) in &mut lists {
        let (Ok(holds), Some(color)) = (roots.get(list.root), list.colors.get(list.age)) else {
            commands.entity(entity).despawn();
            continue;
        };
        spawn(
            &mut commands,
            list.root,
            *color,
            &mut meshes,
            &mut materials,
        );
        if !holds.is_some_and(|holds| holds.paused) {
            list.age += 1;
        }
    }
}

/// Advances delayed flashes and darkening ramps after [`retire`] on battle frames.
pub(crate) fn advance_workers(
    mut commands: Commands,
    mut delayed: Query<(Entity, &mut DelayedScreenFlash, &ChildOf)>,
    mut ramps: Query<(
        Entity,
        &mut ScreenRamp,
        Option<&MeshMaterial2d<UiColorMaterial>>,
    )>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
    mut colors: ResMut<Assets<UiColorMaterial>>,
) {
    for (entity, mut flash, parent) in &mut delayed {
        if flash.remaining != 0 {
            flash.remaining -= 1;
            continue;
        }
        spawn(
            &mut commands,
            parent.parent(),
            Vec3::splat(WHITE_FLASH),
            &mut meshes,
            &mut materials,
        );
        commands.entity(entity).despawn();
    }
    for (entity, mut ramp, material) in &mut ramps {
        let gray = if ramp.step < RAMP_STEPS {
            color::flat(i32::from(ramp.step) * 16)
        } else {
            1.0
        };
        ramp.step = ramp.step.saturating_add(1).min(RAMP_STEPS);
        let color = Color::srgb(gray, gray, gray);
        if let Some(material) = material {
            if let Some(mut material) = colors.get_mut(&material.0) {
                material.color = color;
            }
            continue;
        }
        // Six frame widths cover the visible area of every window shape.
        let size = Vec2::splat(UI_WIDTH * 6.0);
        commands.entity(entity).insert((
            Mesh2d(meshes.add(Rectangle::from_size(size))),
            MeshMaterial2d(colors.add(UiColorMaterial {
                color,
                additive: true,
                subtractive: true,
                ..default()
            })),
            Transform::from_xyz(UI_WIDTH / 2.0, UI_HEIGHT / 2.0, RAMP_Z),
            RenderLayers::layer(UiPlane::Battle.id()),
        ));
    }
}

/// Marks an additive screen quad authoritative until the next fixed update.
#[derive(Component)]
pub(crate) struct ScreenFlash;

/// Creates a flash lasting through the current fixed-clock interval.
///
/// The scope owns the quad. Color channels are normalized display-space RGB and
/// must be finite and within zero through one. The color adds to the screen.
/// Call after [`retire`] in the tick.
pub(crate) fn spawn(
    commands: &mut Commands,
    scope: Entity,
    color: Vec3,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
) {
    if !color.is_finite() || color.min_element() < 0.0 || color.max_element() > 1.0 {
        return;
    }
    let mut mesh = Mesh::from(Rectangle::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![color.extend(1.0).to_array(); 4]);
    let mut material = ModelMaterial::new(AlphaMode::Add, 1.0, 0.0, None);
    material.set_lighting_mode(ModelLightingMode::Unlit);
    // The overlay depth draws the quad after every scene part, also after
    // blended parts close to the camera, such as Sephiroth's eyes in the
    // last battle, which the distance sort would otherwise put after it.
    material.depth = ModelDepth::Overlay;
    commands.spawn((
        ScreenFlash,
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(material)),
        Transform::default(),
        Visibility::Hidden,
        RenderLayers::layer(SceneLayer::Battle.id()),
        ChildOf(scope),
    ));
}

/// Removes the preceding interval's flashes before effect workers run in [`FixedUpdate`].
pub(crate) fn retire(mut commands: Commands, flashes: Query<Entity, With<ScreenFlash>>) {
    for entity in &flashes {
        commands.entity(entity).despawn();
    }
}

/// Fits flashes to the perspective battle viewport after propagation in [`PostUpdate`].
///
/// Publication runs before visibility checks. A missing or invalid camera or
/// parent hides the frame. Quads sit just beyond the camera near plane; their
/// material draws them after the scene geometry without depth tests.
pub(crate) fn present(
    cameras: Query<
        (&Camera, &GlobalTransform, &Projection, &RenderLayers),
        (With<Camera3d>, Without<ScreenFlash>),
    >,
    parents: Query<&GlobalTransform, Without<ScreenFlash>>,
    mut flashes: Query<
        (
            &ChildOf,
            &mut Transform,
            &mut GlobalTransform,
            &mut Visibility,
        ),
        (With<ScreenFlash>, Without<Camera3d>),
    >,
) {
    let battle_layer = RenderLayers::layer(SceneLayer::Battle.id());
    let camera = cameras
        .iter()
        .find(|(camera, _, _, layers)| camera.is_active && layers.intersects(&battle_layer));
    for (parent, mut local, mut global, mut visibility) in &mut flashes {
        *visibility = Visibility::Hidden;
        let Some((_, camera, Projection::Perspective(projection), _)) = camera else {
            continue;
        };
        let Ok(parent) = parents.get(parent.parent()) else {
            continue;
        };
        let parent_affine = parent.affine();
        let determinant = parent_affine.matrix3.determinant();
        let distance = projection.near * 1.001;
        let height = 2.0 * distance * (projection.fov * 0.5).tan();
        let width = height * projection.aspect_ratio;
        if !parent_affine.is_finite()
            || !determinant.is_finite()
            || determinant.abs() <= f32::EPSILON
            || !camera.affine().is_finite()
            || !distance.is_finite()
            || distance <= 0.0
            || !height.is_finite()
            || height <= 0.0
            || !width.is_finite()
            || width <= 0.0
        {
            continue;
        }
        let rotation = camera.compute_transform().rotation;
        let length = rotation.length_squared();
        if !length.is_finite() || length <= f32::EPSILON {
            continue;
        }
        let rotation = rotation.normalize();
        let world = GlobalTransform::from(Transform {
            translation: camera.translation() + rotation * Vec3::new(0.0, 0.0, -distance),
            rotation,
            scale: Vec3::new(width, height, 1.0),
        });
        let relative = world.reparented_to(parent);
        if !relative.translation.is_finite()
            || !relative.rotation.is_finite()
            || !relative.scale.is_finite()
        {
            continue;
        }
        // Culling follows this publication, so the camera-relative world pose is updated here.
        *local = relative;
        *global = world;
        *visibility = Visibility::Inherited;
    }
}
