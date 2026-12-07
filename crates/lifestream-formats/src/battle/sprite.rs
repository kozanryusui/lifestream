//! Reads grouped sprite rectangles for battle effects.
//!
//! Archive tables own source geometry, texture page keys and record flags.
//! Runtime timelines select groups, transforms, tint and optional palette overrides.
//! Parsing retains native units and bounds record counts against remaining bytes.
//! The table keeps every serialized field, and [`SpriteTable::to_bytes`] writes
//! it back byte for byte.

use crate::Parsable;

use anyhow::{ensure, Context, Result};
use binrw::{BinRead, BinWrite};
use std::io::{Cursor, Read, Seek, SeekFrom};

/// Selects the sprite-table header version accepted by the game loader.
#[derive(BinRead, Debug, Clone, Copy, PartialEq, Eq)]
#[br(repr = u8)]
pub enum SpriteVersion {
    /// Version `0x10` supplies grouped twenty-byte sprite records.
    V10 = 0x10,
    /// Version `0x20` supplies grouped twenty-byte sprite records.
    V20 = 0x20,
}

/// Supplies archive-owned sprite groups in their timeline selection order.
#[derive(Debug)]
pub struct SpriteTable {
    /// Header version supplied by the archive member.
    pub version: SpriteVersion,
    /// Header word with unknown semantics; local files contain zero.
    pub reserved: u16,
    /// Archive groups indexed by runtime sprite-frame selection.
    pub groups: Vec<SpriteGroup>,
}

/// Supplies sprite rectangles drawn together for a selected group.
#[derive(Debug)]
pub struct SpriteGroup {
    /// Group header word with unknown semantics; local files contain zero.
    pub reserved: u16,
    /// Archive sprite records in drawing order.
    pub sprites: Vec<SpriteRecord>,
}

/// Defines a textured quad in native sprite-plane and texture coordinates.
///
/// Geometry origins and dimensions become eight native view units per source
/// unit. Runtime owners convert those units into engine coordinates. General
/// rendering uses the low dimension bytes; custom consumers can select the high
/// bytes for UV extents.
#[derive(BinRead, BinWrite, Debug)]
#[brw(little)]
pub struct SpriteRecord {
    /// Archive flags; [`SpriteRecord::flip`] decodes the UV reversal in bits zero and one.
    pub flags: u32,
    /// Archive quad origin in source sprite-plane units, with positive Y downward.
    pub origin: [i16; 2],
    /// Archive texture origin in source texture pixels, with positive V downward.
    pub texture_origin: [i16; 2],
    /// Archive texture-page key resolved against the effect's texture bindings.
    pub texture_page: i16,
    /// Archive packed palette location; ordinary rendering shifts by six and subtracts texture origin Y.
    pub palette: i16,
    /// Archive geometry width in source sprite-plane units.
    pub width: u8,
    /// Archive alternate UV width in texture pixels for custom consumers.
    pub texture_width: u8,
    /// Archive geometry height in source sprite-plane units.
    pub height: u8,
    /// Archive alternate UV height in texture pixels for custom consumers.
    pub texture_height: u8,
}

impl SpriteRecord {
    /// Returns the UV reversal that flag bits zero and one select.
    pub fn flip(&self) -> SpriteFlip {
        match (self.flags & 1 != 0, self.flags & 2 != 0) {
            (false, false) => SpriteFlip::None,
            (true, false) => SpriteFlip::Horizontal,
            (false, true) => SpriteFlip::Vertical,
            (true, true) => SpriteFlip::Both,
        }
    }
}

/// Selects which UV axes a sprite quad reverses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpriteFlip {
    /// Keeps both UV axes.
    None,
    /// Reverses U.
    Horizontal,
    /// Reverses V.
    Vertical,
    /// Reverses U and V.
    Both,
}

/// Reads the table signature and group count before count-bounded allocation.
#[derive(BinRead)]
#[br(little, magic = b"#")]
struct Header {
    /// Archive version that determines accepted header identity.
    version: SpriteVersion,
    /// Archive header word with unknown semantics.
    reserved: u16,
    /// Archive group count bounded by the remaining four-byte group headers.
    count: u32,
}

/// Reads a group's record count before count-bounded allocation.
#[derive(BinRead)]
#[br(little)]
struct GroupHeader {
    /// Archive group word with unknown semantics.
    reserved: u16,
    /// Archive record count bounded by the remaining twenty-byte records.
    count: u16,
}

impl SpriteTable {
    /// Returns the bytes of the table: the header, then each group header and its records.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let version = match self.version {
            SpriteVersion::V10 => 0x10,
            SpriteVersion::V20 => 0x20,
        };
        let mut cursor = Cursor::new(vec![b'#', version]);
        cursor.set_position(2);
        self.reserved.write_le(&mut cursor)?;
        u32::try_from(self.groups.len())?.write_le(&mut cursor)?;
        for group in &self.groups {
            group.reserved.write_le(&mut cursor)?;
            u16::try_from(group.sprites.len())?.write_le(&mut cursor)?;
            for sprite in &group.sprites {
                sprite.write(&mut cursor)?;
            }
        }
        Ok(cursor.into_inner())
    }
}

impl Parsable for SpriteTable {
    /// Recognizes logical sprite-table names and extracted archive suffixes.
    fn is_supported_file_name(filename: &str) -> bool {
        let filename = filename.to_ascii_lowercase();
        filename.ends_with(".s") || filename.ends_with(".spt")
    }

    /// Reads groups and rejects truncated counts or trailing payload.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let start = reader.stream_position()?;
        let end = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(start))?;
        let header = Header::read(reader)?;
        let remaining = end
            .checked_sub(reader.stream_position()?)
            .context("sprite-table header exceeds input")?;
        ensure!(
            u64::from(header.count) <= remaining / 4,
            "sprite group count exceeds remaining headers"
        );
        let mut groups = Vec::new();
        for _ in 0..header.count {
            let group = GroupHeader::read(reader)?;
            let remaining = end
                .checked_sub(reader.stream_position()?)
                .context("sprite group header exceeds input")?;
            ensure!(
                u64::from(group.count) <= remaining / 20,
                "sprite record count exceeds remaining payload"
            );
            let mut sprites = Vec::new();
            for _ in 0..group.count {
                sprites.push(SpriteRecord::read(reader)?);
            }
            groups.push(SpriteGroup {
                reserved: group.reserved,
                sprites,
            });
        }
        ensure!(
            reader.stream_position()? == end,
            "sprite table has trailing payload"
        );
        Ok(Self {
            version: header.version,
            reserved: header.reserved,
            groups,
        })
    }
}
