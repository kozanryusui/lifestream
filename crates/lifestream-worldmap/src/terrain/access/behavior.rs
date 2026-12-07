//! Defines terrain permissions for world effects and scripted movement.
//!
//! Effect and movement systems use these sets after a terrain probe.

use lifestream_formats::world::terrain::attributes::TerrainType;
use TerrainType::*;

/// Character and chocobo shadow terrain from permission bits 0x311b6f05.
pub(super) const SHADOW: &[TerrainType] = &[
    Grass,
    Mountain,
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
    GoldSaucerDesertBorder,
    Bridgehead,
];
/// Terrain codes where a chocobo sinks into the surface while idle.
pub(super) const CHOCOBO_SINK: &[TerrainType] = &[Sea, RiverCrossing, River, Water, Sea2];
/// Chocobo sink terrain types with a shallower idle target.
pub(super) const SHALLOW_CHOCOBO_SINK: &[TerrainType] = &[RiverCrossing, Water];
/// Bridge classifications that constrain the next movement probe.
pub(super) const BRIDGE_APPROACH: &[TerrainType] = &[CorelBridge, WutaiBridge];
/// Terrain classification used by the Zolom contact and route behavior.
pub(super) const ZOLOM: &[TerrainType] = &[Swamp];
/// Terrain classification over which aircraft cannot descend.
pub(super) const CRATER_DESCENT: &[TerrainType] = &[NorthernCave];
/// Terrain classification that emits character footprints.
pub(super) const FOOTPRINTS: &[TerrainType] = &[Snow];
/// Terrain classifications that emit walking puffs.
pub(super) const WALKING_PUFF: &[TerrainType] = &[Desert, GoldSaucerDesert, GoldSaucerDesertBorder];
/// Terrain classifications that emit forest sprites.
pub(super) const FOREST_SPRITE: &[TerrainType] = &[Forest, Jungle];
/// Terrain classification that emits a walking dust trail.
pub(super) const WALKING_TRAIL: &[TerrainType] = &[Swamp];

/// Terrain where a running chocobo kicks up dust or snow, from permission mask `0x01110701`.
pub(super) const CHOCOBO_KICK: &[TerrainType] = &[
    Grass,
    Desert,
    Wasteland,
    Snow,
    Hillside,
    MountainPass,
    GoldSaucerDesert,
];
/// Water terrain where a running chocobo splashes, terrain types 3 through 7.
pub(super) const CHOCOBO_SPLASH: &[TerrainType] = &[Sea, RiverCrossing, River, Water, Swamp];
