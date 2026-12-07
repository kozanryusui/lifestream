//! World snapshot block layout in persistent bank 3.
//!
//! The world module keeps its placements, Glacier markers, camera view and
//! bridge state in bank 3 bytes `0xb6` through `0xfe` while the game runs in
//! another module. [`WorldSnapshotBlock`] is the binrw layout of these bytes.
//! The game state crate converts the block into its session snapshot.

use binrw::{BinRead, BinWrite};
use serde::{Deserialize, Serialize};

/// Bank 3 offset of the first snapshot byte.
pub const WORLD_SNAPSHOT_OFFSET: usize = 0xb6;
/// Number of snapshot bytes, `0xb6` through `0xfe`.
pub const WORLD_SNAPSHOT_SIZE: usize = 0x49;

/// Placement of a world model category, packed into two little-endian words.
///
/// Word 0 holds X in bits 0 to 18, the model in bits 19 to 23 and heading
/// bits 4 to 11 in bits 24 to 31. Word 1 holds Z in bits 0 to 17 and the
/// signed Y in bits 18 to 31.
#[derive(Debug, Clone, Copy, PartialEq, Eq, BinRead, BinWrite, Serialize, Deserialize)]
#[br(little, map = |words: [u32; 2]| Self::from_words(&words))]
#[bw(little, map = |position: &Self| position.to_words())]
pub struct WorldEntityPosition {
    /// Model identity in 0..=31; the slot category is assigned by the world owner.
    pub model: u8,
    /// Native X coordinate in world units, representable in nineteen unsigned bits.
    pub x: i32,
    /// Native Y coordinate in world units, representable in fourteen signed bits.
    pub y: i32,
    /// Native Z coordinate in world units, representable in eighteen unsigned bits.
    pub z: i32,
    /// Target heading in native units, with `0x1000` per turn; the low four bits are discarded.
    pub heading: u16,
}

impl WorldEntityPosition {
    /// Unpacks a placement from its two words.
    fn from_words(words: &[u32; 2]) -> Self {
        let [first, second] = words;
        Self {
            model: ((first >> 19) & 31) as u8,
            x: (first & 0x7ffff) as i32,
            y: (*second as i32) >> 18,
            z: (second & 0x3ffff) as i32,
            heading: ((first >> 20) & 0xff0) as u16,
        }
    }

    /// Packs a placement into its two words; out-of-range values lose their high bits.
    fn to_words(self) -> [u32; 2] {
        [
            (self.x as u32 & 0x7ffff)
                | (u32::from(self.model & 31) << 19)
                | (u32::from(self.heading & 0xff0) << 20),
            (self.z as u32 & 0x3ffff) | ((self.y as u32) << 18),
        ]
    }
}

/// Horizontal placement of a Glacier guide pole, packed into one word.
///
/// The low half holds X and the high half Z. A zero word marks an absent pole.
#[derive(Debug, Clone, Copy)]
pub struct WorldMarkerPosition {
    /// Native X coordinate in world units, limited to an unsigned word.
    pub x: u16,
    /// Native Z coordinate in world units, limited to an unsigned word.
    pub z: u16,
}

impl WorldMarkerPosition {
    /// Unpacks a pole word; zero is an absent pole.
    fn from_word(word: u32) -> Option<Self> {
        (word != 0).then_some(Self {
            x: word as u16,
            z: (word >> 16) as u16,
        })
    }

    /// Packs a pole into its word; an absent pole is zero.
    fn to_word(marker: &Option<Self>) -> u32 {
        marker.as_ref().map_or(0, |marker| {
            u32::from(marker.x) | (u32::from(marker.z) << 16)
        })
    }
}

/// Bank 3 bytes `0xb6` through `0xfe`.
#[derive(Debug, Clone, BinRead, BinWrite)]
#[brw(little)]
pub struct WorldSnapshotBlock {
    /// `0xb6`: terrain-slide recovery countdown in 30 Hz world ticks.
    pub bridge_recovery: u16,
    /// `0xb8`: six model category placements in slot order.
    pub entities: [WorldEntityPosition; 6],
    /// `0xe8`: three Glacier guide pole placements.
    #[br(map = |words: [u32; 3]| words.map(WorldMarkerPosition::from_word))]
    #[bw(map = |markers: &[Option<WorldMarkerPosition>; 3]| markers.each_ref().map(WorldMarkerPosition::to_word))]
    pub markers: [Option<WorldMarkerPosition>; 3],
    /// `0xf4`: surface bridge amplitudes in source order, in native byte units.
    pub bridge_amplitudes: [u8; 3],
    /// `0xf7`: shared bridge oscillation phase in 30 Hz world ticks modulo 256.
    pub bridge_phase: u8,
    /// `0xf8`: camera yaw, camera mode and navigation overlay.
    #[br(map = WorldView::from_word)]
    #[bw(map = WorldView::to_word)]
    pub view: WorldView,
    /// `0xfa`: byte that the world snapshot does not use; writes preserve it.
    pub unused: u8,
    /// `0xfb`: next Glacier guide pole slot.
    pub next_marker: u8,
    /// `0xfc`: chocobo encounter rating.
    pub chocobo_rating: u8,
    /// `0xfd`: controlled model, or the chocobo carried in the Highwind.
    #[br(map = |raw: u8| if raw == 0x2b { SavedControl::ChocoboInHighwind } else { SavedControl::Model(raw) })]
    #[bw(map = |control: &SavedControl| match control { SavedControl::Model(model) => *model, SavedControl::ChocoboInHighwind => 0x2b })]
    pub controlled_model: SavedControl,
    /// `0xfe`: terrain family; selectors other than 2 and 3 read as the surface, which writes 0.
    #[br(map = |raw: u8| match raw { 2 => SavedFamily::Underwater, 3 => SavedFamily::Glacier, _ => SavedFamily::Surface })]
    #[bw(map = |family: &SavedFamily| match family { SavedFamily::Surface => 0u8, SavedFamily::Underwater => 2, SavedFamily::Glacier => 3 })]
    pub family: SavedFamily,
}

/// Camera yaw, camera mode and navigation overlay saved in one word.
///
/// The word holds the yaw in bits 0 to 11, the camera mode in bits 12 and 13
/// and the navigation overlay in bits 14 and 15.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldView {
    /// Camera target yaw in native angle units, in `0..0x1000`.
    pub yaw: u16,
    /// Saved camera mode.
    pub camera: SavedCamera,
    /// Saved navigation overlay.
    pub navigation: SavedNavigation,
}

impl WorldView {
    /// Unpacks the view word.
    fn from_word(word: u16) -> Self {
        Self {
            yaw: word & 0xfff,
            camera: match (word >> 12) & 3 {
                0 => SavedCamera::Distant,
                1 => SavedCamera::Fixed,
                2 => SavedCamera::Rotating,
                _ => SavedCamera::Flight,
            },
            navigation: match word >> 14 {
                0 => SavedNavigation::Compact,
                1 => SavedNavigation::Expanded,
                2 => SavedNavigation::Hidden,
                _ => SavedNavigation::HiddenAlternate,
            },
        }
    }

    /// Packs the view word; yaw bits past 11 are dropped.
    fn to_word(&self) -> u16 {
        let camera = match self.camera {
            SavedCamera::Distant => 0,
            SavedCamera::Fixed => 1,
            SavedCamera::Rotating => 2,
            SavedCamera::Flight => 3,
        };
        let navigation = match self.navigation {
            SavedNavigation::Compact => 0,
            SavedNavigation::Expanded => 1,
            SavedNavigation::Hidden => 2,
            SavedNavigation::HiddenAlternate => 3,
        };
        (self.yaw & 0xfff) | (camera << 12) | (navigation << 14)
    }
}

/// Saved world camera mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedCamera {
    /// Raw `0`: distant ground view.
    Distant,
    /// Raw `1`: fixed close view.
    Fixed,
    /// Raw `2`: rotating close view.
    Rotating,
    /// Raw `3`: flight view; restoration returns it to the distant view.
    Flight,
}

/// Saved world navigation overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedNavigation {
    /// Raw `0`: the compact map.
    Compact,
    /// Raw `1`: the expanded map.
    Expanded,
    /// Raw `2`: no map and no direction cone.
    Hidden,
    /// Raw `3`: no map and no direction cone, with another saved selector.
    HiddenAlternate,
}

/// Saved controlled world actor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedControl {
    /// A world model; models `0..=42` exist.
    Model(u8),
    /// Raw `0x2b`: the chocobo carried in the Highwind.
    ChocoboInHighwind,
}

/// Saved terrain family of the world map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedFamily {
    /// The surface map.
    Surface,
    /// Raw `2`: the underwater map.
    Underwater,
    /// Raw `3`: the Great Glacier.
    Glacier,
}
