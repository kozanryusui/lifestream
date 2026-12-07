//! Fade overlay entity, mesh, and per-frame material update.
//!
//! Each [`FadeLayer`] gets a [`FadeOverlay`] entity. Each overlay
//! owns three quad entities (one per blend pipeline variant: alpha,
//! additive, multiply) so it can switch blend modes without mutating asset
//! handles or re-creating meshes. The active alpha/additive variant is
//! selected by toggling [`Visibility`] based on the primary fade sample,
//! while the multiply variant can stay visible as persistent field-scene
//! modulation under the primary overlay.

use lifestream_render::layer::UiPlane;

use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::prelude::*;

use super::material::{FadeOverlayBlendMode, FadeOverlayMaterial};
use super::state::FadeState;
use super::FadeLayer;

/// Top-level marker for a fade overlay.
#[derive(Component, Debug)]
pub struct FadeOverlay {
    /// Which fade layer this overlay represents.
    pub layer: FadeLayer,
    /// Active fade state machine.
    pub state: FadeState,
    /// Whether the overlay draws.
    ///
    /// The state keeps advancing while the overlay is hidden. The application
    /// hides the field layers while another scene owns the window.
    pub shown: bool,
    /// Part of the camera viewport that the overlay covers, in viewport
    /// fractions from the top-left corner.
    ///
    /// The field restricts its fade layers to the field rectangle, so fades
    /// leave the black area beside a small field black. Other overlays cover
    /// the whole viewport, [`FULL_VIEWPORT`].
    pub region: Rect,
    /// Entity rendering the overlay through the alpha pipeline.
    pub(super) alpha_entity: Entity,
    /// Entity rendering the overlay through the additive pipeline.
    pub(super) additive_entity: Entity,
    /// Entity rendering the overlay through the multiply pipeline.
    pub(super) multiply_entity: Entity,
}

/// Marker for the alpha-pipeline quad of a [`FadeOverlay`].
#[derive(Component, Debug)]
pub struct FadeOverlayAlphaQuad;

/// Marker for the additive-pipeline quad of a [`FadeOverlay`].
#[derive(Component, Debug)]
pub struct FadeOverlayAdditiveQuad;

/// Marker for the multiply-pipeline quad of a [`FadeOverlay`]. The
/// resting multiply color is white (`1,1,1`) so the quad is a no-op
/// for the framebuffer until a multiply-mode fade selects it.
#[derive(Component, Debug)]
pub struct FadeOverlayMultiplyQuad;

/// Covers the whole camera viewport in viewport fractions.
pub const FULL_VIEWPORT: Rect = Rect {
    min: Vec2::ZERO,
    max: Vec2::ONE,
};

/// Returns the [`UiPlane`] and z band used for a [`FadeLayer`].
pub(super) fn plane_for(layer: FadeLayer) -> (UiPlane, f32) {
    match layer {
        FadeLayer::FieldVm => (UiPlane::Field, UiPlane::SCRIPT_FADE_Z),
        FadeLayer::FieldOverlay => (UiPlane::Field, UiPlane::OVERLAY_FADE_Z),
        FadeLayer::MenuOverlay => (UiPlane::Menu, UiPlane::MENU_FADE_Z),
    }
}

/// Spawns the fade overlay entity for the given layer with all pipeline quads.
///
/// The initial overlay state is transparent so screens that render before a
/// field load are not covered. Field load setup resets the engine overlay to
/// opaque black before the engine fade-in starts.
pub(super) fn fade_spawn_overlay(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<FadeOverlayMaterial>,
    layer: FadeLayer,
) {
    let (plane, z) = plane_for(layer);
    let render_layer = RenderLayers::layer(plane.id());

    // Build a 2x2 quad whose corners land at the NDC extremes. The
    // overlay's vertex shader bypasses the camera projection and emits
    // these positions to clip space mapped onto the overlay region, so the
    // overlay fills that region of the camera viewport regardless of camera
    // scaling or window aspect ratio. The menu UI camera's viewport is the 320 by 240 frame.
    // The quads skip frustum culling: their 2x2 bounds sit at the frame
    // origin, outside the view of a frame camera that does not show frame
    // row 240, such as the field UI camera with its 320x224 field frame.
    let mesh = meshes.add(Rectangle::new(2.0, 2.0));

    let region = ndc_region(&FULL_VIEWPORT);
    let alpha_material = materials.add(FadeOverlayMaterial {
        color: Vec4::new(0.0, 0.0, 0.0, 0.0),
        region,
        blend_mode: FadeOverlayBlendMode::Alpha,
    });
    let additive_material = materials.add(FadeOverlayMaterial {
        color: Vec4::new(0.0, 0.0, 0.0, 1.0),
        region,
        blend_mode: FadeOverlayBlendMode::Additive,
    });
    let multiply_material = materials.add(FadeOverlayMaterial {
        color: Vec4::new(1.0, 1.0, 1.0, 1.0),
        region,
        blend_mode: FadeOverlayBlendMode::Multiply,
    });

    // Persistent modulation must draw before the primary alpha/additive
    // quad so a black fade can ramp over the red/pink `tin_3`
    // modulation that was written by earlier type 1/2 fades.
    let primary_z = z + 0.01;

    let alpha_entity = commands
        .spawn((
            FadeOverlayAlphaQuad,
            Mesh2d(mesh.clone()),
            MeshMaterial2d(alpha_material),
            Transform::from_xyz(0.0, 0.0, primary_z),
            render_layer.clone(),
            NoFrustumCulling,
            Visibility::Visible,
        ))
        .id();

    let additive_entity = commands
        .spawn((
            FadeOverlayAdditiveQuad,
            Mesh2d(mesh.clone()),
            MeshMaterial2d(additive_material),
            Transform::from_xyz(0.0, 0.0, primary_z),
            render_layer.clone(),
            NoFrustumCulling,
            Visibility::Hidden,
        ))
        .id();

    let multiply_entity = commands
        .spawn((
            FadeOverlayMultiplyQuad,
            Mesh2d(mesh),
            MeshMaterial2d(multiply_material),
            Transform::from_xyz(0.0, 0.0, z),
            render_layer,
            NoFrustumCulling,
            Visibility::Hidden,
        ))
        .id();

    commands.spawn(FadeOverlay {
        layer,
        state: FadeState::transparent(),
        shown: true,
        region: FULL_VIEWPORT,
        alpha_entity,
        additive_entity,
        multiply_entity,
    });
}

/// Per-frame system that pushes the active [`FadeState`] samples into
/// child materials and toggles blend-pipeline child visibility.
///
/// Hides every quad of an overlay whose [`FadeOverlay::shown`] is false.
/// The owners advance fades a frame per fixed tick; this system samples each
/// fade between two fixed ticks by the fixed-time overstep.
/// Materials and visibilities change only when the sampled values differ, so
/// a held fade marks nothing as changed.
pub fn fade_overlay_sync_materials(
    fixed_time: Res<Time<Fixed>>,
    overlays: Query<&FadeOverlay>,
    alpha_quads: Query<&MeshMaterial2d<FadeOverlayMaterial>, With<FadeOverlayAlphaQuad>>,
    additive_quads: Query<&MeshMaterial2d<FadeOverlayMaterial>, With<FadeOverlayAdditiveQuad>>,
    multiply_quads: Query<&MeshMaterial2d<FadeOverlayMaterial>, With<FadeOverlayMultiplyQuad>>,
    mut visibility: Query<&mut Visibility>,
    mut meshes: Query<&mut Mesh2d>,
    mut materials: ResMut<Assets<FadeOverlayMaterial>>,
) {
    // A quad that turns visible must be queued again in this frame; without a
    // mesh change the retained 2D phase draws it from the next frame on.
    let mut show = |entity: Entity, visible: bool| {
        let Ok(mut current) = visibility.get_mut(entity) else {
            return;
        };
        if current.set_if_neq(visible_if(visible)) && visible {
            if let Ok(mut mesh) = meshes.get_mut(entity) {
                mesh.set_changed();
            }
        }
    };

    for overlay in overlays.iter() {
        if !overlay.shown {
            for entity in [
                overlay.alpha_entity,
                overlay.additive_entity,
                overlay.multiply_entity,
            ] {
                show(entity, false);
            }
            continue;
        }
        // Fades advance in whole frames; the overstep places the rendered
        // frame between the last tick and the next one.
        let samples = overlay.state.samples_ahead(
            fixed_time
                .timestep()
                .mul_f32(fixed_time.overstep_fraction()),
        );
        let primary = samples.primary;
        let modulation = samples.modulation;
        let region = ndc_region(&overlay.region);

        show(
            overlay.alpha_entity,
            primary.blend == FadeOverlayBlendMode::Alpha && primary.color.w > 0.0,
        );
        show(
            overlay.additive_entity,
            primary.blend == FadeOverlayBlendMode::Additive
                && (primary.color.x > 0.0 || primary.color.y > 0.0 || primary.color.z > 0.0),
        );

        let multiply_sample = if primary.blend == FadeOverlayBlendMode::Multiply {
            primary.clone()
        } else {
            modulation
        };
        show(
            overlay.multiply_entity,
            multiply_sample.color.x != 1.0
                || multiply_sample.color.y != 1.0
                || multiply_sample.color.z != 1.0,
        );

        for (handle, color) in [
            (alpha_quads.get(overlay.alpha_entity), primary.color),
            (additive_quads.get(overlay.additive_entity), primary.color),
            (
                multiply_quads.get(overlay.multiply_entity),
                multiply_sample.color,
            ),
        ] {
            let Ok(handle) = handle else {
                continue;
            };
            // Mutable asset access re-uploads the material, so unchanged values skip it.
            if materials
                .get(&handle.0)
                .is_some_and(|material| material.color != color || material.region != region)
            {
                if let Some(mut material) = materials.get_mut(&handle.0) {
                    material.color = color;
                    material.region = region;
                }
            }
        }
    }
}

/// Converts a viewport region in fractions from the top-left corner to
/// normalized device coordinates with Y up: minimum X and Y, then maximum X and Y.
fn ndc_region(region: &Rect) -> Vec4 {
    Vec4::new(
        region.min.x * 2.0 - 1.0,
        1.0 - region.max.y * 2.0,
        region.max.x * 2.0 - 1.0,
        1.0 - region.min.y * 2.0,
    )
}

/// Returns [`Visibility::Visible`] when `visible` is set.
fn visible_if(visible: bool) -> Visibility {
    if visible {
        Visibility::Visible
    } else {
        Visibility::Hidden
    }
}
