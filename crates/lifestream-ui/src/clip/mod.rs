//! Clips UI window descendants to a rectangle placed relative to the window root.
//!
//! Window animations insert [`UiClipRect`] on a window root while it opens or
//! closes. [`ui_apply_clip_rects`] runs in [`PostUpdate`] after transform
//! propagation. It assigns each clipped root a slot in a shared GPU buffer,
//! writes the root's world-space rectangle there, and tags every 2D mesh under
//! the root with that slot through [`MeshTag`]. The UI materials read the tag
//! and discard fragments outside the rectangle. Removing [`UiClipRect`] removes
//! the tags in the next update.
//!
//! The tag lives on the entity, so clipping survives mesh and material swaps by
//! other systems. Slot zero means unclipped; [`MAX_CLIP_SLOTS`] limits the
//! number of windows that can clip at the same time.
//!
//! # Coordinate space
//!
//! Rectangles are in UI world coordinates: logical pixels with the origin at the
//! bottom-left of the `320x240` viewport and Y pointing up.

use bevy::{
    asset::{uuid_handle, RenderAssetUsages},
    mesh::MeshTag,
    prelude::*,
    render::storage::ShaderBuffer,
    shader::load_shader_library,
    transform::TransformSystems,
};
use log::warn;
use std::{collections::HashSet, iter};

/// Number of clip slots in [`UI_CLIP_BUFFER`], including unclipped slot zero.
pub const MAX_CLIP_SLOTS: usize = 32;

/// Shared buffer of clip rectangles bound by every UI material.
///
/// Each slot stores left, right, bottom and top bounds in UI world coordinates.
/// The buffer size stays fixed, so material bind groups keep the same GPU buffer.
pub const UI_CLIP_BUFFER: Handle<ShaderBuffer> =
    uuid_handle!("6f3c2a1e-9b8d-4c57-a2f4-1d0e7b3c5a91");

/// Plugin that registers the clip shader library, the clip buffer and [`ui_apply_clip_rects`].
///
/// UI material plugins add it when it is absent.
pub struct UiClipPlugin;

impl Plugin for UiClipPlugin {
    /// Loads the shader library, inserts the zeroed clip buffer and schedules clip tagging.
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "clip.wesl");
        let buffer =
            ShaderBuffer::new(vec![0u8; MAX_CLIP_SLOTS * 16], RenderAssetUsages::default());
        if let Some(mut buffers) = app.world_mut().get_resource_mut::<Assets<ShaderBuffer>>() {
            if buffers.insert(&UI_CLIP_BUFFER, buffer).is_err() {
                warn!("UI clip buffer could not be inserted");
            }
        } else {
            warn!("UI clip buffer requires the render storage plugin");
        }
        app.add_systems(
            PostUpdate,
            ui_apply_clip_rects.after(TransformSystems::Propagate),
        );
    }
}

/// Clips a window's descendants to a rectangle placed relative to the window root.
///
/// Window animations own the component. They insert it while the visible area is
/// smaller than the window and remove it once the window is fully open. The
/// rectangle stays authoritative until the owner changes or removes it.
#[derive(Component, Debug, Clone, Copy)]
pub struct UiClipRect {
    /// Visible width and height in logical UI pixels.
    pub size: Vec2,
    /// Rectangle center relative to the root origin in logical UI pixels, Y up.
    ///
    /// Zero centers the rectangle on the root. A nonzero offset lets windows
    /// that make up a larger panel share one rectangle.
    pub offset: Vec2,
}

/// Marks a mesh whose [`MeshTag`] [`ui_apply_clip_rects`] owns.
#[derive(Component)]
pub struct UiClipped;

/// Publishes clip rectangles and mesh tags in [`PostUpdate`] after transform propagation.
///
/// Roots beyond [`MAX_CLIP_SLOTS`] stay unclipped with a warning. Tagged meshes
/// outside every clipped root lose their tag.
pub fn ui_apply_clip_rects(
    mut commands: Commands,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    roots: Query<(Entity, &UiClipRect, &GlobalTransform)>,
    children: Query<&Children>,
    meshes: Query<Option<&MeshTag>, With<Mesh2d>>,
    tagged: Query<Entity, With<UiClipped>>,
    mut previous: Local<Vec<u8>>,
) {
    let mut bytes = vec![0u8; MAX_CLIP_SLOTS * 16];
    let mut wanted = HashSet::new();
    for (slot, (root, clip, transform)) in roots.iter().enumerate() {
        let slot = slot + 1;
        let Some(destination) = bytes.get_mut(slot * 16..slot * 16 + 16) else {
            warn!("UI clip slots are exhausted");
            break;
        };
        let center = transform.translation().truncate() + clip.offset;
        let half = clip.size.max(Vec2::ZERO) * 0.5;
        let bounds = [
            center.x - half.x,
            center.x + half.x,
            center.y - half.y,
            center.y + half.y,
        ];
        for (chunk, value) in destination.chunks_exact_mut(4).zip(bounds) {
            chunk.copy_from_slice(&value.to_le_bytes());
        }
        let tag = MeshTag::new(slot as u32);
        for entity in iter::once(root).chain(children.iter_descendants(root)) {
            let Ok(current) = meshes.get(entity) else {
                continue;
            };
            wanted.insert(entity);
            if current.is_none_or(|current| current.value != tag.value) {
                commands.entity(entity).insert((tag.clone(), UiClipped));
            }
        }
    }
    for entity in &tagged {
        if !wanted.contains(&entity) {
            commands.entity(entity).remove::<(MeshTag, UiClipped)>();
        }
    }
    // Rewriting unchanged data would upload the buffer every frame.
    if *previous != bytes {
        if let Some(mut buffer) = buffers.get_mut(&UI_CLIP_BUFFER) {
            buffer.clear();
            buffer.extend_from_slice(&bytes);
        }
        *previous = bytes;
    }
}
