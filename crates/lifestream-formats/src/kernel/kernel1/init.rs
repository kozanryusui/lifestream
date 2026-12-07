//! Initial data section parsing and character-record writing live here.

use crate::{
    read_packed_materia_array, write_packed_materia_array, AccessoryId, ArmorId, CharacterId,
    Equipped, ItemSlot, LimitAttackSlot, LimitLevel, MateriaInstance, StatusEffect, WeaponId,
    CHARACTER_RECORD_COUNT, ITEM_SLOT_COUNT, PARTY_MATERIA_SLOT_COUNT, PARTY_SLOT_COUNT,
    STOLEN_MATERIA_SLOT_COUNT,
};

use super::character::LimitThresholds;

use binrw::{BinRead, BinReaderExt, BinResult, BinWrite, BinWriterExt};
use serde::{Deserialize, Serialize};
use std::{
    array,
    io::{Cursor, SeekFrom},
};

/// Size of a serialized character record in bytes.
pub const CHARACTER_RECORD_SIZE: usize = 132;

/// Stores the status effects persisted in a character record byte.
///
/// The byte represents status ids `0x00..=0x07`. Queries for other
/// [`StatusEffect`] values return `false`, and mutations ignore them.
#[derive(BinRead, BinWrite, Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CharacterStatusEffects {
    /// Raw status flags.
    flags: u8,
}

/// Identifies a character's front or back battle row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CharacterRow {
    /// Bit `0` is set and the character occupies the front row.
    #[default]
    Front,
    /// Bit `0` is clear and the character occupies the back row.
    Back,
}

impl CharacterRow {
    /// Returns the opposite battle row.
    pub fn toggled(&self) -> Self {
        match self {
            Self::Front => Self::Back,
            Self::Back => Self::Front,
        }
    }

    /// Decodes bit `0` from the raw character-record row byte.
    fn from_raw(raw: u8) -> Self {
        if raw & 1 != 0 {
            Self::Front
        } else {
            Self::Back
        }
    }

    /// Encodes the battle row as the canonical character-record byte.
    fn raw(&self) -> u8 {
        match self {
            Self::Front => 1,
            Self::Back => 0,
        }
    }
}

impl CharacterStatusEffects {
    /// Returns whether `effect` is active in the persisted status byte.
    pub fn contains(&self, effect: &StatusEffect) -> bool {
        let Some(bit) = Self::bit(effect) else {
            return false;
        };
        self.flags & (1u8 << bit) != 0
    }

    /// Activates `effect` when the persisted status byte can represent it.
    pub fn insert(&mut self, effect: &StatusEffect) {
        let Some(bit) = Self::bit(effect) else {
            return;
        };
        self.flags |= 1u8 << bit;
    }

    /// Deactivates `effect` when the persisted status byte can represent it.
    pub fn remove(&mut self, effect: &StatusEffect) {
        let Some(bit) = Self::bit(effect) else {
            return;
        };
        self.flags &= !(1u8 << bit);
    }

    /// Returns the persisted bit index for a representable status effect.
    fn bit(effect: &StatusEffect) -> Option<u8> {
        match effect {
            StatusEffect::Death => Some(0),
            StatusEffect::NearDeath => Some(1),
            StatusEffect::Sleep => Some(2),
            StatusEffect::Poison => Some(3),
            StatusEffect::Sadness => Some(4),
            StatusEffect::Fury => Some(5),
            StatusEffect::Confusion => Some(6),
            StatusEffect::Silence => Some(7),
            StatusEffect::Haste
            | StatusEffect::Slow
            | StatusEffect::Stop
            | StatusEffect::Frog
            | StatusEffect::Small
            | StatusEffect::Numb
            | StatusEffect::Petrify
            | StatusEffect::Regenerate
            | StatusEffect::Barrier
            | StatusEffect::MagicBarrier
            | StatusEffect::Reflect
            | StatusEffect::Dual
            | StatusEffect::Shield
            | StatusEffect::DeathSentence
            | StatusEffect::Manipulate
            | StatusEffect::Berserk
            | StatusEffect::Peerless
            | StatusEffect::Paralysis
            | StatusEffect::Darkness
            | StatusEffect::DualDrain
            | StatusEffect::DeathForce
            | StatusEffect::Resist
            | StatusEffect::LuckyGirl
            | StatusEffect::Imprisoned
            | StatusEffect::None => None,
        }
    }
}

#[derive(BinRead, Debug)]
/// Initial game state data.
pub(super) struct InitSection {
    /// Initial character records (nine entries).
    pub(super) character_records: [CharacterRecord; CHARACTER_RECORD_COUNT],
    /// Initial party slot assignments.
    pub(super) party_slots: [CharacterId; PARTY_SLOT_COUNT],
    /// Initial item inventory positions.
    #[br(magic = 0xFFu8)]
    pub(super) items: [ItemSlot; ITEM_SLOT_COUNT],
    /// Initial party materia.
    #[br(parse_with = read_packed_materia_array)]
    pub(super) materias: [Option<MateriaInstance>; PARTY_MATERIA_SLOT_COUNT],
    /// Initial Yuffie-stolen materia.
    #[br(parse_with = read_packed_materia_array)]
    pub(super) materias_stolen: [Option<MateriaInstance>; STOLEN_MATERIA_SLOT_COUNT],
    /// Reserved savemap bytes following the stolen materia positions.
    pub(super) reserved_after_stolen_materia: [u8; 32],
    /// Initial gil amount in gil units.
    pub(super) gil: u32,
    /// Initial play time in seconds.
    pub(super) playtime_seconds: u32,
    /// Initial countdown time in seconds.
    pub(super) countdown_seconds: u32,
    /// Initial play-time subsecond value.
    pub(super) playtime_fraction: u32,
    /// Initial countdown subsecond value.
    pub(super) countdown_fraction: u32,
}

/// Per-character initial stats, equipment, and progression data.
///
/// This is a 132-byte record used both in KERNEL.BIN's init section and in
/// the savemap character record slots.
#[derive(BinRead, BinWrite, Debug, Clone, PartialEq, Eq)]
pub struct CharacterRecord {
    /// Character identity.
    #[bw(map = |value| value.to_raw())]
    pub character_id: CharacterId,
    /// Character level in level units.
    pub level: u8,
    /// Base Strength in statistic points.
    pub strength: u8,
    /// Base Vitality in statistic points.
    pub vitality: u8,
    /// Base Magic in statistic points.
    pub magic: u8,
    /// Base Spirit in statistic points.
    pub spirit: u8,
    /// Base Dexterity in statistic points.
    pub dexterity: u8,
    /// Base Luck in statistic points.
    pub luck: u8,
    /// Strength source bonus in statistic points.
    pub strength_bonus: u8,
    /// Vitality source bonus in statistic points.
    pub vitality_bonus: u8,
    /// Magic source bonus in statistic points.
    pub magic_bonus: u8,
    /// Spirit source bonus in statistic points.
    pub spirit_bonus: u8,
    /// Dexterity source bonus in statistic points.
    pub dexterity_bonus: u8,
    /// Luck source bonus in statistic points.
    pub luck_bonus: u8,
    /// Selected Limit level in the raw `1..=4` menu range.
    pub limit_level: u8,
    /// Current Limit gauge fill in byte-scale units where `0xFF` is full.
    pub limit_bar_status: u8,
    /// Character name in FF7 text encoding (12 bytes, `0xFF`-terminated).
    pub name: [u8; 12],
    /// Equipped weapon.
    #[br(try_map = |raw: u8| WeaponId::new(raw).map(Equipped::Kernel).ok_or("invalid equipped weapon id"))]
    #[bw(try_map = |value: &Equipped<WeaponId>| native_equipment(value, WeaponId::raw))]
    pub weapon: Equipped<WeaponId>,
    /// Equipped armor.
    #[br(try_map = |raw: u8| ArmorId::new(raw).map(Equipped::Kernel).ok_or("invalid equipped armor id"))]
    #[bw(try_map = |value: &Equipped<ArmorId>| native_equipment(value, ArmorId::raw))]
    pub armor: Equipped<ArmorId>,
    /// Equipped accessory, or [`None`] for raw `0xFF`.
    #[br(try_map = parse_accessory_id)]
    #[bw(map = |value: &Option<Equipped<AccessoryId>>| value.as_ref().and_then(Equipped::native).map_or(u8::MAX, AccessoryId::raw))]
    pub accessory: Option<Equipped<AccessoryId>>,
    /// Persistent statuses of status IDs `0x00..=0x07` in the record byte.
    pub status_effects: CharacterStatusEffects,
    /// Battle row.
    #[br(map = |raw: u8| CharacterRow::from_raw(raw))]
    #[bw(map = |value: &CharacterRow| value.raw() | row_reserved_bits)]
    pub row: CharacterRow,
    /// Unclassified upper bits of the saved row byte, retained during row changes.
    #[br(seek_before = SeekFrom::Current(-1), map = |raw: u8| raw & 0xFE)]
    #[bw(ignore)]
    row_reserved_bits: u8,
    /// Next-level gauge fill.
    pub level_progress_bar: u8,
    /// Persisted learned attacks, with three bits per Limit level.
    learned_limit_flags: u16,
    /// Accumulated defeated-enemy count used by Limit progression.
    pub kill_count: u16,
    /// First-attack usage counts for Limit levels 1 through 3.
    pub limit_usage_count: [u16; 3],
    /// Current HP in hit points.
    pub hp_current: u16,
    /// Base HP before equipment and materia modifiers, in hit points.
    pub hp_base: u16,
    /// Current MP in magic points.
    pub mp_current: u16,
    /// Base MP before equipment and materia modifiers, in magic points.
    pub mp_base: u16,
    unknown_34: u32,
    /// Persisted maximum HP in hit points.
    pub hp_max: u16,
    /// Persisted maximum MP in magic points.
    pub mp_max: u16,
    /// Current experience in experience points.
    pub exp_current: u32,
    /// Equipped weapon materia.
    #[br(parse_with = read_packed_materia_array)]
    #[bw(write_with = write_packed_materia_array)]
    pub materia_weapon: [Option<MateriaInstance>; 8],
    /// Equipped armor materia.
    #[br(parse_with = read_packed_materia_array)]
    #[bw(write_with = write_packed_materia_array)]
    pub materia_armor: [Option<MateriaInstance>; 8],
    /// Experience required to reach the next level.
    pub exp_to_next: u32,
}

/// Parses an equipped accessory id or the raw `0xFF` empty marker.
fn parse_accessory_id(raw: u8) -> Result<Option<Equipped<AccessoryId>>, &'static str> {
    if raw == u8::MAX {
        return Ok(None);
    }
    AccessoryId::new(raw)
        .map(|id| Some(Equipped::Kernel(id)))
        .ok_or("invalid equipped accessory id")
}

/// Returns the raw id of the item that the native record layout holds.
///
/// An extended weapon or armor writes its stand-in and fails without one.
fn native_equipment<T>(value: &Equipped<T>, raw: fn(&T) -> u8) -> Result<u8, &'static str> {
    value
        .native()
        .map(raw)
        .ok_or("extended equipment has no stand-in")
}

impl CharacterRecord {
    /// Learns the final Limit only when the existing attacks exactly match prerequisites.
    /// Extra learned bits, including an already learned final Limit, reject the change.
    pub fn learn_final_limit(&mut self, prerequisites: &[(LimitLevel, LimitAttackSlot)]) -> bool {
        let mut required = 0_u16;
        for (level, slot) in prerequisites {
            if *level == LimitLevel::Fourth {
                return false;
            }
            required |= 1 << (level.index() * 3 + slot.index());
        }
        if self.learned_limit_flags != required {
            return false;
        }
        self.learned_limit_flags |= 0x200;
        true
    }

    /// Adds battle kills and Limit uses and learns the attacks whose thresholds the totals reach.
    ///
    /// Totals saturate at 65535. Uses count toward the selected level; level 4 has no
    /// use total. Kill totals unlock the first attack of levels 2 and 3, and a level's
    /// use total unlocks its second and third attacks. Without thresholds only the
    /// totals change. Returns the newly learned flag bits.
    pub fn record_limit_progress(
        &mut self,
        kills: u16,
        uses: u16,
        thresholds: Option<&LimitThresholds>,
    ) -> u16 {
        let before = self.learned_limit_flags;
        self.kill_count = self.kill_count.saturating_add(kills);
        if let Some(thresholds) = thresholds {
            for (level, required) in thresholds.kills.iter().enumerate() {
                // Bits 0x08 and 0x40 hold the first attacks of levels 2 and 3.
                let bit = 0x08 << (3 * level);
                if *required != u16::MAX && *required <= self.kill_count {
                    self.learned_limit_flags |= bit;
                }
            }
        }
        let level = usize::from(self.limit_level.wrapping_sub(1) & 3);
        if let Some(total) = self.limit_usage_count.get_mut(level) {
            *total = total.saturating_add(uses);
            let total = *total;
            if let Some(required) = thresholds.and_then(|thresholds| thresholds.uses.get(level)) {
                for (slot, required) in required.iter().enumerate() {
                    // A level's second and third attacks use bits 1 and 2 of its three-bit group.
                    let bit = 0x02 << (3 * level + slot);
                    if *required != u16::MAX && *required <= total {
                        self.learned_limit_flags |= bit;
                    }
                }
            }
        }
        before ^ self.learned_limit_flags
    }

    /// Learns the attack at a level's position.
    pub fn learn_limit(&mut self, level: &LimitLevel, slot: &LimitAttackSlot) {
        self.learned_limit_flags |= 1 << (level.index() * 3 + slot.index());
    }

    /// Forgets every learned attack, the final one included.
    pub fn forget_limits(&mut self) {
        self.learned_limit_flags = 0;
    }

    /// Returns whether the attack at a level's position has been learned.
    pub fn has_learned_limit(&self, level: &LimitLevel, slot: &LimitAttackSlot) -> bool {
        self.learned_limit_flags & (1 << (level.index() * 3 + slot.index())) != 0
    }

    /// Returns whether a level contains any learned attack.
    pub fn has_learned_limit_level(&self, level: &LimitLevel) -> bool {
        LimitAttackSlot::ALL
            .iter()
            .any(|slot| self.has_learned_limit(level, slot))
    }

    /// Parses a character record from its canonical 132-byte savemap representation.
    pub fn from_savemap_bytes(bytes: &[u8; CHARACTER_RECORD_SIZE]) -> BinResult<Self> {
        let mut cursor = Cursor::new(bytes.as_slice());
        cursor.read_le()
    }

    /// Serializes the character record into its canonical 132-byte savemap representation.
    pub fn to_savemap_bytes(&self) -> BinResult<[u8; CHARACTER_RECORD_SIZE]> {
        let mut bytes = [0; CHARACTER_RECORD_SIZE];
        {
            let mut cursor = Cursor::new(bytes.as_mut_slice());
            cursor.write_le(self)?;
        }
        Ok(bytes)
    }
}

impl Default for CharacterRecord {
    fn default() -> Self {
        Self {
            character_id: CharacterId::Cloud,
            level: 0,
            strength: 0,
            vitality: 0,
            magic: 0,
            spirit: 0,
            dexterity: 0,
            luck: 0,
            strength_bonus: 0,
            vitality_bonus: 0,
            magic_bonus: 0,
            spirit_bonus: 0,
            dexterity_bonus: 0,
            luck_bonus: 0,
            limit_level: 0,
            limit_bar_status: 0,
            name: [0xFF; 12],
            weapon: Equipped::Kernel(WeaponId::default()),
            armor: Equipped::Kernel(ArmorId::default()),
            accessory: None,
            status_effects: CharacterStatusEffects::default(),
            row: CharacterRow::default(),
            row_reserved_bits: 0,
            level_progress_bar: 0,
            learned_limit_flags: 0,
            kill_count: 0,
            limit_usage_count: [0; 3],
            hp_current: 0,
            hp_base: 0,
            mp_current: 0,
            mp_base: 0,
            unknown_34: 0,
            hp_max: 0,
            mp_max: 0,
            exp_current: 0,
            materia_weapon: array::from_fn(|_| None),
            materia_armor: array::from_fn(|_| None),
            exp_to_next: 0,
        }
    }
}
