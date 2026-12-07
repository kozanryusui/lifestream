//! Reads displacement vectors paired with loose battle geometry.
//!
//! The caller selects this resource role and supplies the owning mesh's vertex
//! count. The reader preserves native axes and requires a vector for each vertex.

use anyhow::{ensure, Result};
use binrw::BinRead;
use std::io::{Read, Seek, SeekFrom};

/// Supplies displacement vectors for corresponding LMD vertices.
#[derive(Debug)]
pub struct LmdDisplacement {
    /// Source XYZ offsets in native model units, in the owning mesh's vertex order.
    pub vertices: Vec<[i16; 3]>,
}

/// Reads a displacement vector and its unused source slot.
#[derive(BinRead)]
#[br(little)]
struct Displacement {
    /// Source XYZ offset in native model units.
    vector: [i16; 3],
    /// Source padding ignored by displacement consumers.
    _padding: i16,
}

impl LmdDisplacement {
    /// Returns the bytes of the vectors, each followed by its zero slot.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.vertices
            .iter()
            .flat_map(|[x, y, z]| [*x, *y, *z, 0])
            .flat_map(i16::to_le_bytes)
            .collect()
    }

    /// Reads headerless vectors matching the caller's geometry vertex count.
    ///
    /// `R` is positioned at the first vector. The remaining resource must contain
    /// exactly eight bytes per vertex. Resource names do not establish this role.
    pub fn from_reader<R: Read + Seek>(reader: &mut R, vertex_count: usize) -> Result<Self> {
        let start = reader.stream_position()?;
        let end = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(start))?;
        let bytes = end.saturating_sub(start);
        ensure!(
            end >= start && bytes % 8 == 0 && bytes / 8 == u64::try_from(vertex_count)?,
            "LMD displacement count differs from geometry"
        );
        let mut vertices = Vec::new();
        vertices.try_reserve_exact(vertex_count)?;
        for _ in 0..vertex_count {
            vertices.push(Displacement::read_le(reader)?.vector);
        }
        Ok(Self { vertices })
    }
}
