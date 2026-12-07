//! Parses arena draw styles and mesh pass partitions.
//!
//! The stage companion supplies an eight-byte presentation record. Arena owners
//! apply its style to mesh order and transforms; resource counts come from the
//! model descriptor.

use crate::Parsable;

use anyhow::{ensure, Result};
use binrw::BinRead;
use std::io::{Read, Seek};

/// Selects the arena draw order and transform family.
#[derive(BinRead, Debug, Clone, Copy, PartialEq, Eq)]
#[br(repr = u8)]
pub enum StageDrawStyle {
    /// Type 0: scrolling mesh layers surround the foreground.
    ScrollingLayers = 0,
    /// Type 1: the partition divides background and foreground meshes.
    Partitioned = 1,
    /// Type 2: mesh pairs use scrolling transforms.
    ScrollingPairs = 2,
    /// Type 3: layered meshes rotate at distinct rates.
    RotatingLayers = 3,
    /// Type 4: planetary meshes use separate rotation and translation.
    Planetary = 4,
    /// Type 5: the partition uses the alternate stage selector.
    AlternatePartitioned = 5,
}

/// Defines the stage's rendering style.
///
/// Arena loaders consume this record alongside the model descriptor.
#[derive(BinRead, Debug)]
#[br(little)]
pub struct StagePresentation {
    /// Style selected by the stage member and consumed by the arena renderer.
    pub style: StageDrawStyle,
    /// One-based stage mesh boundary used by partitioned styles.
    pub partition: u8,
    /// Source bytes with unresolved semantics.
    pub reserved: [u8; 6],
}

impl StagePresentation {
    /// Returns the eight bytes of the stage record.
    pub fn to_bytes(&self) -> [u8; 8] {
        let style = match self.style {
            StageDrawStyle::ScrollingLayers => 0,
            StageDrawStyle::Partitioned => 1,
            StageDrawStyle::ScrollingPairs => 2,
            StageDrawStyle::RotatingLayers => 3,
            StageDrawStyle::Planetary => 4,
            StageDrawStyle::AlternatePartitioned => 5,
        };
        let [a, b, c, d, e, f] = self.reserved;
        [style, self.partition, a, b, c, d, e, f]
    }
}

impl Parsable for StagePresentation {
    /// Recognizes named stage companion members and converted stage suffixes.
    fn is_supported_file_name(filename: &str) -> bool {
        let name = filename.to_ascii_lowercase();
        name.ends_with(".b") || (name.len() == 4 && name.ends_with("ab"))
    }

    /// Reads the eight-byte stage record and rejects additional payload.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let presentation = Self::read(reader)?;
        let mut trailing = [0u8; 1];
        ensure!(
            reader.read(&mut trailing)? == 0,
            "stage companion exceeds eight bytes"
        );
        Ok(presentation)
    }
}
