//! Dialog window slots and window styles.

/// Identifies a dialog window slot in `0..=3`.
///
/// Four dialog windows can be open at the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowId(u8);

impl WindowId {
    /// Number of dialog window slots.
    pub const COUNT: usize = 4;

    /// Slot 0, the only slot that world scripts use.
    pub const FIRST: Self = Self(0);

    /// Slot 1, which world scripts leave free.
    pub const SECOND: Self = Self(1);

    /// Returns the slot for `window`, or `None` when `window` is not in `0..=3`.
    pub fn new(window: u8) -> Option<Self> {
        if usize::from(window) < Self::COUNT {
            return Some(Self(window));
        }

        None
    }

    /// Returns the slot number in `0..=3`.
    pub const fn as_u8(&self) -> u8 {
        self.0
    }

    /// Returns the slot number as an array index in `0..WindowId::COUNT`.
    pub const fn as_index(&self) -> usize {
        self.0 as usize
    }
}

/// Selects the frame and background style of a dialog window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowMode {
    /// Mode 0: opaque window with border.
    Normal,
    /// Mode 1: borderless or no-background window.
    NoBorder,
    /// Mode 2: transparent background.
    Transparent,
}
