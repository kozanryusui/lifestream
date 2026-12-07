//! Executable-owned shop data parsing lives here.
//!
//! This module translates known virtual addresses through PE section metadata
//! and returns development-tool records. Runtime crates consume committed JSON
//! generated from these records and never read the executable.

use anyhow::{anyhow, Result};
use binrw::{BinRead, BinReaderExt};
use std::io::{Read, Seek, SeekFrom};

/// Number of shop definitions in the English executable.
pub const SHOP_COUNT: usize = 66;
/// Number of offer slots reserved by each shop record.
pub const SHOP_OFFER_CAPACITY: usize = 10;
/// Number of defined normal-item prices before executable padding.
pub const ITEM_PRICE_COUNT: usize = 320;
/// Number of materia prices in the executable table.
pub const MATERIA_PRICE_COUNT: usize = 128;

/// Executable data required to generate shop runtime resources.
#[derive(Debug)]
pub struct ShopExecutableData {
    /// Shop records in field `MENU 0x08` identifier order.
    pub shops: Vec<ExecutableShop>,
    /// Normal-item buy prices in unified item identifier order.
    pub item_prices: Vec<u32>,
    /// Materia buy prices in materia identifier order.
    pub materia_prices: Vec<u32>,
}

/// Executable shop record after inactive offer slots are removed.
#[derive(Debug)]
pub struct ExecutableShop {
    /// Index into the shop titles of the localization crate.
    pub title_index: u8,
    /// Message-set index multiplied by raw stride `0x1CC` by the renderer.
    pub _message_set_index: u8,
    /// Active offers in display order.
    pub offers: Vec<ExecutableShopOffer>,
}

/// Object offered by a shop record.
#[derive(Debug)]
pub enum ExecutableShopOffer {
    /// Unified normal-item identifier in `0x000..=0x13F`.
    Item(u16),
    /// Materia identifier stored in the low byte of the raw object identifier.
    Materia(u8),
}

/// PE COFF header fields needed to locate the optional header and section table.
#[derive(BinRead)]
#[br(little)]
struct CoffHeader {
    /// Target machine identifier.
    _machine: u16,
    /// Number of following [`SectionHeader`] records.
    section_count: u16,
    /// COFF timestamp.
    _timestamp: u32,
    /// Symbol-table file offset.
    _symbol_table: u32,
    _symbol_count: u32,
    /// Optional-header byte length.
    optional_header_size: u16,
    /// COFF characteristic flags.
    _characteristics: u16,
}

/// PE section metadata used for virtual-address translation.
#[derive(BinRead)]
#[br(little)]
struct SectionHeader {
    /// Eight-byte PE section name.
    _name: [u8; 8],
    /// Mapped section byte length.
    virtual_size: u32,
    /// Section-relative virtual address.
    virtual_address: u32,
    /// File-backed section byte length.
    raw_size: u32,
    /// File offset of section data.
    raw_offset: u32,
    /// Relocation table file offset.
    _relocations: u32,
    /// Line-number table file offset.
    _line_numbers: u32,
    /// Relocation entry count.
    _relocation_count: u16,
    /// Line-number entry count.
    _line_number_count: u16,
    /// Section characteristic flags.
    _characteristics: u32,
}

/// PE address translator for file-backed sections.
struct PeLayout {
    /// Preferred image base added to section-relative virtual addresses.
    image_base: u32,
    /// File section records in header order.
    sections: Vec<SectionHeader>,
}

impl ShopExecutableData {
    /// Parses all executable-owned shop records from a PE image.
    pub fn parse<R>(reader: &mut R) -> Result<Self>
    where
        R: Read + Seek,
    {
        let pe = PeLayout::parse(reader)?;
        let shops = read_shops(reader, &pe)?;
        let prices = read_u32_table(reader, &pe, 0x0092_4E58, 384)?;
        if prices
            .get(ITEM_PRICE_COUNT..)
            .is_none_or(|padding| padding.iter().any(|price| *price != u32::MAX))
        {
            return Err(anyhow!("normal-item price padding is not 0xFFFFFFFF"));
        }
        let item_prices = prices[..ITEM_PRICE_COUNT].to_vec();
        let materia_prices = read_u32_table(reader, &pe, 0x0092_5458, MATERIA_PRICE_COUNT)?;

        Ok(Self {
            shops,
            item_prices,
            materia_prices,
        })
    }
}

impl PeLayout {
    /// Parses the PE image base and section headers.
    fn parse<R>(reader: &mut R) -> Result<Self>
    where
        R: Read + Seek,
    {
        reader.seek(SeekFrom::Start(0x3C))?;
        let pe_offset: u32 = reader.read_le()?;
        reader.seek(SeekFrom::Start(u64::from(pe_offset)))?;
        let signature: u32 = reader.read_le()?;
        if signature != 0x0000_4550 {
            return Err(anyhow!("input is not a PE executable"));
        }
        let coff = CoffHeader::read(reader)?;
        let optional_start = reader.stream_position()?;
        let optional_magic: u16 = reader.read_le()?;
        if optional_magic != 0x010B {
            return Err(anyhow!("only PE32 executable images are supported"));
        }
        reader.seek(SeekFrom::Start(optional_start + 28))?;
        let image_base: u32 = reader.read_le()?;
        reader.seek(SeekFrom::Start(
            optional_start + u64::from(coff.optional_header_size),
        ))?;
        let mut sections = Vec::with_capacity(usize::from(coff.section_count));
        for _ in 0..coff.section_count {
            sections.push(SectionHeader::read(reader)?);
        }
        Ok(Self {
            image_base,
            sections,
        })
    }

    /// Translates an image virtual address into a file offset.
    fn file_offset(&self, address: u32, size: usize) -> Result<u64> {
        let relative = address
            .checked_sub(self.image_base)
            .ok_or_else(|| anyhow!("virtual address {address:#010x} precedes the image base"))?;
        let size =
            u32::try_from(size).map_err(|_| anyhow!("requested executable range is too large"))?;
        for section in &self.sections {
            let span = section.virtual_size.max(section.raw_size);
            let Some(end) = relative.checked_add(size) else {
                continue;
            };
            let Some(section_end) = section.virtual_address.checked_add(span) else {
                continue;
            };
            if relative >= section.virtual_address && end <= section_end {
                let in_section = relative - section.virtual_address;
                if in_section
                    .checked_add(size)
                    .is_none_or(|value| value > section.raw_size)
                {
                    return Err(anyhow!("virtual range {address:#010x} is not file-backed"));
                }
                return Ok(u64::from(section.raw_offset + in_section));
            }
        }
        Err(anyhow!(
            "virtual range {address:#010x} is outside PE sections"
        ))
    }
}

/// Reads and validates the fixed 66-entry shop table.
fn read_shops<R>(reader: &mut R, pe: &PeLayout) -> Result<Vec<ExecutableShop>>
where
    R: Read + Seek,
{
    reader.seek(SeekFrom::Start(
        pe.file_offset(0x0092_3418, SHOP_COUNT * 0x54)?,
    ))?;
    let mut shops = Vec::with_capacity(SHOP_COUNT);
    for shop_index in 0..SHOP_COUNT {
        let title_index: u8 = reader.read_le()?;
        let message_set_index: u8 = reader.read_le()?;
        let offer_count: u16 = reader.read_le()?;
        if !(1..=8).contains(&title_index) || message_set_index != 0 || offer_count > 10 {
            return Err(anyhow!("invalid shop header at index {shop_index}"));
        }
        let mut offers = Vec::with_capacity(usize::from(offer_count));
        for offer_index in 0..SHOP_OFFER_CAPACITY {
            let kind: u16 = reader.read_le()?;
            let unused: u16 = reader.read_le()?;
            let object_id: u32 = reader.read_le()?;
            if offer_index < usize::from(offer_count) {
                if unused != 0 {
                    return Err(anyhow!(
                        "shop {shop_index} offer {offer_index} has nonzero padding"
                    ));
                }
                match kind {
                    0 if object_id <= 0x13F => {
                        offers.push(ExecutableShopOffer::Item(object_id as u16))
                    }
                    1 if object_id <= 0x7F => {
                        offers.push(ExecutableShopOffer::Materia(object_id as u8))
                    }
                    _ => return Err(anyhow!("shop {shop_index} offer {offer_index} is invalid")),
                }
            } else if kind != 0 || unused != 0 || object_id != 0 {
                return Err(anyhow!(
                    "shop {shop_index} inactive offer {offer_index} is not empty"
                ));
            }
        }
        shops.push(ExecutableShop {
            title_index,
            _message_set_index: message_set_index,
            offers,
        });
    }
    Ok(shops)
}

/// Reads a little-endian `u32` table at `address`.
fn read_u32_table<R>(reader: &mut R, pe: &PeLayout, address: u32, count: usize) -> Result<Vec<u32>>
where
    R: Read + Seek,
{
    reader.seek(SeekFrom::Start(pe.file_offset(address, count * 4)?))?;
    (0..count)
        .map(|_| reader.read_le().map_err(Into::into))
        .collect()
}
