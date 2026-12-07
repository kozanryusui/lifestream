//! Splits a field script section into its parts and builds one from them.
//!
//! | Part | Layout |
//! | --- | --- |
//! | Header | `0x0502`, entity count, model count, dialog table offset, music slot count, scale, 6 zero bytes, creator (8 bytes), field name (8 bytes) |
//! | Entity names | 8 bytes each |
//! | Music offsets | `u32` section offsets |
//! | Entry tables | 32 `u16` section offsets per entity |
//! | Code | The code of the entities in entity order, up to the dialog table |
//! | Dialog table | Text count, `u16` offsets from the table start, the texts back to back |
//! | Music blocks | From the first music offset to the end of the section |
//!
//! A dialog count of 0 with a first offset of `0x202` means 256 texts.
//!
//! # Music slots
//!
//! The game reads only byte 4 of a music block: the song reference. The
//! writer emits a 16-byte `AKAO` header with that byte and zero in all other
//! bytes; the sequence data is left out. Four stock fields embed tutorial instruction streams in music
//! slots; these are kept as instructions.
//!
//! # Stock layouts without a source form
//!
//! [`StockLayout`] lists the details that the writer does not reproduce:
//!
//! - Bytes between the last text and the first music block.
//! - A text offset that repeats the offset of the previous text; the writer
//!   writes a copy of the text.
//! - A text without a terminator before the music blocks; the writer ends
//!   it there.
//! - A text that starts in a music block (`life`, `life2`); the writer
//!   copies the bytes of the block into the texts.
//! - A dialog table without room for its count before the music blocks or
//!   the section end; the writer writes an empty table.

use anyhow::{ensure, Context, Result};
use lifestream_formats::{decode_tutorial_stream, encode_tutorial_stream, TutorialInstruction};

/// Holds the parts of a script section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// Number of models of the field.
    pub model_count: u8,
    /// Coordinate scale of the field.
    pub scale: u16,
    /// Creator name, 8 bytes.
    pub creator: [u8; 8],
    /// Field name, 8 bytes.
    pub name: [u8; 8],
    /// Native entity names, 8 bytes each.
    pub entity_names: Vec<[u8; 8]>,
    /// Entry slot addresses of each entity, relative to the start of the code.
    pub tables: Vec<[u16; 32]>,
    /// The code of all entities.
    pub code: Vec<u8>,
    /// Encoded texts, each with its `0xff` terminator.
    pub texts: Vec<Vec<u8>>,
    /// Music slots in table order.
    pub music: Vec<MusicSlot>,
}

/// Describes the content of a music slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MusicSlot {
    /// A song reference: the stored byte is the song number plus 1; 0 selects no song.
    Song(u8),
    /// A tutorial instruction stream.
    Tutorial(Vec<TutorialInstruction>),
}

/// Bytes of the music block header that the writer emits before the song byte.
const AKAO_MAGIC: &[u8; 4] = b"AKAO";

/// Size of a written song block: the 16-byte header without sequence data.
const SONG_BLOCK_SIZE: usize = 16;

/// Returns the written block of a song reference.
fn song_block(stored: u8) -> [u8; SONG_BLOCK_SIZE] {
    let [a, k, a2, o] = *AKAO_MAGIC;
    [a, k, a2, o, stored, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
}

/// Describes the stock layout details that the writer does not reproduce.
#[derive(Clone, Debug, Default)]
pub struct StockLayout {
    /// Descriptions of the details for a rebuild report.
    pub notes: Vec<String>,
    /// Indexes of the texts that the writer ends at the music blocks; scripts must not show them.
    pub cut: Vec<usize>,
}

impl StockLayout {
    /// Returns the details as text for a rebuild report.
    pub fn describe(&self) -> String {
        self.notes.join("; ")
    }
}

/// Returns the extent of a text that starts at `start`: the index after its `0xff` terminator.
fn text_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut at = start;
    loop {
        let byte = *bytes.get(at)?;
        at += match byte {
            0xff => return Some(at + 1),
            0xfa..=0xfd => 2,
            0xfe => match bytes.get(at + 1)? {
                0xdd => 4,
                0xe2 => 6,
                _ => 2,
            },
            _ => 1,
        };
    }
}

impl Section {
    /// Returns the parts of a stock script section.
    ///
    /// Also returns the stock layout details that the writer does not
    /// reproduce. Fails for a layout other than the stock layout.
    pub fn parse(bytes: &[u8]) -> Result<(Self, StockLayout)> {
        let byte =
            |at: usize| -> Result<u8> { bytes.get(at).copied().context("script section header") };
        let word =
            |at: usize| -> Result<u16> { Ok(u16::from_le_bytes([byte(at)?, byte(at + 1)?])) };
        let array = |at: usize| -> Result<[u8; 8]> {
            let slice = bytes.get(at..at + 8).context("script section header")?;
            let mut out = [0; 8];
            out.copy_from_slice(slice);
            Ok(out)
        };
        ensure!(
            word(0)? == 0x0502,
            "the script section does not start with 0x0502"
        );
        let entities = usize::from(byte(2)?);
        let model_count = byte(3)?;
        let dialogs = usize::from(word(4)?);
        let akao_count = usize::from(word(6)?);
        let scale = word(8)?;
        ensure!(
            bytes.get(10..16) == Some(&[0; 6][..]),
            "the header bytes 10 to 15 are not zero"
        );
        let creator = array(16)?;
        let name = array(24)?;
        let mut at = 32;
        let mut entity_names = Vec::with_capacity(entities);
        for _ in 0..entities {
            entity_names.push(array(at)?);
            at += 8;
        }
        let mut akao_offsets = Vec::with_capacity(akao_count);
        for _ in 0..akao_count {
            let slice = bytes.get(at..at + 4).context("AKAO offsets")?;
            akao_offsets
                .push(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as usize);
            at += 4;
        }
        let code_start = at + entities * 64;
        let mut tables = Vec::with_capacity(entities);
        for _ in 0..entities {
            let mut table = [0u16; 32];
            for slot in table.iter_mut() {
                let address = usize::from(word(at)?);
                ensure!(
                    address >= code_start && address <= dialogs,
                    "an entry slot points outside the code"
                );
                *slot = (address - code_start) as u16;
                at += 2;
            }
            tables.push(table);
        }
        ensure!(
            dialogs >= code_start && dialogs <= bytes.len(),
            "the dialog table is outside the section"
        );
        let code = bytes.get(code_start..dialogs).context("code")?.to_vec();
        let area_end = akao_offsets.first().copied().unwrap_or(bytes.len());
        ensure!(
            area_end >= dialogs && area_end <= bytes.len(),
            "the AKAO blocks start before the dialog table"
        );
        let mut notes = Vec::new();
        let mut cut = Vec::new();
        let mut texts: Vec<Vec<u8>> = Vec::new();
        let mut expected = dialogs;
        if dialogs + 2 > area_end {
            notes.push(
                "the dialog table has no room before the music blocks or the section end and is written empty"
                    .to_string(),
            );
        } else {
            let raw_count = usize::from(word(dialogs)?);
            let first = usize::from(word(dialogs + 2).unwrap_or(0));
            let count = match (raw_count, first) {
                (0, 0x202) => 256,
                (count, _) => count,
            };
            let mut aliases = Vec::new();
            expected = dialogs + 2 + 2 * count;
            let mut previous = None;
            for index in 0..count {
                let start = dialogs + usize::from(word(dialogs + 2 + 2 * index)?);
                if Some(start) == previous {
                    let text = texts.last().cloned().context("alias without a text")?;
                    texts.push(text);
                    aliases.push(index);
                    continue;
                }
                previous = Some(start);
                if start >= area_end {
                    // The text shares the bytes of a music block.
                    let block_end = akao_offsets
                        .iter()
                        .copied()
                        .find(|offset| *offset > start)
                        .unwrap_or(bytes.len());
                    let end = text_end(bytes, start).filter(|end| *end <= block_end);
                    let mut text = bytes
                        .get(start..end.unwrap_or(block_end))
                        .context("text")?
                        .to_vec();
                    if end.is_none() {
                        text.push(0xff);
                    }
                    texts.push(text);
                    notes.push(format!(
                        "text {index} starts in a music block; its bytes are copied into the texts"
                    ));
                    continue;
                }
                ensure!(
                    start == expected,
                    "text {index} does not follow the previous text"
                );
                match text_end(bytes, start).filter(|end| *end <= area_end) {
                    Some(end) => {
                        texts.push(bytes.get(start..end).context("text")?.to_vec());
                        expected = end;
                    }
                    None => {
                        let mut text = bytes.get(start..area_end).context("text")?.to_vec();
                        text.push(0xff);
                        texts.push(text);
                        cut.push(index);
                        notes.push(format!(
                            "text {index} has no terminator before the music blocks and ends there"
                        ));
                        expected = area_end;
                    }
                }
            }
            if !aliases.is_empty() {
                notes.push(format!(
                    "texts {aliases:?} share the bytes of the previous text and are written again"
                ));
            }
        }
        ensure!(
            expected <= area_end,
            "the dialog table overlaps the music blocks"
        );
        let gap = bytes.get(expected..area_end).context("text gap")?;
        if gap.iter().all(|byte| *byte == 0) && !gap.is_empty() {
            notes.push(match gap.len() {
                1 => "1 zero byte after the texts is left out".to_string(),
                count => format!("{count} zero bytes after the texts are left out"),
            });
        } else if !gap.is_empty() {
            notes.push(format!(
                "{} unreferenced bytes after the texts are left out",
                gap.len()
            ));
        }
        let mut music = Vec::with_capacity(akao_count);
        let mut sequences = false;
        for (index, start) in akao_offsets.iter().enumerate() {
            let end = akao_offsets.get(index + 1).copied().unwrap_or(bytes.len());
            ensure!(end >= *start, "the music blocks are not in table order");
            let block = bytes.get(*start..end).context("music block")?;
            if block.starts_with(AKAO_MAGIC) {
                let stored = *block.get(4).context("music block without a song byte")?;
                sequences |= block != song_block(stored);
                music.push(MusicSlot::Song(stored));
                continue;
            }
            let stream = decode_tutorial_stream(block).ok().filter(|stream| {
                encode_tutorial_stream(stream).is_ok_and(|encoded| encoded == block)
            });
            if let Some(stream) = stream {
                music.push(MusicSlot::Tutorial(stream));
                continue;
            }
            let stored = *block
                .get(4)
                .with_context(|| format!("music block {index} has no song byte"))?;
            notes.push(format!(
                "music block {index} has no AKAO signature; only its song byte is kept"
            ));
            music.push(MusicSlot::Song(stored));
        }
        if sequences {
            notes.push("music blocks keep only their song byte".to_string());
        }
        Ok((
            Self {
                model_count,
                scale,
                creator,
                name,
                entity_names,
                tables,
                code,
                texts,
                music,
            },
            StockLayout { notes, cut },
        ))
    }

    /// Returns the bytes of the section.
    pub fn write(&self) -> Result<Vec<u8>> {
        let entities = self.entity_names.len();
        ensure!(
            entities == self.tables.len(),
            "every entity needs an entry table"
        );
        let code_start = 32 + entities * 8 + self.music.len() * 4 + entities * 64;
        let mut blocks = Vec::with_capacity(self.music.len());
        for slot in &self.music {
            blocks.push(match slot {
                MusicSlot::Song(stored) => song_block(*stored).to_vec(),
                MusicSlot::Tutorial(stream) => encode_tutorial_stream(stream)?,
            });
        }
        let dialogs = code_start + self.code.len();
        let mut out = Vec::new();
        out.extend_from_slice(&0x0502u16.to_le_bytes());
        out.push(u8::try_from(entities).context("too many entities")?);
        out.push(self.model_count);
        out.extend_from_slice(
            &u16::try_from(dialogs)
                .context("the code is too long")?
                .to_le_bytes(),
        );
        out.extend_from_slice(
            &u16::try_from(self.music.len())
                .context("too many music slots")?
                .to_le_bytes(),
        );
        out.extend_from_slice(&self.scale.to_le_bytes());
        out.extend_from_slice(&[0; 6]);
        out.extend_from_slice(&self.creator);
        out.extend_from_slice(&self.name);
        for name in &self.entity_names {
            out.extend_from_slice(name);
        }
        let table_bytes = 2 + 2 * self.texts.len();
        let texts_end = dialogs + table_bytes + self.texts.iter().map(Vec::len).sum::<usize>();
        let mut akao_at = texts_end;
        for block in &blocks {
            out.extend_from_slice(
                &u32::try_from(akao_at)
                    .context("music offset")?
                    .to_le_bytes(),
            );
            akao_at += block.len();
        }
        for table in &self.tables {
            for slot in table {
                let address =
                    u16::try_from(code_start + usize::from(*slot)).context("entry address")?;
                out.extend_from_slice(&address.to_le_bytes());
            }
        }
        out.extend_from_slice(&self.code);
        let count = match self.texts.len() {
            256 => 0,
            count => u16::try_from(count).context("too many texts")?,
        };
        out.extend_from_slice(&count.to_le_bytes());
        let mut offset = table_bytes;
        for text in &self.texts {
            out.extend_from_slice(
                &u16::try_from(offset)
                    .context("the texts are too long")?
                    .to_le_bytes(),
            );
            offset += text.len();
        }
        for text in &self.texts {
            out.extend_from_slice(text);
        }
        for block in &blocks {
            out.extend_from_slice(block);
        }
        Ok(out)
    }
}
