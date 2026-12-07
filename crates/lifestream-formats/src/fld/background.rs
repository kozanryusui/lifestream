//! Background layer parsing for FF7 field files.
//!
//! Field backgrounds are composed of up to 4 layers of 2D tiles rendered on
//! top of each other. Each layer is a collection of [`Tile`] entries that
//! reference a region within one of up to 42 [`Texture`] pages (each 256x256
//! pixels). Tiles specify:
//!
//! - Screen position (x, y) and z-order for depth sorting
//! - Source coordinates within the texture page
//! - A palette index (for paletted pixel formats)
//! - Alternate texture-page selection, blend conversion, and visibility flags
//!   for dynamic show/hide behavior
//!
//! The section starts with a `PALETTE` magic marker (transparency flags),
//! then the `BACK` base layer, optional overlay layers 1–3, a `TEXTURE`
//! section with 42 texture entries, and an `END` marker.
//!
//! [`BackgroundSection`] reads and writes without loss. Reading rejects data
//! the writer cannot reproduce: flag values other than 0 and 1 and nonzero
//! padding.
//!
use crate::common::image::{Color, PixelData, PixelFormat};
use anyhow::Result;

use binrw::{binrw, BinRead, BinWrite};

#[binrw]
#[derive(Debug)]
#[brw(magic(0u16))]
/// Background section containing layers and textures.
pub struct BackgroundSection {
    /// Pixel format word of the section: 1 in fields with palettes, 2 in the 14 fields without.
    pub pixel_format: PixelFormat,
    /// Base-layer presence flag. Always set in stock; the parser reads the base
    /// layer regardless of the flag, and the PC behavior for a clear flag is not
    /// verified.
    #[br(try_map = flag_from_u8)]
    #[bw(map = |flag: &bool| u8::from(*flag))]
    pub base_present: bool,
    #[brw(magic(b"PALETTE"))]
    #[br(count = 20)]
    #[bw(assert(transparency_flags.len() == 20, "a background has exactly 20 transparency flags"))]
    /// Source-index-zero transparency flag of each palette row; always 20 entries.
    pub transparency_flags: Vec<Transparency>,
    #[brw(magic(b"\0\0\0\0BACK"))]
    /// Base background layer data.
    pub background: Background,
    #[br(temp, assert(layer1_present <= 1, "layer presence byte is not 0 or 1"))]
    #[bw(calc = u8::from(layer1.is_some()))]
    layer1_present: u8,
    #[br(if(layer1_present == 1))]
    /// Optional first overlay layer. Present in every stock field, also without tiles.
    pub layer1: Option<Layer1>,
    #[br(temp, assert(layer2_present <= 1, "layer presence byte is not 0 or 1"))]
    #[bw(calc = u8::from(layer2.is_some()))]
    layer2_present: u8,
    #[br(if(layer2_present == 1))]
    /// Optional second overlay layer.
    pub layer2: Option<Layer2>,
    #[br(temp, assert(layer3_present <= 1, "layer presence byte is not 0 or 1"))]
    #[bw(calc = u8::from(layer3.is_some()))]
    layer3_present: u8,
    #[br(if(layer3_present == 1))]
    /// Optional third overlay layer.
    pub layer3: Option<Layer3>,
    #[brw(magic(b"TEXTURE"))]
    #[br(count = 42)]
    #[bw(assert(textures.len() == 42, "a background has exactly 42 texture slots"))]
    /// Texture slots referenced by tiles; always 42 entries.
    pub textures: Vec<TextureEntry>,
    #[brw(magic(b"END"))]
    #[br(temp)]
    #[bw(calc = ())]
    end_magic: (),
}

/// Reads a flag byte and rejects values other than 0 and 1.
fn flag_from_u8(value: u8) -> Result<bool, String> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(format!("flag byte {value} is not 0 or 1")),
    }
}

/// Reads a flag word and rejects values other than 0 and 1.
fn flag_from_u16(value: u16) -> Result<bool, String> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(format!("flag word {value} is not 0 or 1")),
    }
}

#[derive(Clone, Copy, Debug, BinRead, BinWrite)]
#[brw(repr = u8)]
/// Palette transparency flag.
pub enum Transparency {
    /// Transparency disabled.
    Disabled = 0,
    /// Transparency enabled.
    Enabled = 1,
}

#[binrw]
#[derive(Debug)]
/// Base background layer tiles.
pub struct Background {
    /// Layer width in pixels.
    pub width: u16,
    /// Layer height in pixels.
    pub height: u16,
    #[br(temp)]
    #[bw(try_calc = u16::try_from(tiles.len()))]
    tile_count: u16,
    /// Unused header word: 1 in fields with palettes, 2 in the 14 fields
    /// without. The PC game caches it but tile drawing does not read it.
    pub unused_mode: u16,
    #[brw(magic(0u32))]
    #[br(count = tile_count as usize)]
    /// Tiles of the layer.
    pub tiles: Vec<Tile>,
}

#[binrw]
#[derive(Debug)]
/// Layer 1 tile data with its texture-page ranges.
///
/// Page ranges are half-open texture-page index ranges. The PC game reads
/// only the paletted transparent range, to refresh page colors after palette
/// writes; the other ranges are unused, and stock values vary.
pub struct Layer1 {
    /// Layer width in pixels.
    pub width: u16,
    /// Layer height in pixels.
    pub height: u16,
    #[br(temp)]
    #[bw(try_calc = u16::try_from(tiles.len()))]
    tile_count: u16,
    /// Start of the paletted page range. Unused.
    pub paletted_index_min: u16,
    /// End of the paletted page range. Unused.
    pub paletted_index_max: u16,
    /// Start of the paletted page range that is refreshed after palette writes.
    pub paletted_transparent_index_min: u16,
    /// End of the paletted page range that is refreshed after palette writes.
    pub paletted_transparent_index_max: u16,
    /// Start of the direct-color page range. Unused.
    pub direct_index_min: u16,
    /// End of the direct-color page range. Unused.
    pub direct_index_max: u16,
    /// Start of the direct-color transparent page range. Unused.
    pub direct_transparent_index_min: u16,
    /// End of the direct-color transparent page range. Unused.
    pub direct_transparent_index_max: u16,
    #[brw(magic(0u32))]
    #[br(count = tile_count as usize)]
    /// Tiles of the layer.
    pub tiles: Vec<Tile>,
}

#[binrw]
#[derive(Debug)]
/// Layer 2 tile data
pub struct Layer2 {
    /// Layer width in pixels.
    pub width: u16,
    /// Layer height in pixels.
    pub height: u16,
    #[br(temp)]
    #[bw(try_calc = u16::try_from(tiles.len()))]
    tile_count: u16,
    #[brw(magic(b"\0\0\0\0\0\0\0\0\0\0\0\0\0\0"))]
    #[br(count = tile_count as usize)]
    /// Tiles of the layer.
    pub tiles: Vec<Tile>,
}

#[binrw]
#[derive(Debug)]
/// Layer 3 tile data with its texture-page ranges.
///
/// Page ranges are half-open texture-page index ranges. The PC game reads
/// only the paletted range; the direct-color range is unused.
pub struct Layer3 {
    /// Layer width in pixels.
    pub width: u16,
    /// Layer height in pixels.
    pub height: u16,
    #[br(temp)]
    #[bw(try_calc = u16::try_from(tiles.len()))]
    tile_count: u16,
    #[brw(magic(0u16))]
    /// Start of the paletted page range that is refreshed after palette writes.
    pub paletted_blending_index_min: u16,
    /// End of the paletted page range that is refreshed after palette writes.
    pub paletted_blending_index_max: u16,
    /// Start of the direct-color page range. Unused.
    pub direct_blending_index_min: u16,
    /// End of the direct-color page range. Unused.
    pub direct_blending_index_max: u16,
    #[brw(magic(0u32))]
    #[br(count = tile_count as usize)]
    /// Tiles of the layer.
    pub tiles: Vec<Tile>,
}

#[derive(Debug)]
/// Simplified layer representation used by the parser output.
pub struct Layer {
    /// Layer width in pixels.
    pub width: u16,
    /// Layer height in pixels.
    pub height: u16,
    /// Tiles that make up the layer.
    pub tiles: Vec<Tile>,
}

impl From<Background> for Layer {
    fn from(value: Background) -> Self {
        Self {
            width: value.width,
            height: value.height,
            tiles: value.tiles,
        }
    }
}

impl From<Layer1> for Layer {
    fn from(value: Layer1) -> Self {
        Self {
            width: value.width,
            height: value.height,
            tiles: value.tiles,
        }
    }
}

impl From<Layer2> for Layer {
    fn from(value: Layer2) -> Self {
        Self {
            width: value.width,
            height: value.height,
            tiles: value.tiles,
        }
    }
}

impl From<Layer3> for Layer {
    fn from(value: Layer3) -> Self {
        Self {
            width: value.width,
            height: value.height,
            tiles: value.tiles,
        }
    }
}

#[binrw]
#[derive(Debug, Clone, Eq, PartialEq)]
/// A single background tile describing texture placement.
pub struct Tile {
    /// Tile position on the layer in FF7 field pixels on the X axis.
    pub position_x: i16,
    /// Tile position on the layer in FF7 field pixels on the Y axis.
    pub position_y: i16,
    /// Source X in texture pixels for a legacy drawing path that the PC game does not use.
    pub legacy_source_x: u16,
    /// Source Y in texture pixels for a legacy drawing path that the PC game does not use.
    pub legacy_source_y: u16,
    /// Primary source texture X coordinate in texture pixels.
    pub source_x: u16,
    /// Primary source texture Y coordinate in texture pixels.
    pub source_y: u16,
    /// Alternate source texture X coordinate in texture pixels.
    pub source_x2: u16,
    /// Alternate source texture Y coordinate in texture pixels.
    pub source_y2: u16,
    /// Unused width word: 16 in layer 1, 32 in layers 2 and 3, varying in
    /// layer 0. Texture page metadata controls the drawn tile size.
    pub unused_width: u16,
    /// Unused height word: 16 in layer 1, 32 in layers 2 and 3, varying in layer 0.
    pub unused_height: u16,
    /// Active palette slot used for paletted textures.
    pub active_palette_index: u16,
    /// Sprite id used for depth sorting in the field renderer.
    pub z_order: u16,
    /// Background-state register index used for conditional visibility; [`Tile::visibility`] decodes it.
    pub visibility_register_index: u8,
    /// Bitmask within [`Tile::visibility_register_index`] used for conditional visibility.
    pub visibility_bitmask: u8,
    /// Alternate texture-page selector.
    #[br(try_map = flag_from_u8)]
    #[bw(map = |flag: &bool| u8::from(*flag))]
    pub alternate_texture_page: bool,
    /// Runtime metadata byte from serialized byte `0x1b`.
    pub texture_page_metadata: u8,
    /// Blend/conversion selector used when [`Tile::alternate_texture_page`] is set.
    pub blend_mode: TileBlendMode,
    /// Primary texture page index in the field background texture table.
    pub texture_index: u16,
    /// Alternate texture page index in the field background texture table.
    pub texture_index2: u16,
    /// Pixel format for the source texture page.
    pub pixel_format: PixelFormat,
    /// Raw runtime z-depth slot in renderer depth units.
    ///
    /// The executable stores this value divided by `10000000` in the runtime
    /// tile record. The value is not a linear field-camera distance.
    pub runtime_z_depth_1: u32,
    /// Normalized source U coordinate in units of `1/10000000` of the texture page width.
    ///
    /// Usually `source_x * 10000000 / 256` of the selected page coordinates,
    /// but three stock tiles differ, so the value is kept as stored.
    pub source_u: u32,
    /// Normalized source V coordinate in units of `1/10000000` of the texture page height.
    pub source_v: u32,
    #[br(temp, assert(padding == 0, "tile padding is not zero"))]
    #[bw(calc = 0u32)]
    padding: u32,
}

impl Tile {
    /// Returns the background-state bits that show the tile, or `None` when it always shows.
    ///
    /// Register index 0 shows the tile always.
    pub fn visibility(&self) -> Option<TileVisibility> {
        (self.visibility_register_index != 0).then_some(TileVisibility {
            register: self.visibility_register_index,
            bitmask: self.visibility_bitmask,
        })
    }
}

/// Selects the background-state bits that show a tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileVisibility {
    /// Background-state register.
    pub register: u8,
    /// Bits of the register that show the tile.
    pub bitmask: u8,
}

#[binrw]
#[derive(Debug)]
/// Texture entry wrapper with an enabled flag.
pub struct TextureEntry {
    #[br(temp, assert(enabled <= 1, "texture presence word is not 0 or 1"))]
    #[bw(calc = u16::from(texture.is_some()))]
    enabled: u16,
    #[br(if(enabled == 1))]
    /// Texture data when the entry is enabled.
    pub texture: Option<Texture>,
}

const TEXTURE_WIDTH: usize = 256;
const TEXTURE_HEIGHT: usize = 256;

#[binrw]
#[derive(Debug)]
/// Texture data referenced by background tiles.
pub struct Texture {
    #[br(try_map = flag_from_u16)]
    #[bw(map = |flag: &bool| u16::from(*flag))]
    /// Whether tiles on this page draw 32 by 32 pixel quads instead of 16 by 16.
    pub big: bool,
    /// Pixel format of the stored texture data.
    pub pixel_format: PixelFormat,
    #[br(count = PixelFormat::required_space(TEXTURE_WIDTH * TEXTURE_HEIGHT, &pixel_format), map = |v: Vec<u8>| PixelData::from_vec(v, &pixel_format))]
    #[bw(map = |data: &PixelData| data.bytes().to_vec())]
    /// Raw pixel data in the stored pixel format.
    pub pixel_data: PixelData,
    #[br(calc = TEXTURE_WIDTH)]
    #[bw(ignore)]
    /// Texture width in pixels.
    pub width: usize,
    #[br(calc = TEXTURE_HEIGHT)]
    #[bw(ignore)]
    /// Texture height in pixels.
    pub height: usize,
}

impl Texture {
    /// Returns a copy with pixel data converted to BGRA8888.
    pub fn to_rgba(&self) -> Result<Self> {
        let rgba = self.pixel_data.decode_rgba(self.width, self.height, None)?;
        Ok(Self {
            big: self.big,
            pixel_format: PixelFormat::BGRA8888,
            pixel_data: PixelData::from_vec(rgba.into_vec(), &PixelFormat::BGRA8888),
            width: self.width,
            height: self.height,
        })
    }

    /// Applies a palette to paletted data and returns BGRA8888 output.
    pub fn apply_palette(&self, palette: &[Color]) -> Result<Self> {
        let rgba = self
            .pixel_data
            .decode_rgba(self.width, self.height, Some(palette))?;
        Ok(Self {
            big: self.big,
            pixel_format: PixelFormat::BGRA8888,
            pixel_data: PixelData::from_vec(rgba.into_vec(), &PixelFormat::BGRA8888),
            width: self.width,
            height: self.height,
        })
    }

    /// Extracts a subtexture window from an RGBA texture.
    pub fn get_subtexture(&self, x: usize, y: usize, width: usize, height: usize) -> Result<Self> {
        if self.pixel_format != PixelFormat::BGRA8888 {
            return Err(anyhow::anyhow!(
                "Cannot generate subtexture for non-RGBA textures"
            ));
        }
        let data = self.pixel_data.bytes();

        if x + width > self.width || y + height > self.height {
            return Err(anyhow::anyhow!(
                "Requested subtexture ({}, {}) ({}, {}) window out of range for texture size ({}, {})",
                x,
                y,
                width,
                height,
                self.width,
                self.height
            ));
        }

        let mut out = vec![0; width * height * 4];
        let line_size = width * 4;
        for i in 0..height {
            let offset_src = ((y + i) * self.width + x) * 4;
            let offset_dest = i * width * 4;
            out[offset_dest..offset_dest + line_size]
                .copy_from_slice(&data[offset_src..offset_src + line_size]);
        }

        Ok(Self {
            big: self.big,
            pixel_format: PixelFormat::BGRA8888,
            pixel_data: PixelData::from_vec(out, &PixelFormat::BGRA8888),
            width,
            height,
        })
    }
}

#[derive(BinRead, BinWrite, Debug, Clone, Copy, Eq, PartialEq)]
#[brw(repr = u16)]
/// Blend/conversion selectors used by alternate-page background tiles.
pub enum TileBlendMode {
    /// Selector `0`: alpha-blended alternate texture page.
    Blend = 0,
    /// Selector `1`: additive alternate texture page.
    Add,
    /// Selector `2`: inverse-color texture conversion followed by alpha blending.
    Subtract,
    /// Selector `3`: additive path; quarter-strength behavior is unknown.
    AddQuarter,
    /// Selector `34`: behavior is unknown.
    Unknown34 = 34,
    /// Selector `60`: behavior is unknown.
    Unknown60 = 60,
    /// Selector `349`: behavior is unknown.
    Unknown349 = 349,
    /// Selector `0xffff`: no alternate-page blend behavior.
    None = 0xFFFF,
}
