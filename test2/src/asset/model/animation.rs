//! Writes and reads field animations: a `<clip>.anim` text table per clip.
//!
//! ```text
//! anim 1
//! joints 21
//! frame 0
//! root 0.0 -90.0 0.0 0.0 -13.2 0.0
//! joint 0 12.5 0.0 0.0
//! ```
//!
//! | Record | Value |
//! | --- | --- |
//! | `anim 1` | Header |
//! | `joints n` | Articulated joints with a rotation in each frame; the root is not counted |
//! | `rotation_order a b c` | Euler application order as axis IDs; default `1 0 2` (Y, X, Z) |
//! | `frame n` | Starts frame `n`; frames are numbered from 0 in order |
//! | `root rx ry rz tx ty tz` | Root rotation in degrees and translation in model units |
//! | `joint n rx ry rz` | Rotation of joint `n` in degrees, joints 0 to `joints - 1` in order |
//!
//! Numbers use the shortest decimal form that reads back to the same 32-bit
//! float. A NaN is written as `nan:` with its raw bits in hexadecimal, such
//! as `nan:ffffffff`, so that its payload survives. The two frame addresses
//! that the exporter saved compile to 0; the game replaces them at load.

use crate::diagnostic::{Code, Diagnostic};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{ensure, Result};
use lifestream_formats::common::geometry::{RotationF32, VectorF32};
use lifestream_formats::{AnimationFile, AnimationFrame};
use std::fmt::Write;

/// Header line of the file.
const HEADER: &str = "anim 1";

/// Euler order of every field animation.
const DEFAULT_ORDER: [u8; 3] = [1, 0, 2];

/// Byte offset of the saved frame addresses in the header.
pub const FRAME_ADDRESSES: usize = 0x10;

/// Returns the text of a float, with NaNs as their raw bits.
pub fn float_text(value: f32) -> String {
    match value.is_nan() {
        true => format!("nan:{:08x}", value.to_bits()),
        false => format!("{value:?}"),
    }
}

/// Returns the float of a text that [`float_text`] writes.
pub fn parse_float(text: &str) -> Option<f32> {
    match text.strip_prefix("nan:") {
        Some(bits) => u32::from_str_radix(bits, 16)
            .ok()
            .map(f32::from_bits)
            .filter(|value| value.is_nan()),
        None => text.parse::<f32>().ok().filter(|value| !value.is_nan()),
    }
}

/// Returns the text of an animation.
///
/// Fails when a header word does not follow the field rules.
pub fn render(file: &AnimationFile) -> Result<String> {
    ensure!(file.version == 1, "the animation version is not 1");
    ensure!(file.cache == [0; 3], "the animation cache words are not 0");
    let mut out = format!("{HEADER}\njoints {}\n", file.joint_count);
    if file.rotation_order != DEFAULT_ORDER {
        let [a, b, c] = file.rotation_order;
        let _ = writeln!(out, "rotation_order {a} {b} {c}");
    }
    for (index, frame) in file.frames.iter().enumerate() {
        let r = &frame.root_joint_rotation;
        let t = &frame.root_joint_translation;
        let _ = writeln!(out, "frame {index}");
        let _ = writeln!(
            out,
            "root {} {} {} {} {} {}",
            float_text(r.a),
            float_text(r.b),
            float_text(r.c),
            float_text(t.x),
            float_text(t.y),
            float_text(t.z)
        );
        for (joint, rotation) in frame.joint_rotations.iter().enumerate() {
            let _ = writeln!(
                out,
                "joint {joint} {} {} {}",
                float_text(rotation.a),
                float_text(rotation.b),
                float_text(rotation.c)
            );
        }
    }
    Ok(out)
}

/// Returns the floats of tokens, or `None` when a token is no float.
fn floats<const N: usize>(tokens: &[&str]) -> Option<[f32; N]> {
    let values: Vec<f32> = tokens
        .iter()
        .map(|token| parse_float(token))
        .collect::<Option<Vec<_>>>()?;
    values.try_into().ok()
}

/// Returns the animation of a `.anim` file.
pub fn read(source: &SourceFile) -> Result<AnimationFile, CheckedFile> {
    let mut diagnostics = Vec::new();
    let mut joint_count: Option<u32> = None;
    let mut rotation_order = DEFAULT_ORDER;
    let mut frames: Vec<AnimationFrame> = Vec::new();
    let mut header = false;
    let mut offset = 0;
    for line in source.text.split_inclusive('\n') {
        let span = offset..offset + line.trim_end().len();
        offset += line.len();
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some((kind, rest)) = tokens.split_first() else {
            continue;
        };
        let mut error = |message: String| {
            diagnostics.push(Diagnostic::error(Code::Syntax, span.clone(), message));
        };
        if !header {
            header = true;
            if tokens.join(" ") != HEADER {
                error(format!("the file needs the header `{HEADER}`"));
            }
            continue;
        }
        match (*kind, rest) {
            ("joints", [count]) if frames.is_empty() && joint_count.is_none() => {
                match count.parse() {
                    Ok(count) => joint_count = Some(count),
                    Err(_) => error(format!("`joints {count}` needs a count")),
                }
            }
            ("rotation_order", [a, b, c]) if frames.is_empty() => {
                match (a.parse(), b.parse(), c.parse()) {
                    (Ok(a), Ok(b), Ok(c)) => rotation_order = [a, b, c],
                    _ => error("`rotation_order` needs three axis IDs".to_string()),
                }
            }
            ("frame", [number]) => {
                if number.parse::<usize>().ok() != Some(frames.len()) {
                    error(format!("frame {number} needs the number {}", frames.len()));
                }
                if let Some(last) = frames.last() {
                    let expected = joint_count.unwrap_or(0) as usize;
                    if last.joint_rotations.len() != expected {
                        error(format!(
                            "frame {} has {} joints instead of {expected}",
                            frames.len() - 1,
                            last.joint_rotations.len()
                        ));
                    }
                }
                frames.push(AnimationFrame {
                    root_joint_rotation: RotationF32 {
                        a: 0.0,
                        b: 0.0,
                        c: 0.0,
                    },
                    root_joint_translation: VectorF32 {
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    },
                    joint_rotations: Vec::new(),
                });
            }
            ("root", values) => match (frames.last_mut(), floats::<6>(values)) {
                (Some(frame), Some([a, b, c, x, y, z])) => {
                    frame.root_joint_rotation = RotationF32 { a, b, c };
                    frame.root_joint_translation = VectorF32 { x, y, z };
                }
                _ => error("`root` needs six numbers inside a frame".to_string()),
            },
            ("joint", [number, values @ ..]) => match (frames.last_mut(), floats::<3>(values)) {
                (Some(frame), Some([a, b, c]))
                    if number.parse::<usize>().ok() == Some(frame.joint_rotations.len()) =>
                {
                    frame.joint_rotations.push(RotationF32 { a, b, c });
                }
                _ => error(
                    "`joint n` needs the next joint number and three numbers inside a frame"
                        .to_string(),
                ),
            },
            _ => error(format!("unknown record `{kind}`")),
        }
    }
    let joint_count = joint_count.unwrap_or(0);
    if let Some(last) = frames.last() {
        if last.joint_rotations.len() != joint_count as usize {
            diagnostics.push(Diagnostic::error(
                Code::Syntax,
                0..0,
                format!(
                    "the last frame has {} joints instead of {joint_count}",
                    last.joint_rotations.len()
                ),
            ));
        }
    }
    match diagnostics.is_empty() {
        true => Ok(AnimationFile {
            version: 1,
            joint_count,
            rotation_order,
            stored_addresses: [0; 2],
            cache: [0; 3],
            frames,
        }),
        false => Err(CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics,
        }),
    }
}
