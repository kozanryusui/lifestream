//! Reads and writes the Battle Square handicap container `CO.BIN`.
//!
//! The file is a sequence of framed gzip members, ended by a two-byte zero length word:
//!
//! | Offset | Type | Meaning |
//! | --- | --- | --- |
//! | `+0` | `u16` | Compressed payload length; zero ends the container. |
//! | `+2` | `u16` | Decoded length. |
//! | `+4` | `u16` | Member id. |
//! | `+6` | Bytes | Gzip payload. |
//!
//! Member 0 is the handicap table. Member 1 is a TIM image that the PC menu
//! does not use; the parser checks its framing and skips it, and
//! [`CO::to_bytes`] writes it empty in the stock position before the table.
//!
//! # Handicap table
//!
//! The table holds 2688 little-endian words in 128 sets of three candidate
//! columns with seven rounds each, indexed `set * 21 + candidate * 7 + round`.
//! Each word packs the points of that choice in the low 24 bits and the
//! handicap icon id in the high byte.

use crate::{
    common::compression::{decompress_gzip, pack_gzip_sections},
    Parsable,
};

use anyhow::{bail, ensure, Context, Result};
use binrw::{BinRead, BinReaderExt};
use std::io::{Cursor, Read, Seek};

/// Handicap sets selectable at the start of a Battle Square visit.
pub const HANDICAP_SETS: usize = 128;

/// Candidate columns per round.
pub const HANDICAP_CANDIDATES: usize = 3;

/// Rounds that draw a handicap; the eighth battle draws none.
pub const HANDICAP_ROUNDS: usize = 7;

/// Member id of the handicap table.
const HANDICAP_MEMBER: u16 = 0;

/// Member id of the TIM image that the PC game does not use.
const IMAGE_MEMBER: u16 = 1;

/// Decoded byte length of the handicap table: `128 * 3 * 7 * 4 = 0x2a00`.
const HANDICAP_TABLE_BYTES: usize = HANDICAP_SETS * HANDICAP_CANDIDATES * HANDICAP_ROUNDS * 4;

/// Frames a compressed container member after its nonzero length word.
#[derive(BinRead)]
#[br(little)]
struct MemberHeader {
    /// Decoded length in bytes.
    decoded: u16,
    /// Member id.
    id: u16,
}

/// Holds a handicap choice: points added to the score and the handicap applied.
#[derive(BinRead, Clone, Copy, Debug, PartialEq, Eq)]
#[br(little, map = |word: u32| Self { points: word & 0x00ff_ffff, icon: (word >> 24) as u8 })]
pub struct HandicapChoice {
    /// Battle Square points added when this choice lands, from 0 through `0xffffff`.
    pub points: u32,
    /// Handicap icon id that selects the applied handicap.
    pub icon: u8,
}

/// Supplies the Battle Square handicap choices.
pub struct CO {
    /// Choices indexed `[set][candidate][round]`.
    pub handicaps: Vec<[[HandicapChoice; HANDICAP_ROUNDS]; HANDICAP_CANDIDATES]>,
}

impl CO {
    /// Returns the choice of a set, candidate column and round, or `None` out of range.
    pub fn handicap(&self, set: usize, candidate: usize, round: usize) -> Option<&HandicapChoice> {
        self.handicaps.get(set)?.get(candidate)?.get(round)
    }

    /// Returns the packed `co.bin`: an empty image member, then the handicap table.
    ///
    /// Fails unless the table has [`HANDICAP_SETS`] sets and every choice
    /// has points from 0 through `0xffffff`.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        ensure!(
            self.handicaps.len() == HANDICAP_SETS,
            "the handicap table has {} sets instead of {HANDICAP_SETS}",
            self.handicaps.len()
        );
        let mut table = Vec::with_capacity(HANDICAP_TABLE_BYTES);
        for choice in self.handicaps.iter().flatten().flatten() {
            ensure!(
                choice.points <= 0x00ff_ffff,
                "a handicap choice has {} points; the limit is 0xffffff",
                choice.points
            );
            table
                .extend_from_slice(&(choice.points | (u32::from(choice.icon) << 24)).to_le_bytes());
        }
        pack_gzip_sections(&[(IMAGE_MEMBER, &[]), (HANDICAP_MEMBER, &table)])
    }
}

impl Parsable for CO {
    /// Recognizes the Battle Square container name.
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("co.bin")
    }

    /// Reads every member and decodes the handicap table.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut handicaps = None;
        loop {
            let compressed: u16 = reader.read_le().context("co.bin member length")?;
            if compressed == 0 {
                break;
            }
            let header: MemberHeader = reader.read_le().context("co.bin member header")?;
            let mut payload = vec![0; usize::from(compressed)];
            reader
                .read_exact(&mut payload)
                .context("co.bin member payload is truncated")?;
            let decoded = decompress_gzip(&payload, usize::from(header.decoded))
                .with_context(|| format!("co.bin member {} does not decompress", header.id))?;
            ensure!(
                decoded.len() == usize::from(header.decoded),
                "co.bin member {} decodes to {} bytes instead of {}",
                header.id,
                decoded.len(),
                header.decoded
            );
            if header.id == HANDICAP_MEMBER {
                ensure!(
                    decoded.len() == HANDICAP_TABLE_BYTES,
                    "co.bin handicap table holds {} bytes instead of {HANDICAP_TABLE_BYTES}",
                    decoded.len()
                );
                let mut cursor = Cursor::new(decoded);
                let mut sets = Vec::with_capacity(HANDICAP_SETS);
                for _ in 0..HANDICAP_SETS {
                    let set: [[HandicapChoice; HANDICAP_ROUNDS]; HANDICAP_CANDIDATES] =
                        cursor.read_le().context("co.bin handicap set")?;
                    sets.push(set);
                }
                handicaps = Some(sets);
            }
        }
        match handicaps {
            Some(handicaps) => Ok(Self { handicaps }),
            None => bail!("co.bin has no handicap table"),
        }
    }
}
