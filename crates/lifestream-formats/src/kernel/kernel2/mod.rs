//! Parser for the secondary kernel archive (`KERNEL2.BIN`).
//!
//! KERNEL2.BIN is an LZSS-compressed archive containing 18 text table
//! sections. Each section has a `u32` length prefix followed by raw text
//! data. Text entries within a section use a `u16` offset table.
//!
//! # Text sections (in order)
//!
//! | Index | Field | Encoding | Content |
//! |-------|-------|----------|---------|
//! | 0 | `command_descs` | Battle | Command descriptions |
//! | 1 | `magic_descs` | Battle | Magic/skill descriptions |
//! | 2 | `item_descs` | Battle | Item descriptions |
//! | 3 | `weapon_descs` | Battle | Weapon descriptions |
//! | 4 | `armor_descs` | Battle | Armor descriptions |
//! | 5 | `accessory_descs` | Battle | Accessory descriptions |
//! | 6 | `material_descs` | Battle | Materia descriptions |
//! | 7 | `key_item_descs` | Battle | Key item descriptions |
//! | 8 | `command_names` | Field | Command names |
//! | 9 | `skill_names` | Battle | Skill names (battle UI) |
//! | 10 | `item_names` | Field | Item names |
//! | 11 | `weapon_names` | Field | Weapon names |
//! | 12 | `armor_names` | Field | Armor names |
//! | 13 | `accessory_names` | Field | Accessory names |
//! | 14 | `material_names` | Field | Materia names |
//! | 15 | `key_item_names` | Field | Key item names |
//! | 16 | `battle_texts` | Battle | Battle-only script text |
//! | 17 | `summon_names` | Field | Summon attack names |
//!
//! "Battle" and "Field" refer to the text encoding variant used for
//! parsing (see [`Text<Battle>`](crate::common::text::Text) and
//! [`Text<Field>`](crate::common::text::Text)).
mod archive;

use crate::Parsable;
pub use archive::TextArchive;

use crate::common::compression::decompress_lzss;
use crate::common::text::{Battle, Character, Field, Text, TextType};
use anyhow::{anyhow, Result};
use binrw::{binread, BinRead};
use log::error;

#[derive(Debug)]
/// Representation of KERNEL2.BIN text tables.
pub struct Kernel2 {
    /// Command descriptions
    pub command_descs: Vec<Text<Battle>>,
    /// Magic descriptions
    pub magic_descs: Vec<Text<Battle>>,
    /// Item descriptions
    pub item_descs: Vec<Text<Battle>>,
    /// Weapon descriptions
    pub weapon_descs: Vec<Text<Battle>>,
    /// Armor descriptions
    pub armor_descs: Vec<Text<Battle>>,
    /// Accessory descriptions
    pub accessory_descs: Vec<Text<Battle>>,
    /// Materia descriptions
    pub material_descs: Vec<Text<Battle>>,
    /// Key item descriptions
    pub key_item_descs: Vec<Text<Battle>>,
    /// Command names of section 8 in field text encoding.
    pub command_names: Vec<Text<Field>>,
    /// Skill names for battle UI.
    pub skill_names: Vec<Text<Battle>>,
    /// Item names of section 10 in field text encoding.
    pub item_names: Vec<Text<Field>>,
    /// Weapon names of section 11 in field text encoding.
    pub weapon_names: Vec<Text<Field>>,
    /// Armor names of section 12 in field text encoding.
    pub armor_names: Vec<Text<Field>>,
    /// Accessory names of section 13 in field text encoding.
    pub accessory_names: Vec<Text<Field>>,
    /// Materia names
    pub material_names: Vec<Text<Field>>,
    /// Key item names of section 15 in field text encoding.
    pub key_item_names: Vec<Text<Field>>,
    /// Battle-only text entries used by scripts.
    pub battle_texts: Vec<Text<Battle>>,
    /// Summon attack names of section 17 in field text encoding.
    pub summon_names: Vec<Text<Field>>,
}

/// Number of text sections in a [`Kernel2`] file.
pub const KERNEL2_SECTION_COUNT: usize = 18;

impl Kernel2 {
    /// Returns the encoded entries of a text section in file order.
    ///
    /// Section `index` counts from 0 through 17 in the field order of
    /// [`Kernel2`]; other indices return `None`.
    pub fn section(&self, index: usize) -> Option<Vec<&[Character]>> {
        /// Borrows the encoded characters of each entry.
        fn entries<T: TextType>(texts: &[Text<T>]) -> Vec<&[Character]> {
            texts.iter().map(|text| text.text.as_slice()).collect()
        }
        Some(match index {
            0 => entries(&self.command_descs),
            1 => entries(&self.magic_descs),
            2 => entries(&self.item_descs),
            3 => entries(&self.weapon_descs),
            4 => entries(&self.armor_descs),
            5 => entries(&self.accessory_descs),
            6 => entries(&self.material_descs),
            7 => entries(&self.key_item_descs),
            8 => entries(&self.command_names),
            9 => entries(&self.skill_names),
            10 => entries(&self.item_names),
            11 => entries(&self.weapon_names),
            12 => entries(&self.armor_names),
            13 => entries(&self.accessory_names),
            14 => entries(&self.material_names),
            15 => entries(&self.key_item_names),
            16 => entries(&self.battle_texts),
            17 => entries(&self.summon_names),
            _ => return None,
        })
    }
}

impl Parsable for Kernel2 {
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("kernel2.bin")
    }

    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        let mut source = Vec::new();
        reader.read_to_end(&mut source)?;

        let mut sections = Vec::<Kernel2Section>::new();

        let data_decompressed = decompress_lzss(&source)?;
        let mut cursor = std::io::Cursor::new(&data_decompressed);
        while cursor.position() < data_decompressed.len() as u64 {
            sections.push(Kernel2Section::read_le(&mut cursor)?);
        }

        if sections.len() != 18 {
            return Err(anyhow!(
                "KERNEL2.BIN contains {} sections instead of 18",
                sections.len()
            ));
        }

        let kernel = Kernel2 {
            command_descs: TextSection::<Battle>::parse(&sections[0].data)?.texts,
            magic_descs: TextSection::<Battle>::parse(&sections[1].data)?.texts,
            item_descs: TextSection::<Battle>::parse(&sections[2].data)?.texts,
            weapon_descs: TextSection::<Battle>::parse(&sections[3].data)?.texts,
            armor_descs: TextSection::<Battle>::parse(&sections[4].data)?.texts,
            accessory_descs: TextSection::<Battle>::parse(&sections[5].data)?.texts,
            material_descs: TextSection::<Battle>::parse(&sections[6].data)?.texts,
            key_item_descs: TextSection::<Battle>::parse(&sections[7].data)?.texts,
            command_names: TextSection::<Field>::parse(&sections[8].data)?.texts,
            skill_names: TextSection::<Battle>::parse(&sections[9].data)?.texts,
            item_names: TextSection::<Field>::parse(&sections[10].data)?.texts,
            weapon_names: TextSection::<Field>::parse(&sections[11].data)?.texts,
            armor_names: TextSection::<Field>::parse(&sections[12].data)?.texts,
            accessory_names: TextSection::<Field>::parse(&sections[13].data)?.texts,
            material_names: TextSection::<Field>::parse(&sections[14].data)?.texts,
            key_item_names: TextSection::<Field>::parse(&sections[15].data)?.texts,
            battle_texts: TextSection::<Battle>::parse(&sections[16].data)?.texts,
            summon_names: TextSection::<Field>::parse(&sections[17].data)?.texts,
        };
        for (table_name, actual, expected) in [
            ("item descriptions", kernel.item_descs.len(), 128),
            ("weapon descriptions", kernel.weapon_descs.len(), 128),
            ("armor descriptions", kernel.armor_descs.len(), 32),
            ("accessory descriptions", kernel.accessory_descs.len(), 32),
            ("materia descriptions", kernel.material_descs.len(), 96),
            ("item names", kernel.item_names.len(), 128),
            ("weapon names", kernel.weapon_names.len(), 128),
            ("armor names", kernel.armor_names.len(), 32),
            ("accessory names", kernel.accessory_names.len(), 32),
            ("materia names", kernel.material_names.len(), 96),
        ] {
            if actual != expected {
                return Err(anyhow!(
                    "KERNEL2.BIN {table_name} table contains {actual} entries instead of {expected}"
                ));
            }
        }
        Ok(kernel)
    }
}

#[binread]
#[derive(Debug)]
struct Kernel2Section {
    #[br(temp)]
    length: u32,
    #[br(count = length)]
    data: Vec<u8>,
}

struct TextSection<S: TextType> {
    texts: Vec<Text<S>>,
}

impl<S> TextSection<S>
where
    S: TextType,
{
    fn parse_raw_texts(data: &[u8]) -> Result<(Vec<Vec<u8>>, Vec<usize>)> {
        if data.len() < 2 {
            error!("FieldTextSection is too short.");
            return Err(anyhow::anyhow!("FieldTextSection is too short."));
        }
        let text_count = u16::from_le_bytes([data[0], data[1]]) as usize / 2;
        if data.len() < text_count * 2 {
            error!("FieldTextSection headeris too short.");
            return Err(anyhow::anyhow!("FieldTextSection header is too short."));
        }

        let mut offsets = Vec::with_capacity(text_count);
        for chunk in data[..text_count * 2].chunks_exact(2) {
            offsets.push(u16::from_le_bytes([chunk[0], chunk[1]]) as usize);
        }
        offsets.push(data.len());

        let mut texts = Vec::<Vec<u8>>::with_capacity(text_count);
        for i in 0..text_count {
            let start = offsets[i];
            let end = offsets[i + 1];
            if end < start {
                error!("Invalid offsets in FieldTextSection.");
                return Err(anyhow::anyhow!("Invalid offsets in FieldTextSection."));
            }
            if end > data.len() {
                error!("Invalid offsets in FieldTextSection.");
                return Err(anyhow::anyhow!("Invalid offsets in FieldTextSection."));
            }

            texts.push(data[start..end].to_vec());
        }

        Ok((texts, offsets))
    }
}

impl TextSection<Field> {
    fn parse(data: &[u8]) -> Result<Self> {
        let (texts_raw, _) = TextSection::<Field>::parse_raw_texts(data)?;
        let mut texts = Vec::<Text<Field>>::with_capacity(texts_raw.len());
        for text in texts_raw {
            //let text = ;
            texts.push(Text::<Field>::parse(text.as_slice())?);
        }

        Ok(TextSection::<Field> { texts })
    }
}

impl TextSection<Battle> {
    /// Expands battle-text references before decoding each section string.
    fn parse(data: &[u8]) -> Result<Self> {
        let (texts_raw, offsets) = TextSection::<Battle>::parse_raw_texts(data)?;
        let mut texts = Vec::<Text<Battle>>::with_capacity(texts_raw.len());
        for (i, text) in texts_raw.iter().enumerate() {
            let text_decompressed = Text::<Battle>::decompress(text.as_slice(), data, offsets[i])?;
            texts.push(Text::<Battle>::parse(text_decompressed.as_slice())?);
        }

        Ok(TextSection::<Battle> { texts })
    }
}
