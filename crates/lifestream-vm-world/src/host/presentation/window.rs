//! Defines requests for the world's persistent dialog window.
//!
//! The host latches pending state before returning, preserves choice results,
//! and advances actual completion in the late world phase.

use anyhow::{bail, Result};

/// Selects the world's window background and border.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowStyle {
    /// Style 0 draws the normal background and border.
    Normal,
    /// Style 1 draws text without the window background or border.
    Borderless,
    /// Style 2 draws a transparent window.
    Transparent,
}

impl WindowStyle {
    /// Decodes the first world window option.
    pub fn from_raw(raw: i32) -> Result<Self> {
        Ok(match raw {
            0 => Self::Normal,
            1 => Self::Borderless,
            2 => Self::Transparent,
            _ => bail!("unsupported world window style {raw}"),
        })
    }
}

/// Selects a window operation with native message and coordinate units.
#[derive(Debug, Clone)]
pub enum WindowCommand {
    /// Sets window 0 bounds in logical screen pixels.
    Bounds {
        /// Left edge in signed logical screen pixels.
        x: i16,
        /// Top edge in signed logical screen pixels.
        y: i16,
        /// Width in signed logical screen pixels, validated by the host.
        width: i16,
        /// Height in signed logical screen pixels, validated by the host.
        height: i16,
    },
    /// Opens a message only if window 0 is idle.
    Message(
        /// Native index into the world's message resource.
        i32,
    ),
    /// Opens a choice and leaves a negative result while it remains active.
    Choice {
        /// Native index into the world's message resource.
        message: i32,
        /// First selectable line in native line units.
        first: i16,
        /// Last selectable line in native line units.
        last: i16,
    },
    /// Sets native window presentation options.
    Options {
        /// Background and border presentation mode.
        style: WindowStyle,
        /// Whether confirmation and choice navigation are permitted.
        interactable: bool,
        /// Whether text reveals immediately.
        immediate: bool,
    },
    /// Requests closing without claiming that the window is already idle.
    Close,
}
