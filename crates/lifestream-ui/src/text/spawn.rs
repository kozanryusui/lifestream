//! Spawn helpers for bitmap text roots.
//!
//! This module turns printable [`Text`] values into a transform root with
//! glyph quads as children. The root origin is the top-left of the text run in
//! logical UI pixels. Callers position the returned root and attach ownership
//! markers after spawning. The render layer is passed here because each glyph
//! child must carry it.

use super::{
    layout::{layout_plain_text, TextKerning},
    visual::{glyph_visual, GlyphMaterial},
};
use crate::{
    handles::UiClippedTextStyle,
    resources::{FontColor, GuiResources, UiArtSet},
};

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use lifestream_formats::common::text::{Character, Text, TextType};

/// Style applied to a spawned bitmap text run.
#[derive(Clone, Debug)]
pub struct UiTextStyle {
    /// Text color used for every printable glyph.
    pub color: FontColor,
    /// Horizontal spacing mode for glyph quad width and cursor advance.
    pub kerning: TextKerning,
}

/// Spawns a text root with positioned glyph children.
///
/// The root's local origin is the text run's top-left corner in logical UI
/// pixels. Each glyph child stores its mesh center relative to that origin. `S`
/// selects the source text context and does not change glyph spawning. `art`
/// selects the glyph widths of the draw context.
pub(crate) fn spawn_ui_text<S>(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    gui: &GuiResources,
    layer: &RenderLayers,
    text: &Text<S>,
    style: &UiTextStyle,
    art: &UiArtSet,
) -> Entity
where
    S: TextType,
{
    spawn_ui_characters_with_material(commands, meshes, gui, layer, &text.text, style, art, None)
}

/// Spawns a character stream with an optional caller-owned material override.
///
/// `art` selects the glyph widths of the draw context.
pub(crate) fn spawn_ui_characters_with_material(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    gui: &GuiResources,
    layer: &RenderLayers,
    characters: &[Character],
    style: &UiTextStyle,
    art: &UiArtSet,
    material_override: Option<&UiClippedTextStyle>,
) -> Entity {
    let root = commands
        .spawn((Transform::default(), Visibility::Inherited, layer.clone()))
        .id();
    let glyphs = layout_plain_text(characters, gui, &style.color, style.kerning, art);

    for glyph in glyphs {
        let Some((uv, material)) = glyph_visual(&glyph, gui) else {
            continue;
        };
        let material = match (material, material_override) {
            (GlyphMaterial::Palette(_), Some(style)) => {
                GlyphMaterial::Palette(style.material.clone())
            }
            (GlyphMaterial::Sheet(sheet, page), Some(style)) => {
                let clipped = style.sheet_materials.get(usize::from(page));
                GlyphMaterial::Sheet(clipped.cloned().unwrap_or(sheet), page)
            }
            (material, _) => material,
        };
        let mesh = meshes.add(uv.build_quad_mesh(glyph.width, glyph.height));
        let mut child = commands.spawn((
            Mesh2d(mesh),
            Transform::from_xyz(
                glyph.x + glyph.width / 2.0,
                -glyph.y - glyph.height / 2.0,
                0.0,
            ),
            layer.clone(),
        ));
        material.insert(&mut child);
        let child = child.id();
        commands.entity(root).add_child(child);
    }

    root
}
