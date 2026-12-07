//! KERNEL.BIN archive framing and required-section construction live here.
//!
//! Section modules decode decompressed payloads into internal parser DTOs.
//! This module validates archive structure and flattens those values into
//! [`Kernel1`].

use super::{
    accessory::Accessory,
    archive::{CompressedKernelSection, KernelSectionType},
    armor::Armor,
    attack::Attack,
    character::{CharacterSection, MagicMenuPosition},
    command::Command,
    init::InitSection,
    item::Item,
    materia::read_materia_table,
    weapon::Weapon,
    Kernel1, ACCESSORY_COUNT, ARMOR_COUNT, ATTACK_COUNT, COMMAND_COUNT, ITEM_COUNT, WEAPON_COUNT,
};
use crate::Parsable;

use anyhow::{anyhow, Result};
use binrw::BinRead;
use log::debug;
use std::io::SeekFrom;

impl Parsable for Kernel1 {
    /// Returns whether the filename identifies KERNEL.BIN.
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("kernel.bin")
    }

    /// Parses all required gameplay sections from KERNEL.BIN.
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        let mut commands = None;
        let mut attacks = None;
        let mut characters = None;
        let mut init = None;
        let mut items = None;
        let mut weapons = None;
        let mut armor = None;
        let mut accessories = None;
        let mut materia = None;
        loop {
            let section_start = reader.stream_position()?;
            let archive_end = reader.seek(SeekFrom::End(0))?;
            reader.seek(SeekFrom::Start(section_start))?;
            if section_start == archive_end {
                break;
            }
            let remaining = archive_end.saturating_sub(section_start);
            if remaining < 6 {
                let mut padding = vec![0; usize::try_from(remaining)?];
                reader.read_exact(&mut padding)?;
                if padding.iter().all(|byte| *byte == 0) {
                    break;
                }
                return Err(anyhow!("KERNEL.BIN ends with a truncated section header"));
            }
            let compressed = CompressedKernelSection::read_le(reader)?;
            let data = compressed.decompress()?;
            debug!(
                "section type: {:?}, length uncompressed: {}",
                compressed.section_type,
                data.len()
            );
            let mut cursor = std::io::Cursor::new(&data);
            match compressed.section_type {
                KernelSectionType::Command => {
                    let section = <[Command; COMMAND_COUNT]>::read_le(&mut cursor)?;
                    validate_section_end(cursor.position(), data.len(), "command")?;
                    store_section(&mut commands, section, "command")?;
                }
                KernelSectionType::Attack => {
                    let section = <[Attack; ATTACK_COUNT]>::read_le(&mut cursor)?;
                    validate_section_end(cursor.position(), data.len(), "attack")?;
                    store_section(&mut attacks, section, "attack")?;
                }
                KernelSectionType::Character => {
                    let section = CharacterSection::read_le(&mut cursor)?;
                    validate_section_end(cursor.position(), data.len(), "character")?;
                    store_section(&mut characters, section, "character")?;
                }
                KernelSectionType::Init => {
                    let section = InitSection::read_le(&mut cursor)?;
                    validate_section_end(cursor.position(), data.len(), "init")?;
                    store_section(&mut init, section, "init")?;
                }
                KernelSectionType::Item => {
                    let section = <[Item; ITEM_COUNT]>::read_le(&mut cursor)?;
                    validate_section_end(cursor.position(), data.len(), "item")?;
                    store_section(&mut items, section, "item")?;
                }
                KernelSectionType::Weapon => {
                    let section = <[Weapon; WEAPON_COUNT]>::read_le(&mut cursor)?;
                    validate_section_end(cursor.position(), data.len(), "weapon")?;
                    store_section(&mut weapons, section, "weapon")?;
                }
                KernelSectionType::Armor => {
                    let section = <[Armor; ARMOR_COUNT]>::read_le(&mut cursor)?;
                    validate_section_end(cursor.position(), data.len(), "armor")?;
                    store_section(&mut armor, section, "armor")?;
                }
                KernelSectionType::Accessory => {
                    let section = <[Accessory; ACCESSORY_COUNT]>::read_le(&mut cursor)?;
                    validate_section_end(cursor.position(), data.len(), "accessory")?;
                    store_section(&mut accessories, section, "accessory")?;
                }
                KernelSectionType::Materia => {
                    let section = read_materia_table(&mut cursor)?;
                    validate_section_end(cursor.position(), data.len(), "materia")?;
                    store_section(&mut materia, section, "materia")?;
                }
                KernelSectionType::Text => {}
            }
        }

        let CharacterSection {
            character_data,
            bonuses_stats,
            bonuses_hp,
            bonuses_mp,
            stat_curves,
            ai_data: character_ai_data,
            random_byte_table,
            scene_bin_chunk_first_block_indices,
            magic_menu_order_positions,
        } = require_section(characters, "character")?;

        let InitSection {
            character_records: initial_character_records,
            party_slots: initial_party_slots,
            items: initial_items,
            materias: initial_materia,
            materias_stolen: initial_stolen_materia,
            reserved_after_stolen_materia: initial_reserved_after_stolen_materia,
            gil: initial_gil,
            playtime_seconds: initial_playtime_seconds,
            countdown_seconds: initial_countdown_seconds,
            playtime_fraction: initial_playtime_fraction,
            countdown_fraction: initial_countdown_fraction,
        } = require_section(init, "init")?;

        Ok(Kernel1 {
            commands: require_section(commands, "command")?,
            attacks: require_section(attacks, "attack")?,
            items: require_section(items, "item")?,
            weapons: require_section(weapons, "weapon")?,
            armor: require_section(armor, "armor")?,
            accessories: require_section(accessories, "accessory")?,
            materia: require_section(materia, "materia")?,
            character_data,
            bonuses_stats,
            bonuses_hp,
            bonuses_mp,
            stat_curves,
            character_ai_data,
            random_byte_table,
            scene_bin_chunk_first_block_indices,
            magic_menu_order_positions: magic_menu_order_positions.map(MagicMenuPosition::from_raw),
            initial_character_records,
            initial_party_slots,
            initial_items,
            initial_materia,
            initial_stolen_materia,
            initial_reserved_after_stolen_materia,
            initial_gil,
            initial_playtime_seconds,
            initial_countdown_seconds,
            initial_playtime_fraction,
            initial_countdown_fraction,
        })
    }
}

/// Stores a required section and rejects duplicate section types.
fn store_section<T>(target: &mut Option<T>, section: T, section_name: &str) -> Result<()> {
    if target.replace(section).is_some() {
        return Err(anyhow!("duplicate KERNEL.BIN {section_name} section"));
    }
    Ok(())
}

/// Returns a required section or rejects an incomplete archive.
fn require_section<T>(section: Option<T>, section_name: &str) -> Result<T> {
    section.ok_or_else(|| anyhow!("KERNEL.BIN is missing the {section_name} section"))
}

/// Rejects trailing bytes after a kernel section payload.
fn validate_section_end(position: u64, section_length: usize, section_name: &str) -> Result<()> {
    if position != u64::try_from(section_length)? {
        return Err(anyhow!(
            "KERNEL.BIN {section_name} section consumed {position} of {section_length} bytes"
        ));
    }
    Ok(())
}
