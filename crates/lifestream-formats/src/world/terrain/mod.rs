//! Parses MAP terrain catalogs and BOT initial-loading packets.
//!
//! Both resources own decoded native geometry. World family selection, block
//! replacement, spatial remapping, and residency are caller responsibilities.
//! The [`stage`] and [`permission`] tables that only the executable holds
//! give the replacement blocks of each story stage and the terrain types that
//! each travel mode accepts.

pub mod attributes;
mod block;
pub mod mesh;
pub mod permission;
pub mod stage;

pub use block::{TerrainBlock, BLOCK_BYTES};

use crate::world::read::resource_bytes;
use crate::Parsable;

use anyhow::{anyhow, ensure, Context, Result};
use std::io::{Read, Seek};

/// Owns the terrain blocks available to a world resource family.
#[derive(Debug)]
pub struct WorldTerrainMap {
    /// Blocks in resource order, including story replacement blocks.
    pub blocks: Vec<TerrainBlock>,
}

/// Owns initial neighborhoods without assigning runtime world coordinates.
#[derive(Debug)]
pub struct WorldTerrainBootstrap {
    /// Packets containing four blocks in row-major order.
    pub packets: Vec<[TerrainBlock; 4]>,
}

impl WorldTerrainMap {
    /// Returns the MAP bytes: the encoded blocks in order.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(self.blocks.len() * BLOCK_BYTES);
        for (index, block) in self.blocks.iter().enumerate() {
            bytes.extend(
                block
                    .encode()
                    .with_context(|| format!("MAP block {index}"))?,
            );
        }
        Ok(bytes)
    }
}

impl WorldTerrainBootstrap {
    /// Returns the BOT bytes: the encoded packets in order.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(self.packets.len() * 4 * BLOCK_BYTES);
        for (packet, blocks) in self.packets.iter().enumerate() {
            for (index, block) in blocks.iter().enumerate() {
                bytes.extend(
                    block
                        .encode()
                        .with_context(|| format!("BOT packet {packet}, block {index}"))?,
                );
            }
        }
        Ok(bytes)
    }
}

impl Parsable for WorldTerrainMap {
    /// Recognizes terrain catalog resources by extension.
    fn is_supported_file_extension(extension: &str) -> bool {
        extension.eq_ignore_ascii_case("map")
    }

    /// Requires whole blocks and validates every compressed mesh.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let bytes = resource_bytes(reader)?;
        ensure!(
            !bytes.is_empty() && bytes.len() % BLOCK_BYTES == 0,
            "MAP length must contain whole terrain blocks"
        );
        let blocks = bytes
            .chunks_exact(BLOCK_BYTES)
            .enumerate()
            .map(|(index, bytes)| {
                TerrainBlock::decode(bytes).with_context(|| format!("MAP block {index}"))
            })
            .collect::<Result<_>>()?;
        Ok(Self { blocks })
    }
}

impl Parsable for WorldTerrainBootstrap {
    /// Recognizes initial terrain packet resources by extension.
    fn is_supported_file_extension(extension: &str) -> bool {
        extension.eq_ignore_ascii_case("bot")
    }

    /// Requires whole four-block packets and validates every compressed mesh.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let bytes = resource_bytes(reader)?;
        let packet_bytes = 4 * BLOCK_BYTES;
        ensure!(
            !bytes.is_empty() && bytes.len() % packet_bytes == 0,
            "BOT length must contain whole four-block packets"
        );
        let mut packets = Vec::with_capacity(bytes.len() / packet_bytes);
        for (packet, bytes) in bytes.chunks_exact(packet_bytes).enumerate() {
            let blocks = bytes
                .chunks_exact(BLOCK_BYTES)
                .enumerate()
                .map(|(index, bytes)| {
                    TerrainBlock::decode(bytes)
                        .with_context(|| format!("BOT packet {packet}, block {index}"))
                })
                .collect::<Result<Vec<_>>>()?;
            packets.push(
                blocks
                    .try_into()
                    .map_err(|_| anyhow!("BOT packet requires four blocks"))?,
            );
        }
        Ok(Self { packets })
    }
}
