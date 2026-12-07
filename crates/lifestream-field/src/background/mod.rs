//! Field background loading, VM updates, and parallax systems live here.
//!
//! This module owns background-specific schedule wiring and state. Tile
//! creation consumes loaded field data during [`FieldPhase::Load`].
//! Palette, visibility, parallax, layer-depth messages, and field-specific
//! vertical presentation are applied during startup or later field frames.

mod base;
mod compose;
mod material;
mod palette;
pub(crate) mod parallax;
mod texture;
pub mod tile;
mod vertical_adjustment;
mod visibility;

use crate::vm::FieldScript;
use crate::AddFieldMessage;
use crate::FieldUpdate;
use crate::{
    camera::{field::camera_create_field, position::camera_positioning_update_camera_window},
    field_running,
    movie::FieldMovieSystems,
    FieldDataLoadedSystems, FieldPhase,
};
use crate::{field_run_apply, FieldApply, FieldApplySystems};
use lifestream_app::scene::FieldScene;
use lifestream_vm_field::{BackgroundCommand, BackgroundDepthLayer};

use bevy::{
    ecs::{message::MessageReader, schedule::common_conditions::on_message},
    prelude::*,
};

/// Active palette change message consumed by background palette uploads.
pub use palette::FieldBackgroundPaletteChanged;
/// Parallax scroll message and runtime resource consumed by background parallax systems.
pub use parallax::FieldParallaxState;
/// Layer-depth change message consumed by background tile transform updates.
/// Movie visibility message consumed by background visibility systems.
pub(crate) use visibility::FieldBackgroundMovieVisibilityMessage;
/// Background-state visibility message consumed by background visibility systems.
pub use visibility::FieldBackgroundVisibilityChanged;

/// Identifies a field background layer for debug and VM-driven updates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FieldLayerType {
    /// Base background layer rendered at the fixed layer 0 depth plane.
    Background,
    /// Overlay layer indexed by the field layer number.
    Layer(
        /// Field layer number.
        usize,
    ),
}

/// Returns the background layer that a script depth layer selects.
///
/// Script depth and scroll commands address the third and fourth layers,
/// which are field layers 2 and 3.
pub(crate) fn script_layer(layer: &BackgroundDepthLayer) -> FieldLayerType {
    match layer {
        BackgroundDepthLayer::Third => FieldLayerType::Layer(2),
        BackgroundDepthLayer::Fourth => FieldLayerType::Layer(3),
    }
}

/// Message requesting a debug visibility toggle for a background layer.
///
/// Debug input writes this message during render-frame updates. The background
/// toggle system consumes it and latches the debug override until another
/// toggle message targets the same layer.
#[derive(Message, Debug)]
pub struct BackgroundToggleVisibility {
    /// Background layer whose debug override should toggle.
    pub layer: FieldLayerType,
}

/// Registers field background rendering and runtime update systems.
///
/// Registers the custom material, background messages, load-time content
/// creation, fixed-frame VM application, render-frame movie visibility,
/// per-frame parallax, and vertical compatibility updates for field backgrounds.
pub struct FieldBackgroundPlugin;

impl Plugin for FieldBackgroundPlugin {
    /// Registers background material, message, startup, fixed-frame, and render-frame systems.
    fn build(&self, app: &mut App) {
        app.add_plugins(material::FieldBackgroundMaterialPlugin)
            .init_resource::<texture::DecodedBackgroundTextures>()
            .add_systems(OnExit(FieldScene), background_release_textures)
            .add_message::<BackgroundToggleVisibility>()
            .add_field_message::<FieldBackgroundPaletteChanged>()
            .add_field_message::<FieldBackgroundVisibilityChanged>()
            .add_field_message::<FieldBackgroundMovieVisibilityMessage>()
            .add_systems(
                OnEnter(FieldPhase::Load),
                (
                    palette::background_create_palette_texture,
                    texture::background_decode_textures,
                    base::background_create_base_layer,
                    tile::background_create_tiles,
                    parallax::parallax_init,
                )
                    .chain()
                    .in_set(FieldDataLoadedSystems::ContentLoad)
                    .after(camera_create_field),
            )
            .add_systems(
                FieldApply,
                (
                    palette::background_apply_palette_texture_changes
                        .run_if(on_message::<FieldBackgroundPaletteChanged>),
                    visibility::background_apply_visibility_changes
                        .run_if(on_message::<FieldBackgroundVisibilityChanged>),
                    base::background_apply_base_movie_visibility
                        .run_if(on_message::<FieldBackgroundMovieVisibilityMessage>),
                    visibility::background_apply_movie_visibility
                        .run_if(on_message::<FieldBackgroundMovieVisibilityMessage>),
                    parallax::parallax_apply_scroll_velocity
                        .run_if(on_message::<FieldScript<BackgroundCommand>>),
                    tile::background_apply_layer_depth
                        .run_if(on_message::<FieldScript<BackgroundCommand>>),
                )
                    .in_set(FieldApplySystems::Apply)
                    .after(FieldMovieSystems::Cleanup),
            )
            .add_systems(
                FieldApply,
                parallax::parallax_tick
                    .in_set(FieldApplySystems::Apply)
                    .after(parallax::parallax_apply_scroll_velocity)
                    .run_if(field_running),
            )
            .add_systems(
                FieldApply,
                base::background_recompose_base_stamps
                    .in_set(FieldApplySystems::Apply)
                    .after(visibility::background_apply_visibility_changes)
                    .after(visibility::background_apply_movie_visibility)
                    .run_if(background_base_stamp_recompose_needed),
            )
            .add_systems(
                OnEnter(FieldPhase::Load),
                base::background_recompose_base_stamps
                    .in_set(FieldDataLoadedSystems::VmApply)
                    .after(field_run_apply),
            )
            // Parallax runs in Update after the camera window has been
            // repositioned so the correction uses the current frame's
            // camera position, not the previous frame's.
            .add_systems(
                FieldUpdate,
                (
                    base::background_apply_base_movie_visibility,
                    visibility::background_apply_movie_visibility,
                    base::background_recompose_base_stamps,
                )
                    .chain()
                    .after(FieldMovieSystems::Playback)
                    .run_if(on_message::<FieldBackgroundMovieVisibilityMessage>)
                    .run_if(field_running),
            )
            .add_systems(
                FieldUpdate,
                parallax::parallax_update
                    .after(camera_positioning_update_camera_window)
                    .run_if(field_running),
            )
            .add_systems(
                FieldUpdate,
                vertical_adjustment::background_update_vertical_adjustments
                    .after(camera_positioning_update_camera_window)
                    .run_if(field_running),
            )
            .add_systems(FieldUpdate, background_toggle_visibility);
    }
}

/// Drops the decoded texture pages of a field that is no longer loaded.
fn background_release_textures(mut textures: ResMut<texture::DecodedBackgroundTextures>) {
    *textures = texture::DecodedBackgroundTextures::default();
}

/// Returns whether a visibility message arrived since the previous fixed frame.
///
/// The readers keep their own cursors, so each message triggers a single
/// recomposition. Both readers advance on every call.
fn background_base_stamp_recompose_needed(
    mut visibility_events: MessageReader<FieldBackgroundVisibilityChanged>,
    mut movie_visibility_events: MessageReader<FieldBackgroundMovieVisibilityMessage>,
) -> bool {
    let visibility_changed = visibility_events.read().count() > 0;
    let movie_changed = movie_visibility_events.read().count() > 0;
    visibility_changed || movie_changed
}

/// Toggles the debug visibility override of a background layer.
fn background_toggle_visibility(
    mut events: MessageReader<BackgroundToggleVisibility>,
    mut visibility_events: MessageWriter<FieldBackgroundVisibilityChanged>,
    mut bases: Query<(&mut base::BaseBackground, &mut Visibility)>,
    mut tile_infos: Query<
        (&tile::BackgroundTileInfo, &mut Visibility),
        Without<base::BaseBackground>,
    >,
    mut query: Query<(&mut tile::BackgroundTileState, &tile::BackgroundTileInfo)>,
) {
    for event in events.read() {
        if event.layer == FieldLayerType::Background {
            let mut base_visibility = None;
            for (mut base, mut visibility) in bases.iter_mut() {
                base.toggle_force_invisible();
                let next_visibility = base.effective_visibility();
                *visibility = next_visibility;
                base_visibility = Some(next_visibility);
            }

            if let Some(next_visibility) = base_visibility {
                for (tile_info, mut visibility) in tile_infos.iter_mut() {
                    if tile_info.layer != FieldLayerType::Background {
                        continue;
                    }

                    *visibility = next_visibility;
                }
            }
        }

        for (mut tile, tile_info) in query.iter_mut() {
            if tile_info.layer != event.layer {
                continue;
            }

            tile.force_invisible = !tile.force_invisible;
        }

        // Background visibility register 0 is reserved for unconditional tiles.
        // Reusing it here forces all tile visibility to be rebuilt from
        // `true_visibility` plus the debug-only `force_invisible` override.
        visibility_events.write(FieldBackgroundVisibilityChanged {
            register_index: 0,
            mask: 0,
        });
    }
}
