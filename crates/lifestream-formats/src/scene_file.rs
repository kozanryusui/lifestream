//! Lossless layer of the `scene.bin` battle archive.
//!
//! [`SceneFile`] holds the 256 decompressed collections as typed
//! [`CollectionRecord`]s. Every field keeps its stored value, so a record
//! writes back to identical bytes. [`SceneFile::to_bytes`] packs the
//! collections canonically and [`SceneFile::block_lookup`] derives the 64-byte
//! block table of `KERNEL.BIN` for that packing.
//!
//! # Packing
//!
//! A block has `0x2000` bytes. Its first 16 `u32` words hold the offsets of
//! its gzip members in units of four bytes, followed by `0xFFFFFFFF` words.
//! Members start at byte 64 and at four-byte boundaries; `0xFF` fills the
//! alignment gaps and the rest of the block. The packer keeps the collection
//! order and starts a new block when the next member does not fit or the
//! block already has 16 members.

use crate::common::compression::{compress_gzip, decompress_gzip};
use crate::common::geometry::VectorI16;
use crate::kernel::kernel1::AttackRecord;
use crate::Parsable;

use anyhow::{bail, ensure, Context, Result};
use binrw::{BinRead, BinWrite};
use std::io::{Cursor, Read, Seek};

/// Size of a block in bytes.
pub const BLOCK_SIZE: usize = 0x2000;

/// Size of a decompressed collection in bytes.
pub const COLLECTION_SIZE: usize = 0x1E80;

/// Most members of a block: the directory has 16 words.
pub const MEMBERS_PER_BLOCK: usize = 16;

/// Number of entries of the kernel block lookup table.
pub const LOOKUP_ENTRIES: usize = 64;

/// Size of the block directory in bytes.
const DIRECTORY_SIZE: usize = 4 * MEMBERS_PER_BLOCK;

/// Decompressed collections of `scene.bin`.
#[derive(Debug)]
pub struct SceneFile {
    /// Collections in native index order.
    pub collections: Vec<CollectionRecord>,
}

/// Decompressed battle collection with every byte, as stored.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct CollectionRecord {
    /// Enemy IDs of the three enemy records; `0xFFFF` marks an absent record.
    pub enemy_ids: [u16; 3],
    /// Fixed word after the enemy IDs; `0xFFFF` in every stock collection.
    pub unused_6: u16,
    /// Setup records of the four formations.
    pub setups: [SetupRecord; 4],
    /// Camera sets of the four formations.
    pub cameras: [CameraSet; 4],
    /// Six actor slots of each of the four formations.
    pub formations: [[ActorSlot; 6]; 4],
    /// Enemy records matched by [`CollectionRecord::enemy_ids`].
    pub enemies: [EnemyRecord; 3],
    /// Local attack records.
    pub attacks: [AttackRecord; 32],
    /// Native attack IDs of the local attack records; `0xFFFF` marks a vacant slot.
    pub attack_ids: [u16; 32],
    /// Attack names in battle text, 32 bytes each, `0xFF`-terminated and filled.
    pub attack_names: [[u8; 32]; 32],
    /// Formation AI arena, root table included.
    pub formation_ai: [u8; 512],
    /// Enemy AI arena, root table included.
    pub enemy_ai: [u8; 4096],
}

/// Setup record of a formation.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct SetupRecord {
    /// Battle stage ID; `0xFFFF` in unused setups.
    pub stage: u16,
    /// Next formation ID of a battle chain, or `0xFFFF`.
    pub next_formation: u16,
    /// Initial escape counter.
    pub escape_counter: u16,
    /// Unused word; `0xFFFF` in every stock setup.
    pub unused_6: u16,
    /// Possible next formation IDs in the Battle Square, or `0xFFFF`.
    pub arena_next_formations: [u16; 4],
    /// Battle configuration flags.
    pub flags: u16,
    /// Layout selector: 0 to 8, or `0xFF` for none.
    pub layout: u8,
    /// Opening camera ID.
    pub opening_camera: u8,
}

/// Four camera poses of a formation.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct CameraSet {
    /// Poses, each an eye and a focus point in native battle world units.
    pub poses: [[VectorI16; 2]; 4],
}

/// Actor slot of a formation.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct ActorSlot {
    /// Enemy ID, or `0xFFFF` for an empty slot (all 16 bytes `0xFF`).
    pub enemy_id: u16,
    /// Position in native battle world units.
    pub position: VectorI16,
    /// Depth row in the low byte; the high byte is 0 in occupied stock slots.
    pub row: u16,
    /// Cover category mask.
    pub cover: u16,
    /// Startup flags in bits 0 to 4; the stock data sets bits 5 to 31.
    pub flags: u32,
}

/// Enemy record of a collection.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct EnemyRecord {
    /// Display name in battle text, `0xFF`-terminated and filled.
    pub name: [u8; 32],
    /// Level, speed, luck, evade, strength, defense, magic, magic defense.
    pub stats: [u8; 8],
    /// Resistance selectors: elements 0 to 31, statuses above, `0xFF` absent.
    pub resistance_selectors: [u8; 8],
    /// Resistance response codes paired with the selectors.
    pub resistance_rates: [u8; 8],
    /// Actor animation stream IDs of the 16 action slots, or `0xFF`.
    pub action_streams: [u8; 16],
    /// Attack IDs of the 16 action slots, or `0xFFFF`.
    pub action_attacks: [u16; 16],
    /// Camera selectors of the 16 action slots, or `0xFFFF`.
    pub action_cameras: [u16; 16],
    /// Item rate and drop or steal control of the four item slots.
    pub item_rates: [u8; 4],
    /// Item IDs of the four item slots.
    pub item_ids: [u16; 4],
    /// Manipulate attack IDs, or `0xFFFF`.
    pub manipulate_attacks: [u16; 3],
    /// AI flags: bit 0 permits main-script selection while silenced; stock sets bits 1 to 15.
    pub ai_flags: u16,
    /// Maximum MP.
    pub mp: u16,
    /// AP reward.
    pub ap: u16,
    /// Morph reward item ID, or `0xFFFF`.
    pub morph_item: u16,
    /// Back-damage multiplier in eighths.
    pub back_damage: u8,
    /// Unused byte; `0xFF` in every stock record.
    pub unused_a3: u8,
    /// Maximum HP.
    pub hp: u32,
    /// EXP reward.
    pub exp: u32,
    /// Gil reward.
    pub gil: u32,
    /// Allowed statuses; clear bits confer immunity.
    pub allowed_statuses: u32,
    /// Unused word; `0xFFFFFFFF` in every stock record.
    pub unused_b4: u32,
}

impl CollectionRecord {
    /// Returns the decompressed bytes of the collection.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut cursor = Cursor::new(Vec::with_capacity(COLLECTION_SIZE));
        self.write_le(&mut cursor)?;
        Ok(cursor.into_inner())
    }

    /// Reads a decompressed collection.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        ensure!(
            bytes.len() == COLLECTION_SIZE,
            "a collection has {} bytes instead of {COLLECTION_SIZE}",
            bytes.len()
        );
        Ok(Self::read_le(&mut Cursor::new(bytes))?)
    }
}

/// Returns the members of each block of a packed file.
fn split_blocks(data: &[u8]) -> Result<Vec<Vec<Vec<u8>>>> {
    ensure!(
        data.len().is_multiple_of(BLOCK_SIZE),
        "scene.bin is not a whole number of blocks"
    );
    let mut blocks = Vec::new();
    for (index, block) in data.chunks_exact(BLOCK_SIZE).enumerate() {
        let directory = <[u32; MEMBERS_PER_BLOCK]>::read_le(&mut Cursor::new(block))?;
        let mut offsets = Vec::new();
        for word in directory.iter().take_while(|word| **word != u32::MAX) {
            let offset = usize::try_from(*word)?
                .checked_mul(4)
                .context("scene member offset overflows")?;
            ensure!(
                (DIRECTORY_SIZE..BLOCK_SIZE).contains(&offset),
                "scene block {index}: member offset {offset} is outside the block"
            );
            offsets.push(offset);
        }
        offsets.push(BLOCK_SIZE);
        let mut members = Vec::new();
        for pair in offsets.windows(2) {
            let (start, end) = match pair {
                [start, end] if start < end => (*start, *end),
                _ => bail!("scene block {index}: member offsets are not increasing"),
            };
            let bytes = block
                .get(start..end)
                .context("scene member outside its block")?;
            members.push(decompress_gzip(bytes, COLLECTION_SIZE)?);
        }
        blocks.push(members);
    }
    Ok(blocks)
}

impl SceneFile {
    /// Reads a packed `scene.bin`.
    pub fn from_packed(data: &[u8]) -> Result<Self> {
        let mut collections = Vec::new();
        for members in split_blocks(data)? {
            for bytes in members {
                collections.push(CollectionRecord::from_bytes(&bytes)?);
            }
        }
        Ok(Self { collections })
    }

    /// Returns the packed blocks and the number of collections in each block.
    fn pack(&self) -> Result<(Vec<u8>, Vec<usize>)> {
        let mut file = Vec::new();
        let mut counts = Vec::new();
        let mut block: Vec<Vec<u8>> = Vec::new();
        let mut used = DIRECTORY_SIZE;
        let flush = |block: &mut Vec<Vec<u8>>, file: &mut Vec<u8>, counts: &mut Vec<usize>| {
            let mut bytes = vec![0xFFu8; BLOCK_SIZE];
            let mut offset = DIRECTORY_SIZE;
            for (index, member) in block.iter().enumerate() {
                let word = u32::try_from(offset / 4).unwrap_or(u32::MAX);
                if let Some(slot) = bytes.get_mut(4 * index..4 * index + 4) {
                    slot.copy_from_slice(&word.to_le_bytes());
                }
                if let Some(target) = bytes.get_mut(offset..offset + member.len()) {
                    target.copy_from_slice(member);
                }
                offset = (offset + member.len()).next_multiple_of(4);
            }
            file.extend_from_slice(&bytes);
            counts.push(block.len());
            block.clear();
        };
        for (index, collection) in self.collections.iter().enumerate() {
            let member = compress_gzip(&collection.to_bytes()?)?;
            ensure!(
                DIRECTORY_SIZE + member.len() <= BLOCK_SIZE,
                "collection {index} does not fit a block when compressed"
            );
            if used + member.len() > BLOCK_SIZE || block.len() == MEMBERS_PER_BLOCK {
                flush(&mut block, &mut file, &mut counts);
                used = DIRECTORY_SIZE;
            }
            used = (used + member.len()).next_multiple_of(4);
            block.push(member);
        }
        if !block.is_empty() {
            flush(&mut block, &mut file, &mut counts);
        }
        Ok((file, counts))
    }

    /// Returns the packed `scene.bin`.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        Ok(self.pack()?.0)
    }

    /// Returns the number of collections in each block of the packing of [`SceneFile::to_bytes`].
    pub fn block_counts(&self) -> Result<Vec<usize>> {
        Ok(self.pack()?.1)
    }

    /// Returns the block lookup table of `KERNEL.BIN` for the packing of [`SceneFile::to_bytes`].
    ///
    /// Entry `b` is the index of the first collection of block `b`; unused
    /// entries are `0xFF`. Fails when a first index exceeds 255 or the file
    /// needs more than 64 blocks.
    pub fn block_lookup(&self) -> Result<[u8; LOOKUP_ENTRIES]> {
        let (_, counts) = self.pack()?;
        ensure!(
            counts.len() <= LOOKUP_ENTRIES,
            "scene.bin needs {} blocks; the lookup table addresses {LOOKUP_ENTRIES}",
            counts.len()
        );
        let mut table = [0xFFu8; LOOKUP_ENTRIES];
        let mut first = 0usize;
        for (entry, count) in table.iter_mut().zip(&counts) {
            *entry = u8::try_from(first)
                .with_context(|| format!("a block starts at collection {first}, above 255"))?;
            first += count;
        }
        Ok(table)
    }
}

impl Parsable for SceneFile {
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("scene.bin")
    }

    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut data = Vec::new();
        reader.read_to_end(&mut data)?;
        Self::from_packed(&data)
    }
}

/// Returns the decompressed collection bytes of a packed `scene.bin`, in order.
pub fn decompressed_collections(data: &[u8]) -> Result<Vec<Vec<u8>>> {
    Ok(split_blocks(data)?.into_iter().flatten().collect())
}
