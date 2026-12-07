//! Legacy compact tile section (section 5) of FF7 field files.
//!
//! The section describes the background in an older compact form. The PC
//! game loads it but never draws from it; it draws section 8 instead. The
//! stock tables differ from section 8 in several fields, so section 8 cannot
//! regenerate them, and [`LegacyTileSection`] keeps them as typed word tables
//! that read and write without loss.
//!
//! Layout: four section-relative `u32` offsets, four run lists, then the base,
//! depth, overlay, and parallax record streams. Each run list ends with the
//! word `0x7FFF`. The offsets derive from the list and stream lengths.
//!
//! The Steam release with Japanese leaves the section empty or holds a short
//! block in this place in many fields. [`LegacyTiles`] keeps those bytes.

use binrw::{
    io::{Read, Seek, SeekFrom, Write},
    BinRead, BinResult, BinWrite, Endian,
};

/// Word that ends a run list.
const LIST_END: u16 = 0x7FFF;

/// Size of the offset table in bytes.
const OFFSETS_SIZE: u64 = 16;

/// Contents of section 5.
///
/// Nothing draws from this section, so a field with either variant loads.
#[derive(Debug)]
pub enum LegacyTiles {
    /// Bytes that form the tile tables.
    Tables(LegacyTileSection),
    /// Bytes that do not form the tile tables.
    Raw(Vec<u8>),
}

/// Legacy compact tile tables of a field.
#[derive(Debug)]
pub struct LegacyTileSection {
    /// Run lists of layers 0 to 3. Key `0x7FFE` marks a depth boundary;
    /// other keys select runs of tile records.
    pub run_lists: [Vec<TileRun>; 4],
    /// Base tile records, four words each.
    pub base_tiles: Vec<[u16; 4]>,
    /// Depth-boundary words, one per `0x7FFE` run of lists 0, 2, and 3.
    pub depth_words: Vec<u16>,
    /// Overlay tile records, seven words each.
    pub overlay_tiles: Vec<[u16; 7]>,
    /// Parallax tile records of lists 2 and 3, five words each.
    pub parallax_tiles: Vec<[u16; 5]>,
}

/// Entry of a run list.
#[derive(BinRead, BinWrite, Debug, Clone, Copy)]
pub struct TileRun {
    /// Run key; `0x7FFE` marks a depth boundary. Never `0x7FFF`.
    pub key: u16,
    /// First record index of the run.
    pub index: u16,
    /// Number of records in the run.
    pub count: u16,
}

/// Returns an assertion error at the current stream position.
fn layout_error<S: Seek>(stream: &mut S, message: &str) -> binrw::Error {
    binrw::Error::AssertFail {
        pos: stream.stream_position().unwrap_or(0),
        message: message.to_string(),
    }
}

/// Reads `count` records of `N` words.
fn read_records<R: Read + Seek, const N: usize>(
    reader: &mut R,
    endian: Endian,
    count: u64,
) -> BinResult<Vec<[u16; N]>> {
    let mut records = Vec::new();
    for _ in 0..count {
        records.push(<[u16; N]>::read_options(reader, endian, ())?);
    }
    Ok(records)
}

/// Returns the number of `size`-byte records between two offsets.
fn record_count<S: Seek>(stream: &mut S, start: u64, end: u64, size: u64) -> BinResult<u64> {
    match end.checked_sub(start) {
        Some(length) if length % size == 0 => Ok(length / size),
        _ => Err(layout_error(
            stream,
            "legacy tile stream offsets are invalid",
        )),
    }
}

impl BinRead for LegacyTileSection {
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(
        reader: &mut R,
        endian: Endian,
        _args: Self::Args<'_>,
    ) -> BinResult<Self> {
        let start = reader.stream_position()?;
        let end = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(start))?;
        let offsets = <[u32; 4]>::read_options(reader, endian, ())?.map(u64::from);

        let mut run_lists: [Vec<TileRun>; 4] = Default::default();
        for list in &mut run_lists {
            loop {
                let key = u16::read_options(reader, endian, ())?;
                if key == LIST_END {
                    break;
                }
                list.push(TileRun {
                    key,
                    index: u16::read_options(reader, endian, ())?,
                    count: u16::read_options(reader, endian, ())?,
                });
            }
        }
        if reader.stream_position()? - start != offsets[0] {
            return Err(layout_error(
                reader,
                "legacy tile run lists end before the base stream offset",
            ));
        }
        let base = record_count(reader, offsets[0], offsets[1], 8)?;
        let depth = record_count(reader, offsets[1], offsets[2], 2)?;
        let overlay = record_count(reader, offsets[2], offsets[3], 14)?;
        let parallax = record_count(reader, offsets[3], end.saturating_sub(start), 10)?;
        Ok(Self {
            run_lists,
            base_tiles: read_records(reader, endian, base)?,
            depth_words: read_records::<_, 1>(reader, endian, depth)?
                .into_iter()
                .map(|[word]| word)
                .collect(),
            overlay_tiles: read_records(reader, endian, overlay)?,
            parallax_tiles: read_records(reader, endian, parallax)?,
        })
    }
}

impl BinWrite for LegacyTileSection {
    type Args<'a> = ();

    fn write_options<W: Write + Seek>(
        &self,
        writer: &mut W,
        endian: Endian,
        _args: Self::Args<'_>,
    ) -> BinResult<()> {
        if self
            .run_lists
            .iter()
            .flatten()
            .any(|run| run.key == LIST_END)
        {
            return Err(layout_error(
                writer,
                "a legacy tile run uses the list end key",
            ));
        }
        // Each run takes 6 bytes and each list ends with a 2-byte end word.
        let lists: usize = self.run_lists.iter().map(|list| 6 * list.len() + 2).sum();
        let mut offsets = [0u64; 4];
        offsets[0] = OFFSETS_SIZE + lists as u64;
        offsets[1] = offsets[0] + 8 * self.base_tiles.len() as u64;
        offsets[2] = offsets[1] + 2 * self.depth_words.len() as u64;
        offsets[3] = offsets[2] + 14 * self.overlay_tiles.len() as u64;
        for offset in offsets {
            u32::try_from(offset)
                .map_err(|_| layout_error(writer, "legacy tile section exceeds u32 offsets"))?
                .write_options(writer, endian, ())?;
        }
        for list in &self.run_lists {
            list.write_options(writer, endian, ())?;
            LIST_END.write_options(writer, endian, ())?;
        }
        self.base_tiles.write_options(writer, endian, ())?;
        self.depth_words.write_options(writer, endian, ())?;
        self.overlay_tiles.write_options(writer, endian, ())?;
        self.parallax_tiles.write_options(writer, endian, ())
    }
}
