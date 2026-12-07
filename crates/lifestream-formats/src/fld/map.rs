//! Map section parsing for FF7 field files.
//!
//! The map section contains metadata about the field, including:
//!
//! - The field's name identifier (up to 9 characters)
//! - Camera range bounds that constrain camera scrolling
//! - Up to 12 [`Exit`] triggers — line segments that transport the player to
//!   another field when crossed. Each exit stores target-field X/Y coordinates
//!   and a walkmesh id for the spawn point.
//! - Up to 12 [`Trigger`] lines — line segments that toggle background tile
//!   visibility by setting register bits (used for doors, switches, etc.)
//! - Up to 12 [`Arrow`] markers — directional cues shown to the player
//! - Optional diagonal camera-window restriction from section byte `+0x14`
//! - Per-layer parallax scrolling configuration for layers 2 and 3
//!   ([`ParallaxConfig`])
//!
//! [`MapSection`] reads and writes without loss. It keeps all 12 slots of
//! each table and the optional arrow tail. Reading rejects data the writer
//! cannot reproduce: nonzero padding, exit tail bytes that differ from the
//! orientation, and name bytes after the NUL suffix.
//!
use super::{fixed_text_from_bytes, fixed_text_to_bytes};
use crate::common::geometry::VectorI16;
use binrw::{binrw, BinRead, BinWrite};

/// Parallax scrolling configuration for one background layer.
///
/// Layers 2 and 3 can scroll relative to the camera at a configurable rate.
/// The multiplier controls how much camera movement translates to layer
/// movement (8.8 fixed-point: 256 = 1:1, 128 = half-speed). Tile positions
/// wrap at the `width`/`height` boundaries to create seamless repetition.
#[derive(Debug, Clone, Copy)]
pub struct ParallaxConfig {
    /// Tile area width in pixels. Tile positions wrap at this boundary.
    pub width: u16,
    /// Tile area height in pixels. Tile positions wrap at this boundary.
    pub height: u16,
    /// Initial X scroll offset in sub-tile units (16 per tile).
    pub initial_scroll_x: i16,
    /// Initial Y scroll offset in sub-tile units (16 per tile).
    pub initial_scroll_y: i16,
    /// X parallax multiplier in signed 8.8 fixed-point (256 = 1:1 with camera).
    pub parallax_multiplier_x: i16,
    /// Y parallax multiplier in signed 8.8 fixed-point (256 = 1:1 with camera).
    ///
    /// Field `sango2` uses `-128` on layer 2: the layer moves against the camera at half speed.
    pub parallax_multiplier_y: i16,
}

#[binrw]
#[derive(Debug)]
/// Map metadata, exits, triggers, and arrows.
pub struct MapSection {
    /// Map name identifier of at most 9 ASCII bytes, case preserved.
    #[br(try_map = |bytes: [u8; 9]| fixed_text_from_bytes(&bytes))]
    #[bw(try_map = |name: &String| fixed_text_to_bytes::<9>(name))]
    pub name: String,
    /// Control direction flags.
    pub control_direction: u8,
    /// Camera focus height used by the map.
    pub camera_focus_height: i16,
    /// Camera range bounds.
    pub camera_range: CameraRange,
    /// Diagonal camera-window restriction from section-7 byte `+0x14`.
    ///
    /// The value constrains normal follow-camera centers in logical
    /// camera-window pixels after rectangular clamping.
    pub camera_diagonal_restriction: CameraDiagonalRestriction,
    /// Unused parallax byte of layer 1, 0 or 1 in stock. The PC game does not read it.
    pub layer1_parallax_unused: u8,
    /// Unused parallax byte of layer 2, 0 or 1 in stock. The PC game does not read it.
    pub layer2_parallax_unused: u8,
    /// Unused parallax byte of layer 3, 0 or 1 in stock. The PC game does not read it.
    pub layer3_parallax_unused: u8,
    /// Parallax tile area width for layer 2, in pixels. Tiles wrap at this boundary.
    pub layer2_parallax_width: u16,
    /// Parallax tile area height for layer 2, in pixels. Tiles wrap at this boundary.
    pub layer2_parallax_height: u16,
    /// Parallax tile area width for layer 3, in pixels. Tiles wrap at this boundary.
    pub layer3_parallax_width: u16,
    /// Parallax tile area height for layer 3, in pixels. Tiles wrap at this boundary.
    pub layer3_parallax_height: u16,
    /// Initial X scroll offset for layer 2, in sub-tile units (16 per tile).
    pub layer2_initial_scroll_x: i16,
    /// Initial Y scroll offset for layer 2, in sub-tile units (16 per tile).
    pub layer2_initial_scroll_y: i16,
    /// Initial X scroll offset for layer 3, in sub-tile units (16 per tile).
    pub layer3_initial_scroll_x: i16,
    /// Initial Y scroll offset for layer 3, in sub-tile units (16 per tile).
    pub layer3_initial_scroll_y: i16,
    /// X parallax multiplier for layer 2 in signed 8.8 fixed-point (256 = 1:1 with camera).
    pub layer2_parallax_multiplier_x: i16,
    /// Y parallax multiplier for layer 2 in signed 8.8 fixed-point (256 = 1:1 with camera).
    pub layer2_parallax_multiplier_y: i16,
    /// X parallax multiplier for layer 3 in signed 8.8 fixed-point (256 = 1:1 with camera).
    pub layer3_parallax_multiplier_x: i16,
    /// Y parallax multiplier for layer 3 in signed 8.8 fixed-point (256 = 1:1 with camera).
    pub layer3_parallax_multiplier_y: i16,
    /// Zero padding before the exit table.
    #[br(temp, assert(padding == 0, "map section padding is not zero"))]
    #[bw(calc = 0u64)]
    padding: u64,
    /// Exit table with all 12 slots; destination field `0x7FFF` marks an unused slot.
    pub raw_exits: [Exit; 12],
    /// Trigger table with all 12 slots; register index `0xFF` marks an unused slot.
    pub raw_triggers: [Trigger; 12],
    /// Exit-arrow visibility and map-arrow tables. Absent only in field `nivl_2`.
    #[br(try)]
    pub arrow_tail: Option<ArrowTail>,
}

#[derive(BinRead, BinWrite, Debug)]
/// Optional tables at the end of the map section.
pub struct ArrowTail {
    /// Exit-arrow visibility bytes indexed by exit slot.
    pub exit_arrow_visibility: [u8; 12],
    /// Map-arrow table with all 12 slots.
    pub arrows: [Arrow; 12],
}

#[derive(BinRead, BinWrite, Debug)]
/// Camera range bounds in field coordinates.
pub struct CameraRange {
    /// Left boundary.
    pub left: i16,
    /// Top boundary.
    pub top: i16,
    /// Right boundary.
    pub right: i16,
    /// Bottom boundary.
    pub bottom: i16,
}

#[derive(BinRead, BinWrite, Debug, PartialEq)]
#[brw(repr = u8)]
/// Diagonal restriction applied to normal follow-camera window centers.
pub enum CameraDiagonalRestriction {
    /// No diagonal camera-window restriction applies.
    None = 0,
    /// The camera center projects from top-left to bottom-right in logical camera-window pixels.
    TopLeftToBottomRight = 1,
    /// The camera center projects from bottom-left to top-right in logical camera-window pixels.
    BottomLeftToTopRight = 2,
}

#[binrw]
#[derive(Debug, Clone)]
/// Exit trigger leading to another field.
pub struct Exit {
    /// Start point of the trigger line.
    pub trigger_line_start: VectorI16,
    /// End point of the trigger line.
    pub trigger_line_end: VectorI16,
    /// Destination X position in field world units.
    pub destination_x: i16,
    /// Destination Y position in field world units.
    pub destination_y: i16,
    /// Destination walkmesh triangle id used to project the spawn height.
    pub destination_walkmesh: u16,
    /// Target field identifier.
    pub destination_field_id: u16,
    /// Destination orientation for the player.
    pub destination_orientation: u8,
    /// Three copies of the orientation that follow it in every stock exit.
    #[br(temp, assert(orientation_copies == [destination_orientation; 3], "exit tail bytes differ from the orientation"))]
    #[bw(calc = [*destination_orientation; 3])]
    orientation_copies: [u8; 3],
}

#[derive(BinRead, BinWrite, Debug)]
/// Script trigger line with behavior configuration.
pub struct Trigger {
    /// Start point of the trigger line.
    pub trigger_line_start: VectorI16,
    /// End point of the trigger line.
    pub trigger_line_end: VectorI16,
    /// Register index used for trigger state.
    pub register_index: u8,
    /// Register bit used for trigger state.
    pub register_bit: u8,
    /// Trigger behavior mode.
    pub behavior: TriggerBehavior,
    /// Trigger sound preset selector.
    pub sound_id: BackgroundTriggerSound,
}

#[derive(BinRead, BinWrite, Debug, Clone, Copy, PartialEq, Eq)]
#[brw(repr = u8)]
/// Trigger sound preset encoded in a FLD map trigger record.
pub enum BackgroundTriggerSound {
    /// Preset `0`: no sound is requested.
    None = 0,
    /// Preset `1`: resolves to sound effect id `0x36`.
    Sound36,
    /// Preset `2`: resolves to sound effect id `0x7a`.
    Sound7a,
    /// Preset `3`: resolves to sound effect id `0x12a`.
    Sound12a,
}

impl BackgroundTriggerSound {
    /// Returns the resolved FF7 sound effect id for this preset.
    pub fn to_sound_id(&self) -> Option<u16> {
        match self {
            Self::None => None,
            Self::Sound36 => Some(0x36),
            Self::Sound7a => Some(0x7a),
            Self::Sound12a => Some(0x12a),
        }
    }
}

#[derive(BinRead, BinWrite, Debug, Clone, Copy)]
#[brw(repr = u8)]
/// Trigger toggling behavior.
pub enum TriggerBehavior {
    /// Mode `0`: Set the background-state bit while the player activates the line.
    SetOnActivate = 0,
    /// Mode `1`: Clear the background-state bit while the player activates the line.
    ClearOnActivate,
    /// Mode `2`: Set the bit while active and clear it while away.
    SetOnActivateClearAway,
    /// Mode `3`: Clear the bit while active and set it while away.
    ClearOnActivateSetAway,
    /// Mode `4`: Set the bit while active and clear it while away on the non-positive side.
    SetOnActivateClearAwayOnNegativeSide,
    /// Mode `5`: Clear the bit while active and set it while away on the non-positive side.
    ClearOnActivateSetAwayOnNegativeSide,
}

#[derive(BinRead, BinWrite, Clone, Debug, Default)]
/// Arrow marker entry used by the field map.
pub struct Arrow {
    /// [`ArrowPosition`] source point in native field coordinates.
    pub position: ArrowPosition,
    /// [`ArrowType`] visual selector from the map-arrow table.
    pub arrow_type: ArrowType,
}

#[binrw]
#[derive(Clone, Copy, Debug, Default)]
/// Position for an [`Arrow`] stored in the map-arrow table.
///
/// Each component is followed by a zero high word.
pub struct ArrowPosition {
    /// X axis component in native field coordinates from the map-arrow table.
    pub x: i16,
    #[br(temp, assert(x_padding == 0, "arrow padding is not zero"))]
    #[bw(calc = 0u16)]
    x_padding: u16,
    /// Y axis component in native field coordinates from the map-arrow table.
    pub y: i16,
    #[br(temp, assert(y_padding == 0, "arrow padding is not zero"))]
    #[bw(calc = 0u16)]
    y_padding: u16,
    /// Z axis component in native field coordinates from the map-arrow table.
    pub z: i16,
    #[br(temp, assert(z_padding == 0, "arrow padding is not zero"))]
    #[bw(calc = 0u16)]
    z_padding: u16,
}

#[derive(BinRead, BinWrite, Clone, Copy, Debug, PartialEq, Default)]
#[brw(repr = u32)]
/// Arrow visual types used by the map.
pub enum ArrowType {
    #[default]
    /// No arrow.
    Disabled = 0,
    /// Red arrow.
    Red,
    /// Green arrow.
    Green,
}
