//! Element domain values live here.
//!
//! Binary parsers resolve scalar and bitfield encodings into these variants.

use serde::{Deserialize, Serialize};

/// Element used by attacks, defenses, equipment, materia, and enemy data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Element {
    /// Fire element.
    Fire,
    /// Ice element.
    Ice,
    /// Lightning element.
    Lightning,
    /// Earth element.
    Earth,
    /// Poison element.
    Poison,
    /// Gravity element.
    Gravity,
    /// Water element.
    Water,
    /// Wind element.
    Wind,
    /// Holy element.
    Holy,
    /// Restorative element.
    Restore,
    /// Cutting physical element.
    Cut,
    /// Impact physical element.
    Hit,
    /// Punch physical element.
    Punch,
    /// Projectile physical element.
    Shoot,
    /// Shout physical element.
    Shout,
    /// Hidden element.
    Hidden,
    /// Absence of an element.
    None,
}

impl Element {
    /// Converts a scalar serialized identifier into an element.
    pub fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            0x00 => Some(Self::Fire),
            0x01 => Some(Self::Ice),
            0x02 => Some(Self::Lightning),
            0x03 => Some(Self::Earth),
            0x04 => Some(Self::Poison),
            0x05 => Some(Self::Gravity),
            0x06 => Some(Self::Water),
            0x07 => Some(Self::Wind),
            0x08 => Some(Self::Holy),
            0x09 => Some(Self::Restore),
            0x0A => Some(Self::Cut),
            0x0B => Some(Self::Hit),
            0x0C => Some(Self::Punch),
            0x0D => Some(Self::Shoot),
            0x0E => Some(Self::Shout),
            0x0F => Some(Self::Hidden),
            0xFF => Some(Self::None),
            _ => None,
        }
    }

    /// Returns the scalar serialized identifier for format writers and memory storage.
    pub fn raw(&self) -> u8 {
        match self {
            Self::Fire => 0x00,
            Self::Ice => 0x01,
            Self::Lightning => 0x02,
            Self::Earth => 0x03,
            Self::Poison => 0x04,
            Self::Gravity => 0x05,
            Self::Water => 0x06,
            Self::Wind => 0x07,
            Self::Holy => 0x08,
            Self::Restore => 0x09,
            Self::Cut => 0x0A,
            Self::Hit => 0x0B,
            Self::Punch => 0x0C,
            Self::Shoot => 0x0D,
            Self::Shout => 0x0E,
            Self::Hidden => 0x0F,
            Self::None => 0xFF,
        }
    }
}
