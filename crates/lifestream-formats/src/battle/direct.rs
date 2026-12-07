//! Parses the joint meshes of direct enemy containers.
//!
//! A direct `ENEMYnnn.DAT` container starts with a section count and that many
//! section offsets; the last section ends at the end of the file. Section 0 is
//! a joint table whose records point to embedded LMD meshes. The other
//! sections (actor stream, motions and the embedded texture) stay unparsed,
//! because their split counterparts supply the same data.
//!
//! The meshes keep native joint-local coordinates. Callers pose them with the
//! actor's joint transforms.
//!
//! # Section 0 layout
//!
//! | Offset | Field |
//! | --- | --- |
//! | `+0x00` | `u32` joint count |
//! | `+0x04` | Eight unread bytes |
//! | `+0x0c` | Joint records of eight bytes: `u16` parent plus one, `i16` bone length, `u32` section-relative mesh offset (zero: no mesh) |
//!
//! Each embedded mesh ends at the next mesh in offset order or at the section end.

use super::lmd::{read_mesh, LmdMesh};
use crate::Parsable;

use anyhow::{ensure, Context, Result};
use binrw::BinRead;
use std::io::{Cursor, Read, Seek};

/// Maximum section count accepted from a direct container header.
const MAX_SECTIONS: u32 = 256;

/// Maximum joint count accepted from a direct joint table.
const MAX_JOINTS: u32 = 256;

/// Supplies the joint meshes of a direct enemy container.
#[derive(Debug)]
pub struct DirectEnemy {
    /// Joint meshes in joint order; absent entries are joints without geometry.
    ///
    /// Joint `j` is the actor's model point `j + 1`.
    pub joints: Vec<Option<LmdMesh>>,
}

/// Reads a joint record of the direct joint table.
#[derive(BinRead)]
#[br(little)]
struct JointRecord {
    /// Source parent index plus one; zero is a root.
    _parent: u16,
    /// Source signed bone length in native units.
    _length: i16,
    /// Section-relative offset of the embedded mesh; zero means no mesh.
    mesh: u32,
}

impl Parsable for DirectEnemy {
    /// Recognizes `enemyNNN.dat` names.
    fn is_supported_file_name(filename: &str) -> bool {
        let name = filename.to_ascii_lowercase();
        name.strip_prefix("enemy")
            .and_then(|rest| rest.strip_suffix(".dat"))
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
    }

    /// Reads the section table and the meshes of the section 0 joint table.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        let mut cursor = Cursor::new(bytes.as_slice());
        let count = u32::read_le(&mut cursor)?;
        ensure!(
            (1..=MAX_SECTIONS).contains(&count),
            "direct container section count is invalid"
        );
        let mut offsets = Vec::new();
        for _ in 0..count {
            offsets.push(usize::try_from(u32::read_le(&mut cursor)?)?);
        }
        let start = *offsets
            .first()
            .context("direct container has no sections")?;
        let end = offsets.get(1).copied().unwrap_or(bytes.len());
        ensure!(
            start <= end && end <= bytes.len(),
            "direct joint section exceeds the container"
        );
        let section = bytes
            .get(start..end)
            .context("direct joint section is out of range")?;
        let mut cursor = Cursor::new(section);
        let joint_count = u32::read_le(&mut cursor)?;
        ensure!(
            (1..=MAX_JOINTS).contains(&joint_count),
            "direct joint count is invalid"
        );
        cursor.set_position(0x0c);
        let mut records = Vec::new();
        for _ in 0..joint_count {
            records.push(JointRecord::read(&mut cursor)?);
        }
        // Each mesh ends at the next mesh offset or at the section end.
        let mut bounds: Vec<usize> = records
            .iter()
            .filter(|record| record.mesh != 0)
            .map(|record| usize::try_from(record.mesh))
            .collect::<Result<_, _>>()?;
        bounds.push(section.len());
        bounds.sort_unstable();
        bounds.dedup();
        let mut joints = Vec::new();
        for record in &records {
            if record.mesh == 0 {
                joints.push(None);
                continue;
            }
            let offset = usize::try_from(record.mesh)?;
            let next = bounds
                .iter()
                .find(|bound| **bound > offset)
                .copied()
                .context("direct joint mesh has no end")?;
            let data = section
                .get(offset..next)
                .context("direct joint mesh is out of range")?;
            joints.push(Some(read_mesh(&mut Cursor::new(data))?));
        }
        Ok(Self { joints })
    }
}
