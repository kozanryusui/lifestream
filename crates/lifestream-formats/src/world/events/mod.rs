//! Parses the world event directory and retains its wordcode arena.
//!
//! Directory order and duplicate keys remain intact. Parsing validates structure
//! and entry bounds; instruction decoding and execution belong to the world VM.
//! [`WorldEvents::to_bytes`] writes a resource back.

pub mod key;

use crate::world::read::resource_bytes;
use crate::Parsable;
use key::WorldEventKey;

use anyhow::{anyhow, ensure, Context, Result};
use binrw::{BinRead, VecArgs};
use std::io::{Cursor, Read, Seek};
use std::num::NonZeroU16;

/// Preserves a directory record's role without collapsing duplicate keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorldEventRecord {
    /// Record zero contains the {0, 0} search sentinel.
    Sentinel,
    /// Key 0xffff with address zero denotes an unused directory record.
    Unused,
    /// A keyed record supplies an active entry or an inactive address.
    Event {
        /// Event identity decoded from the directory word.
        key: WorldEventKey,
        /// Word index validated against the code arena; encoded PC zero means inactive.
        entry: Option<NonZeroU16>,
    },
}

/// Supplies a world event directory and undecoded wordcode.
#[derive(Debug)]
pub struct WorldEvents {
    /// Ordered records including sentinel, duplicates, and unused entries.
    pub directory: [WorldEventRecord; 256],
    /// Original code words including word zero and trailing padding.
    pub words: Vec<u16>,
}

/// Reads a directory record before sentinel and key classification.
#[derive(BinRead)]
struct EventReader {
    /// Encoded key used to verify directory ordering.
    key: u16,
    /// Word index relative to the code arena, with zero meaning inactive.
    pc: u16,
}

impl WorldEvents {
    /// Returns the resource bytes: the 256 directory records, then the code words.
    ///
    /// The words are written as they are, including word zero and padding.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(0x400 + self.words.len() * 2);
        for record in &self.directory {
            let (key, pc) = match record {
                WorldEventRecord::Sentinel => (0, 0),
                WorldEventRecord::Unused => (0xffff, 0),
                WorldEventRecord::Event { key, entry } => {
                    (u16::from(key), entry.map_or(0, |pc| pc.get()))
                }
            };
            bytes.extend_from_slice(&key.to_le_bytes());
            bytes.extend_from_slice(&pc.to_le_bytes());
        }
        for word in &self.words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes
    }
}

impl Parsable for WorldEvents {
    /// Recognizes world event resources by extension.
    fn is_supported_file_extension(extension: &str) -> bool {
        extension.eq_ignore_ascii_case("ev")
    }

    /// Validates directory ordering, word alignment, and active entry bounds.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let bytes = resource_bytes(reader)?;
        ensure!(
            bytes.len() >= 0x400 && bytes.len() % 2 == 0,
            "EV requires a directory and whole code words"
        );
        let mut reader = Cursor::new(&bytes);
        let records = <[EventReader; 256]>::read_le(&mut reader).context("EV directory")?;
        let word_count = (bytes.len() - 0x400) / 2;
        let words = Vec::<u16>::read_le_args(
            &mut reader,
            VecArgs {
                count: word_count,
                inner: (),
            },
        )?;
        let mut directory = Vec::with_capacity(256);
        let mut previous = 0;
        for (index, record) in records.into_iter().enumerate() {
            ensure!(
                record.key >= previous,
                "EV directory is unsorted at record {index}"
            );
            previous = record.key;
            let entry = match NonZeroU16::new(record.pc) {
                Some(pc) => {
                    ensure!(
                        usize::from(pc.get()) < word_count,
                        "EV record {index} entry {:#x} exceeds wordcode",
                        pc.get()
                    );
                    Some(pc)
                }
                None => None,
            };
            directory.push(if index == 0 && record.key == 0 && entry.is_none() {
                WorldEventRecord::Sentinel
            } else if record.key == 0xffff && entry.is_none() {
                WorldEventRecord::Unused
            } else {
                WorldEventRecord::Event {
                    key: WorldEventKey::from(record.key),
                    entry,
                }
            });
        }
        Ok(Self {
            directory: directory
                .try_into()
                .map_err(|_| anyhow!("EV requires 256 records"))?,
            words,
        })
    }
}
