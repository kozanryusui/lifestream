//! Defines the types of the Fort Condor tables in [`crate::data`].
//!
//! `tools gen condor-tables` writes the tables: it runs the sprite
//! registration of the module start and reads the model frame counts and
//! marker heights of the data section.

/// Names the texture sheets of the HUD sprites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpriteSheet {
    /// `eunit00.tex`: panels, gauges and frames.
    Panels,
    /// `eunit01.tex`: cursors, commands, icons and letters.
    Icons,
    /// `emes00.tex`: message lines.
    Messages,
    /// `emes01.tex`: unit names and digits.
    Names,
    /// `mes02.tex`: Japanese message lines.
    MessagesJapanese,
    /// `emes08.tex`: unit descriptions.
    Descriptions,
}

/// Names the position a sprite adds to its stored position on every draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpriteAnchor {
    /// No anchor.
    None,
    /// Cursor position, added to the stored sprite position.
    Cursor,
    /// The unit panel anchor, 10 pixels left of the view's right edge.
    Panel,
    /// The target cursor.
    Target,
}

/// Holds a HUD sprite record.
#[derive(Debug, Clone)]
pub(crate) struct SpriteRecord {
    /// Size in pixels.
    pub size: [u16; 2],
    /// Texel origin.
    pub uv: [u16; 2],
    /// Palette row of the sheet.
    pub palette: u8,
    /// Texture sheet.
    pub sheet: SpriteSheet,
    /// Whether the sprite draws half transparent in the second pass.
    pub blended: bool,
    /// Anchor position.
    pub anchor: SpriteAnchor,
    /// Depth `0..=1`; smaller values draw in front.
    pub depth: f32,
}
