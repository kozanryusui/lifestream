//! Reads and writes direct battle packages without loss: `ENEMYnnn.DAT` and `STAGEnn.DAT`.
//!
//! A direct package starts with a section count and that many section
//! offsets from the file start. The sections follow the offset table without
//! gaps, and the last section ends at the end of the file. An offset's high
//! bit selects a render-request mode for a stage mesh; no stock package sets
//! it. [`DirectFile`] keeps the sections as bytes; [`DirectJoints`] reads and
//! writes the joint table, and [`crate::TimFile`] the embedded texture.
//!
//! | Package | Section 0 | Sections `1..count-1` | Last section |
//! | --- | --- | --- | --- |
//! | Enemy | Joint table with LMD meshes | Actor stream, then packed motion payloads without record headers | TIM |
//! | Stage | Stage record | LMD meshes | TIM |

use super::lmd::{read_mesh, LmdMesh};
use crate::Parsable;

use anyhow::{ensure, Context, Result};
use binrw::BinRead;
use std::io::{Cursor, Read, Seek};

/// Maximum section count accepted from a direct package header.
const MAX_SECTIONS: u32 = 256;

/// Offset bit that selects the render-request mode of a stage mesh.
const MODE_BIT: u32 = 0x8000_0000;

/// Direct package with its sections as stored.
#[derive(Debug, Clone)]
pub struct DirectFile {
    /// Section bytes in package order.
    pub sections: Vec<Vec<u8>>,
    /// Render-request mode bit of each section offset.
    pub modes: Vec<bool>,
}

impl DirectFile {
    /// Returns the bytes of the package: the section count, the derived offsets, and the sections.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        ensure!(
            self.modes.len() == self.sections.len(),
            "a direct package needs a mode bit per section"
        );
        let mut out = Vec::new();
        out.extend_from_slice(&u32::try_from(self.sections.len())?.to_le_bytes());
        let mut offset = 4 + 4 * self.sections.len();
        for (section, mode) in self.sections.iter().zip(&self.modes) {
            let word = u32::try_from(offset)? | if *mode { MODE_BIT } else { 0 };
            out.extend_from_slice(&word.to_le_bytes());
            offset += section.len();
        }
        for section in &self.sections {
            out.extend_from_slice(section);
        }
        Ok(out)
    }
}

impl Parsable for DirectFile {
    /// Recognizes `enemyNNN.dat` and `stageNN.dat` names.
    fn is_supported_file_name(filename: &str) -> bool {
        let name = filename.to_ascii_lowercase();
        ["enemy", "stage"].iter().any(|prefix| {
            name.strip_prefix(prefix)
                .and_then(|rest| rest.strip_suffix(".dat"))
                .is_some_and(|digits| {
                    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
                })
        })
    }

    /// Reads the section table and checks that the sections follow it without gaps.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        let mut cursor = Cursor::new(bytes.as_slice());
        let count = u32::read_le(&mut cursor)?;
        ensure!(
            (1..=MAX_SECTIONS).contains(&count),
            "direct package section count is invalid"
        );
        let count = usize::try_from(count)?;
        let mut offsets = Vec::with_capacity(count);
        let mut modes = Vec::with_capacity(count);
        for _ in 0..count {
            let word = u32::read_le(&mut cursor)?;
            offsets.push(usize::try_from(word & !MODE_BIT)?);
            modes.push(word & MODE_BIT != 0);
        }
        ensure!(
            offsets.first() == Some(&(4 + 4 * count)),
            "the first direct section does not follow the offset table"
        );
        let mut sections = Vec::with_capacity(count);
        for (index, start) in offsets.iter().enumerate() {
            let end = offsets.get(index + 1).copied().unwrap_or(bytes.len());
            let section = bytes
                .get(*start..end)
                .with_context(|| format!("direct section {index} is out of order or range"))?;
            sections.push(section.to_vec());
        }
        Ok(Self { sections, modes })
    }
}

/// Joint of a direct enemy joint table.
#[derive(Debug)]
pub struct DirectJoint {
    /// Parent joint index; `None` for a root.
    pub parent: Option<u16>,
    /// Signed bone length in native model units.
    pub length: i16,
    /// Embedded mesh; `None` for a joint without geometry.
    pub mesh: Option<LmdMesh>,
}

/// Joint table of a direct enemy package, section 0.
///
/// The table holds a joint count, eight zero bytes, eight-byte joint
/// records, and the meshes in joint order after the records.
#[derive(Debug)]
pub struct DirectJoints {
    /// Joints in table order.
    pub joints: Vec<DirectJoint>,
}

impl DirectJoints {
    /// Reads a joint table section.
    pub fn from_section(section: &[u8]) -> Result<Self> {
        let mut cursor = Cursor::new(section);
        let count = u32::read_le(&mut cursor)?;
        let count = usize::try_from(count)?;
        ensure!(
            12 + 8 * count <= section.len(),
            "the direct joint records exceed the section"
        );
        cursor.set_position(12);
        let mut records = Vec::with_capacity(count);
        for _ in 0..count {
            let parent = u16::read_le(&mut cursor)?;
            let length = i16::read_le(&mut cursor)?;
            let mesh = usize::try_from(u32::read_le(&mut cursor)?)?;
            records.push((parent, length, mesh));
        }
        // Each mesh ends at the next mesh offset or at the section end.
        let mut bounds: Vec<usize> = records
            .iter()
            .filter(|(_, _, mesh)| *mesh != 0)
            .map(|(_, _, mesh)| *mesh)
            .collect();
        bounds.push(section.len());
        bounds.sort_unstable();
        bounds.dedup();
        let mut joints = Vec::with_capacity(count);
        for (parent, length, offset) in records {
            let mesh = match offset {
                0 => None,
                _ => {
                    let next = bounds
                        .iter()
                        .find(|bound| **bound > offset)
                        .copied()
                        .context("direct joint mesh has no end")?;
                    let data = section
                        .get(offset..next)
                        .context("direct joint mesh is out of range")?;
                    Some(read_mesh(&mut Cursor::new(data))?)
                }
            };
            joints.push(DirectJoint {
                parent: parent.checked_sub(1),
                length,
                mesh,
            });
        }
        Ok(Self { joints })
    }

    /// Returns the section bytes, with the meshes in joint order after the records.
    pub fn to_section(&self) -> Result<Vec<u8>> {
        let mut meshes = Vec::new();
        let mut records = Vec::new();
        let mut offset = 12 + 8 * self.joints.len();
        for joint in &self.joints {
            let parent = match joint.parent {
                Some(parent) => parent
                    .checked_add(1)
                    .context("direct joint parent overflow")?,
                None => 0,
            };
            records.extend_from_slice(&parent.to_le_bytes());
            records.extend_from_slice(&joint.length.to_le_bytes());
            let start = match &joint.mesh {
                Some(mesh) => {
                    let bytes = mesh.to_bytes()?;
                    let start = offset;
                    offset += bytes.len();
                    meshes.extend_from_slice(&bytes);
                    u32::try_from(start)?
                }
                None => 0,
            };
            records.extend_from_slice(&start.to_le_bytes());
        }
        let mut out = Vec::with_capacity(offset);
        out.extend_from_slice(&u32::try_from(self.joints.len())?.to_le_bytes());
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(&records);
        out.extend_from_slice(&meshes);
        Ok(out)
    }
}
