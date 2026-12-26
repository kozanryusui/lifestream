//! Builds pad words in the original button layout from the gameplay buttons.
//!
//! The minigame simulations read a 16-bit pad word per tick. Its bits follow
//! the layout of the original pad reader:
//!
//! | Bit | Button | Bit | Button |
//! | --- | --- | --- | --- |
//! | `0x0001` | [`InputButton::Camera`] (L2) | `0x0080` | [`InputButton::Switch`] (square) |
//! | `0x0002` | [`InputButton::Target`] (R2) | `0x0100` | [`InputButton::Assist`] (select) |
//! | `0x0004` | [`InputButton::PagePrevious`] (L1) | `0x0800` | [`InputButton::Start`] |
//! | `0x0008` | [`InputButton::PageNext`] (R1) | `0x1000` | [`InputButton::Up`] |
//! | `0x0010` | [`InputButton::Menu`] (triangle) | `0x2000` | [`InputButton::Right`] |
//! | `0x0020` | [`InputButton::Ok`] (circle) | `0x4000` | [`InputButton::Down`] |
//! | `0x0040` | [`InputButton::Cancel`] (cross) | `0x8000` | [`InputButton::Left`] |

use super::{FixedPlayerInput, InputButton};

impl InputButton {
    /// Returns the bit of the button in the pad word; 0 for
    /// [`InputButton::Encounters`], which the original pad does not have.
    pub const fn pad_bit(&self) -> u16 {
        match self {
            Self::Camera => 0x0001,
            Self::Target => 0x0002,
            Self::PagePrevious => 0x0004,
            Self::PageNext => 0x0008,
            Self::Menu => 0x0010,
            Self::Ok => 0x0020,
            Self::Cancel => 0x0040,
            Self::Switch => 0x0080,
            Self::Assist => 0x0100,
            Self::Start => 0x0800,
            Self::Up => 0x1000,
            Self::Right => 0x2000,
            Self::Down => 0x4000,
            Self::Left => 0x8000,
            Self::Encounters => 0,
        }
    }
}

impl FixedPlayerInput {
    /// Returns the pad word of the buttons held during this fixed frame.
    pub fn held_pad(&self) -> u16 {
        self.gameplay
            .held
            .iter()
            .fold(0, |word, button| word | button.pad_bit())
    }

    /// Returns the pad word of the buttons pressed during this fixed frame.
    pub fn pressed_pad(&self) -> u16 {
        self.gameplay
            .pressed
            .iter()
            .fold(0, |word, button| word | button.pad_bit())
    }
}
