//! Clipped text drawing methods live here.
//!
//! A screen creates a typed style for its clip rectangle, shares that material
//! across its labels, and releases the style before the screen root despawns.

use super::*;
use crate::{color::UiColorMaterial, resources::japanese_font::tint};

impl LifestreamUi<'_, '_> {
    /// Creates a font style clipped to a high-resolution viewport rectangle.
    pub fn clipped_text_style(
        &mut self,
        color: FontColor,
        clip_rect: UiRectHighRes,
    ) -> UiClippedTextStyle {
        let left = f32::from(clip_rect.x) / 2.0;
        let right = left + f32::from(clip_rect.width) / 2.0;
        let top = crate::camera::UI_HEIGHT - f32::from(clip_rect.y) / 2.0;
        let bottom = top - f32::from(clip_rect.height) / 2.0;
        let material = self.glyph_materials.add(
            self.gui
                .atlas
                .font_material(&color)
                .with_clip_rect(Vec4::new(left, right, bottom, top)),
        );
        let sheet_materials = self.gui.japanese.as_ref().map_or_else(Vec::new, |font| {
            font.sheets()
                .iter()
                .map(|sheet| {
                    self.materials.add(UiColorMaterial {
                        color: tint(&color),
                        texture: Some(sheet.clone()),
                        clip_rect: Some(Vec4::new(left, right, bottom, top)),
                        ..default()
                    })
                })
                .collect()
        });
        UiClippedTextStyle {
            color,
            material,
            sheet_materials,
        }
    }

    /// Releases a clipped font style after its owning screen despawns.
    pub fn remove_clipped_text_style(&mut self, style: &UiClippedTextStyle) {
        let _ = self.glyph_materials.remove(&style.material);
        for material in &style.sheet_materials {
            let _ = self.materials.remove(material);
        }
    }

    /// Spawns a character stream through a caller-owned clipped font style.
    pub fn clipped_characters<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        characters: &[Character],
        style: &UiClippedTextStyle,
        point: Point,
        z: f32,
        scale: f32,
    ) -> UiTextHandle
    where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let point = point.logical_point();
        let root = spawn_ui_characters_with_material(
            commands,
            &mut self.meshes,
            &self.gui,
            target.render_layers(),
            characters,
            &UiTextStyle {
                color: style.color,
                kerning: TextKerning::Normal,
            },
            target.art_set(),
            Some(style),
        );
        commands.entity(root).insert(
            Transform::from_translation(target.top_left_position(point, z))
                .with_scale(Vec3::splat(scale)),
        );
        if let Some(parent) = target.parent_entity() {
            commands.entity(parent).add_child(root);
        }
        UiTextHandle { root }
    }
}
