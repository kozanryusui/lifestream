//! Decodes and encodes camera operands according to their eye or focus lane.
//!
//! Instructions retain native coordinates, signed selectors and visual-update
//! durations. Actor binding and motion execution belong to consumers. Unknown
//! bytes terminate a script using the original interpreter's stop behavior.
//! [`CameraInstruction::encode`] writes the bytes that decode to the same
//! instruction in the same lane.

use anyhow::{bail, Context, Result};
use binrw::BinRead;
use std::io::{Read, Seek, SeekFrom};

/// Selects the operand schema for a camera coordinate lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraLane {
    /// Drives the camera eye position.
    Eye,
    /// Drives the camera look-at point.
    Focus,
}

/// Selects the actor supplying a camera attachment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraActor {
    /// Uses the action's acting actor.
    Acting,
    /// Uses the lane's selected actor or target-center sentinel.
    Selected,
    /// Uses a signed scene actor index.
    Explicit(
        /// Archive-owned signed actor index; consumers check scene membership.
        i8,
    ),
    /// Uses the action's actor mapping table.
    Mapped(
        /// Archive-owned signed mapping key; consumers check mapping membership.
        i8,
    ),
}

/// Supplies an actor attachment and native coordinate offset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CameraPoint {
    /// Archive-selected actor resolved against action bindings.
    pub actor: CameraActor,
    /// Archive attachment-selector slot; consumers check the model's selector array.
    pub attachment: i8,
    /// Archive offset in native battle XYZ; eye and focus use distinct adjustment rules.
    pub offset: [i16; 3],
}

/// Supplies a decoded camera operation for fixed visual-update execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CameraInstruction {
    /// Plays a centered sound from position opcode `0xd5`.
    Sound {
        /// Archive sound identity consumed by the sound catalog.
        sound: u16,
    },
    /// Plays sound `0x10c` and submits a pale screen quad from position opcode `0xd6`.
    Flash,
    /// Writes an action visual-control byte from position opcode `0xd7`.
    VisualControl {
        /// Archive signed control index, checked by the action host.
        index: i8,
        /// Archive signed control value whose low byte is authoritative.
        value: i8,
    },
    /// Copies the currently published lane vector from opcode `0xd9`.
    Published,
    /// Selects ordinary motion interpolation from lane-specific opcodes `0xda..0xdc`.
    Interpolation {
        /// Archive mode; true selects velocity motion, false selects cosine easing.
        linear: bool,
    },
    /// Enables or disables facing rotation of eye offsets from `0xdc` or `0xf1`.
    Facing {
        /// Lane-owned latch used by subsequent actor-relative eye operations.
        enabled: bool,
    },
    /// Selects the formation camera pose from opcode `0xdd`.
    FormationPose {
        /// Archive signed pose index, checked against four formation records.
        index: i8,
    },
    /// Conditionally selects scene actor three from opcode `0xde`.
    SelectEnemy {
        /// Archive byte; nonzero changes the selected actor.
        enabled: bool,
    },
    /// Selects the target-mask center sentinel from opcode `0xdf`.
    SelectTargetCenter,
    /// Moves toward the selected actor's model-header camera anchor from opcode `0xe0`.
    ActorAnchor {
        /// Archive signed anchor slot, checked against the model's two records.
        slot: i8,
        /// Archive signed duration in visual updates; consumers reject nonpositive motion durations.
        duration: i16,
    },
    /// Copies the selected formation pose's lane vector from opcode `0xe1`.
    Formation,
    /// Moves toward the selected formation pose from opcode `0xe2`.
    FormationMotion {
        /// Archive signed duration in visual updates; consumers reject nonpositive motion durations.
        duration: i16,
    },
    /// Schedules actor-relative motion from opcodes `0xd8` or `0xe3..0xe5`.
    Motion {
        /// Archive actor attachment and native offset sampled at motion startup.
        point: CameraPoint,
        /// Archive unsigned duration in visual updates; zero is invalid for motion.
        duration: u8,
        /// Focus `0xd8` sets a destination-ground latch used by later snapshot motions.
        ground_focus: bool,
    },
    /// Schedules absolute motion from opcode `0xe6`.
    AbsoluteMotion {
        /// Archive destination in native battle XYZ.
        destination: [i16; 3],
        /// Archive signed duration in visual updates; consumers reject nonpositive motion durations.
        duration: i16,
    },
    /// Tracks an actor attachment each visual update from lane-specific `0xe7..0xec`.
    Tracking {
        /// Archive actor attachment and native offset sampled throughout the motion.
        point: CameraPoint,
        /// Archive signed duration in visual updates; consumers reject nonpositive motion durations.
        duration: i16,
    },
    /// Sets an actor-relative vector and yields from `0xef` or lane-specific `0xf0/0xf7..0xf9`.
    SetPoint {
        /// Archive actor attachment and native offset sampled on execution.
        point: CameraPoint,
    },
    /// Sets the lane vector from eye `0xf9` or focus `0xfa`.
    Absolute {
        /// Archive coordinates in native battle XYZ.
        position: [i16; 3],
    },
    /// Sets an actor-centered orbit point from position `0xf2/0xf3`.
    Orbit {
        /// Archive-selected acting or selected actor supplying orbit geometry.
        actor: CameraActor,
        /// Archive signed shift applied to the scaled X/Z radius; consumers check shift range.
        distance_shift: i8,
        /// Archive angular offset in units of 4096 per turn.
        angle: i16,
        /// Archive height offset in native battle units relative to current focus Y.
        height: i16,
    },
    /// Schedules eye motion around focus from position `0xf8`.
    Spiral {
        /// Archive angular increment in units of 4096 per turn per visual update.
        angular_step: i16,
        /// Archive initial radius in the callback's native scaled units.
        radius: i16,
        /// Archive initial angle in units of 4096 per turn.
        angle: i16,
        /// Archive radius increment in callback units per visual update.
        radius_step: i16,
        /// Archive eye Y increment in native battle units per visual update.
        vertical_step: i16,
        /// Archive duration in visual updates; consumers reject nonpositive values.
        duration: i16,
    },
    /// Yields until the lane's wait counter expires from opcode `0xf4`.
    Wait,
    /// Loads a signed lane wait counter from opcode `0xf5`.
    LoadWait {
        /// Archive signed duration in visual updates; negative values count down through 16-bit wrapping.
        duration: i16,
    },
    /// Restarts when wait is zero and the following byte is `0xc0`, from opcode `0xfe`.
    Restart {
        /// Archive lookahead latch that permits restart on zero wait.
        enabled: bool,
    },
    /// Holds the lane at opcode `0xff` while motion callbacks finish.
    Hold,
    /// Ends the lane pass at an unrecognized or lane-inapplicable byte; the next
    /// update continues after it.
    Stop {
        /// Archive byte retained for diagnostics; no operands are consumed.
        opcode: u8,
    },
}

/// Reads an attachment selector and coordinate offset after actor selection.
fn point<R: Read + Seek>(reader: &mut R, actor: CameraActor) -> Result<CameraPoint> {
    Ok(CameraPoint {
        actor,
        attachment: i8::read_le(reader)?,
        offset: <[i16; 3]>::read_le(reader)?,
    })
}

/// Reads a lane-specific instruction after its opcode byte.
pub(super) fn decode<R: Read + Seek>(
    reader: &mut R,
    opcode: u8,
    lane: &CameraLane,
) -> Result<CameraInstruction> {
    let eye = *lane == CameraLane::Eye;
    Ok(match opcode {
        0xd5 if eye => CameraInstruction::Sound {
            sound: u16::read_le(reader)?,
        },
        0xd6 if eye => CameraInstruction::Flash,
        0xd7 if eye => CameraInstruction::VisualControl {
            index: i8::read_le(reader)?,
            value: i8::read_le(reader)?,
        },
        0xd8 | 0xe3 => {
            let actor = i8::read_le(reader)?;
            let actor = if opcode == 0xd8 {
                CameraActor::Mapped(actor)
            } else {
                CameraActor::Explicit(actor)
            };
            CameraInstruction::Motion {
                point: point(reader, actor)?,
                duration: u8::read_le(reader)?,
                ground_focus: opcode == 0xd8 && !eye,
            }
        }
        0xd9 => CameraInstruction::Published,
        0xda if eye => CameraInstruction::Interpolation { linear: false },
        0xdb => CameraInstruction::Interpolation { linear: eye },
        0xdc if eye => CameraInstruction::Facing { enabled: true },
        0xdc => CameraInstruction::Interpolation { linear: true },
        0xdd => CameraInstruction::FormationPose {
            index: i8::read_le(reader)?,
        },
        0xde => CameraInstruction::SelectEnemy {
            enabled: u8::read_le(reader)? != 0,
        },
        0xdf => CameraInstruction::SelectTargetCenter,
        0xe0 => CameraInstruction::ActorAnchor {
            slot: i8::read_le(reader)?,
            duration: i16::from(i8::read_le(reader)?),
        },
        0xe1 => CameraInstruction::Formation,
        0xe2 => CameraInstruction::FormationMotion {
            duration: i16::from(i8::read_le(reader)?),
        },
        0xe4 | 0xe5 => CameraInstruction::Motion {
            point: point(
                reader,
                if opcode == 0xe4 {
                    CameraActor::Acting
                } else {
                    CameraActor::Selected
                },
            )?,
            duration: u8::read_le(reader)?,
            ground_focus: false,
        },
        0xe6 => CameraInstruction::AbsoluteMotion {
            destination: <[i16; 3]>::read_le(reader)?,
            duration: i16::from(i8::read_le(reader)?),
        },
        0xe7 | 0xe9 if eye => CameraInstruction::Tracking {
            point: point(
                reader,
                if opcode == 0xe7 {
                    CameraActor::Acting
                } else {
                    CameraActor::Selected
                },
            )?,
            duration: i16::from(i8::read_le(reader)?),
        },
        0xe8 | 0xea if !eye => CameraInstruction::Tracking {
            point: point(
                reader,
                if opcode == 0xe8 {
                    CameraActor::Acting
                } else {
                    CameraActor::Selected
                },
            )?,
            duration: i16::from(i8::read_le(reader)?),
        },
        0xeb if eye => {
            let actor = CameraActor::Explicit(i8::read_le(reader)?);
            CameraInstruction::Tracking {
                point: point(reader, actor)?,
                duration: i16::from(i8::read_le(reader)?),
            }
        }
        0xec if !eye => {
            let actor = CameraActor::Explicit(i8::read_le(reader)?);
            CameraInstruction::Tracking {
                point: point(reader, actor)?,
                duration: i16::from(i8::read_le(reader)?),
            }
        }
        0xef if eye => {
            let actor = CameraActor::Explicit(i8::read_le(reader)?);
            CameraInstruction::SetPoint {
                point: point(reader, actor)?,
            }
        }
        0xf0 if !eye => {
            let actor = CameraActor::Explicit(i8::read_le(reader)?);
            CameraInstruction::SetPoint {
                point: point(reader, actor)?,
            }
        }
        0xf0 | 0xf9 if opcode == 0xf0 || !eye => CameraInstruction::SetPoint {
            point: point(reader, CameraActor::Acting)?,
        },
        0xf1 if eye => CameraInstruction::Facing { enabled: false },
        0xf2 | 0xf3 if eye => CameraInstruction::Orbit {
            actor: if opcode == 0xf2 {
                CameraActor::Acting
            } else {
                CameraActor::Selected
            },
            distance_shift: i8::read_le(reader)?,
            angle: i16::read_le(reader)?,
            height: i16::read_le(reader)?,
        },
        0xf4 => CameraInstruction::Wait,
        0xf5 => CameraInstruction::LoadWait {
            duration: i16::from(i8::read_le(reader)?),
        },
        0xf7 if eye => CameraInstruction::SetPoint {
            point: point(reader, CameraActor::Selected)?,
        },
        0xf8 if !eye => CameraInstruction::SetPoint {
            point: point(reader, CameraActor::Selected)?,
        },
        0xf8 => CameraInstruction::Spiral {
            angular_step: i16::read_le(reader)?,
            radius: i16::read_le(reader)?,
            angle: i16::read_le(reader)?,
            radius_step: i16::read_le(reader)?,
            vertical_step: i16::read_le(reader)?,
            duration: i16::read_le(reader)?,
        },
        0xf9 | 0xfa if opcode == 0xf9 || !eye => CameraInstruction::Absolute {
            position: <[i16; 3]>::read_le(reader)?,
        },
        0xfe => {
            let position = reader.stream_position()?;
            let next = u8::read_le(reader)?;
            reader.seek(SeekFrom::Start(position))?;
            CameraInstruction::Restart {
                enabled: next == 0xc0,
            }
        }
        0xff => CameraInstruction::Hold,
        _ => CameraInstruction::Stop { opcode },
    })
}

impl CameraInstruction {
    /// Appends the bytes of the instruction in `lane` to `out`.
    ///
    /// Fails when the lane has no opcode for the instruction, or when an
    /// operand does not fit its byte. [`CameraInstruction::Restart`] with
    /// `enabled` writes `0xfe` and its `0xc0` lookahead byte;
    /// [`CameraInstruction::Stop`] writes its retained byte.
    pub fn encode(&self, lane: &CameraLane, out: &mut Vec<u8>) -> Result<()> {
        let eye = *lane == CameraLane::Eye;
        match self {
            Self::Sound { sound } if eye => {
                out.push(0xd5);
                out.extend_from_slice(&sound.to_le_bytes());
            }
            Self::Flash if eye => out.push(0xd6),
            Self::VisualControl { index, value } if eye => {
                out.extend_from_slice(&[0xd7, *index as u8, *value as u8]);
            }
            Self::Published => out.push(0xd9),
            Self::Interpolation { linear } => out.push(match (eye, linear) {
                (true, false) => 0xda,
                (true, true) | (false, false) => 0xdb,
                (false, true) => 0xdc,
            }),
            Self::Facing { enabled } if eye => out.push(if *enabled { 0xdc } else { 0xf1 }),
            Self::FormationPose { index } => out.extend_from_slice(&[0xdd, *index as u8]),
            Self::SelectEnemy { enabled } => out.extend_from_slice(&[0xde, u8::from(*enabled)]),
            Self::SelectTargetCenter => out.push(0xdf),
            Self::ActorAnchor { slot, duration } => {
                out.extend_from_slice(&[0xe0, *slot as u8, byte(*duration)?]);
            }
            Self::Formation => out.push(0xe1),
            Self::FormationMotion { duration } => out.extend_from_slice(&[0xe2, byte(*duration)?]),
            Self::Motion {
                point,
                duration,
                ground_focus,
            } => {
                match (&point.actor, ground_focus) {
                    (CameraActor::Mapped(actor), _) if *ground_focus == !eye => {
                        out.extend_from_slice(&[0xd8, *actor as u8]);
                    }
                    (CameraActor::Explicit(actor), false) => {
                        out.extend_from_slice(&[0xe3, *actor as u8]);
                    }
                    (CameraActor::Acting, false) => out.push(0xe4),
                    (CameraActor::Selected, false) => out.push(0xe5),
                    _ => bail!("camera motion has no encoding for its actor in this lane"),
                }
                write_point(point, out);
                out.push(*duration);
            }
            Self::AbsoluteMotion {
                destination,
                duration,
            } => {
                out.push(0xe6);
                write_coordinates(destination, out);
                out.push(byte(*duration)?);
            }
            Self::Tracking { point, duration } => {
                match (&point.actor, eye) {
                    (CameraActor::Acting, true) => out.push(0xe7),
                    (CameraActor::Acting, false) => out.push(0xe8),
                    (CameraActor::Selected, true) => out.push(0xe9),
                    (CameraActor::Selected, false) => out.push(0xea),
                    (CameraActor::Explicit(actor), true) => {
                        out.extend_from_slice(&[0xeb, *actor as u8])
                    }
                    (CameraActor::Explicit(actor), false) => {
                        out.extend_from_slice(&[0xec, *actor as u8])
                    }
                    (CameraActor::Mapped(_), _) => {
                        bail!("camera tracking has no mapped actor form")
                    }
                }
                write_point(point, out);
                out.push(byte(*duration)?);
            }
            Self::SetPoint { point } => {
                match (&point.actor, eye) {
                    (CameraActor::Explicit(actor), true) => {
                        out.extend_from_slice(&[0xef, *actor as u8])
                    }
                    (CameraActor::Explicit(actor), false) => {
                        out.extend_from_slice(&[0xf0, *actor as u8])
                    }
                    (CameraActor::Acting, true) => out.push(0xf0),
                    (CameraActor::Acting, false) => out.push(0xf9),
                    (CameraActor::Selected, true) => out.push(0xf7),
                    (CameraActor::Selected, false) => out.push(0xf8),
                    (CameraActor::Mapped(_), _) => bail!("camera set has no mapped actor form"),
                }
                write_point(point, out);
            }
            Self::Absolute { position } => {
                out.push(if eye { 0xf9 } else { 0xfa });
                write_coordinates(position, out);
            }
            Self::Orbit {
                actor,
                distance_shift,
                angle,
                height,
            } if eye => {
                out.push(match actor {
                    CameraActor::Acting => 0xf2,
                    CameraActor::Selected => 0xf3,
                    _ => bail!("camera orbit needs the acting or selected actor"),
                });
                out.push(*distance_shift as u8);
                out.extend_from_slice(&angle.to_le_bytes());
                out.extend_from_slice(&height.to_le_bytes());
            }
            Self::Spiral {
                angular_step,
                radius,
                angle,
                radius_step,
                vertical_step,
                duration,
            } if eye => {
                out.push(0xf8);
                for value in [
                    angular_step,
                    radius,
                    angle,
                    radius_step,
                    vertical_step,
                    duration,
                ] {
                    out.extend_from_slice(&value.to_le_bytes());
                }
            }
            Self::Wait => out.push(0xf4),
            Self::LoadWait { duration } => out.extend_from_slice(&[0xf5, byte(*duration)?]),
            Self::Restart { enabled: true } => out.extend_from_slice(&[0xfe, 0xc0]),
            Self::Hold => out.push(0xff),
            Self::Stop { opcode } => out.push(*opcode),
            _ => bail!("camera instruction {self:?} has no encoding in the {lane:?} lane"),
        }
        Ok(())
    }
}

/// Returns a signed duration as its operand byte, or fails when it is outside `-128..=127`.
fn byte(duration: i16) -> Result<u8> {
    let value = i8::try_from(duration)
        .with_context(|| format!("camera duration {duration} does not fit a byte"))?;
    Ok(value as u8)
}

/// Appends three little-endian coordinates.
fn write_coordinates(values: &[i16; 3], out: &mut Vec<u8>) {
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
}

/// Appends the attachment selector and offset of a point.
fn write_point(point: &CameraPoint, out: &mut Vec<u8>) {
    out.push(point.attachment as u8);
    write_coordinates(&point.offset, out);
}
