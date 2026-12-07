//! Tutorial resources contain indexed menu instruction streams.
//!
//! Decoding preserves unused slots and header offsets. Hosts own input mapping,
//! clocks, and presentation; captions retain their encoded text bytes.
//! [`TUT::to_bytes`] writes a resource with the entries in slot order.

use crate::Parsable;
use anyhow::{ensure, Context, Result};
use binrw::BinRead;
use std::io::{Cursor, Read, Seek};

/// Decoded entries retain their zero-based file slot identities.
#[derive(Debug)]
pub struct TUT {
    /// Nine file-owned slots; unused offsets remain absent.
    pub tutorials: [Option<Vec<TutorialInstruction>>; 9],
}

/// Describes an instruction without owning menu execution state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TutorialInstruction {
    /// Waits for the operand's number of 60 Hz updates.
    Wait(
        /// File-owned delay in 60 Hz updates.
        u16,
    ),
    /// Pulses a button encoded by instruction IDs `0x02..=0x0d`.
    Button(
        /// Semantic control selected by the instruction byte.
        TutorialButton,
    ),
    /// Displays encoded text until acknowledged.
    Caption(
        /// File-owned encoded characters without the terminating `0xff`.
        Vec<u8>,
    ),
    /// Disables injection without closing the menu.
    End,
    /// Positions the next caption in native menu pixels.
    Position {
        /// File-owned horizontal position in native menu pixels.
        x: u16,
        /// File-owned vertical position in native menu pixels.
        y: u16,
    },
    /// Consumes an unknown byte without changing delay or input.
    Noop,
}

/// Names tutorial controls independently of physical key bindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, BinRead)]
#[br(repr = u8)]
pub enum TutorialButton {
    /// Moves up.
    Up = 2,
    /// Moves down.
    Down = 3,
    /// Moves left.
    Left = 4,
    /// Moves right.
    Right = 5,
    /// Presses Menu.
    Menu = 6,
    /// Presses Cancel.
    Cancel = 7,
    /// Presses Switch.
    Switch = 8,
    /// Presses Confirm.
    Confirm = 9,
    /// Advances a page.
    PageNext = 10,
    /// Presses Target.
    Target = 11,
    /// Returns to the previous page.
    PagePrevious = 12,
    /// Presses Camera.
    Camera = 13,
}

impl TUT {
    /// Returns the resource bytes: the offset table, then the entries in slot order.
    ///
    /// Unused slots get the offset `0xFFFF`. A [`TutorialInstruction::Noop`]
    /// is written as `0xFF`; the game treats every byte without an
    /// instruction the same way.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        // The table holds nine u16 offsets: 9 * 2 = 18 bytes.
        let mut out = vec![0u8; 18];
        for (slot, entry) in self.tutorials.iter().enumerate() {
            let offset = match entry {
                Some(instructions) => {
                    let offset = u16::try_from(out.len())
                        .context("tutorial resource exceeds 65535 bytes")?;
                    for instruction in instructions {
                        encode(instruction, &mut out)?;
                    }
                    offset
                }
                None => 0xffff,
            };
            let position = slot * 2;
            out.get_mut(position..position + 2)
                .context("tutorial offset table is too short")?
                .copy_from_slice(&offset.to_le_bytes());
        }
        u16::try_from(out.len()).context("tutorial resource exceeds 65535 bytes")?;
        Ok(out)
    }
}

/// Returns the bytes of an instruction stream.
///
/// Field script sections embed streams without the offset table of a
/// tutorial resource.
pub fn encode_tutorial_stream(instructions: &[TutorialInstruction]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for instruction in instructions {
        encode(instruction, &mut out)?;
    }
    Ok(out)
}

/// Appends the bytes of an instruction.
fn encode(instruction: &TutorialInstruction, out: &mut Vec<u8>) -> Result<()> {
    match instruction {
        TutorialInstruction::Wait(updates) => {
            out.push(0);
            out.extend_from_slice(&updates.to_le_bytes());
        }
        TutorialInstruction::Button(button) => out.push(*button as u8),
        TutorialInstruction::Caption(text) => {
            ensure!(
                !text.contains(&0xff),
                "tutorial caption contains the terminator byte 0xFF"
            );
            out.push(0x10);
            out.extend_from_slice(text);
            out.push(0xff);
        }
        TutorialInstruction::End => out.push(0x11),
        TutorialInstruction::Position { x, y } => {
            out.push(0x12);
            out.extend_from_slice(&x.to_le_bytes());
            out.extend_from_slice(&y.to_le_bytes());
        }
        TutorialInstruction::Noop => out.push(0xff),
    }
    Ok(())
}

impl Parsable for TUT {
    fn is_supported_file_extension(ext: &str) -> bool {
        ext.eq_ignore_ascii_case("tut")
    }

    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        let offsets = <[u16; 9]>::read_le(&mut Cursor::new(&bytes))?;
        let mut tutorials = std::array::from_fn(|_| None);
        for (slot, offset) in tutorials.iter_mut().zip(offsets.iter()) {
            if *offset == 0xffff {
                continue;
            }
            let end = offsets
                .iter()
                .filter(|next| **next != 0xffff && **next > *offset)
                .map(|next| usize::from(*next))
                .min()
                .unwrap_or(bytes.len());
            let data = bytes
                .get(usize::from(*offset)..end)
                .context("tutorial offset outside resource")?;
            *slot = Some(
                decode_tutorial_stream(data)
                    .with_context(|| format!("tutorial at {offset:#06x}"))?,
            );
        }
        Ok(Self { tutorials })
    }
}

/// Decodes a bounded stream through End and rejects truncated instructions.
///
/// Bytes after End are not read.
pub fn decode_tutorial_stream(bytes: &[u8]) -> Result<Vec<TutorialInstruction>> {
    let mut reader = Cursor::new(bytes);
    let mut instructions = Vec::new();
    loop {
        let opcode = u8::read_le(&mut reader).context("tutorial has no End")?;
        let instruction = match opcode {
            0 => TutorialInstruction::Wait(u16::read_le(&mut reader)?),
            2..=13 => {
                TutorialInstruction::Button(TutorialButton::read_le(&mut Cursor::new([opcode]))?)
            }
            0x10 => {
                let mut text = Vec::new();
                loop {
                    let byte = u8::read_le(&mut reader).context("unterminated tutorial caption")?;
                    if byte == 0xff {
                        break;
                    }
                    text.push(byte);
                    if byte >= 0xfa {
                        text.push(u8::read_le(&mut reader)?);
                    }
                }
                TutorialInstruction::Caption(text)
            }
            0x11 => TutorialInstruction::End,
            0x12 => TutorialInstruction::Position {
                x: u16::read_le(&mut reader)?,
                y: u16::read_le(&mut reader)?,
            },
            _ => TutorialInstruction::Noop,
        };
        let ended = matches!(instruction, TutorialInstruction::End);
        instructions.push(instruction);
        if ended {
            return Ok(instructions);
        }
    }
}
