//! UI drawing helpers live here.
//!
//! This module provides spawn helpers for callers that own the domain state
//! for a screen or overlay. It centralizes `320x240` logical UI coordinate
//! conversion, rectangle spawning, and cursor sprite spawning while leaving
//! menu commands, dialog streaming, and debug content in their owning modules.

use crate::color::UiColorMaterial;
use crate::{
    handles::{UiColorRectHandle, UiCursorHandle},
    resources::{
        GuiResources, UiArtSet, CURSOR_HAND_HEIGHT, CURSOR_HAND_WIDTH, CURSOR_SHADOW_HEIGHT,
    },
};

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::sprite_render::AlphaMode2d;

/// Converts top-left window coordinates into a local child transform.
///
/// The `x` and `y` inputs are logical UI pixels measured from the window's
/// top-left corner. The returned [`Vec3`] uses Bevy local axes under a
/// [`UiWindowContentRoot`](crate::window::UiWindowContentRoot), where positive
/// Y points up from the window center.
pub(crate) fn window_top_left_position(x: f32, y: f32, width: f32, height: f32, z: f32) -> Vec3 {
    Vec3::new(x - width / 2.0, height / 2.0 - y, z)
}

/// Converts top-left screen coordinates into a bottom-left screen transform.
///
/// The `x` and `y` inputs are logical UI pixels measured from the top-left
/// screen corner. The returned [`Vec3`] uses Bevy UI camera axes, where
/// positive Y points up from the bottom edge of the logical viewport.
pub fn screen_top_left_position(x: f32, y: f32, screen_height: f32, z: f32) -> Vec3 {
    Vec3::new(x, screen_height - y, z)
}

/// Spawns a solid rectangle and returns its entity and mutable material handle.
pub(crate) fn spawn_solid_rect(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<UiColorMaterial>,
    layer: &RenderLayers,
    width: f32,
    height: f32,
    color: Color,
    translation: Vec3,
) -> UiColorRectHandle {
    let mesh = meshes.add(Rectangle::new(width, height));
    let material = materials.add(UiColorMaterial {
        color,
        alpha_mode: AlphaMode2d::Blend,
        ..default()
    });
    let entity = commands
        .spawn((
            Mesh2d(mesh),
            MeshMaterial2d(material.clone()),
            Transform::from_translation(translation),
            layer.clone(),
        ))
        .id();
    UiColorRectHandle { entity, material }
}

/// Returns the hand position for a cursor top-left point inside a window.
///
/// The `x` and `y` inputs are logical UI pixels measured from the window's
/// top-left corner. The returned [`Vec3`] uses Bevy local axes under a
/// [`UiWindowContentRoot`](crate::window::UiWindowContentRoot).
pub(crate) fn window_cursor_position(x: f32, y: f32, width: f32, height: f32, z: f32) -> Vec3 {
    let hand_x = x + CURSOR_HAND_WIDTH / 2.0;
    let hand_y = y + CURSOR_HAND_HEIGHT / 2.0;
    window_top_left_position(hand_x, hand_y, width, height, z)
}

/// Spawns a hand cursor with the shadow parented under the hand entity.
///
/// The `hand_translation` input must use the coordinate space of the caller's
/// target parent. The shadow is parented under the hand, so it follows later
/// hand transform updates. `art` selects the hand and shadow sprites.
pub(crate) fn spawn_cursor_with_child_shadow<HandBundle>(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    gui: &GuiResources,
    layer: &RenderLayers,
    hand_bundle: HandBundle,
    hand_translation: Vec3,
    shadow_local_z: f32,
    art: &UiArtSet,
) -> UiCursorHandle
where
    HandBundle: Bundle,
{
    let shadow_local_translation = Vec3::new(
        0.0,
        -CURSOR_HAND_HEIGHT / 2.0 - CURSOR_SHADOW_HEIGHT / 2.0,
        shadow_local_z,
    );
    let hand_mesh = meshes.add(gui.cursor.hand.get(art).build_quad_mesh());
    let hand = commands
        .spawn((
            hand_bundle,
            Mesh2d(hand_mesh),
            MeshMaterial2d(gui.cursor.hand_material.clone()),
            Transform::from_translation(hand_translation),
            layer.clone(),
        ))
        .id();

    let shadow_mesh = meshes.add(gui.cursor.shadow.get(art).build_quad_mesh());
    let shadow = commands
        .spawn((
            Mesh2d(shadow_mesh),
            MeshMaterial2d(gui.cursor.shadow_material.clone()),
            Transform::from_translation(shadow_local_translation),
            layer.clone(),
        ))
        .id();
    let pair = UiCursorHandle { hand, shadow };
    commands.entity(pair.hand).add_child(pair.shadow);
    pair
}
