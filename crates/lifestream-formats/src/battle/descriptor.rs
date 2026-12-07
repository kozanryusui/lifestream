//! Parses split battle model descriptors and their joint forests.
//!
//! The descriptor supplies resource counts and native joint lengths. Callers
//! select actor or stage loading from the resource role; class values remain
//! available for inspection. Parent links and lengths are checked before return.
//!
//! [`DescriptorFile`] is the lossless layer: it keeps every word and writes
//! the descriptor back byte for byte. [`ModelDescriptor`] is the consumer view
//! built from it.

use crate::Parsable;

use anyhow::{bail, ensure, Context, Result};
use binrw::{binrw, BinRead, BinWrite};
use std::io::{Cursor, Read, Seek, SeekFrom};

/// Identifies a joint's parent within a battle model forest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointParent {
    /// Starts a root in model space.
    Root,
    /// Attaches to an earlier zero-based joint in the descriptor.
    Joint {
        /// Parent index supplied by the descriptor, smaller than the child index.
        index: usize,
    },
}

/// Describes a rigid attachment in native model coordinates.
#[derive(Debug, Clone)]
pub struct ModelJoint {
    /// Parent supplied by the descriptor, checked against joint ordering.
    pub parent: JointParent,
    /// Signed native bone length used for child-local Z translation before scale.
    pub length: f32,
    /// Whether the joint loads a corresponding polygon member.
    pub has_geometry: bool,
}

/// Defines resources and joints for a split battle model package.
#[derive(Debug)]
pub struct ModelDescriptor {
    /// Source class marker: 0 actor, 1 stage, 2 party; other values remain available.
    pub class: u32,
    /// Whether the package requests an animation-script member.
    pub has_scripts: bool,
    /// Whether the actor loader builds descriptor joints.
    pub has_actor_parts: bool,
    /// Stage polygon member count supplied by the descriptor.
    pub stage_mesh_count: u32,
    /// Texture member count supplied by the descriptor.
    pub texture_count: u32,
    /// Base motion slot count supplied by the descriptor.
    pub base_motion_count: u32,
    /// Optional geometry member count used by weapon selection.
    pub weapon_count: u32,
    /// Additional motion slots appended after the base slots.
    pub additional_motion_count: u32,
    /// Source words with unresolved or loader-replaced semantics.
    pub reserved: [u32; 4],
    /// Ordered native joint forest supplied by the descriptor.
    pub joints: Vec<ModelJoint>,
}

/// Descriptor with every word, as stored.
///
/// The consumer view is [`ModelDescriptor`].
#[binrw]
#[brw(little)]
#[derive(Debug, Clone)]
pub struct DescriptorFile {
    /// Model class marker: 0 actor, 1 stage, 2 party.
    pub class: u32,
    /// Nonzero loads the actor stream member.
    pub scripts: u32,
    /// Nonzero builds the actor parts from the joint records.
    pub actor_parts: u32,
    /// Joint record count.
    #[br(temp)]
    #[bw(try_calc = u32::try_from(joints.len()))]
    joint_count: u32,
    /// Word without a known reader.
    pub unused_10: u32,
    /// Stage polygon member count.
    pub stage_mesh_count: u32,
    /// Texture member count.
    pub texture_count: u32,
    /// Base motion slot count.
    pub base_motion_count: u32,
    /// Count-like word without a known reader.
    pub unused_20: u32,
    /// Weapon geometry member count.
    pub weapon_count: u32,
    /// Additional motion slot count.
    pub additional_motion_count: u32,
    /// Word without a known reader.
    pub unused_2c: u32,
    /// Word that the loader replaces with the address of the joint records.
    pub joint_address: u32,
    /// Joint records in descriptor order.
    #[br(count = joint_count)]
    pub joints: Vec<JointRecord>,
}

/// Joint record of a [`DescriptorFile`], as stored.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy)]
pub struct JointRecord {
    /// Signed parent index; -1 starts a root.
    pub parent: i32,
    /// Signed native child-local Z length before model scale.
    pub length: f32,
    /// Positive values request polygon geometry.
    pub geometry: i32,
}

/// Byte length of the descriptor header.
const HEADER_BYTES: u64 = 0x34;

impl DescriptorFile {
    /// Returns the bytes of the descriptor.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut cursor = Cursor::new(Vec::new());
        self.write(&mut cursor)?;
        Ok(cursor.into_inner())
    }
}

impl Parsable for DescriptorFile {
    /// Recognizes named descriptors and converted four-letter descriptor members.
    fn is_supported_file_name(filename: &str) -> bool {
        ModelDescriptor::is_supported_file_name(filename)
    }

    /// Reads every word and checks that the joint records end at the end of the input.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let start = reader.stream_position()?;
        let end = reader.seek(SeekFrom::End(0))?;
        let length = end.checked_sub(start).context("descriptor length")?;
        ensure!(
            length >= HEADER_BYTES,
            "descriptor is shorter than its header"
        );
        reader.seek(SeekFrom::Start(start + 0x0c))?;
        let joint_count = u32::read_le(reader)?;
        // Each joint uses 12 bytes, so the input bounds allocation before reading.
        ensure!(
            HEADER_BYTES + u64::from(joint_count) * 12 == length,
            "descriptor joint count {joint_count} does not match {} remaining bytes",
            length - HEADER_BYTES
        );
        reader.seek(SeekFrom::Start(start))?;
        Ok(Self::read(reader)?)
    }
}

impl Parsable for ModelDescriptor {
    /// Recognizes named descriptors and converted four-letter descriptor members.
    fn is_supported_file_name(filename: &str) -> bool {
        let name = filename.to_ascii_lowercase();
        name.ends_with(".d")
            || (name.len() == 4
                && name.bytes().all(|byte| byte.is_ascii_lowercase())
                && name.ends_with("aa"))
    }

    /// Reads resource counts and checks the native joint forest.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let file = DescriptorFile::from_reader(reader)?;
        let mut joints = Vec::with_capacity(file.joints.len());
        for (index, record) in file.joints.iter().enumerate() {
            ensure!(
                record.length.is_finite(),
                "joint {index} has a nonfinite length"
            );
            let parent = if record.parent == -1 {
                JointParent::Root
            } else {
                let parent = usize::try_from(record.parent).with_context(|| {
                    format!("joint {index} has invalid parent {}", record.parent)
                })?;
                if parent >= index {
                    bail!("joint {index} parent {parent} does not precede its child");
                }
                JointParent::Joint { index: parent }
            };
            joints.push(ModelJoint {
                parent,
                length: record.length,
                has_geometry: record.geometry > 0,
            });
        }
        Ok(Self {
            class: file.class,
            has_scripts: file.scripts != 0,
            has_actor_parts: file.actor_parts != 0,
            stage_mesh_count: file.stage_mesh_count,
            texture_count: file.texture_count,
            base_motion_count: file.base_motion_count,
            weapon_count: file.weapon_count,
            additional_motion_count: file.additional_motion_count,
            reserved: [
                file.unused_10,
                file.unused_20,
                file.unused_2c,
                file.joint_address,
            ],
            joints,
        })
    }
}
