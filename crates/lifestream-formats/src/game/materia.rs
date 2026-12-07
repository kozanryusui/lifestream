//! Materia domain classifications and instances live here.
//!
//! Binary parsers resolve category property bytes and packed materia values
//! into these values. Empty inventory positions use [`Option::None`].

use super::MateriaId;

use binrw::{BinRead, BinResult, BinWrite, Endian, Error as BinError};
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::io::{Read, Seek, Write};

/// Mastered materia AP marker stored in packed bits `8..=31`.
const MATERIA_AP_MASTERED: u32 = 0x00FF_FFFF;
/// Highest AP value represented by [`MateriaInstance::Unmastered`].
const MATERIA_AP_UNMASTERED_MAX: u32 = MATERIA_AP_MASTERED - 1;
/// Packed value representing an empty materia position.
const MATERIA_EMPTY: u32 = 0xFFFF_FFFF;
/// Materia identity reserved for Enemy Skill.
const ENEMY_SKILL_MATERIA_ID: u8 = 0x2C;

/// Materia category encoded by a materia property record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MateriaCategory {
    /// Command materia grants or changes battle commands.
    Command,
    /// Independent materia changes passive character behavior or stats.
    Independent,
    /// Magic materia grants spell abilities.
    Magic,
    /// Summon materia grants summon abilities.
    Summon,
    /// Support materia modifies linked materia behavior.
    Support,
}

/// Stores learned Enemy Skill flags from packed materia bits `8..=31`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnemySkillSet {
    /// Raw 24-bit learned-skill mask in battle skill order.
    learned: u32,
}

impl EnemySkillSet {
    /// Decodes a packed 24-bit learned-skill mask.
    pub fn from_raw(raw: u32) -> Self {
        Self {
            learned: raw & MATERIA_AP_MASTERED,
        }
    }

    /// Returns whether the zero-based Enemy Skill index is learned.
    pub fn is_learned(&self, skill: u8) -> bool {
        skill < 24 && self.learned & (1_u32 << skill) != 0
    }

    /// Returns the packed 24-bit learned-skill mask.
    pub fn to_raw(&self) -> u32 {
        self.learned
    }

    /// Returns whether all 24 Enemy Skills are learned.
    pub fn is_complete(&self) -> bool {
        self.learned == MATERIA_AP_MASTERED
    }

    /// Returns the learned-bit value used by materia sale pricing.
    pub fn sale_value(&self) -> u32 {
        self.learned
    }
}

/// Represents a decoded materia object stored in inventory or equipment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MateriaInstance {
    /// Stores materia with AP below its mastered marker.
    Unmastered {
        /// Materia catalog identity.
        id: MateriaId,
        /// Accumulated AP in normal AP units.
        ap: u32,
    },
    /// Stores materia with the packed mastered marker.
    Mastered {
        /// Materia catalog identity.
        id: MateriaId,
    },
    /// Stores Enemy Skill materia with learned-skill flags.
    EnemySkill {
        /// Materia catalog identity; Enemy Skill uses raw id `0x2C`.
        id: MateriaId,
        /// Learned Enemy Skill flags in battle skill order.
        learned: EnemySkillSet,
    },
}

/// Reports a materia identity outside the materia table range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MateriaDecodeError {
    /// Invalid raw materia identity.
    raw_id: u8,
}

impl Display for MateriaDecodeError {
    /// Formats the invalid materia identity.
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "invalid materia id: {}", self.raw_id)
    }
}

impl Error for MateriaDecodeError {}

impl MateriaInstance {
    /// Returns the materia catalog identity.
    pub fn id(&self) -> &MateriaId {
        match self {
            Self::Unmastered { id, .. } | Self::Mastered { id } | Self::EnemySkill { id, .. } => id,
        }
    }
}

/// Decodes a packed materia value into an occupied or empty position.
pub fn decode_packed_materia(raw: u32) -> Result<Option<MateriaInstance>, MateriaDecodeError> {
    if raw == MATERIA_EMPTY {
        return Ok(None);
    }
    let raw_id = (raw & 0xFF) as u8;
    let Some(id) = MateriaId::new(raw_id) else {
        return Err(MateriaDecodeError { raw_id });
    };
    let progress = (raw >> 8) & MATERIA_AP_MASTERED;
    if raw_id == ENEMY_SKILL_MATERIA_ID {
        return Ok(Some(MateriaInstance::EnemySkill {
            id,
            learned: EnemySkillSet::from_raw(progress),
        }));
    }
    if progress == MATERIA_AP_MASTERED {
        Ok(Some(MateriaInstance::Mastered { id }))
    } else {
        Ok(Some(MateriaInstance::Unmastered { id, ap: progress }))
    }
}

/// Encodes an occupied or empty materia position into its packed representation.
pub fn encode_packed_materia(materia: Option<&MateriaInstance>) -> u32 {
    let Some(materia) = materia else {
        return MATERIA_EMPTY;
    };
    let (id, progress) = match materia {
        MateriaInstance::Unmastered { id, ap } => (id, (*ap).min(MATERIA_AP_UNMASTERED_MAX)),
        MateriaInstance::Mastered { id } => (id, MATERIA_AP_MASTERED),
        MateriaInstance::EnemySkill { id, learned } => (id, learned.to_raw()),
    };
    u32::from(id.raw()) | (progress << 8)
}

/// Reads a fixed materia array from packed values.
pub fn read_packed_materia_array<R: Read + Seek, const N: usize>(
    reader: &mut R,
    endian: Endian,
    _args: (),
) -> BinResult<[Option<MateriaInstance>; N]> {
    let mut values = Vec::with_capacity(N);
    for _ in 0..N {
        let position = reader.stream_position()?;
        let raw = u32::read_options(reader, endian, ())?;
        let materia = decode_packed_materia(raw).map_err(|error| BinError::Custom {
            pos: position,
            err: Box::new(error),
        })?;
        values.push(materia);
    }
    let position = reader.stream_position()?;
    values
        .try_into()
        .map_err(|values: Vec<_>| BinError::AssertFail {
            pos: position,
            message: format!("read {} materia values instead of {N}", values.len()),
        })
}

/// Writes a fixed materia array as packed values.
pub fn write_packed_materia_array<W: Write + Seek, const N: usize>(
    values: &[Option<MateriaInstance>; N],
    writer: &mut W,
    endian: Endian,
    _args: (),
) -> BinResult<()> {
    for materia in values {
        encode_packed_materia(materia.as_ref()).write_options(writer, endian, ())?;
    }
    Ok(())
}
