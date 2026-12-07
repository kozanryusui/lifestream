//! Resolves a laid-out glyph to its texture rectangle and material.
//!
//! Font glyphs use the palette atlas. Images use materials of their own sheets.

use super::layout::{GlyphData, GlyphImage};
use crate::{
    atlas::{UiAtlasUv, UiGlyphMaterial},
    color::UiColorMaterial,
    resources::GuiResources,
};

use bevy::{ecs::system::EntityCommands, prelude::*};

/// Material of a glyph quad.
pub(super) enum GlyphMaterial {
    /// Palette atlas material.
    Palette(Handle<UiGlyphMaterial>),
    /// Material of an RGBA sheet that does not change color.
    Color(Handle<UiColorMaterial>),
    /// Material of a Japanese font sheet, with its page.
    Sheet(Handle<UiColorMaterial>, u8),
}

/// Marks a glyph that draws from a Japanese font sheet, with its page.
///
/// Systems that change a glyph color read it to select the material of the page.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiSheetGlyph(pub u8);

impl GlyphMaterial {
    /// Inserts the material component on a glyph entity.
    pub(super) fn insert(self, entity: &mut EntityCommands) {
        match self {
            Self::Palette(material) => entity.insert(MeshMaterial2d(material)),
            Self::Color(material) => entity.insert(MeshMaterial2d(material)),
            Self::Sheet(material, page) => {
                entity.insert((MeshMaterial2d(material), UiSheetGlyph(page)))
            }
        };
    }
}

/// Returns the texture rectangle and material of `glyph`, or `None` when it draws nothing.
pub(super) fn glyph_visual(
    glyph: &GlyphData,
    gui: &GuiResources,
) -> Option<(UiAtlasUv, GlyphMaterial)> {
    match &glyph.image {
        GlyphImage::Font(index) => Some((
            gui.glyph_uv(*index, glyph.texture_width)?,
            GlyphMaterial::Palette(gui.atlas.material_for_font_color(&glyph.color)?.clone()),
        )),
        GlyphImage::Button(code) => {
            let image = gui.buttons.image(code)?;
            Some((image.uv, GlyphMaterial::Color(image.material.clone())))
        }
        GlyphImage::Japanese(cell) => {
            let font = gui.japanese.as_ref()?;
            Some((
                font.uv(cell, glyph.texture_width),
                GlyphMaterial::Sheet(font.material(cell.page, &glyph.color)?.clone(), cell.page),
            ))
        }
    }
}
