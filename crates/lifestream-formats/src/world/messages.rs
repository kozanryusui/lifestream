//! Parses the world message directory and field-encoded text.
//!
//! Messages own decoded text and retain source bytes, including unused padding.
//! Dialog lifetime and substitutions belong to callers. [`WorldMessages::write`]
//! builds a resource in the stock layout: the count, the offsets, the texts in
//! order, and zero bytes up to [`WORLD_MESSAGES_SIZE`].

use crate::common::text::{Field, Text};
use crate::world::read::resource_bytes;
use crate::Parsable;

use anyhow::{ensure, Context, Result};
use binrw::BinRead;
use std::io::{Cursor, Read, Seek};

/// Supplies indexed world messages and retains their original encoded resource.
#[derive(Debug)]
pub struct WorldMessages {
    /// Decoded strings in directory order, including entries with shared offsets.
    pub messages: Vec<Text<Field>>,
    /// Original resource bytes, including unreferenced text and padding.
    pub source: Vec<u8>,
}

/// Size in bytes of the stock `mes` resource.
pub const WORLD_MESSAGES_SIZE: usize = 4096;

impl WorldMessages {
    /// Returns the bytes of a message resource for encoded texts, each with its `0xff` terminator.
    ///
    /// Fails when the texts do not fit [`WORLD_MESSAGES_SIZE`].
    pub fn write(texts: &[Vec<u8>]) -> Result<Vec<u8>> {
        let count = u16::try_from(texts.len()).context("too many world messages")?;
        let mut bytes = Vec::with_capacity(WORLD_MESSAGES_SIZE);
        bytes.extend_from_slice(&count.to_le_bytes());
        let mut offset = 2 + 2 * texts.len();
        for text in texts {
            let start = u16::try_from(offset).context("world message offset exceeds 16 bits")?;
            bytes.extend_from_slice(&start.to_le_bytes());
            offset += text.len();
        }
        for text in texts {
            bytes.extend_from_slice(text);
        }
        ensure!(
            bytes.len() <= WORLD_MESSAGES_SIZE,
            "the world messages need {} bytes; {WORLD_MESSAGES_SIZE} fit",
            bytes.len()
        );
        bytes.resize(WORLD_MESSAGES_SIZE, 0);
        Ok(bytes)
    }
}

impl Parsable for WorldMessages {
    /// Recognizes the world message resource name.
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("mes")
    }

    /// Validates directory bounds and requires terminated text at every offset.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let source = resource_bytes(reader)?;
        let mut reader = Cursor::new(&source);
        let count = usize::from(u16::read_le(&mut reader).context("mes count")?);
        let table_end = 2 + 2 * count;
        ensure!(
            table_end <= source.len(),
            "mes offset table exceeds resource"
        );
        let mut messages = Vec::with_capacity(count);
        for index in 0..count {
            let offset = usize::from(u16::read_le(&mut reader)?);
            ensure!(
                offset >= table_end,
                "mes message {index} points into directory"
            );
            let tail = source.get(offset..).with_context(|| {
                format!("mes message {index} offset {offset:#x} exceeds resource")
            })?;
            messages.push(
                decode_message(tail)
                    .with_context(|| format!("mes message {index} at {offset:#x}"))?,
            );
        }
        Ok(Self { messages, source })
    }
}

/// Finds the text terminator while treating control operands as payload bytes.
fn decode_message(bytes: &[u8]) -> Result<Text<Field>> {
    let mut reader = Cursor::new(bytes);
    loop {
        let byte = u8::read_le(&mut reader).context("mes message has no terminator")?;
        match byte {
            0xff => break,
            0xfa..=0xfd => {
                u8::read_le(&mut reader).context("truncated extended character")?;
            }
            0xfe => {
                let control = u8::read_le(&mut reader).context("truncated text control")?;
                // Duration and inline-reference operands may contain 0xff without ending text.
                match control {
                    0xdd => {
                        u16::read_le(&mut reader).context("truncated text duration")?;
                    }
                    0xe2 => {
                        <[u16; 2]>::read_le(&mut reader)
                            .context("truncated inline text reference")?;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    let length = usize::try_from(reader.position())?;
    Text::<Field>::parse(bytes.get(..length).context("mes message extent")?)
}
