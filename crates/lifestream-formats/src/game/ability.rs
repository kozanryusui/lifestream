//! Materia-granted ability identities live here.
//!
//! Parsers resolve encoded property values into these types while retaining
//! the source ability family.

use serde::{Deserialize, Serialize};

/// Identifies an entry in the kernel magic and skill table.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MagicId(u8);

impl MagicId {
    /// Builds an identity from a non-empty serialized skill-table index.
    pub fn new(raw: u8) -> Option<Self> {
        (raw != u8::MAX).then_some(Self(raw))
    }

    /// Returns the zero-based skill-table index used by kernel text data.
    pub fn raw(&self) -> u8 {
        self.0
    }
}

/// Identifies an entry in the kernel summon-name table.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SummonId(u8);

impl SummonId {
    /// Builds an identity from a non-empty serialized summon-table index.
    pub fn new(raw: u8) -> Option<Self> {
        (raw != u8::MAX).then_some(Self(raw))
    }

    /// Returns the zero-based summon-table index used by kernel text data.
    pub fn raw(&self) -> u8 {
        self.0
    }
}

/// Identifies a battle command granted or replaced by materia.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Command {
    /// Standard attack command (`0x01`).
    Attack,
    /// Magic command (`0x02`).
    Magic,
    /// Summon command (`0x03`).
    Summon,
    /// Item command (`0x04`).
    Item,
    /// Steal command (`0x05`).
    Steal,
    /// Sense command (`0x06`).
    Sense,
    /// Coin command (`0x07`).
    Coin,
    /// Throw command (`0x08`).
    Throw,
    /// Morph command (`0x09`).
    Morph,
    /// Deathblow command (`0x0A`).
    Deathblow,
    /// Manipulate command (`0x0B`).
    Manipulate,
    /// Mime command (`0x0C`).
    Mime,
    /// Enemy Skill command (`0x0D`).
    EnemySkill,
    /// Mug command (`0x11`).
    Mug,
    /// Double Magic command (`0x15`).
    DoubleMagic,
    /// Double Summon command (`0x16`).
    DoubleSummon,
    /// Double Item command (`0x17`).
    DoubleItem,
    /// Slash-All command (`0x18`).
    SlashAll,
    /// 2x-Cut command (`0x19`).
    X2Cut,
    /// Flash command (`0x1A`).
    Flash,
    /// 4x-Cut command (`0x1B`).
    X4Cut,
}

impl Command {
    /// Converts a serialized command identifier into a semantic command.
    pub fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            0x01 => Some(Self::Attack),
            0x02 => Some(Self::Magic),
            0x03 => Some(Self::Summon),
            0x04 => Some(Self::Item),
            0x05 => Some(Self::Steal),
            0x06 => Some(Self::Sense),
            0x07 => Some(Self::Coin),
            0x08 => Some(Self::Throw),
            0x09 => Some(Self::Morph),
            0x0A => Some(Self::Deathblow),
            0x0B => Some(Self::Manipulate),
            0x0C => Some(Self::Mime),
            0x0D => Some(Self::EnemySkill),
            0x11 => Some(Self::Mug),
            0x15 => Some(Self::DoubleMagic),
            0x16 => Some(Self::DoubleSummon),
            0x17 => Some(Self::DoubleItem),
            0x18 => Some(Self::SlashAll),
            0x19 => Some(Self::X2Cut),
            0x1A => Some(Self::Flash),
            0x1B => Some(Self::X4Cut),
            _ => None,
        }
    }

    /// Returns the command-table index used by kernel text data.
    pub fn raw(&self) -> u8 {
        match self {
            Self::Attack => 0x01,
            Self::Magic => 0x02,
            Self::Summon => 0x03,
            Self::Item => 0x04,
            Self::Steal => 0x05,
            Self::Sense => 0x06,
            Self::Coin => 0x07,
            Self::Throw => 0x08,
            Self::Morph => 0x09,
            Self::Deathblow => 0x0A,
            Self::Manipulate => 0x0B,
            Self::Mime => 0x0C,
            Self::EnemySkill => 0x0D,
            Self::Mug => 0x11,
            Self::DoubleMagic => 0x15,
            Self::DoubleSummon => 0x16,
            Self::DoubleItem => 0x17,
            Self::SlashAll => 0x18,
            Self::X2Cut => 0x19,
            Self::Flash => 0x1A,
            Self::X4Cut => 0x1B,
        }
    }
}

/// Identifies an ability granted by a materia property.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum MateriaAbility {
    /// Ability from the magic and skill table.
    Magic(MagicId),
    /// Ability from the summon-name table.
    Summon(SummonId),
    /// Battle command ability.
    Command(Command),
}
