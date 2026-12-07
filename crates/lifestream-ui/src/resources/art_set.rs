//! Selects the original texture set whose layout and glyph extents a UI element reproduces.
//!
//! The original loads one of two texture sets with identical atlas coordinates.
//! The field menu system loads the `_h` set and lays out text at 5/6 of the
//! `window.bin` widths with a 6-pixel digit advance. Battle, field dialogs and
//! world dialogs use the `_l` set at full `window.bin` widths with a 7-pixel
//! digit advance. Lifestream loads only the `_h` textures. In `_l` contexts it
//! keeps the original quad positions and sizes and samples a narrower `_h`
//! source region, so the stretched `_h` art covers the area of the `_l` art.
//!
//! Draw targets own the context: window surfaces take it from their
//! [`UiWindowId`](crate::window::UiWindowId) and canvases from their owner.
//!
//! # Measured stretch factors
//!
//! Each factor is the `_l` ink width divided by the `_h` ink width of the same
//! atlas region. Ink starts at the left source edge in both sets, so the
//! stretch keeps the left edge in place.
//!
//! | Region | `_h` ink | `_l` ink | Stretch |
//! | --- | --- | --- | --- |
//! | Font glyphs 0-209 with ink, without glyph 202 | 2125 texels in total | 2506 texels in total | 2506 / 2125 = 1.179 |
//! | Digits 0 and 2-9 (`btl_win_b` `(16+16d,0,14,16)`) | 12 texels | 14 texels | 14 / 12 = 1.167 |
//! | Digit 1 | texels 2-12 | texels 2-12 | 1 |
//! | Hand cursor (`btl_win_b` `(192,16,48,26)`) | 40 texels | 48 texels | 48 / 40 = 1.2 |
//! | Hand shadow (`btl_win_a` `(48,152,48,8)`) | texels 3-40 | texels 4-48 | 48 / 40 = 1.2 |
//!
//! Glyph 202 is 24 texels wide in `_h` and 6 texels wide in `_l`; it is not a
//! stretched copy and stays out of the font total. Per-glyph `_l` widths
//! differ from the stretched `_h` widths by 0.49 texels on average and by at
//! most 2.2 texels. Other battle elements (slash, captions, frames, gauges,
//! damage and clock digits, the refused hand, reel symbols) have the same
//! extents in both sets and keep their `_h` sampling.

/// Glyph advance scale of the field menu system.
///
/// The menu system multiplies the `window.bin` pre-advance and draw width by
/// `0x3F555555` = 5/6 before it draws `_h` glyphs.
const MENU_TEXT_SCALE: f32 = 5.0 / 6.0;

/// Horizontal stretch from `_h` font glyph art to `_l` font glyph extents.
///
/// Derivation: the summed `_l` ink width of glyphs 0-209 (205 glyphs with ink,
/// glyph 202 excluded) divided by the summed `_h` ink width, 2506 / 2125.
const LOW_TEXT_STRETCH: f32 = 2506.0 / 2125.0;

/// Horizontal stretch from `_h` to `_l` art for the hand cursor and its shadow.
///
/// Derivation: the `_l` hand ink is 48 texels wide and the `_h` hand ink is
/// 40 texels wide, 48 / 40 = 1.2.
pub(crate) const LOW_HAND_STRETCH: f32 = 48.0 / 40.0;

/// Horizontal stretch from `_h` to `_l` art for decimal digits `0..=9`.
///
/// Derivation: digits 0 and 2-9 have 12 texels of `_h` ink and 14 texels of
/// `_l` ink, 14 / 12. Digit 1 has the same ink in both sets.
pub const LOW_DIGIT_STRETCH: [f32; 10] = [
    14.0 / 12.0,
    1.0,
    14.0 / 12.0,
    14.0 / 12.0,
    14.0 / 12.0,
    14.0 / 12.0,
    14.0 / 12.0,
    14.0 / 12.0,
    14.0 / 12.0,
    14.0 / 12.0,
];

/// Digit advance of the field menu system in logical UI pixels (12 high-resolution pixels).
const HIGH_DIGIT_ADVANCE: f32 = 6.0;

/// Digit advance outside the field menu system in logical UI pixels (14 high-resolution pixels).
const LOW_DIGIT_ADVANCE: f32 = 7.0;

/// Selects the original texture set that a draw context reproduces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiArtSet {
    /// `_h` layout and art: the field menu system, including the reward screens.
    High,
    /// `_l` layout with the `_h` art stretched to `_l` extents: battle, field and world dialogs.
    Low,
}

impl UiArtSet {
    /// Returns the factor that converts `window.bin` glyph widths into layout widths.
    ///
    /// The result applies to pre-advance and draw width, both in logical UI pixels.
    pub fn text_advance_scale(&self) -> f32 {
        match self {
            Self::High => MENU_TEXT_SCALE,
            Self::Low => 1.0,
        }
    }

    /// Returns the factor that converts a `window.bin` draw width into the sampled `_h` glyph width.
    ///
    /// The result is in logical UI pixels; the glyph source is twice as wide in
    /// atlas texels. In `_l` contexts the quad keeps the full draw width, so the
    /// narrower source stretches by [`LOW_TEXT_STRETCH`].
    pub(crate) fn text_source_scale(&self) -> f32 {
        match self {
            Self::High => MENU_TEXT_SCALE,
            Self::Low => 1.0 / LOW_TEXT_STRETCH,
        }
    }

    /// Returns the horizontal digit advance in logical UI pixels.
    pub(crate) fn digit_advance(&self) -> f32 {
        match self {
            Self::High => HIGH_DIGIT_ADVANCE,
            Self::Low => LOW_DIGIT_ADVANCE,
        }
    }
}

/// Holds a value for each [`UiArtSet`] context.
#[derive(Debug, Clone)]
pub struct UiArtVariants<T> {
    /// Value for [`UiArtSet::High`] contexts.
    pub high: T,
    /// Value for [`UiArtSet::Low`] contexts.
    pub low: T,
}

impl<T> UiArtVariants<T> {
    /// Returns the value for `art`.
    pub fn get(&self, art: &UiArtSet) -> &T {
        match art {
            UiArtSet::High => &self.high,
            UiArtSet::Low => &self.low,
        }
    }
}
