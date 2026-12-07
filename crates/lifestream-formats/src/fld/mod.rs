//! Parser for FF7 field files (`.fld`).
//!
//! A field file is the primary container for an explorable location in FF7.
//! Each field (e.g. `"md1stin"` — the Sector 1 reactor opening) is stored as
//! a single LZSS-compressed binary blob that, once decompressed, contains a
//! section table pointing to 9 independently-parseable sections:
//!
//! | Index | Section | Module | Description |
//! |-------|---------|--------|-------------|
//! | 0 | Script | [`script`] | Entity definitions with script entry offsets, shared script bytecode arena, and dialog text |
//! | 1 | Camera | [`camera`] | Camera records with orientation, origin, screen offsets, and focal length |
//! | 2 | Model | [`model`] | Field model names, scales, lights, and animation lists |
//! | 3 | Palette | [`palette`] | RGB555 color palettes for background textures |
//! | 4 | Walkmesh | [`walkmesh`] | Navigation mesh triangles with neighbor connectivity |
//! | 5 | Legacy tiles | [`tiles`] | Compact tile tables that the PC game loads but does not draw |
//! | 6 | Encounter | [`encounter`] | Random battle encounter tables and probabilities |
//! | 7 | Map | [`map`] | Field name, exits, triggers, arrows, and camera range |
//! | 8 | Background | [`background`] | Background layers, textures (256x256), and tile data |
//!
//! The module has two layers:
//!
//! - [`FieldFile`] is the lossless layer. Its sections read and write every
//!   byte of the decompressed file; editors and compilers use it.
//! - [`FLD`] is the consumer view for the engine. It converts [`FieldFile`]:
//!   it filters unused table slots, decodes palette colors, and applies
//!   palette transparency. If a palette has its transparency flag enabled,
//!   the first color becomes fully transparent and all previously-transparent
//!   pixels adopt the original first color.
//!
mod background;
mod camera;
mod container;
mod edit;
mod encounter;
pub mod map;
mod model;
mod palette;
mod script;
mod tiles;
mod walkmesh;

use crate::common::image::{Color, PixelFormat};
use crate::Parsable;
use anyhow::Result;
use binrw::BinRead;
use std::io::Cursor;

use crate::common::text::{Field as FieldText, Text};
pub use background::{
    Background, BackgroundSection, Layer, Layer1, Layer2, Layer3, Texture, TextureEntry, Tile,
    TileBlendMode, Transparency,
};
pub use camera::{Camera, CameraSection};
pub use container::FieldFile;
pub use edit::EditableField;
pub use encounter::{EncounterSection, EncounterSlot, EncounterTable};
use map::{Arrow, ArrowType, CameraRange, Exit, ParallaxConfig, Trigger};
pub use map::{CameraDiagonalRestriction, MapSection};
pub use model::{
    AnimationName, ModelColor, ModelData, ModelLight, ModelSection, ModelType, MODEL_FPS,
};
pub use palette::PaletteSection;
use script::ScriptSection;
pub use script::{Akao, AkaoEntry, Entity, ENTITY_SCRIPT_COUNT};
pub use tiles::{LegacyTileSection, LegacyTiles, TileRun};
use walkmesh::Sector;
pub use walkmesh::WalkmeshSection;

#[derive(Debug)]
/// Representation of a field (`.fld`) file.
pub struct FLD {
    /// Field name identifier from the map section.
    pub name: String,
    /// Model entries used by the field.
    pub models: Vec<ModelData>,
    /// Scripted entities defined in the field.
    pub entities: Vec<Entity>,
    /// Shared script bytecode arena for all entity script entries.
    pub script_arena: Vec<u8>,
    /// AKAO entries stored in the script section.
    pub akao_entries: Vec<AkaoEntry>,
    /// Field dialog text entries from the script section.
    pub dialogs: Vec<Text<FieldText>>,

    /// Palettes used by background textures.
    pub palette: Vec<Vec<Color>>,
    // pub background: Layer,
    /// Pixel format used for background textures.
    pub pixel_format: PixelFormat,
    /// Raw background textures, if present.
    pub textures: Vec<Option<Texture>>,
    /// Background layers.
    pub layers: [Option<Layer>; 4],

    /// Walkmesh sectors for navigation.
    pub walkmesh: Vec<Sector>,
    /// Trigger volumes in the field.
    pub triggers: Vec<Trigger>,
    /// Raw exit definitions indexed by serialized map-section slot.
    pub raw_exits: [Exit; 12],
    /// Exit definitions for field transitions.
    pub exits: Vec<Exit>,
    /// Exit-arrow visibility bytes indexed by raw exit trigger slot.
    pub exit_arrow_visibility: [u8; 12],
    /// Raw map-arrow records indexed by serialized map-section slot.
    pub raw_arrows: [Arrow; 12],
    /// Enabled map-arrow records used for direction cues.
    pub arrows: Vec<Arrow>,
    /// Encounter tables for battle configuration.
    pub encounters: [EncounterTable; 2],

    /// Camera records.
    ///
    /// The original PC runtime loads record 0 at field init and keeps later
    /// viewport motion in the map section's scroll state.
    pub cameras: Vec<Camera>,
    /// Camera range limits.
    pub camera_range: CameraRange,
    /// Diagonal camera-window restriction from section-7 byte `+0x14`.
    pub camera_diagonal_restriction: CameraDiagonalRestriction,
    /// Parallax scrolling configuration for layers 2 and 3.
    /// Index 0 is layer 2, index 1 is layer 3. [`None`] when the
    /// layer has zero-sized parallax dimensions.
    pub parallax: [Option<ParallaxConfig>; 2],
    /// Coordinate scale applied to model data.
    pub coordinate_scale: u16,
    /// Default camera focus height.
    pub camera_focus_height: i16,
    /// Control direction flags.
    pub control_direction: u8,
}

impl Parsable for FLD {
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        let mut data = Vec::new();
        reader.read_to_end(&mut data)?;
        FLD::from_file(FieldFile::from_compressed(&data)?)
    }
}

impl FLD {
    /// Builds the consumer view of a field file.
    ///
    /// Fails when the script section cannot be read.
    pub fn from_file(file: FieldFile) -> Result<Self> {
        let script_section = ScriptSection::read_le(&mut Cursor::new(&file.script))?;
        let mut palette = file.palettes.colors();
        let background = file.background;

        // If the transparency flag is set for a palette, the first color in the palette is
        // replaced with the color value 0 (i.e., completely transparent) and
        // all instances of the color value 0 are replaced with the first color in the palette.
        for (i, p) in palette
            .iter_mut()
            .enumerate()
            .filter(|(_, p)| !p.is_empty())
        {
            match background
                .transparency_flags
                .get(i)
                .unwrap_or(&Transparency::Disabled)
            {
                Transparency::Disabled => continue,
                Transparency::Enabled => {
                    let transparent_color = p[0];
                    p.iter_mut()
                        .filter(|c| **c == Color::default())
                        .for_each(|c| *c = transparent_color);
                    p[0] = Color::default();
                }
            }
        }

        let map = file.map;
        let (exit_arrow_visibility, raw_arrows) = match map.arrow_tail {
            Some(tail) => (tail.exit_arrow_visibility, tail.arrows),
            None => ([0; 12], Default::default()),
        };
        let parallax = |width: u16,
                        height: u16,
                        initial_scroll_x: i16,
                        initial_scroll_y: i16,
                        parallax_multiplier_x: i16,
                        parallax_multiplier_y: i16| {
            (width > 0 && height > 0).then_some(ParallaxConfig {
                width,
                height,
                initial_scroll_x,
                initial_scroll_y,
                parallax_multiplier_x,
                parallax_multiplier_y,
            })
        };

        Ok(FLD {
            name: map.name.to_lowercase(),
            palette,
            pixel_format: background.pixel_format,
            layers: [
                Some(Layer::from(background.background)),
                background.layer1.map(Layer::from),
                background.layer2.map(Layer::from),
                background.layer3.map(Layer::from),
            ],
            textures: background.textures.into_iter().map(|t| t.texture).collect(),
            walkmesh: file.walkmesh.sectors(),
            models: file.models.models,
            coordinate_scale: file.models.model_scale,
            entities: script_section.get_entities(),
            script_arena: script_section.get_script_arena(),
            akao_entries: script_section.get_akao_entries(),
            dialogs: script_section.get_dialogs(),
            encounters: file.encounters.encounter_tables,
            triggers: map
                .raw_triggers
                .into_iter()
                .filter(|trigger| trigger.register_index != 0xFF)
                .collect(),
            exits: map
                .raw_exits
                .iter()
                .filter(|exit| exit.destination_field_id != 0x7FFF)
                .cloned()
                .collect(),
            raw_exits: map.raw_exits,
            exit_arrow_visibility,
            arrows: raw_arrows
                .iter()
                .filter(|arrow| arrow.arrow_type != ArrowType::Disabled)
                .cloned()
                .collect(),
            raw_arrows,
            cameras: file.camera.cameras,
            camera_range: map.camera_range,
            camera_diagonal_restriction: map.camera_diagonal_restriction,
            parallax: [
                parallax(
                    map.layer2_parallax_width,
                    map.layer2_parallax_height,
                    map.layer2_initial_scroll_x,
                    map.layer2_initial_scroll_y,
                    map.layer2_parallax_multiplier_x,
                    map.layer2_parallax_multiplier_y,
                ),
                parallax(
                    map.layer3_parallax_width,
                    map.layer3_parallax_height,
                    map.layer3_initial_scroll_x,
                    map.layer3_initial_scroll_y,
                    map.layer3_parallax_multiplier_x,
                    map.layer3_parallax_multiplier_y,
                ),
            ],
            camera_focus_height: map.camera_focus_height,
            control_direction: map.control_direction,
        })
    }
}

/// Reads a NUL-padded ASCII name and rejects bytes after the first NUL.
fn fixed_text_from_bytes(bytes: &[u8]) -> Result<String, String> {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    let (text, padding) = bytes.split_at(end);
    if padding.iter().any(|byte| *byte != 0) || !text.is_ascii() {
        return Err(format!(
            "fixed-width name {bytes:02x?} is not NUL-padded ASCII"
        ));
    }
    String::from_utf8(text.to_vec()).map_err(|error| error.to_string())
}

/// Writes an ASCII name NUL-padded to `N` bytes.
fn fixed_text_to_bytes<const N: usize>(text: &str) -> Result<[u8; N], String> {
    if text.len() > N || !text.is_ascii() || text.contains('\0') {
        return Err(format!(
            "`{text}` is not an ASCII name of at most {N} bytes"
        ));
    }
    let mut bytes = [0u8; N];
    bytes[..text.len()].copy_from_slice(text.as_bytes());
    Ok(bytes)
}
