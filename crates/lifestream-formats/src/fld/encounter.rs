//! Encounter table parsing for field files.
//!
//! Each field has two [`EncounterTable`]s. Field scripts select the active
//! table with `BTLTB`. A table holds six normal slots and four special slots
//! (two back attacks, a side attack and a pincer attack). Each slot packs a
//! 10-bit formation ID and a 6-bit probability into a little-endian `u16`.
//!
//! # Usage in lifestream
//!
//! The field encounter owner rolls random battles from the active table while
//! the player moves.
//!
//! The tables read and write without loss: reading rejects enable bytes
//! other than 0 and 1 and nonzero padding.

use binrw::{binrw, BinRead, BinWrite};

/// Encounter tables for a field.
#[derive(BinRead, BinWrite, Debug)]
pub struct EncounterSection {
    /// Table 0 and table 1, selected by `BTLTB`.
    pub encounter_tables: [EncounterTable; 2],
}

/// Random battle configuration for a field.
#[binrw]
#[derive(Debug, Clone)]
pub struct EncounterTable {
    /// Whether random battles can occur with this table.
    #[br(try_map = |value: u8| match value { 0 => Ok(false), 1 => Ok(true), _ => Err(format!("encounter enable byte {value} is not 0 or 1")) })]
    #[bw(map = |enabled: &bool| u8::from(*enabled))]
    pub enabled: bool,
    /// Danger divisor; a higher value makes battles less frequent. Zero leaves
    /// danger unchanged.
    pub rate: u8,
    /// Normal formations. The first five slots use their probability out of 64;
    /// the sixth slot takes the remainder.
    pub normal: [EncounterSlot; 6],
    /// Back attack formations.
    pub back_attacks: [EncounterSlot; 2],
    /// Side attack formation.
    pub side_attack: EncounterSlot,
    /// Pincer attack formation.
    pub pincer_attack: EncounterSlot,
    /// Zero padding to the 24-byte table stride.
    #[br(temp, assert(padding == 0, "encounter table padding is not zero"))]
    #[bw(calc = 0u16)]
    padding: u16,
}

/// Formation and probability of an encounter slot.
#[derive(BinRead, BinWrite, Debug, Clone)]
#[br(map = |raw: u16| Self { formation: raw & 0x03ff, probability: (raw >> 10) as u8 })]
#[bw(try_map = |slot: &Self| match slot.formation <= 0x03ff && slot.probability < 64 {
    true => Ok(slot.formation | (u16::from(slot.probability) << 10)),
    false => Err("encounter slot formation or probability is out of range"),
})]
pub struct EncounterSlot {
    /// Scene battle formation ID, from 0 through 1023.
    pub formation: u16,
    /// Chance out of 64, from 0 through 63.
    pub probability: u8,
}
