//! Lossless layer of `KERNEL.BIN`.
//!
//! [`KernelFile`] holds the 27 sections as typed records: nine gameplay
//! sections and 18 text sections. Every field keeps its stored value, so the
//! decompressed sections write back to identical bytes.
//! [`KernelFile::to_bytes`] writes each section as a gzip member behind its
//! six-byte header and ends the file with a zero length word.
//!
//! The text sections stay encoded bytes here: their entries can reference
//! bytes of other entries, which the text layer of the compiler models.

use super::AttackRecord;
use crate::common::compression::{gzip_sections, pack_gzip_sections};
use crate::Parsable;

use anyhow::{bail, ensure, Context, Result};
use binrw::{BinRead, BinWrite};
use std::io::{Cursor, Read, Seek};
use std::slice;

/// Number of text sections.
pub const TEXT_SECTIONS: usize = 18;

/// Section type of the text sections.
const TEXT_TYPE: u16 = 9;

/// Decompressed sections of `KERNEL.BIN`.
#[derive(Debug, Clone)]
pub struct KernelFile {
    /// Section 0: commands.
    pub commands: Vec<CommandRecord>,
    /// Section 1: attacks.
    pub attacks: Vec<AttackRecord>,
    /// Section 2: character growth, Limit data, curves, party AI, and tables.
    pub characters: CharacterSection,
    /// Section 3: initial game state.
    pub init: InitSection,
    /// Section 4: items.
    pub items: Vec<ItemRecord>,
    /// Section 5: weapons.
    pub weapons: Vec<WeaponRecord>,
    /// Section 6: armor.
    pub armor: Vec<ArmorRecord>,
    /// Section 7: accessories.
    pub accessories: Vec<AccessoryRecord>,
    /// Section 8: materia.
    pub materia: Vec<MateriaRecord>,
    /// Text sections 9 to 26, as encoded bytes.
    pub texts: Vec<Vec<u8>>,
}

/// Command record of section 0.
#[derive(BinRead, BinWrite, Debug, Clone, Copy)]
pub struct CommandRecord {
    /// Menu or cursor action; `0xFF` marks an unused command.
    pub action: u8,
    /// Targeting bit mask; `0xFF` defers to the attack.
    pub targeting: u8,
    /// Unused word; `0xFFFF` in every stock record.
    pub unused_2: u16,
    /// Camera ID for a single target; `0xFFFF` defers.
    pub camera_single: u16,
    /// Camera ID for several targets; `0xFFFF` defers.
    pub camera_multiple: u16,
}

/// Growth and Limit record of a character in section 2.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct GrowthRecord {
    /// Curve IDs: Strength, Vitality, Magic, Spirit, Dexterity, Luck, HP, MP, EXP.
    pub curves: [u8; 9],
    /// Separator; `0xFF` in every stock record.
    pub unused_9: u8,
    /// Signed join-level rule.
    pub join_level: i8,
    /// Separator; `0xFF` in every stock record.
    pub unused_b: u8,
    /// Three Limit attack IDs for each of the four Limit levels; `0xFF` means none.
    pub limits: [u8; 12],
    /// Enemy kills that unlock Limit levels 2 and 3.
    pub kill_thresholds: [u16; 2],
    /// Uses that unlock the second and third attacks of Limit levels 1 to 3.
    pub use_thresholds: [u16; 6],
    /// Limit gauge divisors of the four Limit levels.
    pub gauge_divisors: [u32; 4],
}

/// Section 2: growth records and the battle tables.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct CharacterSection {
    /// Growth records of characters 0 to 8.
    pub growth: [GrowthRecord; 9],
    /// Twelve stat growth bonus values.
    pub stat_bonuses: [u8; 12],
    /// Twelve HP growth bonus values.
    pub hp_bonuses: [u8; 12],
    /// Twelve MP growth bonus values.
    pub mp_bonuses: [u8; 12],
    /// 64 curves of eight coefficient and intercept pairs.
    pub curves: [[u8; 16]; 64],
    /// Party AI arena.
    pub party_ai: [u8; 2048],
    /// Permutation of the 256 byte values used as random numbers.
    pub random_table: [u8; 256],
    /// First collection of each `scene.bin` block; `0xFF` for unused entries.
    pub scene_lookup: [u8; 64],
    /// Magic menu order codes.
    pub magic_order: [u8; 54],
    /// Unused bytes; `0xFF` in stock.
    pub unused_tail: [u8; 2],
}

/// Section 3: initial game state, copied to the savemap at load.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct InitSection {
    /// Nine initial character records.
    pub characters: [InitCharacter; 9],
    /// Three active party character IDs.
    pub party: [u8; 3],
    /// Separator; `0xFF` in stock.
    pub unused_party: u8,
    /// 320 packed inventory slots: low 9 bits item, upper 7 bits quantity; `0xFFFF` empty.
    pub inventory: [u16; 320],
    /// 200 packed materia slots: low byte materia, upper 24 bits AP; `0xFFFFFFFF` empty.
    pub materia: [u32; 200],
    /// 48 materia slots of the materia that Yuffie steals.
    pub stolen_materia: [u32; 48],
    /// Reserved bytes; `0xFF` in stock.
    pub reserved: [u8; 32],
    /// Initial gil.
    pub gil: u32,
    /// Play time in seconds; `0xFFFFFFFF` at startup.
    pub play_time: u32,
    /// Countdown time in seconds; `0xFFFFFFFF` at startup.
    pub countdown: u32,
    /// Play time fraction accumulator.
    pub play_fraction: u32,
    /// Countdown fraction accumulator.
    pub countdown_fraction: u32,
}

/// Initial character record of section 3, the savemap character layout.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct InitCharacter {
    /// Character identity.
    pub id: u8,
    /// Character level at the start of the game.
    pub level: u8,
    /// Base Strength, Vitality, Magic, Spirit, Dexterity, Luck.
    pub stats: [u8; 6],
    /// Source bonuses of the six stats.
    pub bonuses: [u8; 6],
    /// Selected Limit level, 1 to 4.
    pub limit_level: u8,
    /// Limit gauge, 0 to 255.
    pub limit_gauge: u8,
    /// Name in field text, `0xFF`-terminated and filled.
    pub name: [u8; 12],
    /// Weapon, armor, and accessory IDs; accessory `0xFF` means none.
    pub equipment: [u8; 3],
    /// Persistent status bits.
    pub statuses: u8,
    /// Battle row in bit 0: 1 front, 0 back; stock sets bits 1 to 7.
    pub row: u8,
    /// Next-level display gauge.
    pub level_gauge: u8,
    /// Learned Limit attack flags, three bits per Limit level.
    pub learned_limits: u16,
    /// Kill total used by Limit unlocks.
    pub kills: u16,
    /// First-Limit use counts of Limit levels 1 to 3.
    pub limit_uses: [u16; 3],
    /// Current and base HP.
    pub hp: [u16; 2],
    /// Current and base MP.
    pub mp: [u16; 2],
    /// Four bytes that are 0 in every stock record.
    pub unused_34: u32,
    /// Maximum HP.
    pub hp_max: u16,
    /// Maximum MP.
    pub mp_max: u16,
    /// EXP total at the start of the game.
    pub exp: u32,
    /// Weapon materia slots: low byte materia, upper 24 bits AP; `0xFFFFFFFF` empty.
    pub weapon_materia: [u32; 8],
    /// Armor materia slots in the same format.
    pub armor_materia: [u32; 8],
    /// EXP to the next level.
    pub exp_to_next: u32,
}

/// Item record of section 4.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct ItemRecord {
    /// Unused bytes; `0xFF` in every stock record.
    pub unused_0: [u8; 8],
    /// Camera ID.
    pub camera: u16,
    /// Inverted permissions: sale, battle use, menu use, Throw.
    pub permissions: u16,
    /// Targeting bit mask.
    pub targeting: u8,
    /// Attack visual effect ID.
    pub effect: u8,
    /// Statistic category and damage formula selector.
    pub calculation: u8,
    /// Power, in units that the formula selects.
    pub power: u8,
    /// Menu condition display.
    pub condition: u8,
    /// Status operation and probability code.
    pub status_operation: u8,
    /// Additional effect selector.
    pub additional_effect: u8,
    /// Additional effect argument.
    pub additional_argument: u8,
    /// Status bit mask.
    pub statuses: u32,
    /// Element bit mask.
    pub elements: u16,
    /// Inverted special action flags.
    pub flags: u16,
}

/// Weapon record of section 5.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct WeaponRecord {
    /// Targeting bit mask.
    pub targeting: u8,
    /// Attack visual effect ID.
    pub effect: u8,
    /// Statistic category and damage formula selector.
    pub calculation: u8,
    /// Unused byte; `0xFF` in every stock record.
    pub unused_3: u8,
    /// Weapon power in attack points.
    pub power: u8,
    /// Inflicted status ID; `0xFF` none.
    pub status: u8,
    /// Materia growth category.
    pub growth: u8,
    /// Critical chance bonus in percentage points.
    pub critical: u8,
    /// Hit accuracy in percentage points.
    pub accuracy: u8,
    /// Model selectors: high nibble body variant, low nibble weapon mesh.
    pub model: u8,
    /// Unused byte; `0xFF` in every stock record.
    pub unused_a: u8,
    /// Sound selector bits.
    pub sound_flags: u8,
    /// Camera ID.
    pub camera: u16,
    /// Character eligibility mask.
    pub characters: u16,
    /// Attack element mask.
    pub elements: u16,
    /// Unused word; `0xFFFF` in every stock record.
    pub unused_12: u16,
    /// Four stat IDs; `0xFF` absent.
    pub stat_ids: [u8; 4],
    /// Four stat bonus amounts.
    pub stat_amounts: [u8; 4],
    /// Eight materia socket layout codes.
    pub slots: [u8; 8],
    /// Hit, critical, and miss sound low bytes.
    pub sounds: [u8; 3],
    /// Impact visual ID.
    pub impact_effect: u8,
    /// Inverted action flags.
    pub flags: u16,
    /// Inverted usage permissions.
    pub permissions: u16,
}

/// Armor record of section 6.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct ArmorRecord {
    /// Unused byte; `0xFF` for armor 12 and 0 otherwise in stock.
    pub unused_0: u8,
    /// Element reduction: absorb, nullify, halve, or `0xFF` normal.
    pub element_reduction: u8,
    /// Physical defense, magic defense, physical dodge, magic dodge.
    pub defense: [u8; 4],
    /// Protected status ID; `0xFF` none.
    pub status: u8,
    /// Unused byte; `0xFF` in every stock record.
    pub unused_7: u8,
    /// Unused byte; `0xFF` for armor 21 and 0 otherwise in stock.
    pub unused_8: u8,
    /// Eight materia socket layout codes.
    pub slots: [u8; 8],
    /// Materia growth category.
    pub growth: u8,
    /// Character eligibility mask.
    pub characters: u16,
    /// Defensive element mask.
    pub elements: u16,
    /// Unused word; `0xFF00` in every stock record.
    pub unused_16: u16,
    /// Four stat bonus IDs.
    pub stat_ids: [u8; 4],
    /// Four stat bonus amounts.
    pub stat_amounts: [u8; 4],
    /// Inverted usage permissions.
    pub permissions: u16,
    /// Unused word; `0xFFFF` in every stock record.
    pub unused_22: u16,
}

/// Accessory record of section 7.
#[derive(BinRead, BinWrite, Debug, Clone, Copy)]
pub struct AccessoryRecord {
    /// Two stat bonus IDs.
    pub stat_ids: [u8; 2],
    /// Two stat bonus amounts.
    pub stat_amounts: [u8; 2],
    /// Element reduction category.
    pub element_reduction: u8,
    /// Special effect, or `0xFF` none.
    pub special: u8,
    /// Defensive element mask.
    pub elements: u16,
    /// Status immunity mask.
    pub statuses: u32,
    /// Character eligibility mask.
    pub characters: u16,
    /// Inverted usage permissions.
    pub permissions: u16,
}

/// Materia record of section 8.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct MateriaRecord {
    /// Four cumulative AP thresholds in hundreds of AP; `0xFFFF` none.
    pub ap_thresholds: [u16; 4],
    /// Stat effect preset ID.
    pub stat_preset: u8,
    /// 24-bit linked status mask.
    pub statuses: [u8; 3],
    /// Element ID.
    pub element: u8,
    /// Type and subtype byte.
    pub kind: u8,
    /// Six type-specific parameters.
    pub parameters: [u8; 6],
}

/// Returns records of a section payload of fixed-size records.
fn records<T>(payload: &[u8], size: usize, name: &str) -> Result<Vec<T>>
where
    T: for<'a> BinRead<Args<'a> = ()>,
{
    ensure!(
        payload.len().is_multiple_of(size),
        "the {name} section is not a whole number of {size}-byte records"
    );
    let mut cursor = Cursor::new(payload);
    let mut list = Vec::with_capacity(payload.len() / size);
    while (cursor.position() as usize) < payload.len() {
        list.push(T::read_le(&mut cursor)?);
    }
    Ok(list)
}

/// Returns a value that reads a whole section payload.
fn whole<T>(payload: &[u8], name: &str) -> Result<T>
where
    T: for<'a> BinRead<Args<'a> = ()>,
{
    let mut cursor = Cursor::new(payload);
    let value = T::read_le(&mut cursor).with_context(|| format!("the {name} section"))?;
    ensure!(
        cursor.position() as usize == payload.len(),
        "the {name} section has bytes after its records"
    );
    Ok(value)
}

/// Returns the bytes of values written in order.
fn bytes_of<T>(values: &[T]) -> Result<Vec<u8>>
where
    T: for<'a> BinWrite<Args<'a> = ()>,
{
    let mut cursor = Cursor::new(Vec::new());
    for value in values {
        value.write_le(&mut cursor)?;
    }
    Ok(cursor.into_inner())
}

impl KernelFile {
    /// Reads a packed `KERNEL.BIN`.
    pub fn from_packed(data: &[u8]) -> Result<Self> {
        let sections = gzip_sections(data)?;
        ensure!(
            sections.len() == 9 + TEXT_SECTIONS,
            "KERNEL.BIN has {} sections instead of 27",
            sections.len()
        );
        for (index, (kind, _)) in sections.iter().enumerate() {
            let expected = u16::try_from(index.min(9))?;
            if *kind != expected {
                bail!("KERNEL.BIN section {index} has type {kind} instead of {expected}");
            }
        }
        let payload = |index: usize| {
            sections
                .get(index)
                .map_or(&[][..], |(_, bytes)| bytes.as_slice())
        };
        Ok(Self {
            commands: records(payload(0), 8, "command")?,
            attacks: records(payload(1), 28, "attack")?,
            characters: whole(payload(2), "character")?,
            init: whole(payload(3), "initialization")?,
            items: records(payload(4), 28, "item")?,
            weapons: records(payload(5), 44, "weapon")?,
            armor: records(payload(6), 36, "armor")?,
            accessories: records(payload(7), 16, "accessory")?,
            materia: records(payload(8), 20, "materia")?,
            texts: sections
                .iter()
                .skip(9)
                .map(|(_, bytes)| bytes.clone())
                .collect(),
        })
    }

    /// Returns the decompressed payload of each section in order.
    pub fn section_payloads(&self) -> Result<Vec<Vec<u8>>> {
        let mut payloads = vec![
            bytes_of(&self.commands)?,
            bytes_of(&self.attacks)?,
            bytes_of(slice::from_ref(&self.characters))?,
            bytes_of(slice::from_ref(&self.init))?,
            bytes_of(&self.items)?,
            bytes_of(&self.weapons)?,
            bytes_of(&self.armor)?,
            bytes_of(&self.accessories)?,
            bytes_of(&self.materia)?,
        ];
        payloads.extend(self.texts.iter().cloned());
        Ok(payloads)
    }

    /// Returns the packed `KERNEL.BIN`.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let payloads = self.section_payloads()?;
        let mut sections = Vec::with_capacity(payloads.len());
        for (index, payload) in payloads.iter().enumerate() {
            let kind = match index < 9 {
                true => u16::try_from(index)?,
                false => TEXT_TYPE,
            };
            sections.push((kind, payload.as_slice()));
        }
        pack_gzip_sections(&sections)
    }
}

impl Parsable for KernelFile {
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("kernel.bin")
    }

    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut data = Vec::new();
        reader.read_to_end(&mut data)?;
        Self::from_packed(&data)
    }
}
