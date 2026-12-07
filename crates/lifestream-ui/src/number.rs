//! Fixed-width menu number drawing lives here.
//!
//! [`LifestreamUi`] draws unsigned values with battle-window digit sprites.
//! Callers choose slot count, padding, maximum value, and semantic color. The
//! draw target's [`UiArtSet`](super::resources::UiArtSet) selects the digit
//! advance and the digit sprites.

use super::{
    atlas::UiGlyphMaterial,
    draw::UiDrawTarget,
    geometry::UiPointCoordinates,
    resources::{
        NumberColor, MULTIPLICATION_MARK_DISPLAY_SIZE, NUMBER_DIGIT_HEIGHT, NUMBER_DIGIT_WIDTH,
    },
    LifestreamUi, UiPointLowRes,
};

use bevy::prelude::*;

/// Controls fixed-slot alignment, leading zeroes, and value clamping.
#[derive(Debug, Clone, Copy)]
pub struct NumberFormat {
    /// Number of horizontal digit positions in logical number-glyph advances.
    slots: usize,
    /// Whether unused leading positions display zeroes.
    zero_padded: bool,
    /// Inclusive maximum display value, or [`None`] when the source range applies.
    maximum: Option<u32>,
}

impl NumberFormat {
    /// Creates a right-aligned format with `slots` digit positions.
    pub const fn digits(slots: usize) -> Self {
        Self {
            slots,
            zero_padded: false,
            maximum: None,
        }
    }

    /// Creates a zero-padded format with `slots` digit positions.
    pub const fn zero_padded(slots: usize) -> Self {
        Self {
            slots,
            zero_padded: true,
            maximum: None,
        }
    }

    /// Sets the inclusive maximum display value.
    pub const fn with_maximum(mut self, maximum: u32) -> Self {
        self.maximum = Some(maximum);
        self
    }

    /// Returns the number of horizontal digit positions.
    fn slots(&self) -> usize {
        self.slots
    }

    /// Applies the configured inclusive maximum.
    fn clamped_value(&self, value: u32) -> u32 {
        self.maximum.map_or(value, |maximum| value.min(maximum))
    }

    /// Formats the value with the configured leading-position behavior.
    fn formatted_value(&self, value: u32) -> String {
        let value = self.clamped_value(value);
        if self.zero_padded {
            format!("{value:0width$}", width = self.slots)
        } else {
            value.to_string()
        }
    }
}

impl LifestreamUi<'_, '_> {
    /// Draws the separator used between fixed-width play-time fields.
    pub fn number_time_separator<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        point: Point,
        color: NumberColor,
        z: f32,
    ) where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let point = point.logical_point();
        let sprite = self.gui.numbers.multiplication_mark.clone();
        let material = self.gui.numbers.material(&color).clone();
        let center = UiPointLowRes::new(
            point.x + MULTIPLICATION_MARK_DISPLAY_SIZE / 2.0,
            point.y + MULTIPLICATION_MARK_DISPLAY_SIZE / 2.0,
        );
        let entity = commands
            .spawn((
                Mesh2d(self.meshes.add(sprite.build_quad_mesh())),
                MeshMaterial2d::<UiGlyphMaterial>(material),
                Transform::from_translation(target.top_left_position(center.logical_point(), z)),
                target.render_layers().clone(),
            ))
            .id();
        if let Some(parent) = target.parent_entity() {
            commands.entity(parent).add_child(entity);
        }
    }

    /// Draws the multiplication mark used before item quantities.
    pub fn number_multiplication_mark<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        point: Point,
        z: f32,
    ) where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let point = point.logical_point();
        let sprite = &self.gui.numbers.multiplication_mark;
        let center = UiPointLowRes::new(
            point.x + MULTIPLICATION_MARK_DISPLAY_SIZE / 2.0,
            point.y + MULTIPLICATION_MARK_DISPLAY_SIZE / 2.0,
        );
        let entity = commands
            .spawn((
                Mesh2d(self.meshes.add(sprite.build_quad_mesh())),
                MeshMaterial2d::<UiGlyphMaterial>(
                    self.gui.numbers.material(&NumberColor::Normal).clone(),
                ),
                Transform::from_translation(target.top_left_position(center.logical_point(), z)),
                target.render_layers().clone(),
            ))
            .id();
        if let Some(parent) = target.parent_entity() {
            commands.entity(parent).add_child(entity);
        }
    }

    /// Draws an unsigned value in a fixed-width battle-window digit field.
    ///
    /// The target's texture-set context selects the digit advance (6 logical
    /// UI pixels in the field menu system, 7 elsewhere) and the digit sprites.
    pub fn number<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        value: u32,
        format: NumberFormat,
        color: NumberColor,
        point: Point,
        z: f32,
    ) where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let point = point.logical_point();
        let slots = format.slots();
        let text = format.formatted_value(value);
        let first_slot = slots.saturating_sub(text.len());
        let material = self.gui.numbers.material(&color).clone();
        let art = target.art_set();
        let advance = art.digit_advance();

        for (index, byte) in text.bytes().enumerate() {
            let Some(digit) = byte.checked_sub(b'0').map(usize::from) else {
                continue;
            };
            let Some(sprite) = self.gui.numbers.digits.get(art).get(digit) else {
                continue;
            };
            let x = first_slot.saturating_add(index) as f32 * advance;
            let center = UiPointLowRes::new(
                point.x + x + NUMBER_DIGIT_WIDTH / 2.0,
                point.y + NUMBER_DIGIT_HEIGHT / 2.0,
            );
            let entity = commands
                .spawn((
                    Mesh2d(self.meshes.add(sprite.build_quad_mesh())),
                    MeshMaterial2d::<UiGlyphMaterial>(material.clone()),
                    Transform::from_translation(
                        target.top_left_position(center.logical_point(), z),
                    ),
                    target.render_layers().clone(),
                ))
                .id();
            if let Some(parent) = target.parent_entity() {
                commands.entity(parent).add_child(entity);
            }
        }
    }
}
