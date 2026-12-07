//! Mutable drawing methods live here.

use super::*;

impl LifestreamUi<'_, '_> {
    /// Spawns a mutable normal-kerning label on a text root.
    pub fn mutable_label<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        text: &str,
        color: FontColor,
        point: Point,
        z: f32,
        scale: f32,
    ) -> UiTextHandle
    where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        self.mutable_text(
            commands,
            target,
            Text::<FieldText>::from_str_lossy(text),
            color,
            point,
            z,
            scale,
        )
    }

    /// Spawns mutable decoded text on a root whose glyphs follow later component changes.
    pub fn mutable_text<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        text: Text<FieldText>,
        color: FontColor,
        point: Point,
        z: f32,
        scale: f32,
    ) -> UiTextHandle
    where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let point = point.logical_point();
        let root = commands
            .spawn((
                UiTextRun {
                    text,
                    style: UiTextStyle {
                        color,
                        kerning: TextKerning::Normal,
                    },
                    art: *target.art_set(),
                },
                Transform::from_translation(target.top_left_position(point, z))
                    .with_scale(Vec3::splat(scale)),
                Visibility::Inherited,
                target.render_layers().clone(),
            ))
            .id();
        if let Some(parent) = target.parent_entity() {
            commands.entity(parent).add_child(root);
        }
        UiTextHandle { root }
    }

    /// Spawns mutable fixed-advance menu-text bytes on a text root.
    pub fn glyph_strip<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        bytes: Vec<u8>,
        advance: f32,
        color: FontColor,
        point: Point,
        z: f32,
    ) -> UiTextHandle
    where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let point = point.logical_point();
        let root = commands
            .spawn((
                UiGlyphStrip {
                    bytes,
                    advance,
                    color,
                    art: *target.art_set(),
                },
                Transform::from_translation(target.top_left_position(point, z)),
                Visibility::Inherited,
                target.render_layers().clone(),
            ))
            .id();
        if let Some(parent) = target.parent_entity() {
            commands.entity(parent).add_child(root);
        }
        UiTextHandle { root }
    }
}
