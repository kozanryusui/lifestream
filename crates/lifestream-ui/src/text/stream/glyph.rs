//! Dialog text glyph implementation lives here.

use super::*;

/// Spawns a single glyph entity as a visible child of the window.
///
/// Positions are converted from logical UI top-left-origin space to the
/// window's center-origin local space. Effect markers are attached for the
/// effect systems.
pub(super) fn spawn_glyph(
    commands: &mut Commands,
    window_entity: Entity,
    dialog: &DialogContent,
    glyph: &GlyphData,
    gui: &GuiResources,
    meshes: &mut Assets<Mesh>,
    layer: &RenderLayers,
    text_scroll: f32,
) {
    // Crop UVs with the metric width, then use the layout-selected quad
    // width so kerning can widen spacing without sampling adjacent glyphs.
    let Some((uv, material)) = glyph_visual(glyph, gui) else {
        debug!(
            "No image for glyph {:?} (draw_w={:.2}, color={:?})",
            glyph.image, glyph.texture_width, glyph.color
        );
        return;
    };
    let layout = DialogGlyphLayout {
        logical_x: glyph.x,
        logical_y: glyph.y,
        width: glyph.width,
        height: glyph.height,
        uv,
    };
    let (mesh, local_x, local_y) = clipped_glyph_mesh_and_position(dialog, &layout, text_scroll);
    let mesh_handle = meshes.add(mesh);

    let mut child = commands.spawn((
        DialogGlyph,
        layout,
        Mesh2d(mesh_handle),
        Transform::from_xyz(local_x, local_y, UiWindowLayer::Text.z()),
        layer.clone(),
    ));
    material.insert(&mut child);
    let child_id = child.id();

    // Attach effect markers for the effect systems.
    match &glyph.effect {
        GlyphEffect::Rainbow { char_index } => {
            commands.entity(child_id).insert(RainbowGlyph {
                char_index: *char_index,
                steps_per_second: DIALOG_RAINBOW_RATE,
            });
        }
        GlyphEffect::Flash => {
            commands.entity(child_id).insert(FlashGlyph);
        }
        GlyphEffect::None => {}
    }

    commands.entity(window_entity).add_child(child_id);
}

/// Updates glyph meshes and transforms for the active text scroll.
pub(super) fn update_glyph_clipping(
    dialog: &DialogContent,
    maybe_children: Option<&Children>,
    scroll: f32,
    glyph_query: &mut Query<
        (&DialogGlyphLayout, &Mesh2d, &mut Transform),
        (With<DialogGlyph>, Without<AskCursorHand>),
    >,
    meshes: &mut Assets<Mesh>,
) {
    let Some(children) = maybe_children else {
        return;
    };

    for child in children.iter() {
        let Ok((layout, mesh, mut transform)) = glyph_query.get_mut(child) else {
            continue;
        };
        let (local_x, local_y) = glyph_local_position(dialog, layout, scroll);
        if glyph_intersects_clip_top(layout, scroll) {
            let Some(mut mesh_asset) = meshes.get_mut(&mesh.0) else {
                continue;
            };
            *mesh_asset = clipped_glyph_mesh(layout, scroll);
        }
        transform.translation.x = local_x;
        transform.translation.y = local_y;
    }
}

/// Despawns glyphs that finished above the text viewport after scrolling.
pub(super) fn despawn_scrolled_out_glyphs(
    commands: &mut Commands,
    maybe_children: Option<&Children>,
    scroll: f32,
    glyph_query: &mut Query<
        (&DialogGlyphLayout, &Mesh2d, &mut Transform),
        (With<DialogGlyph>, Without<AskCursorHand>),
    >,
) {
    let Some(children) = maybe_children else {
        return;
    };

    for child in children.iter() {
        let Ok((layout, _, _)) = glyph_query.get_mut(child) else {
            continue;
        };
        let visible_bottom = layout.logical_y - scroll + layout.height;
        if visible_bottom <= TEXT_CLIP_TOP {
            commands.entity(child).despawn();
        }
    }
}

/// Despawns all visible glyphs in the current window.
pub(super) fn despawn_visible_glyphs(
    commands: &mut Commands,
    maybe_children: Option<&Children>,
    glyph_query: &mut Query<
        (&DialogGlyphLayout, &Mesh2d, &mut Transform),
        (With<DialogGlyph>, Without<AskCursorHand>),
    >,
) {
    let Some(children) = maybe_children else {
        return;
    };

    for child in children.iter() {
        if glyph_query.get_mut(child).is_ok() {
            commands.entity(child).despawn();
        }
    }
}
