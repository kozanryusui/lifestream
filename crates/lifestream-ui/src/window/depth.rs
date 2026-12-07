//! Window depth changes that keep transparent draw order current live here.
//!
//! Bevy computes the sort key of a transparent 2D mesh from its Z when it queues
//! the mesh, and queues it again only after its [`Mesh2d`] or material changes.
//! A plain [`Transform`] Z change on a window root therefore leaves the chrome
//! and content of the window sorted at the old depth. [`UiWindowDepth`] moves the
//! root and marks every descendant mesh changed, so the next frame sorts them at
//! the new depth.

use bevy::prelude::*;

/// Requests a window root depth change.
///
/// Callers insert it on a window root. [`ui_apply_window_depth`] applies it in
/// the same [`Update`] pass and removes it. The depth stays until another
/// request or a window rectangle animation writes the root again.
#[derive(Component, Debug, Clone, Copy)]
pub struct UiWindowDepth {
    /// Window root Z in Bevy UI coordinates.
    pub z: f32,
}

/// Applies [`UiWindowDepth`] requests and re-sorts the descendant meshes.
///
/// Runs in [`Update`] after window rectangle animations, so a request wins over
/// the final animation frame that writes the root in the same pass.
pub(crate) fn ui_apply_window_depth(
    mut commands: Commands,
    mut windows: Query<(Entity, &UiWindowDepth, &mut Transform)>,
    children: Query<&Children>,
    mut meshes: Query<&mut Mesh2d>,
) {
    for (root, depth, mut transform) in &mut windows {
        transform.translation.z = depth.z;
        for entity in children.iter_descendants(root) {
            if let Ok(mut mesh) = meshes.get_mut(entity) {
                mesh.set_changed();
            }
        }
        commands.entity(root).remove::<UiWindowDepth>();
    }
}
