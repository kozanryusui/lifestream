//! FF7 field model animation (".a") format.
//!
//! This module parses the binary animation files used by field models. Each
//! `.a` file contains a sequence of frames. Every frame has:
//!
//! - a rotation and translation for the implicit root joint (the whole model)
//! - one rotation per articulated joint
//!
//! Rotations are stored as Euler angles in degrees along three axes, with a
//! per-file rotation application order specified by [`A::rotation_order`].
//! Translations are stored as simple XYZ vectors.
//!
//! [`AnimationFile`] is the lossless layer: it keeps every header word and
//! writes the file back byte for byte, NaN payloads included. [`A`] is the
//! consumer view built from it.
use crate::common::geometry::{RotationF32, VectorF32};
use crate::Parsable;
use anyhow::Result;
use binrw::{binrw, BinRead, BinWrite};
use log::trace;
use std::io::Cursor;

/// Representation of an FF7 field animation file (`.a`).
pub struct A {
    /// Rotation application order for Euler angles encoded in frames.
    ///
    /// The three bytes are indices for the axes in order of application
    /// (e.g., `[0, 1, 2]` means apply X then Y then Z).
    pub rotation_order: [u8; 3],
    /// Number of articulated joints the animation provides rotations for.
    ///
    /// The `root` joint is implicit and not counted here. Each frame contains
    /// exactly `joint_count` joint rotations in model order.
    pub joint_count: u32,
    /// Sequential frames comprising the animation clip.
    pub frames: Vec<AnimationFrame>,
}

/// Animation file with every header word, as stored.
#[binrw]
#[derive(Debug)]
pub struct AnimationFile {
    /// Format version; the PC loader accepts only 1.
    pub version: u32,
    #[br(temp)]
    #[bw(try_calc = u32::try_from(frames.len()))]
    frame_count: u32,
    /// Number of articulated joints with a rotation in each frame; the root is not counted.
    pub joint_count: u32,
    /// Euler application order as three axis IDs; every field file stores `[1, 0, 2]`.
    pub rotation_order: [u8; 3],
    /// Zero padding after the rotation order.
    #[br(temp, assert(padding == 0, "animation header padding is not zero"))]
    #[bw(calc = 0u8)]
    padding: u8,
    /// Memory addresses of the frame payload and the frame pointer pairs that
    /// the exporter saved. The loader replaces them; their values have no effect.
    pub stored_addresses: [u32; 2],
    /// Matrix cache gate and two cache pointers. The loader clears them;
    /// every field file stores zeros.
    pub cache: [u32; 3],
    /// Frames, each with `joint_count` joint rotations.
    #[br(count = frame_count, args { inner: binrw::args! { joint_count } })]
    #[bw(assert(frames.iter().all(|frame| frame.joint_rotations.len() == *joint_count as usize), "a frame has another joint count than the header"))]
    pub frames: Vec<AnimationFrame>,
}

impl AnimationFile {
    /// Returns the bytes of the animation file.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut cursor = Cursor::new(Vec::new());
        self.write_le(&mut cursor)?;
        Ok(cursor.into_inner())
    }
}

impl Parsable for AnimationFile {
    /// Returns true for `"a"` file extension (case-insensitive).
    fn is_supported_file_extension(ext: &str) -> bool {
        ext.eq_ignore_ascii_case("a")
    }

    /// Reads an `.a` animation file with every header word.
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        Ok(Self::read_le(reader)?)
    }
}

#[derive(BinRead, BinWrite, Debug, Clone)]
#[br(import {joint_count: u32}) ]
/// A single animation frame with root and joint transforms.
pub struct AnimationFrame {
    /// Euler rotation (degrees) for the implicit root joint (whole model).
    pub root_joint_rotation: RotationF32,
    /// Translation for the implicit root joint (whole model), in file space.
    pub root_joint_translation: VectorF32,
    /// Per-joint Euler rotations (degrees), one for each articulated joint.
    #[br(count = joint_count)]
    pub joint_rotations: Vec<RotationF32>,
}

impl Parsable for A {
    /// Returns true for `"a"` file extension (case-insensitive).
    fn is_supported_file_extension(ext: &str) -> bool {
        ext.eq_ignore_ascii_case("a")
    }

    /// Parses an `.a` animation file from raw bytes.
    ///
    /// This function reads the binary header (version, frame count, joint
    /// count, and rotation order) and then decodes `frame_count` frames. The
    /// rotation order and coordinates remain in their serialized form.
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        let file = AnimationFile::read_le(reader)?;
        trace!("{:?}", file.version);
        Ok(Self {
            rotation_order: file.rotation_order,
            joint_count: file.joint_count,
            frames: file.frames,
        })
    }
}
