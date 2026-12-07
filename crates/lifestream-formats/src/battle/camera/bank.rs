//! Reads camera pointer tables and bounds instruction streams against bank bytes.
//!
//! The archive owns virtual pointers. Parsing translates them into checked file
//! positions and retains typed instruction lists. Scripts end at a hold
//! instruction. A stop byte only ends the lane pass, so decoding continues
//! after it; adjacent pointers can alias the same instruction bytes.

use super::{instruction::decode, CameraInstruction, CameraLane};
use crate::Parsable;

use anyhow::{anyhow, ensure, Context, Result};
use binrw::BinRead;
use std::io::{Cursor, Read, Seek};
use std::ops::Range;

/// Supplies an instruction and its source position for camera diagnostics.
#[derive(Clone, Debug)]
pub struct CameraScriptEntry {
    /// Byte offset within the bank for decoded scripts, or the instruction index for scripts built from typed tables.
    pub offset: usize,
    /// Opcode byte that distinguishes semantic aliases; absent for scripts built from typed tables.
    pub opcode: Option<u8>,
    /// Archive-decoded operation consumed by the camera lane executor.
    pub instruction: CameraInstruction,
}

/// Retains a typed instruction stream through a terminal hold or stop.
#[derive(Clone, Debug)]
pub struct CameraScript {
    /// Archive lane kind that determines operand interpretation.
    pub lane: CameraLane,
    /// Archive operations in fetching order, bounded to 4096 entries.
    pub entries: Vec<CameraScriptEntry>,
}

/// Retains three eye/focus lane choices for a camera identity.
#[derive(Debug)]
pub struct CameraScriptPair {
    /// Archive eye scripts indexed by action lane zero through two.
    pub eye: [CameraScript; 3],
    /// Archive focus scripts indexed by action lane zero through two.
    pub focus: [CameraScript; 3],
}

/// Supplies ordinary and result camera scripts from a selected file bank.
#[derive(Debug)]
pub struct CameraBank {
    /// Archive ordinary camera pairs indexed by nonnegative camera identity.
    pub ordinary: Vec<CameraScriptPair>,
    /// Archive result-camera scripts selected by native camera identity `-3`.
    pub result: CameraScriptPair,
    /// Byte ranges of the ordinary and the result program areas, between the header and the pointer tables.
    pub areas: [Range<usize>; 2],
}

/// Reads virtual pointer roots for ordinary and result lane tables.
#[derive(BinRead)]
#[br(little)]
struct Header {
    /// Archive virtual address of the ordinary eye pointer table.
    eye: u32,
    /// Archive virtual address of the ordinary focus pointer table.
    focus: u32,
    /// Archive virtual address of three result-eye script pointers.
    result_eye: u32,
    /// Archive virtual address of three result-focus script pointers.
    result_focus: u32,
}

/// Lists the program starts of a camera for [`CameraBankImage`].
#[derive(Clone, Debug, Default)]
pub struct CameraStarts {
    /// Eye program starts of variants 0 to 2, as byte offsets into the program area of the camera.
    pub eye: [usize; 3],
    /// Focus program starts of variants 0 to 2, as byte offsets into the program area of the camera.
    pub focus: [usize; 3],
}

/// Describes the program areas and cameras of a bank to write.
#[derive(Debug, Default)]
pub struct CameraBankImage {
    /// Encoded programs of the ordinary cameras.
    pub programs: Vec<u8>,
    /// Ordinary cameras by identity, with starts into [`Self::programs`].
    pub cameras: Vec<CameraStarts>,
    /// Encoded programs of the result camera.
    pub result_programs: Vec<u8>,
    /// Result camera, with starts into [`Self::result_programs`].
    pub result: CameraStarts,
}

impl CameraBankImage {
    /// Returns the bank bytes.
    ///
    /// Fails when a start is outside its program area, when the bank has no
    /// ordinary camera, or when the bank exceeds the 4 MiB parser budget.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        ensure!(
            !self.cameras.is_empty(),
            "camera bank has no ordinary camera"
        );
        let pointer = |offset: usize| -> Result<[u8; 4]> {
            ensure!(offset < 4 * 1024 * 1024, "camera bank exceeds byte budget");
            Ok((0x801a0000 + offset as u32).to_le_bytes())
        };
        // Returns the pointers of three starts into the area at byte `area` with `length` bytes.
        let starts = |starts: &[usize; 3], area: usize, length: usize| -> Result<Vec<u8>> {
            let mut out = Vec::new();
            for start in starts {
                ensure!(*start < length, "camera program start exceeds its area");
                out.extend_from_slice(&pointer(area + start)?);
            }
            Ok(out)
        };
        let mut bytes = vec![0; 16];
        bytes.extend_from_slice(&self.programs);
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        let eye = bytes.len();
        for camera in &self.cameras {
            bytes.extend(starts(&camera.eye, 16, self.programs.len())?);
        }
        let focus = bytes.len();
        for camera in &self.cameras {
            bytes.extend(starts(&camera.focus, 16, self.programs.len())?);
        }
        let area = bytes.len();
        bytes.extend_from_slice(&self.result_programs);
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        let result_eye = bytes.len();
        bytes.extend(starts(&self.result.eye, area, self.result_programs.len())?);
        let result_focus = bytes.len();
        bytes.extend(starts(
            &self.result.focus,
            area,
            self.result_programs.len(),
        )?);
        let mut header = Vec::new();
        for offset in [eye, focus, result_eye, result_focus] {
            header.extend_from_slice(&pointer(offset)?);
        }
        bytes.splice(0..16, header);
        ensure!(
            bytes.len() <= 4 * 1024 * 1024,
            "camera bank exceeds byte budget"
        );
        Ok(bytes)
    }
}

/// Converts a bank-owned virtual address into a checked byte position.
fn offset(pointer: u32, length: usize) -> Result<usize> {
    let offset = usize::try_from(
        pointer
            .checked_sub(0x801a0000)
            .context("camera pointer precedes virtual base")?,
    )?;
    ensure!(offset < length, "camera pointer exceeds bank length");
    Ok(offset)
}

/// Decodes a checked stream until its terminal hold instruction.
fn script(bytes: &[u8], pointer: u32, lane: CameraLane) -> Result<CameraScript> {
    CameraScript::decode(bytes, offset(pointer, bytes.len())?, lane)
}

impl CameraScript {
    /// Decodes a lane stream at byte `start` of `bytes` until its terminal hold.
    ///
    /// Stop bytes do not end the script: the original resumes after them on
    /// the next update (eye camera 22, variant 1, of `camdat1.bin` and
    /// `camdat2.bin`).
    ///
    /// Entry offsets are byte positions within `bytes`.
    pub fn decode(bytes: &[u8], start: usize, lane: CameraLane) -> Result<Self> {
        ensure!(start < bytes.len(), "camera script start exceeds its bytes");
        let mut reader = Cursor::new(bytes);
        reader.set_position(start as u64);
        let mut entries = Vec::new();
        loop {
            ensure!(
                entries.len() < 4096,
                "camera script exceeds instruction budget"
            );
            let offset = usize::try_from(reader.position())?;
            let opcode = u8::read_le(&mut reader)
                .with_context(|| format!("camera {lane:?} opcode at {offset:#x}"))?;
            let instruction = decode(&mut reader, opcode, &lane)
                .with_context(|| format!("camera {lane:?} operands at {offset:#x}"))?;
            let terminal = matches!(instruction, CameraInstruction::Hold);
            entries.push(CameraScriptEntry {
                offset,
                opcode: Some(opcode),
                instruction,
            });
            if terminal {
                break;
            }
        }
        Ok(CameraScript { lane, entries })
    }
}

/// Reads three checked script pointers and decodes their lane streams.
fn lanes(bytes: &[u8], table: usize, lane: CameraLane) -> Result<[CameraScript; 3]> {
    let end = table
        .checked_add(12)
        .context("camera lane table overflow")?;
    let input = bytes
        .get(table..end)
        .context("camera lane table is truncated")?;
    let pointers = <[u32; 3]>::read_le(&mut Cursor::new(input))?;
    let mut scripts = Vec::new();
    for pointer in pointers {
        scripts.push(script(bytes, pointer, lane)?);
    }
    scripts
        .try_into()
        .map_err(|_| anyhow!("camera lane count differs from three"))
}

impl Parsable for CameraBank {
    /// Recognizes the three file-backed battle camera banks.
    fn is_supported_file_name(filename: &str) -> bool {
        matches!(
            filename.to_ascii_lowercase().as_str(),
            "camdat0.bin" | "camdat1.bin" | "camdat2.bin"
        )
    }

    /// Reads bounded bank bytes, pointer tables and lane-specific scripts.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut bytes = Vec::new();
        reader.take(4 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() <= 4 * 1024 * 1024,
            "camera bank exceeds byte budget"
        );
        let header = Header::read(&mut Cursor::new(&bytes))?;
        let eye = offset(header.eye, bytes.len())?;
        let focus = offset(header.focus, bytes.len())?;
        let result_eye = offset(header.result_eye, bytes.len())?;
        let result_focus = offset(header.result_focus, bytes.len())?;
        let span = focus
            .checked_sub(eye)
            .context("camera pointer tables are reversed")?;
        ensure!(
            span != 0 && span % 12 == 0,
            "camera eye table has incomplete lane groups"
        );
        let count = span / 12;
        ensure!(count <= 1024, "camera bank exceeds identity budget");
        let focus_end = focus
            .checked_add(span)
            .context("camera focus table overflow")?;
        ensure!(
            focus_end <= result_eye && result_eye < result_focus,
            "camera focus table overlaps result tables"
        );
        let mut ordinary = Vec::new();
        let mut entries = 0;
        for index in 0..count {
            let pair = CameraScriptPair {
                eye: lanes(&bytes, eye + index * 12, CameraLane::Eye)?,
                focus: lanes(&bytes, focus + index * 12, CameraLane::Focus)?,
            };
            entries += pair
                .eye
                .iter()
                .chain(&pair.focus)
                .map(|script| script.entries.len())
                .sum::<usize>();
            ensure!(
                entries <= 262144,
                "camera bank exceeds total instruction budget"
            );
            ordinary.push(pair);
        }
        let result = CameraScriptPair {
            eye: lanes(&bytes, result_eye, CameraLane::Eye)?,
            focus: lanes(&bytes, result_focus, CameraLane::Focus)?,
        };
        Ok(Self {
            ordinary,
            result,
            areas: [16..eye, focus_end..result_eye],
        })
    }
}
