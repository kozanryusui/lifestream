//! Writes and reads battle motion clips: a `clips/anim_<n>.motion` text table per motion bank record.
//!
//! ```text
//! motion 1
//! joints 9
//! precision 4
//! frame 0
//! root 0 -120 30
//! joint 0 0 1024 -16
//! ```
//!
//! | Record | Value |
//! | --- | --- |
//! | `motion 1` | Header |
//! | `joints n` | Joints with a rotation in each frame, the root included |
//! | `precision n` | Rotation precision shift, 0 to 12; every angle is a multiple of `1 << n` |
//! | `byte_limit n` | Stop threshold in stream bytes; default: the bytes that the frames use, rounded up |
//! | `payload_length n` | Payload bytes; default: `5 + byte_limit` rounded up to a multiple of 4 |
//! | `mode7 frame joint axis` | The rotation delta of `axis` (`x`, `y`, `z`) uses the long form although a shorter one holds it |
//! | `tail bit...` | Stream bit positions after the last frame that are 1; a neighbouring placeholder clip reads them as its pose |
//! | `placeholder 0xnnnn` | The clip is a four-byte record with this marker and no poses |
//! | `frame n` | Starts frame `n`; frames are numbered from 0 in order |
//! | `root x y z` | Root translation in native model units |
//! | `joint n x y z` | Rotation of joint `n` around X, Y, and Z, in raw angle units with 0x1000 per turn |
//!
//! Angles are the signed values of the game's 16-bit accumulators; they are
//! not reduced to a single turn. The game decodes the root Y translation with
//! the opposite sign; the source keeps the stored sign. The compiler writes
//! zeros after the last frame, apart from the `tail` bits, and the frame count
//! into the first payload word.

use crate::diagnostic::{Code, Diagnostic};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{bail, ensure, Result};
use lifestream_formats::battle::{
    ForcedDelta, MotionEncoding, MotionPayload, MotionPose, PackedMotion,
};
use std::fmt::Write;

/// Header line of the file.
const HEADER: &str = "motion 1";

/// Axis names of `mode7` records, by axis number.
const AXES: [&str; 3] = ["x", "y", "z"];

/// Returns the text of a clip.
///
/// `tail` holds the stream bit positions after the last frame that another
/// record reads and that are 1. Fails when a four-byte record has bytes after
/// its marker, or a packed record does not decode, because the source could
/// not rebuild them.
pub fn render(record: &PackedMotion, tail: &[u32]) -> Result<String> {
    let mut out = format!("{HEADER}\njoints {}\n", record.joint_count);
    if let MotionPayload::Short { bytes, .. } = &record.payload {
        let [low, high, limit_low, limit_high] = bytes;
        ensure!(
            [*limit_low, *limit_high] == [0, 0],
            "the four-byte record has a stop threshold"
        );
        ensure!(
            record.frame_count == 1,
            "the four-byte record has more than one frame"
        );
        let _ = writeln!(
            out,
            "placeholder {:#06x}",
            u16::from_le_bytes([*low, *high])
        );
        return Ok(out);
    }
    let (poses, encoding) = record.analyze()?;
    let _ = writeln!(out, "precision {}", encoding.precision);
    if let Some(limit) = encoding.byte_limit {
        let _ = writeln!(out, "byte_limit {limit}");
    }
    if let Some(length) = encoding.payload_length {
        let _ = writeln!(out, "payload_length {length}");
    }
    if !tail.is_empty() {
        let bits: Vec<String> = tail.iter().map(u32::to_string).collect();
        let _ = writeln!(out, "tail {}", bits.join(" "));
    }
    for delta in &encoding.forced {
        let axis = AXES.get(usize::from(delta.axis)).copied().unwrap_or("x");
        let _ = writeln!(out, "mode7 {} {} {axis}", delta.frame, delta.joint);
    }
    for (frame, pose) in poses.iter().enumerate() {
        let [x, y, z] = pose.root_translation;
        let _ = writeln!(out, "frame {frame}\nroot {x} {y} {z}");
        for (joint, [x, y, z]) in pose.joint_rotations.iter().enumerate() {
            let _ = writeln!(out, "joint {joint} {x} {y} {z}");
        }
    }
    Ok(out)
}

/// Returns three `i16` values of tokens.
fn triple(tokens: &[&str]) -> Option<[i16; 3]> {
    match tokens {
        [x, y, z] => Some([x.parse().ok()?, y.parse().ok()?, z.parse().ok()?]),
        _ => None,
    }
}

/// Records of a clip file.
struct Records {
    /// Joint count, the root included.
    joints: Option<u32>,
    /// Marker of a four-byte record.
    placeholder: Option<u16>,
    /// Encoding choices.
    encoding: MotionEncoding,
    /// Frames in order.
    poses: Vec<MotionPose>,
}

/// Returns the motion record of a clip file and its poses; a placeholder clip has no poses.
pub fn read(source: &SourceFile) -> Result<(PackedMotion, Vec<MotionPose>), CheckedFile> {
    let mut diagnostics = Vec::new();
    let mut records = Records {
        joints: None,
        placeholder: None,
        encoding: MotionEncoding {
            precision: 0,
            byte_limit: None,
            payload_length: None,
            forced: Vec::new(),
            tail: Vec::new(),
        },
        poses: Vec::new(),
    };
    let mut header = false;
    let mut offset = 0;
    for line in source.text.split_inclusive('\n') {
        let span = offset..offset + line.trim_end().len();
        offset += line.len();
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some((kind, rest)) = tokens.split_first() else {
            continue;
        };
        if !header {
            header = true;
            if tokens.join(" ") != HEADER {
                diagnostics.push(Diagnostic::error(
                    Code::Header,
                    span,
                    format!("the file needs the header `{HEADER}`"),
                ));
            }
            continue;
        }
        let pose = records.poses.last_mut();
        let fits = match (*kind, rest, pose) {
            ("joints", [value], _) => value.parse().map(|n| records.joints = Some(n)).is_ok(),
            ("precision", [value], _) => value
                .parse::<u8>()
                .ok()
                .filter(|precision| *precision <= 12)
                .map(|precision| records.encoding.precision = precision)
                .is_some(),
            ("byte_limit", [value], _) => value
                .parse()
                .map(|limit| records.encoding.byte_limit = Some(limit))
                .is_ok(),
            ("payload_length", [value], _) => value
                .parse()
                .map(|length| records.encoding.payload_length = Some(length))
                .is_ok(),
            ("placeholder", [value], _) => value
                .strip_prefix("0x")
                .and_then(|hex| u16::from_str_radix(hex, 16).ok())
                .map(|marker| records.placeholder = Some(marker))
                .is_some(),
            ("tail", bits, _) if !bits.is_empty() => {
                match bits
                    .iter()
                    .map(|bit| bit.parse())
                    .collect::<Result<Vec<u32>, _>>()
                {
                    Ok(bits) => {
                        records.encoding.tail.extend(bits);
                        true
                    }
                    Err(_) => false,
                }
            }
            ("mode7", [frame, joint, axis], _) => {
                match (
                    frame.parse(),
                    joint.parse(),
                    AXES.iter().position(|name| name == axis),
                ) {
                    (Ok(frame), Ok(joint), Some(axis)) => {
                        records.encoding.forced.push(ForcedDelta {
                            frame,
                            joint,
                            axis: axis as u8,
                        });
                        true
                    }
                    _ => false,
                }
            }
            ("frame", [value], _) => match value.parse::<usize>() {
                Ok(frame) if frame == records.poses.len() => {
                    records.poses.push(MotionPose {
                        root_translation: [0; 3],
                        joint_rotations: Vec::new(),
                    });
                    true
                }
                _ => false,
            },
            ("root", values, Some(pose)) => triple(values)
                .map(|values| pose.root_translation = values)
                .is_some(),
            ("joint", [index, values @ ..], Some(pose)) => {
                match (index.parse::<usize>(), triple(values)) {
                    (Ok(index), Some(values)) if index == pose.joint_rotations.len() => {
                        pose.joint_rotations.push(values);
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        if !fits {
            diagnostics.push(Diagnostic::error(
                Code::Syntax,
                span,
                format!("`{}` is not a valid motion record", line.trim_end()),
            ));
        }
    }
    if !diagnostics.is_empty() {
        return Err(CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics,
        });
    }
    let poses = records.poses.clone();
    match build(records) {
        Ok(record) => Ok((record, poses)),
        Err(error) => Err(CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics: vec![Diagnostic::error(
                Code::Represent,
                0..0,
                format!("{error:#}"),
            )],
        }),
    }
}

/// Returns the motion record of the records of a clip file.
fn build(records: Records) -> Result<PackedMotion> {
    let Some(joints) = records.joints else {
        bail!("a clip needs `joints`");
    };
    records.encoding.forced.windows(2).try_for_each(|pair| {
        ensure!(
            pair.first() < pair.get(1),
            "`mode7` records need frame, joint, and axis order"
        );
        Ok(())
    })?;
    ensure!(
        records
            .encoding
            .tail
            .windows(2)
            .all(|pair| pair.first() < pair.get(1)),
        "`tail` bits need ascending order"
    );
    if let Some(marker) = records.placeholder {
        ensure!(records.poses.is_empty(), "a placeholder clip has no frames");
        let [low, high] = marker.to_le_bytes();
        return Ok(PackedMotion {
            joint_count: joints,
            frame_count: 1,
            payload: MotionPayload::Short {
                bytes: [low, high, 0, 0],
                following: Vec::new(),
            },
        });
    }
    for (frame, pose) in records.poses.iter().enumerate() {
        ensure!(
            pose.joint_rotations.len() == joints as usize,
            "frame {frame} has {} joints; `joints` says {joints}",
            pose.joint_rotations.len()
        );
    }
    PackedMotion::encode(&records.poses, &records.encoding)
}
