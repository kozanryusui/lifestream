//! Runtime window operations live here.
//!
//! The dialog host and clock content call these helpers to open, move and
//! restyle live window roots.

use super::{
    entity::{background_visibility, border_visibility, configure_background_material},
    layout::window_center,
    state::{UiWindow, UiWindowBackground, UiWindowBorderPiece},
};
use crate::{
    animation::{UiWindowReveal, WindowPhase},
    gradient::UiGradientMaterial,
    WindowMode,
};

use bevy::prelude::*;

/// Sets a [`UiWindow`] root to [`WindowPhase::Open`] and reveals it at full size.
pub(crate) fn force_window_open(
    commands: &mut Commands,
    query: &mut Query<&mut WindowPhase, With<UiWindow>>,
    root: Entity,
) {
    let Ok(mut phase) = query.get_mut(root) else {
        return;
    };
    *phase = WindowPhase::Open;
    commands
        .entity(root)
        .insert(UiWindowReveal { progress: 1.0 });
}

/// Places a window root at the top-left position `x`, `y` in logical UI pixels.
pub(crate) fn move_window(transform: &mut Transform, window: &UiWindow, x: i16, y: i16) {
    let (center_x, center_y) =
        window_center(f32::from(x), f32::from(y), window.width, window.height);
    transform.translation.x = center_x;
    transform.translation.y = center_y;
}

/// Shows or hides the background and border children of a window root for `mode`.
pub(crate) fn restyle_window(
    window: &mut UiWindow,
    children: Option<&Children>,
    backgrounds: &mut Query<
        (&mut Visibility, &MeshMaterial2d<UiGradientMaterial>),
        (With<UiWindowBackground>, Without<UiWindowBorderPiece>),
    >,
    borders: &mut Query<&mut Visibility, (With<UiWindowBorderPiece>, Without<UiWindowBackground>)>,
    materials: &mut Assets<UiGradientMaterial>,
    mode: &WindowMode,
) {
    window.mode = *mode;
    let background_visibility = background_visibility(mode);
    let border_visibility = border_visibility(mode);
    let Some(children) = children else {
        return;
    };
    for child in children.iter() {
        if let Ok((mut visibility, material_handle)) = backgrounds.get_mut(child) {
            *visibility = background_visibility;
            if let Some(mut material) = materials.get_mut(&material_handle.0) {
                configure_background_material(&mut material, mode);
            }
        }
        if let Ok(mut visibility) = borders.get_mut(child) {
            *visibility = border_visibility;
        }
    }
}
