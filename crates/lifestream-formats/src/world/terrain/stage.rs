//! Lists the story stages of the surface terrain and their replacement blocks.
//!
//! The surface MAP holds 63 canonical blocks followed by six replacement
//! blocks. Only the executable holds which canonical block each replacement
//! covers and from which stage on. The world map and the randomizer tools
//! read this table to select the stage geometry.

/// Selects the surface geometry available at a story replacement stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TerrainStage {
    /// Stage 0 uses the base terrain.
    Base,
    /// Stage 1 applies the first replacement.
    First,
    /// Stage 2 applies the first two replacement groups.
    Second,
    /// Stage 3 applies the first three replacement groups.
    Third,
    /// Stage 4 and higher apply every replacement group.
    Fourth,
}

impl TerrainStage {
    /// Converts a script stage into its effective geometry selection.
    pub fn from_raw(raw: u8) -> Self {
        match raw {
            0 => Self::Base,
            1 => Self::First,
            2 => Self::Second,
            3 => Self::Third,
            _ => Self::Fourth,
        }
    }
}

/// Selects a surface source block from a story stage onward.
#[derive(Debug, Clone, Copy)]
pub struct StageReplacement {
    /// Canonical block column within the 9 by 7 block grid.
    pub block_x: u8,
    /// Canonical block row within the 9 by 7 block grid.
    pub block_z: u8,
    /// First stage that uses the replacement geometry.
    pub first_stage: TerrainStage,
    /// Replacement block index in the MAP resource.
    pub source_block: usize,
}

/// Surface block replacements `0x3f..=0x44` in increasing stage order.
pub const STAGE_REPLACEMENTS: [StageReplacement; 6] = [
    StageReplacement {
        block_x: 5,
        block_z: 5,
        first_stage: TerrainStage::First,
        source_block: 63,
    },
    StageReplacement {
        block_x: 5,
        block_z: 4,
        first_stage: TerrainStage::Second,
        source_block: 64,
    },
    StageReplacement {
        block_x: 6,
        block_z: 4,
        first_stage: TerrainStage::Second,
        source_block: 65,
    },
    StageReplacement {
        block_x: 6,
        block_z: 6,
        first_stage: TerrainStage::Third,
        source_block: 66,
    },
    StageReplacement {
        block_x: 2,
        block_z: 5,
        first_stage: TerrainStage::Fourth,
        source_block: 67,
    },
    StageReplacement {
        block_x: 3,
        block_z: 5,
        first_stage: TerrainStage::Fourth,
        source_block: 68,
    },
];
