//! Decodes and encodes compressed terrain blocks shared by MAP and BOT resources.
//!
//! The encoder writes the stock layout: meshes in index order, the first at
//! `0x40`, each later one at `align_up(previous_offset + 4 + previous_size, 4)`,
//! and zero bytes in the alignment gaps and the block tail.

use super::mesh::TerrainMesh;
use crate::common::compression::decompress_lzss;
use crate::common::lzss::compress_lzss;

use anyhow::{anyhow, ensure, Context, Result};
use binrw::BinRead;
use std::io::Cursor;

/// Compressed bytes per terrain block, including its mesh directory and padding.
pub const BLOCK_BYTES: usize = 0xb800;

/// Owns a four-by-four group of decoded meshes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainBlock {
    /// Meshes in row-major order within the block.
    pub meshes: [TerrainMesh; 16],
    /// Low two bits of each mesh offset; their meaning is unknown.
    pub offset_flags: [u8; 16],
}

impl TerrainBlock {
    /// Decodes bounded mesh streams and preserves offset flags.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        ensure!(
            bytes.len() == BLOCK_BYTES,
            "terrain block requires {BLOCK_BYTES} bytes"
        );
        let offsets = <[u32; 16]>::read_le(&mut Cursor::new(bytes))?;
        let offset_flags = offsets.map(|offset| (offset & 3) as u8);
        let mut meshes = Vec::with_capacity(16);
        for (index, offset) in offsets.iter().enumerate() {
            let start = usize::try_from(offset & !3)?;
            ensure!(start >= 64, "mesh {index} points into the block directory");
            let tail = bytes
                .get(start..)
                .with_context(|| format!("mesh {index} offset {start:#x}"))?;
            let length = usize::try_from(u32::read_le(&mut Cursor::new(tail))?)?;
            let extent = length
                .checked_add(4)
                .context("compressed mesh extent overflow")?;
            let stream = tail
                .get(..extent)
                .with_context(|| format!("mesh {index} exceeds its block"))?;
            let decoded = decompress_lzss(stream)
                .with_context(|| format!("mesh {index} LZSS at {start:#x}"))?;
            meshes.push(
                TerrainMesh::decode(&decoded)
                    .with_context(|| format!("mesh {index} at {start:#x}"))?,
            );
        }
        Ok(Self {
            meshes: meshes
                .try_into()
                .map_err(|_| anyhow!("terrain block requires sixteen meshes"))?,
            offset_flags,
        })
    }

    /// Returns the `0xb800` block bytes with LZSS-compressed meshes.
    ///
    /// Fails when a mesh does not encode, when an offset flag is above 3, or
    /// when the meshes do not fit the block.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut bytes = self.encode_unpadded()?;
        ensure!(
            bytes.len() <= BLOCK_BYTES,
            "the compressed meshes need {:#x} bytes; a block holds {BLOCK_BYTES:#x}",
            bytes.len()
        );
        bytes.resize(BLOCK_BYTES, 0);
        Ok(bytes)
    }

    /// Returns the block bytes without the zero tail; their length is the block space in use.
    ///
    /// Fails when a mesh does not encode or when an offset flag is above 3.
    pub fn encode_unpadded(&self) -> Result<Vec<u8>> {
        let mut bytes = vec![0u8; 64];
        for (index, (mesh, flags)) in self.meshes.iter().zip(&self.offset_flags).enumerate() {
            ensure!(*flags <= 3, "mesh {index} offset flags are above 3");
            let offset = u32::try_from(bytes.len())? | u32::from(*flags);
            let slot = bytes
                .get_mut(index * 4..index * 4 + 4)
                .context("mesh offset outside the directory")?;
            slot.copy_from_slice(&offset.to_le_bytes());
            let stream = compress_lzss(&mesh.encode().with_context(|| format!("mesh {index}"))?)?;
            bytes.extend_from_slice(&stream);
            bytes.resize(bytes.len().next_multiple_of(4), 0);
        }
        Ok(bytes)
    }
}
