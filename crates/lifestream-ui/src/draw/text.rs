//! Text drawing methods live here.

use super::*;

impl LifestreamUi<'_, '_> {
    /// Spawns normal-kerning text from a terminated encoded byte slice.
    pub fn encoded_text<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        bytes: &[u8],
        color: FontColor,
        point: Point,
        z: f32,
    ) -> Option<UiTextHandle>
    where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let Ok(text) = Text::<FieldText>::parse(bytes) else {
            warn!("UI text skipped because its encoded bytes did not parse");
            return None;
        };
        Some(self.text(
            commands,
            target,
            &text,
            &UiTextStyle {
                color,
                kerning: TextKerning::Normal,
            },
            point,
            z,
            1.0,
        ))
    }

    /// Spawns normal-kerning text from a character stream.
    pub fn characters<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        characters: &[Character],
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
        let root = spawn_ui_characters_with_material(
            commands,
            &mut self.meshes,
            &self.gui,
            target.render_layers(),
            characters,
            &UiTextStyle {
                color,
                kerning: TextKerning::Normal,
            },
            target.art_set(),
            None,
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

    /// Spawns bitmap text at a top-left target position.
    pub fn text<Target, TextMarker, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        text: &Text<TextMarker>,
        style: &UiTextStyle,
        point: Point,
        z: f32,
        scale: f32,
    ) -> UiTextHandle
    where
        Target: UiDrawTarget,
        TextMarker: TextType,
        Point: UiPointCoordinates,
    {
        let point = point.logical_point();
        let root = spawn_ui_text(
            commands,
            &mut self.meshes,
            &self.gui,
            target.render_layers(),
            text,
            style,
            target.art_set(),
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

    /// Spawns a normal-kerning label at a top-left target position.
    pub fn label<Target, Point>(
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
        let text = Text::<FieldText>::from_str_lossy(text);
        self.text(
            commands,
            target,
            &text,
            &UiTextStyle {
                color,
                kerning: TextKerning::Normal,
            },
            point,
            z,
            scale,
        )
    }

    /// Returns the width in logical pixels of a normal-kerning label at scale 1 on `target`.
    pub fn label_width<Target: UiDrawTarget>(&self, target: &Target, text: &str) -> f32 {
        let text = Text::<FieldText>::from_str_lossy(text);
        crate::text::layout::layout_plain_text(
            &text.text,
            &self.gui,
            &FontColor::White,
            TextKerning::Normal,
            target.art_set(),
        )
        .iter()
        .map(|glyph| glyph.x + glyph.width)
        .fold(0.0_f32, f32::max)
    }

    /// Returns the scale that fits `characters` into `max_width` native menu pixels.
    ///
    /// Text that already fits keeps scale 1. The width comes from the glyph
    /// layout at the high-resolution art set, where a logical pixel is two
    /// native menu pixels.
    pub fn fit_scale(&self, characters: &[Character], max_width: f32) -> f32 {
        let width = self.characters_native_width(characters);
        if width > max_width && width > 0.0 {
            max_width / width
        } else {
            1.0
        }
    }

    /// Returns the width of `text` in native menu pixels at the high-resolution art set.
    pub fn label_native_width(&self, text: &str) -> f32 {
        self.characters_native_width(&Text::<FieldText>::from_str_lossy(text).text)
    }

    /// Returns the width of `characters` in native menu pixels at the high-resolution art set.
    fn characters_native_width(&self, characters: &[Character]) -> f32 {
        crate::text::layout::layout_plain_text(
            characters,
            &self.gui,
            &FontColor::White,
            TextKerning::Normal,
            &UiArtSet::High,
        )
        .iter()
        .map(|glyph| glyph.x + glyph.width)
        .fold(0.0_f32, f32::max)
            * 2.0
    }

    /// Spawns a label that shrinks to fit `max_width` native menu pixels.
    ///
    /// Translated labels can be wider than the space that their screen leaves.
    /// A shrunken label stays vertically centered on its line.
    pub fn fitted_label<Target>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        text: &str,
        color: FontColor,
        point: UiPointHighRes,
        max_width: f32,
        z: f32,
    ) -> UiTextHandle
    where
        Target: UiDrawTarget,
    {
        let encoded = Text::<FieldText>::from_str_lossy(text);
        let scale = self.fit_scale(&encoded.text, max_width);
        // A text line is about 24 native pixels high.
        let y = point.y + (1.0 - scale) * 12.0;
        self.text(
            commands,
            target,
            &encoded,
            &UiTextStyle {
                color,
                kerning: TextKerning::Normal,
            },
            UiPointHighRes::new(point.x, y),
            z,
            scale,
        )
    }

    /// Spawns normal-kerning text at `scale` that narrows to fit `max_width` native menu pixels.
    ///
    /// The text keeps its scaled height, for labels in columns that the original
    /// fixes. `max_width` is measured at the high-resolution art set.
    pub fn narrowed_characters<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        characters: &[Character],
        color: FontColor,
        point: Point,
        max_width: f32,
        z: f32,
        scale: f32,
    ) -> UiTextHandle
    where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let narrowing = scale * self.fit_scale(characters, max_width / scale);
        let handle = self.characters(commands, target, characters, color, point, z, scale);
        commands
            .entity(handle.root)
            .entry::<Transform>()
            .and_modify(move |mut transform| transform.scale.x = narrowing);
        handle
    }

    /// Returns the summed glyph advances of `text` in logical pixels.
    ///
    /// Window sizing uses the advances, so the width includes the space after
    /// the last glyph, unlike [`Self::label_width`].
    pub fn label_advance(&self, text: &str, art: &UiArtSet) -> f32 {
        Text::<FieldText>::from_str_lossy(text)
            .text
            .iter()
            .filter_map(|character| self.gui.character_image(&self.gui.font, character))
            .filter_map(|image| self.gui.image_metrics(&image))
            .map(|metric| metric.advance(art))
            .sum()
    }

    /// Spawns a normal-kerning label centered on a target-local X coordinate.
    pub fn centered_label<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        text: &str,
        color: FontColor,
        center: Point,
        z: f32,
        scale: f32,
    ) -> UiTextHandle
    where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let center = center.logical_point();
        let width = self.label_width(target, text) * scale;
        let text = Text::<FieldText>::from_str_lossy(text);
        let style = UiTextStyle {
            color,
            kerning: TextKerning::Normal,
        };
        self.text(
            commands,
            target,
            &text,
            &style,
            UiPointLowRes::new(center.x - width / 2.0, center.y),
            z,
            scale,
        )
    }
}
