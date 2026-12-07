//! Font color mapping lives here.
//!
//! [`FontColor`] maps text color choices to TEX palette indices used by the
//! unified UI atlas. Text layout and text effects use this type before glyph
//! spawning resolves palette-row materials.

/// Text color variant for dialog rendering.
///
/// Each variant maps to a TEX palette index. The game selects colors through
/// `0xFE 0xD2`-`0xDB` control codes in the text stream. Odd palette indices
/// (1, 3, 5, ...) contain shadow/outline variants of each color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontColor {
    /// Default grey text with palette index 0.
    Normal,
    /// Blue text with palette index 2 from `0xFE 0xD3`.
    Blue,
    /// Red text with palette index 4 from `0xFE 0xD4`.
    Red,
    /// Purple text with palette index 6 from `0xFE 0xD5`.
    Purple,
    /// Green text with palette index 8 from `0xFE 0xD6`.
    Green,
    /// Cyan text with palette index 10 from `0xFE 0xD7`.
    Cyan,
    /// Yellow text with palette index 12 from `0xFE 0xD8`.
    Yellow,
    /// White text with palette index 14 from `0xFE 0xD9`.
    White,
}

impl FontColor {
    /// Returns the TEX palette index for this text color.
    ///
    /// Even palettes are the foreground colors; odd palettes are the
    /// corresponding shadow/outline variants.
    pub fn palette_index(&self) -> usize {
        match self {
            Self::Normal => 0,
            Self::Blue => 2,
            Self::Red => 4,
            Self::Purple => 6,
            Self::Green => 8,
            Self::Cyan => 10,
            Self::Yellow => 12,
            Self::White => 14,
        }
    }

    /// Returns all color variants used during resource initialization.
    pub fn all() -> &'static [FontColor] {
        &[
            Self::Normal,
            Self::Blue,
            Self::Red,
            Self::Purple,
            Self::Green,
            Self::Cyan,
            Self::Yellow,
            Self::White,
        ]
    }
}
