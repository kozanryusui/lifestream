//! Parses terrain texture-animation timing and retains legacy payload bytes.
//!
//! Entries describe timer-clock ticks. Texture names and target identities come
//! from a separate catalog; callers own playback and time conversion.

use crate::world::read::resource_bytes;
use crate::Parsable;

use anyhow::{ensure, Context, Result};
use binrw::BinRead;
use std::io::{Cursor, Read, Seek};
use std::num::NonZeroU8;

/// Describes a terrain texture sequence in the source animation clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainTextureAnimation {
    /// Legacy payload offset supplied by the file, retained without dereferencing.
    pub legacy_offset: u32,
    /// Unclassified metadata word retained from the resource.
    pub unknown: u16,
    /// Number of frames in the externally supplied texture sequence.
    pub frame_count: NonZeroU8,
    /// Timer callbacks per frame, not simulation frames or milliseconds.
    pub clock_divisor: NonZeroU8,
}

/// Supplies texture-animation metadata in registry order.
#[derive(Debug)]
pub struct WorldTextureAnimations {
    /// Sequences that callers link to texture catalogs in this order.
    pub entries: Vec<TerrainTextureAnimation>,
    /// Uninterpreted bytes after the entry table, retained from the source.
    pub legacy_payload: Vec<u8>,
}

impl Parsable for WorldTextureAnimations {
    /// Recognizes the terrain texture-animation resource name.
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("wm.ta")
    }

    /// Rejects truncated entries and zero frame counts or clock divisors.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let bytes = resource_bytes(reader)?;
        let mut reader = Cursor::new(&bytes);
        let count = usize::try_from(u32::read_le(&mut reader).context("wm.ta count")?)?;
        let end = count
            .checked_mul(8)
            .and_then(|size| size.checked_add(4))
            .context("wm.ta table length overflow")?;
        ensure!(end <= bytes.len(), "wm.ta entry table exceeds resource");
        let mut entries = Vec::with_capacity(count);
        for index in 0..count {
            let legacy_offset = u32::read_le(&mut reader)?;
            let unknown = u16::read_le(&mut reader)?;
            let frame_count = NonZeroU8::new(u8::read_le(&mut reader)?)
                .with_context(|| format!("wm.ta entry {index} has zero frames"))?;
            let clock_divisor = NonZeroU8::new(u8::read_le(&mut reader)?)
                .with_context(|| format!("wm.ta entry {index} has zero clock divisor"))?;
            entries.push(TerrainTextureAnimation {
                legacy_offset,
                unknown,
                frame_count,
                clock_divisor,
            });
        }
        let legacy_payload = bytes.get(end..).context("wm.ta payload extent")?.to_vec();
        Ok(Self {
            entries,
            legacy_payload,
        })
    }
}
