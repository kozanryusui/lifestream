//! Generic UI window entity construction lives here.
//!
//! Window construction owns the root, background, border, and content-root
//! hierarchy. Callers select identity, geometry, display mode, initial phase,
//! and corner colors while this module resolves rendering resources.

use super::{
    layout::{window_center, UiWindowLayer},
    state::{
        SpawnedUiWindow, UiWindow, UiWindowBackground, UiWindowContentRoot, UiWindowInitialPhase,
    },
    UiWindowId,
};
use crate::{
    animation::UiWindowReveal,
    clip::UiClipRect,
    geometry::LogicalUiRect,
    gradient::{build_gradient_quad, UiGradientCorners, UiGradientMaterial},
    resources::{spawn_border_pieces, GuiResources},
    WindowMode,
};

use bevy::prelude::*;
use lifestream_formats::WindowCornerColors;

/// Background alpha used for transparent dialog windows.
const TRANSPARENT_BACKGROUND_ALPHA: f32 = 128.0 / 255.0;

/// Returns the background visibility for a [`WindowMode`].
pub(super) fn background_visibility(mode: &WindowMode) -> Visibility {
    match mode {
        WindowMode::Normal | WindowMode::Transparent => Visibility::Inherited,
        WindowMode::NoBorder => Visibility::Hidden,
    }
}

/// Returns the border visibility for a [`WindowMode`].
pub(super) fn border_visibility(mode: &WindowMode) -> Visibility {
    match mode {
        WindowMode::Normal | WindowMode::Transparent => Visibility::Inherited,
        WindowMode::NoBorder => Visibility::Hidden,
    }
}

/// Applies the background material state for a [`WindowMode`].
pub(super) fn configure_background_material(material: &mut UiGradientMaterial, mode: &WindowMode) {
    match mode {
        WindowMode::Normal | WindowMode::NoBorder => material.set_alpha(1.0),
        WindowMode::Transparent => material.set_alpha(TRANSPARENT_BACKGROUND_ALPHA),
    }
}

/// Spawns a UI-internal generic window entity.
///
/// The returned [`SpawnedUiWindow::content_root`] is the attachment point for
/// UI-owned content such as dialog text, clock digits, menus, or debug labels.
/// The caller owns scene cleanup. The root owns chrome, animation and the generic
/// [`UiWindow`] component. [`UiWindowInitialPhase`] selects whether the root
/// starts hidden behind a zero reveal for open animation or fully shown for
/// immediate display. Field windows use the field-window z band so VM fades leave them
/// visible while engine overlay fades cover them. The rectangle is
/// authoritative and is not clamped here.
pub fn spawn_window(
    commands: &mut Commands,
    gui: &GuiResources,
    meshes: &mut Assets<Mesh>,
    gradient_materials: &mut Assets<UiGradientMaterial>,
    window: UiWindowId,
    rect: &LogicalUiRect,
    mode: WindowMode,
    initial_phase: UiWindowInitialPhase,
) -> SpawnedUiWindow {
    spawn_window_with_colors(
        commands,
        gui,
        meshes,
        gradient_materials,
        window,
        rect,
        mode,
        initial_phase,
        &WindowCornerColors::default(),
    )
}

/// Spawns a UI-internal generic window with caller-selected corner colors.
pub(crate) fn spawn_window_with_colors(
    commands: &mut Commands,
    gui: &GuiResources,
    meshes: &mut Assets<Mesh>,
    gradient_materials: &mut Assets<UiGradientMaterial>,
    window: UiWindowId,
    rect: &LogicalUiRect,
    mode: WindowMode,
    initial_phase: UiWindowInitialPhase,
    colors: &WindowCornerColors,
) -> SpawnedUiWindow {
    let (center_x, center_y) = window_center(rect.x, rect.y, rect.width, rect.height);
    let z = window.z_position();
    let layer = window.render_layers();

    // The inset prevents the background from showing through transparent corner texels.
    let background_width = rect.width - 4.0;
    let background_height = rect.height - 4.0;
    let background_mesh = build_gradient_quad(
        background_width,
        background_height,
        &UiGradientCorners::from_window_colors(colors),
    );
    let mesh_handle = meshes.add(background_mesh);

    // Vertex colors remain authoritative because the shader interpolates them in display space.
    let mut background_material = UiGradientMaterial::new(1.0);
    configure_background_material(&mut background_material, &mode);
    let material_handle = gradient_materials.add(background_material);

    // Children use window-center local coordinates, so chrome starts at the top-left offset.
    let offset_x = -rect.width / 2.0;
    let offset_y = -rect.height / 2.0;
    let ui_window = UiWindow {
        width: rect.width,
        height: rect.height,
        mode,
        colors: colors.clone(),
    };
    let window_phase = initial_phase.window_phase();

    let root = commands
        .spawn((
            ui_window,
            window_phase,
            Transform::from_xyz(center_x, center_y, z),
            Visibility::Inherited,
            layer.clone(),
        ))
        .id();
    // An opening window stays hidden until its reveal animation advances.
    if matches!(initial_phase, UiWindowInitialPhase::Opening) {
        commands.entity(root).insert((
            UiWindowReveal { progress: 0.0 },
            UiClipRect {
                size: Vec2::ZERO,
                offset: Vec2::ZERO,
            },
        ));
    }

    let mut content_root = root;
    commands.entity(root).with_children(|parent| {
        parent.spawn((
            UiWindowBackground,
            Mesh2d(mesh_handle),
            MeshMaterial2d(material_handle),
            Transform::from_xyz(0.0, 0.0, UiWindowLayer::Background.z()),
            background_visibility(&mode),
            layer.clone(),
        ));
        spawn_border_pieces(
            parent,
            &gui.window_bin,
            meshes,
            rect.width,
            rect.height,
            offset_x,
            offset_y,
            &layer,
            border_visibility(&mode),
        );
        content_root = parent
            .spawn((
                UiWindowContentRoot,
                Transform::from_xyz(0.0, 0.0, UiWindowLayer::Content.z()),
                Visibility::Inherited,
                layer.clone(),
            ))
            .id();
    });

    SpawnedUiWindow { root, content_root }
}
