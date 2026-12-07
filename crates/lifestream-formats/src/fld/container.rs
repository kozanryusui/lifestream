//! Lossless view of a decompressed field file.
//!
//! [`FieldFile`] holds the nine sections as typed values and the container
//! bytes that no section owns. Writing it back reproduces the decompressed
//! stock file exactly. The section offsets and length prefixes derive from
//! the section sizes, apart from the section 0 exceptions below.
//!
//! Reading rejects data the writer cannot reproduce: a section count other
//! than 9, gaps between sections, and sections other than sections 5 and 8 that
//! do not consume their whole payload.
//!
//! # Section 0 length exceptions
//!
//! The PC game finds sections through the offset table and ignores the length
//! prefixes. In five stock fields the section 0 prefix differs from the
//! physical payload:
//!
//! | Fields | Representation |
//! | --- | --- |
//! | `blackbgb`, `fship_4`, `las0_8` | [`FieldFile::script_length_excess`]: the prefix counts bytes of the camera section |
//! | `frcyo`, `las2_1` | [`FieldFile::script_padding`]: padding bytes follow the declared payload |

use super::{
    BackgroundSection, CameraSection, EncounterSection, LegacyTiles, MapSection, ModelSection,
    PaletteSection, WalkmeshSection,
};
use crate::common::{compression::decompress_lzss, lzss::compress_lzss};
use anyhow::{bail, ensure, Context, Result};
use binrw::{BinRead, BinWrite};
use std::io::Cursor;

/// Number of sections of a field file.
const SECTION_COUNT: usize = 9;

/// Size of the file header in bytes: a zero word, the section count, and nine offsets.
const HEADER_SIZE: usize = 2 + 4 + 4 * SECTION_COUNT;

/// Field file with typed sections, as stored after decompression.
#[derive(Debug)]
pub struct FieldFile {
    /// Section 0 payload: scripts, dialog, and AKAO blocks.
    pub script: Vec<u8>,
    /// Bytes that the section 0 length prefix counts beyond [`FieldFile::script`].
    ///
    /// Zero except in `blackbgb` (127), `fship_4` (5), and `las0_8` (14).
    pub script_length_excess: u32,
    /// Bytes between the declared section 0 payload and the camera section.
    ///
    /// Zero except in `frcyo` (1) and `las2_1` (4) in English. The bytes are zero
    /// there, and serialization writes zeros. Some translated fields hold other
    /// bytes, so they do not serialize back to their original bytes.
    pub script_padding: u32,
    /// Section 1: camera records.
    pub camera: CameraSection,
    /// Section 2: model loader.
    pub models: ModelSection,
    /// Section 3: palette rows.
    pub palettes: PaletteSection,
    /// Section 4: walkmesh.
    pub walkmesh: WalkmeshSection,
    /// Section 5: legacy compact tiles.
    pub legacy_tiles: LegacyTiles,
    /// Section 6: encounter tables.
    pub encounters: EncounterSection,
    /// Section 7: map metadata, exits, triggers, and arrows.
    pub map: MapSection,
    /// Section 8: background layers and texture pages.
    pub background: BackgroundSection,
    /// Bytes that the section 8 length prefix counts beyond [`FieldFile::background`].
    ///
    /// Zero, or the size of [`FieldFile::footer`] in many fields of the Steam
    /// release with Japanese, whose prefix counts the footer.
    pub background_length_excess: u32,
    /// Bytes after section 8. The PC game does not read them.
    ///
    /// Usually the 14 bytes `FINAL FANTASY7`; four stock fields store longer
    /// footers.
    pub footer: Vec<u8>,
}

impl FieldFile {
    /// Decompresses and reads a field file member of `flevel.lgp`.
    pub fn from_compressed(data: &[u8]) -> Result<Self> {
        Self::from_decompressed(&decompress_lzss(data).context("invalid compressed field file")?)
    }

    /// Writes the field file and compresses it for `flevel.lgp`.
    pub fn to_compressed(&self) -> Result<Vec<u8>> {
        compress_lzss(&self.to_decompressed()?)
    }

    /// Reads a decompressed field file.
    pub fn from_decompressed(data: &[u8]) -> Result<Self> {
        ensure!(
            read_u16(data, 0)? == 0,
            "field file does not start with a zero word"
        );
        let count = read_u32(data, 2)?;
        ensure!(
            count as usize == SECTION_COUNT,
            "field file has {count} sections instead of {SECTION_COUNT}"
        );
        let mut offsets = [0usize; SECTION_COUNT];
        for (index, offset) in offsets.iter_mut().enumerate() {
            *offset = usize::try_from(read_u32(data, 6 + 4 * index)?)?;
        }
        ensure!(
            offsets[0] == HEADER_SIZE,
            "field file sections do not start after the header"
        );

        // Section 0 ends at the next offset; the prefix may differ from that end.
        let declared = usize::try_from(read_u32(data, offsets[0])?)?;
        let physical = offsets[1]
            .checked_sub(offsets[0] + 4)
            .context("field file section 1 starts inside section 0")?;
        let start = offsets[0] + 4;
        let (script, script_length_excess, script_padding) = match declared <= physical {
            true => {
                // Five translated fields keep leftover script bytes here, such as
                // `crcin_1` in `fflevel.lgp`. Nothing reads them.
                let padding = slice(data, start + declared, start + physical)?;
                (
                    slice(data, start, start + declared)?.to_vec(),
                    0,
                    padding.len(),
                )
            }
            false => (
                slice(data, start, start + physical)?.to_vec(),
                declared - physical,
                0,
            ),
        };

        let mut payloads = Vec::with_capacity(SECTION_COUNT - 1);
        for index in 1..SECTION_COUNT {
            let length = usize::try_from(read_u32(data, offsets[index])?)?;
            let start = offsets[index] + 4;
            let end = start + length;
            if let Some(next) = offsets.get(index + 1) {
                ensure!(
                    end == *next,
                    "field file section {index} does not end at section {}",
                    index + 1
                );
            }
            payloads.push(slice(data, start, end)?);
        }
        let background_payload = payloads.last().context("field file has no section 8")?;
        let mut background_reader = Cursor::new(background_payload);
        let background = BackgroundSection::read_le(&mut background_reader)
            .context("invalid field file section 8")?;
        let background_length = usize::try_from(background_reader.position())?;
        let footer_start = offsets[SECTION_COUNT - 1] + 4 + background_length;

        Ok(Self {
            script,
            script_length_excess: u32::try_from(script_length_excess)?,
            script_padding: u32::try_from(script_padding)?,
            camera: parse(&payloads, 1)?,
            models: parse(&payloads, 2)?,
            palettes: parse(&payloads, 3)?,
            walkmesh: parse(&payloads, 4)?,
            legacy_tiles: match parse(&payloads, 5) {
                Ok(tables) => LegacyTiles::Tables(tables),
                Err(_) => LegacyTiles::Raw(
                    payloads
                        .get(4)
                        .context("field file has no section 5")?
                        .to_vec(),
                ),
            },
            encounters: parse(&payloads, 6)?,
            map: parse(&payloads, 7)?,
            background,
            background_length_excess: u32::try_from(background_payload.len() - background_length)?,
            footer: slice(data, footer_start, data.len())?.to_vec(),
        })
    }

    /// Writes the decompressed field file.
    pub fn to_decompressed(&self) -> Result<Vec<u8>> {
        let sections = [
            serialize(&self.camera)?,
            serialize(&self.models)?,
            serialize(&self.palettes)?,
            serialize(&self.walkmesh)?,
            match &self.legacy_tiles {
                LegacyTiles::Tables(tables) => serialize(tables)?,
                LegacyTiles::Raw(bytes) => bytes.clone(),
            },
            serialize(&self.encounters)?,
            serialize(&self.map)?,
            serialize(&self.background)?,
        ];
        let padding = usize::try_from(self.script_padding)?;
        ensure!(
            self.script_length_excess == 0 || padding == 0,
            "section 0 has both a length excess and padding"
        );

        let mut offsets = [0u32; SECTION_COUNT];
        let mut offset = HEADER_SIZE + 4 + self.script.len() + padding;
        offsets[0] = u32::try_from(HEADER_SIZE)?;
        for (index, section) in sections.iter().enumerate() {
            offsets[index + 1] = u32::try_from(offset)?;
            offset += 4 + section.len();
        }

        let mut data = Vec::with_capacity(offset + self.footer.len());
        data.extend_from_slice(&0u16.to_le_bytes());
        data.extend_from_slice(&u32::try_from(SECTION_COUNT)?.to_le_bytes());
        for offset in offsets {
            data.extend_from_slice(&offset.to_le_bytes());
        }
        let declared = u32::try_from(self.script.len())?
            .checked_add(self.script_length_excess)
            .context("section 0 length exceeds u32")?;
        data.extend_from_slice(&declared.to_le_bytes());
        data.extend_from_slice(&self.script);
        data.resize(data.len() + padding, 0);
        for (index, section) in sections.iter().enumerate() {
            let excess = match index + 1 == sections.len() {
                true => self.background_length_excess,
                false => 0,
            };
            let length = u32::try_from(section.len())?
                .checked_add(excess)
                .context("section length exceeds u32")?;
            data.extend_from_slice(&length.to_le_bytes());
            data.extend_from_slice(section);
        }
        data.extend_from_slice(&self.footer);
        Ok(data)
    }
}

/// Reads section `index` from the payloads of sections 1 to 8 and requires
/// it to consume its whole payload.
fn parse<T>(payloads: &[&[u8]], index: usize) -> Result<T>
where
    T: for<'a> BinRead<Args<'a> = ()>,
{
    let payload = payloads
        .get(index - 1)
        .with_context(|| format!("field file has no section {index}"))?;
    let mut cursor = Cursor::new(payload);
    let section =
        T::read_le(&mut cursor).with_context(|| format!("invalid field file section {index}"))?;
    if cursor.position() != payload.len() as u64 {
        bail!(
            "field file section {index} has {} unread bytes",
            payload.len() as u64 - cursor.position()
        );
    }
    Ok(section)
}

/// Writes a section into a byte vector.
fn serialize<T>(section: &T) -> Result<Vec<u8>>
where
    T: for<'a> BinWrite<Args<'a> = ()>,
{
    let mut cursor = Cursor::new(Vec::new());
    section.write_le(&mut cursor)?;
    Ok(cursor.into_inner())
}

/// Returns the bytes from `start` to `end`.
fn slice(data: &[u8], start: usize, end: usize) -> Result<&[u8]> {
    data.get(start..end).with_context(|| {
        format!(
            "field file range {start}..{end} exceeds {} bytes",
            data.len()
        )
    })
}

/// Reads a little-endian `u16` at `offset`.
fn read_u16(data: &[u8], offset: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(
        slice(data, offset, offset + 2)?.try_into()?,
    ))
}

/// Reads a little-endian `u32` at `offset`.
fn read_u32(data: &[u8], offset: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        slice(data, offset, offset + 4)?.try_into()?,
    ))
}
