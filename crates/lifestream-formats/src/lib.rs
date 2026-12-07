//! Self-contained parsers for Final Fantasy 7 game data formats.
//!
//! This crate exposes game-domain values and data structures mirroring on-disk
//! formats. Parsers accept reader sources through [`Parsable::from_reader`],
//! byte slices through [`Parsable::from_bytes`], and paths through
//! [`Parsable::from_path`].
//!
//! # Supported formats
//!
//! | Type | Description |
//! |------|-------------|
//! | [`A`] | Field model skeletal animation clips (`.a`) |
//! | [`HRC`] | Skeleton and joint hierarchy definitions (`.hrc`) |
//! | [`P`] | Model polygon geometry and materials (`.p`) |
//! | [`RSD`] | Model resource descriptors linking geometry and textures (`.rsd`) |
//! | [`TEX`] | Texture pixel data with palette support (`.tex`) |
//! | [`TMD`] | PSX TMD models of the snowboard minigame (`.tmd`) |
//! | [`TIM`] | PSX TIM images (`.tim`) |
//! | [`FLD`] | Compressed field files containing background, camera, walkmesh, script, model, and map data |
//! | [`LGP`] | LGP archive reader for indexed file access |
//! | [`Scene`] | Battle scene archive (`scene.bin`) with enemy, formation, and attack data |
//! | [`Kernel1`] and [`Kernel2`] | Combined KERNEL.BIN and KERNEL2.BIN game data and text tables |
//! | [`MapList`] | Ordered field map identifiers (`maplist`) |
//! | [`FieldSizes`] | Field file allocation sizes (`flevel.siz`) |
//! | [`MovieCamera`] | Movie camera packet stream (`.cam`) |
//! | [`SoundAtlas`] | Sound effect atlas with WAV construction (`audio.fmt` and `audio.dat`) |
//! | [`TrackList`] | Ordered music track identifiers (`music.idx`) |
//! | [`TUT`] | Indexed tutorial menu instruction streams (`.tut`) |
//! | [`WindowBin`] | Glyph width table with a writer (`window.bin`) |
//! | [`WorldTerrainMap`] | MAP terrain blocks with native geometry and triangle attributes |
//! | [`WorldTerrainBootstrap`] | BOT initial terrain packets |
//! | [`WorldEvents`] | EV event directory and undecoded wordcode |
//! | [`WorldTextureAnimations`] | Terrain texture frame counts and timer divisors (`wm.ta`) |
//! | [`WorldFieldDestinations`] | World-to-field placements (`field.tbl`) |
//! | [`WorldEncounters`] | World encounter groups and formation metadata (`enc_w.bin`) |
//! | [`WorldAngleTable`] | Quantized world arctangent samples (`atn.tbl`) |
//! | [`WorldMessages`] | Indexed world messages (`mes`) |
//! | [`CO`] | Battle Square handicap table (`co.bin`) |
//! | [`credits::CreditLines`] | Ending credits lines (`people.bin`) |
//! | [`minigame::bike::BikeData`] | Bike minigame course tables (`aaaa.adr` and `baaa.bin`) |
//!
//! # Field model loading pipeline
//!
//! Field model assets reference a chain of format types:
//! 1. [`FLD`] — the field file lists model names and animation references
//! 2. [`HRC`] — each model's skeleton file defines joints and references RSD files
//! 3. [`RSD`] — each joint's resource descriptor names a `.p` geometry file and texture files
//! 4. [`P`] — polygon data with vertices, normals, UVs, materials, and meshes
//! 5. [`TEX`] — texture pixel data applied to textured meshes
//! 6. [`A`] — animation clips with per-frame root and joint rotations
#![forbid(unsafe_code)]
#![deny(rust_2018_idioms)]

mod a;
mod audio;
pub mod battle;
mod cam;
mod co;
pub mod common;
pub mod credits;
pub mod fld;
mod flevel_siz;
mod game;
mod hrc;
pub mod kernel;
mod lgp;
mod maplist;
pub mod media;
pub mod minigame;
mod p;
mod rsd;
mod save;
mod scene;
pub mod scene_file;
mod tex;
mod tim;
mod tmd;
mod tut;
pub mod ui;
pub mod world;

pub use a::{AnimationFile, AnimationFrame, A};
pub use audio::adpcm;
pub use audio::{SoundAtlas, SoundEntry, SoundLoop, SoundSource, TrackList, SOUND_SLOTS};
pub use cam::{MovieCamera, MovieCameraRecord};
pub use co::{HandicapChoice, CO, HANDICAP_CANDIDATES, HANDICAP_ROUNDS, HANDICAP_SETS};
pub use fld::{FLD, MODEL_FPS};
pub use flevel_siz::{FieldSizes, ALLOCATION_MARGIN};
pub use game::{
    decode_packed_materia, encode_packed_materia, read_packed_materia_array,
    write_packed_materia_array, AccessoryId, ArmorId, CharacterId, Command, Element,
    ElementalDefense, EnemySkillSet, EquipmentEffects, EquipmentSpecialEffect, Equipped, ExtItemId,
    ItemId, ItemInventorySlot, ItemSlot, ItemStack, KeyItemId, LimitAttackSlot, LimitLevel,
    MagicId, MateriaAbility, MateriaCategory, MateriaDecodeError, MateriaId, MateriaInstance,
    SavePreview, Savemap, Stat, StatChange, StatusEffect, SummonId, WeaponId, WindowColor,
    WindowCornerColors, CHARACTER_RECORD_COUNT, ITEM_SLOT_COUNT, ITEM_STACK_LIMIT,
    PACKED_ITEM_ID_MASK, PARTY_MATERIA_SLOT_COUNT, PARTY_SLOT_COUNT, SAVEMAP_CHARACTER_RECORD_SIZE,
    SAVEMAP_SIZE, STOLEN_MATERIA_SLOT_COUNT,
};
pub use hrc::{JointRecord, ParentJoint, SkeletonFile, HRC};
pub use kernel::kernel1::init::{CharacterRow, CharacterStatusEffects};
pub use kernel::{
    Accessory, Armor, Item, Kernel1, Kernel2, Materia, Weapon, KERNEL2_SECTION_COUNT,
};
pub use lgp::LGP;
pub use maplist::MapList;
pub use p::{
    GroupRecord, MaterialBlendMode, MaterialRecord, MaterialShading, MaterialUpdates, MeshFile,
    TriangleRecord, P,
};
pub use rsd::{ResourceFile, ResourceLine, RSD};
pub use save::{
    PcSave, PcSaveSlot, SaveSelection, SlotOccupancy, PC_SAVE_SIZE, PC_SAVE_SLOT_COUNT,
    PC_SAVE_SLOT_SIZE,
};
pub use scene::{
    BattleCamera, BattleCollection, BattleLayout, CameraData, ElementModification, ElementRate,
    EnemyData, EnemyItem, EnemyItemKind, FormationData, Scene, SceneItem,
};
pub use tex::{ColorKey, TextureFile, TEX};
pub use tim::{TimBlock, TimDepth, TimFile, TIM};
pub use tmd::{PageBlend, TextureDepth, TexturePage, TmdObject, TmdPrimitive, TMD};
pub use tut::{
    decode_tutorial_stream, encode_tutorial_stream, TutorialButton, TutorialInstruction, TUT,
};
pub use ui::WindowBin;
pub use world::{
    WorldAngleTable, WorldEncounters, WorldEvents, WorldFieldDestinations, WorldMessages,
    WorldTerrainBootstrap, WorldTerrainMap, WorldTextureAnimationFile, WorldTextureAnimations,
};

use anyhow::Result;
use log::debug;

/// Trait implemented by all parsers in this crate.
///
/// Implementors provide a [`from_reader`](Parsable::from_reader) function which converts a reader into
/// a strongly-typed representation of an FF7 file format. Convenience helpers
/// for parsing from bytes or from a file path are provided and forward to
/// [`from_reader`](Parsable::from_reader).
pub trait Parsable {
    /// Returns true if the parser handles the given file extension.
    fn is_supported_file_extension(_ext: &str) -> bool {
        false
    }

    /// Returns true if the parser handles the given file name.
    fn is_supported_file_name(_filename: &str) -> bool {
        false
    }

    /// Parse an instance from a reader.
    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self>
    where
        Self: Sized;

    /// Parses an instance from a byte slice.
    fn from_bytes(data: &[u8]) -> Result<Self>
    where
        Self: Sized,
    {
        debug!("parsing from bytes, length: {}", data.len());
        let mut cursor = std::io::Cursor::new(data);
        Self::from_reader(&mut cursor)
    }

    /// Parses a file from the given path using buffered I/O.
    fn from_path<P: AsRef<std::path::Path>>(path: P) -> Result<Self>
    where
        Self: Sized,
    {
        debug!("parsing from file {:?}", path.as_ref());
        let file = std::fs::File::open(path)?;
        let mut reader = std::io::BufReader::new(file);
        Self::from_reader(&mut reader)
    }

    /// Returns true if this parser supports the given file path based on either
    /// file name or file extension.
    fn supports_path(path: &std::path::Path) -> bool {
        let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let extension = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        Self::is_supported_file_name(file_name) || Self::is_supported_file_extension(extension)
    }
}
