//! Lists the terrain permission sets of world travel and vehicle exits.
//!
//! Only the executable holds these sets, as 32-bit masks with one bit per
//! [`TerrainType`]. The world map movement and dismount systems select a set
//! when they probe world triangles; the randomizer world tool floods the
//! terrain with the same sets.

use super::attributes::TerrainType;
use TerrainType::*;

/// On-foot terrain types from permission bits 0x721b6f83.
pub const ON_FOOT: &[TerrainType] = &[
    Grass,
    Forest,
    Swamp,
    Desert,
    Wasteland,
    Snow,
    Riverside,
    CorelBridge,
    WutaiBridge,
    Hillside,
    Beach,
    Canyon,
    MountainPass,
    Jungle,
    GoldSaucerDesertBorder,
    Bridgehead,
    BackEntrance,
];
/// Bridge recovery terrain types from permission bits 0x20006000.
pub const BRIDGE_RECOVERY: &[TerrainType] = &[CorelBridge, WutaiBridge, Bridgehead];
/// Yellow and unridden chocobo terrain types from permission bits 0x321b6f83.
pub const CHOCOBO: &[TerrainType] = &[
    Grass,
    Forest,
    Swamp,
    Desert,
    Wasteland,
    Snow,
    Riverside,
    CorelBridge,
    WutaiBridge,
    Hillside,
    Beach,
    Canyon,
    MountainPass,
    Jungle,
    GoldSaucerDesertBorder,
    Bridgehead,
];
/// Green chocobo terrain types from permission bits 0x321b6f87.
pub const GREEN_CHOCOBO: &[TerrainType] = &[
    Grass,
    Forest,
    Mountain,
    Swamp,
    Desert,
    Wasteland,
    Snow,
    Riverside,
    CorelBridge,
    WutaiBridge,
    Hillside,
    Beach,
    Canyon,
    MountainPass,
    Jungle,
    GoldSaucerDesertBorder,
    Bridgehead,
];
/// Blue chocobo terrain types from permission bits 0x321b6ff3.
pub const BLUE_CHOCOBO: &[TerrainType] = &[
    Grass,
    Forest,
    RiverCrossing,
    River,
    Water,
    Swamp,
    Desert,
    Wasteland,
    Snow,
    Riverside,
    CorelBridge,
    WutaiBridge,
    Hillside,
    Beach,
    Canyon,
    MountainPass,
    Jungle,
    GoldSaucerDesertBorder,
    Bridgehead,
];
/// Black chocobo terrain types from permission bits 0x325b7ff7.
pub const BLACK_CHOCOBO: &[TerrainType] = &[
    Grass,
    Forest,
    Mountain,
    RiverCrossing,
    River,
    Water,
    Swamp,
    Desert,
    Wasteland,
    Snow,
    Riverside,
    Cliff,
    CorelBridge,
    WutaiBridge,
    Hillside,
    Beach,
    Canyon,
    MountainPass,
    Waterfall,
    Jungle,
    GoldSaucerDesertBorder,
    Bridgehead,
];
/// Gold chocobo terrain types from permission bits 0x375b7fff.
pub const GOLD_CHOCOBO: &[TerrainType] = &[
    Grass,
    Forest,
    Mountain,
    Sea,
    RiverCrossing,
    River,
    Water,
    Swamp,
    Desert,
    Wasteland,
    Snow,
    Riverside,
    Cliff,
    CorelBridge,
    WutaiBridge,
    Hillside,
    Beach,
    Canyon,
    MountainPass,
    Waterfall,
    GoldSaucerDesert,
    Jungle,
    Sea2,
    GoldSaucerDesertBorder,
    Bridgehead,
];
/// Highwind landing terrain from permission bits 0x00000001.
pub const HIGHWIND: &[TerrainType] = &[Grass];
/// Tiny Bronco travel and landing terrain from permission bits 0x00000070.
pub const TINY_BRONCO: &[TerrainType] = &[RiverCrossing, River, Water];
/// Buggy travel terrain from permission bits 0x331b6f13.
pub const BUGGY: &[TerrainType] = &[
    Grass,
    Forest,
    RiverCrossing,
    Desert,
    Wasteland,
    Snow,
    Riverside,
    CorelBridge,
    WutaiBridge,
    Hillside,
    Beach,
    Canyon,
    MountainPass,
    GoldSaucerDesert,
    Jungle,
    GoldSaucerDesertBorder,
    Bridgehead,
];
/// Submarine travel terrain from permission bits 0x04048008.
pub const SUBMARINE: &[TerrainType] = &[Sea, UnderwaterTunnel, SubPen, Sea2];

/// Chocobo dismount terrain from permission bits 0x221b0f03.
pub const CHOCOBO_DISMOUNT: &[TerrainType] = &[
    Grass,
    Forest,
    Desert,
    Wasteland,
    Snow,
    Riverside,
    Hillside,
    Beach,
    Canyon,
    MountainPass,
    Jungle,
    Bridgehead,
];
/// Buggy dismount terrain from permission bits 0x221b0f83.
pub const BUGGY_DISMOUNT: &[TerrainType] = &[
    Grass,
    Forest,
    Swamp,
    Desert,
    Wasteland,
    Snow,
    Riverside,
    Hillside,
    Beach,
    Canyon,
    MountainPass,
    Jungle,
    Bridgehead,
];
/// Submarine dismount surface at the dedicated pen classification.
pub const SUBMARINE_DISMOUNT: &[TerrainType] = &[SubPen];
/// Tiny Bronco rider placement terrain from permission bits 0x00020800.
pub const TINY_BRONCO_EXIT: &[TerrainType] = &[Riverside, Beach];
/// Highwind and Buggy rider placement terrain from permission bits 0x021b6f83.
pub const LARGE_VEHICLE_EXIT: &[TerrainType] = &[
    Grass,
    Forest,
    Swamp,
    Desert,
    Wasteland,
    Snow,
    Riverside,
    CorelBridge,
    WutaiBridge,
    Hillside,
    Beach,
    Canyon,
    MountainPass,
    Jungle,
];
