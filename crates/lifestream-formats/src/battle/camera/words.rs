//! Decodes embedded battle camera word programs into lane operations.
//!
//! Callers select the operand schema for the effect's interpreter. Programs
//! retain native coordinates, duration references and attachment selectors.
//! Consumers own motion, actor binding and projection. Truncation, unknown
//! commands and unterminated programs return errors before execution.

use super::CameraLane;

use anyhow::{bail, ensure, Context, Result};
use binrw::BinRead;
use std::io::Cursor;

/// Selects operand framing for an embedded camera interpreter.
#[derive(Clone, Copy, Debug)]
pub enum CameraWordSchema {
    /// Reads opcodes `0..=7` with fixed double-sine interpolation, used by Choco/Mog.
    Basic,
    /// Reads opcodes `0..=9` and an interpolation-shape operand, used by Titan.
    Extended,
}

/// Selects a literal clock duration or a caller-owned duration table entry.
#[derive(Clone, Copy, Debug)]
pub enum CameraWordDuration {
    /// Supplies a nonnegative duration from the program.
    Ticks(
        /// Program-owned duration in 30 Hz updates, in `0..=32767`.
        u16,
    ),
    /// Selects a runtime duration table entry.
    Reference(
        /// Program-owned absolute index from a negative duration word, in `1..=32768`.
        u16,
    ),
}

/// Selects the shape applied to normalized interpolation progress.
#[derive(Clone, Copy, Debug)]
pub enum CameraWordEasing {
    /// Applies the basic interpreter's two nested sine evaluations.
    DoubleSine,
    /// Supplies the extended interpreter's signed shape operand.
    Shape(
        /// Program-owned dimensionless shape value; execution interprets its iteration behavior.
        i16,
    ),
}

/// Supplies motion and binding operands for an eye or focus lane.
#[derive(Clone, Debug)]
pub enum CameraWordOperation {
    /// Opcode 0 holds the lane's coordinate.
    Hold {
        /// Program-owned duration in 30 Hz updates or a runtime table reference.
        duration: CameraWordDuration,
    },
    /// Opcode 1 sets the lane coordinate without consuming a tick.
    Set {
        /// Program-owned signed native battle XYZ before effect placement.
        position: [i16; 3],
    },
    /// Opcode 2 moves linearly toward a coordinate.
    Linear {
        /// Program-owned positive duration in 30 Hz updates or a runtime table reference.
        duration: CameraWordDuration,
        /// Program-owned signed native battle XYZ destination.
        target: [i16; 3],
    },
    /// Opcode 3 moves the lane while changing its distance from the other lane.
    Distance {
        /// Program-owned positive duration in 30 Hz updates or a runtime table reference.
        duration: CameraWordDuration,
        /// Program-owned signed native battle XYZ destination.
        target: [i16; 3],
    },
    /// Opcode 4 accelerates the lane toward a coordinate from its current velocity.
    Accelerate {
        /// Program-owned positive duration in 30 Hz updates or a runtime table reference.
        duration: CameraWordDuration,
        /// Program-owned signed native battle XYZ destination.
        target: [i16; 3],
    },
    /// Opcode 5 interpolates from a saved coordinate with shaped progress.
    Interpolate {
        /// Program-owned positive duration in 30 Hz updates or a runtime table reference.
        duration: CameraWordDuration,
        /// Program-owned dimensionless progress-shaping rule.
        easing: CameraWordEasing,
        /// Program-owned signed native battle XYZ destination.
        target: [i16; 3],
    },
    /// Opcode 6 attaches the lane to an actor or model point.
    Attach {
        /// Program-owned signed actor selector; zero selects the acting actor.
        actor: i16,
        /// Program-owned signed model point; `-1` selects the actor position.
        point: i16,
    },
    /// Opcode 7 clears the lane's attachment.
    Detach,
    /// Extended opcode 8 changes projection focal length.
    FocalLength {
        /// Program-owned native focal length word; zero preserves the preceding projection.
        value: i16,
    },
    /// Extended opcode 9 holds the lane while suppressing its publication.
    Suppress {
        /// Program-owned duration in 30 Hz updates or a runtime table reference.
        duration: CameraWordDuration,
    },
}

/// Selects a lane operation or the program's terminal command.
#[derive(Clone, Debug)]
pub enum CameraWordInstruction {
    /// Executes an operation on the selected lane.
    Lane {
        /// Program-owned lane selected by command bit `0x40`.
        lane: CameraLane,
        /// Program-owned coordinate, clock or attachment operation.
        operation: CameraWordOperation,
    },
    /// Word `0xffff` ends the camera task.
    End,
}

/// Retains a typed command and its source location for diagnostics.
#[derive(Clone, Debug)]
pub struct CameraWordEntry {
    /// Program-owned byte offset from the start of the supplied word stream.
    pub offset: usize,
    /// Program-owned instruction consumed in source order.
    pub instruction: CameraWordInstruction,
}

/// Retains a finite embedded camera program through its terminator.
#[derive(Clone, Debug)]
pub struct CameraWordProgram {
    /// Program-owned ordered commands, including the terminal instruction, with at most 4096 entries.
    pub instructions: Vec<CameraWordEntry>,
}

impl CameraWordProgram {
    /// Decodes a bounded little-endian stream using the caller-selected operand schema.
    ///
    /// Trailing bytes after the terminator remain outside the program. Literal
    /// motion durations must be positive; runtime references require resolution
    /// before motion executes. Coordinates remain signed native battle units.
    pub fn from_bytes(bytes: &[u8], schema: &CameraWordSchema) -> Result<Self> {
        let mut reader = Cursor::new(bytes);
        let mut instructions = Vec::new();
        for _ in 0..4096 {
            let offset = reader.position() as usize;
            let command = u16::read_le(&mut reader)
                .with_context(|| format!("camera command at byte {offset}"))?;
            if command == 0xffff {
                instructions.push(CameraWordEntry {
                    offset,
                    instruction: CameraWordInstruction::End,
                });
                return Ok(Self { instructions });
            }
            let opcode = match schema {
                CameraWordSchema::Basic => command & 0x3f,
                CameraWordSchema::Extended => command & 0xff3f,
            };
            let operation = match opcode {
                0 => CameraWordOperation::Hold {
                    duration: duration(&mut reader, false)?,
                },
                1 => CameraWordOperation::Set {
                    position: <[i16; 3]>::read_le(&mut reader)?,
                },
                2..=4 => {
                    let duration = duration(&mut reader, true)?;
                    let target = <[i16; 3]>::read_le(&mut reader)?;
                    match opcode {
                        2 => CameraWordOperation::Linear { duration, target },
                        3 => CameraWordOperation::Distance { duration, target },
                        _ => CameraWordOperation::Accelerate { duration, target },
                    }
                }
                5 => {
                    let duration = duration(&mut reader, true)?;
                    let easing = match schema {
                        CameraWordSchema::Basic => CameraWordEasing::DoubleSine,
                        CameraWordSchema::Extended => {
                            CameraWordEasing::Shape(i16::read_le(&mut reader)?)
                        }
                    };
                    CameraWordOperation::Interpolate {
                        duration,
                        easing,
                        target: <[i16; 3]>::read_le(&mut reader)?,
                    }
                }
                6 => CameraWordOperation::Attach {
                    actor: i16::read_le(&mut reader)?,
                    point: i16::read_le(&mut reader)?,
                },
                7 => CameraWordOperation::Detach,
                8 if matches!(schema, CameraWordSchema::Extended) => {
                    CameraWordOperation::FocalLength {
                        value: i16::read_le(&mut reader)?,
                    }
                }
                9 if matches!(schema, CameraWordSchema::Extended) => {
                    CameraWordOperation::Suppress {
                        duration: duration(&mut reader, false)?,
                    }
                }
                _ => bail!("unknown camera word 0x{command:04x} at byte {offset}"),
            };
            let lane = if command & 0x40 != 0 {
                CameraLane::Eye
            } else {
                CameraLane::Focus
            };
            instructions.push(CameraWordEntry {
                offset,
                instruction: CameraWordInstruction::Lane { lane, operation },
            });
        }
        bail!("camera word program exceeds 4096 commands or lacks a terminator")
    }
}

/// Reads a signed duration and rejects literal zero for motion operations.
fn duration(reader: &mut Cursor<&[u8]>, motion: bool) -> Result<CameraWordDuration> {
    let value = i16::read_le(reader)?;
    ensure!(!motion || value != 0, "camera word motion duration is zero");
    Ok(if value < 0 {
        CameraWordDuration::Reference((-i32::from(value)) as u16)
    } else {
        CameraWordDuration::Ticks(value as u16)
    })
}
