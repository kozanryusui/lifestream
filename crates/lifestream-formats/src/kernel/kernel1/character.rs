//! Parses character growth curves, Limit configuration and party scripts from KERNEL.BIN.
//!
//! Kernel loading owns these records until runtime catalogs project them. Curve
//! coefficients and signed intercepts supply integer growth equations; callers
//! select sections by the character's pre-growth level.
use crate::CHARACTER_RECORD_COUNT;

use binrw::BinRead;

/// Selects the level a character reaches when it joins after name entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinLevelRule {
    /// The average level of the other available characters plus `offset`.
    PartyAverage {
        /// Level offset in levels.
        offset: i8,
    },
    /// The global join level that scripts store in field bank 1 offset `0x02`;
    /// growth restarts from level 1.
    GlobalLevel,
}

impl JoinLevelRule {
    /// Decodes the rule byte: a set low bit selects the global level, otherwise
    /// the signed byte halved toward zero is the offset.
    fn from_raw(raw: u8) -> Self {
        if raw & 1 != 0 {
            Self::GlobalLevel
        } else {
            Self::PartyAverage {
                offset: i8::from_ne_bytes([raw]) / 2,
            }
        }
    }
}

/// Places an ability in the Magic menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MagicMenuPosition {
    /// Menu group, from zero through three, before the configured group order applies.
    pub group: u8,
    /// Cell in the group, from zero through 23.
    pub cell: u8,
}

impl MagicMenuPosition {
    /// Decodes the position byte: bits 5 to 7 select the group and bits 0 to 4
    /// the cell; cells past 23 leave the ability out of the menu.
    pub(super) fn from_raw(raw: u8) -> Option<Self> {
        let cell = raw & 31;
        (cell < 24).then_some(Self {
            group: raw >> 5,
            cell,
        })
    }
}

#[derive(BinRead, Debug)]
/// Character data section.
pub(super) struct CharacterSection {
    /// Per-character base data blocks.
    pub(super) character_data: [CharacterData; CHARACTER_RECORD_COUNT],
    /// Bonus stat values applied by character level.
    pub(super) bonuses_stats: [u8; 12],
    /// Bonus HP values applied by character level.
    pub(super) bonuses_hp: [u8; 12],
    /// Bonus MP values applied by character level.
    pub(super) bonuses_mp: [u8; 12],
    /// Stat curve tables referenced by character data.
    pub(super) stat_curves: [StatCurve; 64],
    /// Party AI arena bytes containing twelve root groups and their script-kind data.
    pub(super) ai_data: [u8; 2048],
    /// Random-byte permutation used by growth and battle calculations.
    pub(super) random_byte_table: [u8; 256],
    /// First scene-record block index for each compressed scene chunk.
    pub(super) scene_bin_chunk_first_block_indices: [u8; 64],
    /// Encoded Magic-menu positions for ability records.
    pub(super) magic_menu_order_positions: [u8; 56],
}

#[derive(BinRead, Debug)]
/// Per-character base stats and limit configuration.
pub struct CharacterData {
    /// Strength curve index.
    pub str_curve_id: u8,
    /// Vitality curve index.
    pub vit_curve_id: u8,
    /// Magic curve index.
    pub mag_curve_id: u8,
    /// Spirit curve index.
    pub spi_curve_id: u8,
    /// Dexterity curve index.
    pub dex_curve_id: u8,
    /// Luck curve index.
    pub lck_curve_id: u8,
    /// HP curve index.
    pub hp_curve_id: u8,
    /// MP curve index.
    pub mp_curve_id: u8,
    /// Experience curve index.
    pub exp_curve_id: u8,
    /// Level rule applied when the character joins after name entry.
    #[br(magic = 0xFFu8)]
    #[br(map = JoinLevelRule::from_raw)]
    pub join_level_rule: JoinLevelRule,
    /// Limit commands for level 1.
    #[br(magic = 0xFFu8)]
    pub limit_commands_l1: [u8; 3],
    /// Limit commands for level 2.
    pub limit_commands_l2: [u8; 3],
    /// Limit commands for level 3.
    pub limit_commands_l3: [u8; 3],
    /// Limit commands for level 4.
    pub limit_commands_l4: [u8; 3],
    /// Enemy kills required to unlock limit level 2.
    pub limit_kills_req_l2: u16,
    /// Enemy kills required to unlock limit level 3.
    pub limit_kills_req_l3: u16,
    /// Limit uses required to unlock limit 1-2.
    pub limit_uses_req_l1_2: u16,
    /// Limit uses required to unlock limit 1-3.
    pub limit_uses_req_l1_3: u16,
    /// Limit uses required to unlock limit 2-2.
    pub limit_uses_req_l2_2: u16,
    /// Limit uses required to unlock limit 2-3.
    pub limit_uses_req_l2_3: u16,
    /// Limit uses required to unlock limit 3-2.
    pub limit_uses_req_l3_2: u16,
    /// Limit uses required to unlock limit 3-3.
    pub limit_uses_req_l3_3: u16,
    /// Divisors used to scale the limit bar for each level.
    pub limit_bar_divisors: [u32; 4],
}

#[derive(BinRead, Debug)]
/// A stat curve composed of eight curve sections.
pub struct StatCurve {
    /// Curve segments used to interpolate stat growth.
    pub curve_sections: [StatCurveSection; 8],
}

#[derive(BinRead, Debug)]
/// Supplies coefficients for a level range's integer growth equations.
pub struct StatCurveSection {
    /// Kernel-owned unsigned coefficient; its scale depends on the statistic equation.
    pub coefficient: u8,
    /// Kernel-owned signed intercept in the statistic equation's scale.
    pub intercept: i8,
}

/// Holds the battle totals that unlock a character's Limit attacks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitThresholds {
    /// Saved kill totals that unlock the first attack of levels 2 and 3; `0xffff` never unlocks.
    pub kills: [u16; 2],
    /// Saved use totals of levels 1 through 3 that unlock that level's second and third
    /// attacks; `0xffff` never unlocks.
    pub uses: [[u16; 2]; 3],
}

impl CharacterData {
    /// Returns the kill and use totals that unlock Limit attacks.
    pub fn limit_thresholds(&self) -> LimitThresholds {
        LimitThresholds {
            kills: [self.limit_kills_req_l2, self.limit_kills_req_l3],
            uses: [
                [self.limit_uses_req_l1_2, self.limit_uses_req_l1_3],
                [self.limit_uses_req_l2_2, self.limit_uses_req_l2_3],
                [self.limit_uses_req_l3_2, self.limit_uses_req_l3_3],
            ],
        }
    }
}
