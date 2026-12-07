//! Darkens, tints or modulates the arena or replaces it with a backdrop under effect-owned leases.
//!
//! Effect execution spawns [`ArenaFade`] leases beneath the invocation. Fixed
//! updates advance their clocks. Presentation mixes every stage material toward
//! the color of the strongest live mix lease and multiplies it by white mixed
//! toward the color of the strongest live modulation lease. Backdrop leases draw a flat quad
//! over a logical viewport region of the 320 by 240 view, measured from its
//! top-left corner:
//!
//! | [`Backdrop::depth`] | Stage | Quad |
//! | --- | --- | --- |
//! | `None` | Hidden | Behind every actor and effect; the rest of the view stays black. |
//! | `Some(distance)` | Visible | At the view distance; it hides stage geometry, actors and effects beyond it. |
//!
//! A backdrop that reaches the bottom of the original `320x166` scene
//! viewport extends to the view bottom, because the original shows no scene
//! below that viewport.
//!
//! Mesh-hiding leases hide selected stage meshes, such as the sky (the
//! original's stage flag 4), and leave the other meshes and the background
//! visible. An instance stays hidden while any live lease selects it.
//!
//! Lease removal through expiry or effect cancellation restores the ordinary stage.

use super::StageGeometry;
use crate::{effect::recipe::ArenaMeshes, presentation, turn::clock::TimerHolds};
use lifestream_render::model::ModelMaterial;

use crate::clock::BattleTime;

use bevy::prelude::*;
use std::borrow::Cow;

/// Defines the logical view size in pixels that backdrop extents divide.
const VIEW: Vec2 = Vec2::new(320.0, 240.0);

/// Defines the original scene viewport height in logical pixels; rows below it stay black.
const VIEWPORT_HEIGHT: f32 = 166.0;

/// Selects the region and the depth of a backdrop lease.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Backdrop {
    /// Definition-owned logical viewport width and height in pixels from the top-left corner, within 320 by 240.
    pub extent: Vec2,
    /// Definition-owned view distance in Bevy battle world units.
    ///
    /// `None` hides the stage and draws the quad behind every model. A distance
    /// keeps the stage visible and draws the quad with depth testing at that
    /// distance from the battle camera.
    pub depth: Option<f32>,
}

/// Selects how an arena fade lease changes the stage.
#[derive(Clone, Debug)]
pub(crate) enum FadeTarget {
    /// Mixes stage materials toward the color by the weight.
    Mix,
    /// Multiplies stage materials by white mixed toward the color by the weight.
    ///
    /// Weight zero keeps the stage colors; weight one multiplies them by the color.
    Modulate,
    /// Draws a backdrop quad in the color scaled by the weight.
    Backdrop(Backdrop),
    /// Hides the selected stage meshes; the weight and the color have no effect.
    HideMeshes(ArenaMeshes),
}

/// Mixes or modulates the arena toward a color, or replaces it with a backdrop, while its effect-owned lifetime remains active.
///
/// Effect execution creates this beneath the invocation. [`advance`] owns the
/// clock; [`present`] reads the samples. Concurrent leases of a kind on a scene
/// compose by maximum weight; the strongest lease supplies the color and the
/// backdrop region. Mixes, modulations, stage-hiding backdrops, depth
/// backdrops and mesh-hiding leases are separate kinds; a live mix and a live
/// modulation both apply, the modulation after the mix. Mesh-hiding leases
/// compose by union instead of weight.
#[derive(Component)]
pub(crate) struct ArenaFade {
    /// Scene-owned root supplying pause state and stage materials.
    pub root: Entity,
    /// Definition-owned mix weights in `0..=1`, one per battle frame from birth.
    pub samples: Cow<'static, [f32]>,
    /// Definition-owned normalized RGB target; black darkens the arena.
    ///
    /// A backdrop shows this color scaled by the weight.
    pub color: Vec3,
    /// Definition-owned stage change: a mix, a modulation or a backdrop region and depth.
    pub target: FadeTarget,
    /// Lease-owned elapsed eligible updates at 15 Hz, starting at zero on birth.
    pub age: u16,
    /// Holds the first sample until scene teardown instead of advancing.
    pub held: bool,
}

/// Advances fade leases before effect births in [`FixedUpdate`].
///
/// Pause holds the clock. A missing root or the last sample's end releases the lease.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<Option<&TimerHolds>>,
    mut fades: Query<(Entity, &mut ArenaFade)>,
) {
    for (entity, mut fade) in &mut fades {
        let Ok(holds) = roots.get(fade.root) else {
            commands.entity(entity).despawn();
            continue;
        };
        if fade.held || holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        fade.age = fade.age.saturating_add(1);
        if usize::from(fade.age) >= fade.samples.len() {
            commands.entity(entity).despawn();
        }
    }
}

/// Identifies a kind of arena fade lease.
#[derive(PartialEq)]
enum FadeKind {
    /// Mixes stage materials.
    Mix,
    /// Multiplies stage materials.
    Modulate,
    /// Hides the stage behind a backdrop.
    Hide,
    /// Draws a backdrop at a view distance.
    Depth,
    /// Hides selected stage meshes.
    Meshes,
}

impl FadeKind {
    /// Returns the kind of a lease.
    fn of(fade: &ArenaFade) -> Self {
        match &fade.target {
            FadeTarget::Mix => Self::Mix,
            FadeTarget::Modulate => Self::Modulate,
            FadeTarget::Backdrop(Backdrop { depth: None, .. }) => Self::Hide,
            FadeTarget::Backdrop(Backdrop { depth: Some(_), .. }) => Self::Depth,
            FadeTarget::HideMeshes(_) => Self::Meshes,
        }
    }
}

/// Writes the interpolated arena fade and backdrops to the stage in [`Update`].
///
/// Samples interpolate between fixed updates and hold while the scene pauses.
/// Materials and visibility change only when the published values differ. The
/// backdrop quads follow their camera's current projection.
pub(crate) fn present(
    time: BattleTime,
    roots: Query<(Entity, &StageGeometry, Option<&TimerHolds>)>,
    fades: Query<&ArenaFade>,
    mut materials: ResMut<Assets<ModelMaterial>>,
    mut visibilities: Query<&mut Visibility>,
    mut quads: Query<(&mut Transform, &ChildOf)>,
    projections: Query<&Projection>,
) {
    for (root, geometry, holds) in &roots {
        let fraction = if holds.is_some_and(|holds| holds.paused) {
            1.0
        } else {
            time.overstep_fraction()
        };
        let strongest = |wanted: FadeKind| {
            fades
                .iter()
                .filter(|fade| fade.root == root && FadeKind::of(fade) == wanted)
                .filter_map(|fade| {
                    let age = usize::from(fade.age);
                    let current = fade.samples.get(age)?;
                    let previous = fade.samples.get(age.saturating_sub(1)).unwrap_or(current);
                    Some((fade, previous + (current - previous) * fraction))
                })
                .filter(|(_, weight)| weight.is_finite())
                .fold(
                    None,
                    |strongest: Option<(&ArenaFade, f32)>, lease| match strongest {
                        Some(strongest) if strongest.1 >= lease.1 => Some(strongest),
                        _ => Some(lease),
                    },
                )
        };
        let mix = strongest(FadeKind::Mix)
            .map(|(fade, weight)| fade.color.extend(weight.clamp(0.0, 1.0)))
            .unwrap_or(Vec4::ZERO);
        let multiply = strongest(FadeKind::Modulate)
            .map(|(fade, weight)| Vec3::ONE.lerp(fade.color, weight.clamp(0.0, 1.0)))
            .unwrap_or(Vec3::ONE);
        for group in &geometry.groups {
            set_display(&mut materials, &group.material, mix, multiply);
        }
        let hide = strongest(FadeKind::Hide);
        let depth = strongest(FadeKind::Depth);
        // A mesh-hiding lease is live while it has a sample for its age.
        let hidden: Vec<&ArenaMeshes> = fades
            .iter()
            .filter(|fade| fade.root == root && usize::from(fade.age) < fade.samples.len())
            .filter_map(|fade| match &fade.target {
                FadeTarget::HideMeshes(meshes) => Some(meshes),
                _ => None,
            })
            .collect();
        let stage = presentation::shown(hide.is_none());
        for (entity, visibility) in [
            (geometry.instances, stage),
            (geometry.backdrop, presentation::shown(hide.is_some())),
            (geometry.screen, presentation::shown(depth.is_some())),
        ]
        .into_iter()
        .chain(geometry.meshes.iter().map(|mesh| {
            let selected = hidden.iter().any(|meshes| match meshes {
                ArenaMeshes::Sky => mesh.sky,
                ArenaMeshes::Members(members) => members.contains(&mesh.member),
            });
            (mesh.entity, presentation::shown(!selected))
        })) {
            if let Ok(mut current) = visibilities.get_mut(entity) {
                current.set_if_neq(visibility);
            }
        }
        for (lease, quad, material) in [
            (hide, geometry.backdrop, &geometry.backdrop_material),
            (depth, geometry.screen, &geometry.screen_material),
        ] {
            let Some((fade, weight)) = lease else {
                continue;
            };
            let FadeTarget::Backdrop(backdrop) = &fade.target else {
                continue;
            };
            // The backdrop mixes black toward the color by the weight.
            set_display(
                &mut materials,
                material,
                (fade.color * weight.clamp(0.0, 1.0)).extend(1.0),
                Vec3::ONE,
            );
            let Ok((mut transform, camera)) = quads.get_mut(quad) else {
                continue;
            };
            let Ok(Projection::Perspective(projection)) = projections.get(camera.parent()) else {
                continue;
            };
            // A stage-hiding quad sits just beyond the near plane in camera space;
            // the camera looks along -Z.
            let distance = backdrop.depth.unwrap_or(projection.near * 1.001);
            let height = 2.0 * distance * (projection.fov * 0.5).tan();
            let width = height * projection.aspect_ratio;
            if !height.is_finite() || height <= 0.0 || !width.is_finite() || width <= 0.0 {
                continue;
            }
            // The region starts at the top-left corner, so its center moves from the
            // view center by half the uncovered width and height.
            // The original crops the scene at the viewport bottom and keeps the
            // rows below black. The scene here reaches the view bottom, so a
            // backdrop down to the viewport bottom also covers those rows.
            let mut extent = backdrop.extent;
            if extent.y >= VIEWPORT_HEIGHT {
                extent.y = VIEW.y;
            }
            let size = extent / VIEW;
            *transform = Transform {
                translation: Vec3::new(
                    -width * (0.5 - size.x * 0.5),
                    height * (0.5 - size.y * 0.5),
                    -distance,
                ),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(width * size.x, height * size.y, 1.0),
            };
        }
    }
}

/// Writes a display mix and multiplier to a material when either value changes.
fn set_display(
    materials: &mut Assets<ModelMaterial>,
    handle: &Handle<ModelMaterial>,
    mix: Vec4,
    multiply: Vec3,
) {
    let unchanged = materials.get(handle).is_some_and(|material| {
        material.uniform.display_mix == mix && material.uniform.display_multiply == multiply
    });
    if unchanged {
        return;
    }
    if let Some(mut material) = materials.get_mut(handle) {
        material.uniform.display_mix = mix;
        material.uniform.display_multiply = multiply;
    }
}
