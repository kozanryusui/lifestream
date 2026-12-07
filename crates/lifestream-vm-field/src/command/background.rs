//! Background-domain commands.

use crate::opcode::BackgroundDepthLayer;

/// A background command for the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackgroundCommand {
    /// Update a background state byte used by tile visibility masks.
    BackgroundChange { background_state_id: u8, value: u8 },
    /// Notify the host that an active palette slot changed.
    PaletteChanged { palette_index: u8 },
    /// Turns background movie playback on or off; `BGMOVIE` sends it.
    SetBackgroundMovieState { enabled: bool },
    /// Sets the Z depth of background layer 2 or 3; `BGPDH` sends it.
    SetBackgroundLayerZ { layer: BackgroundDepthLayer, z: i16 },
    /// Scroll background layers.
    SetBackgroundScroll {
        layer: BackgroundDepthLayer,
        x: i16,
        y: i16,
    },
}
