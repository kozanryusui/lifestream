//! Defines terrain permissions for world movement and presentation.
//!
//! Movement, vehicle exits, effects, and chocobo routing select a named policy. The
//! definitions retain the original permission sets.

mod behavior;

use self::behavior::*;
use lifestream_formats::world::terrain::attributes::TerrainType;
use lifestream_formats::world::terrain::permission::*;
use TerrainType::{Forest, Jungle, RiverCrossing, Swamp, WutaiBridge};

/// Reports whether a triangle belongs to a Wutai surface bridge.
pub fn is_bridge(code: &TerrainType) -> bool {
    code == &WutaiBridge
}

/// Returns the grounded leader offset in world Y units for a terrain type.
pub(crate) fn ground_offset(terrain: &TerrainType) -> f32 {
    match terrain {
        Forest | Jungle => -192.0,
        RiverCrossing | Swamp => -64.0,
        _ => 0.0,
    }
}

/// Selects which terrain classifications permit an operation.
pub(crate) enum TerrainAccess {
    /// Grounded leader travel.
    OnFoot,
    /// Continued movement from a bridge classification.
    BridgeRecovery,
    /// Unridden or yellow chocobo travel and rider placement.
    Chocobo,
    /// Green chocobo travel.
    GreenChocobo,
    /// Blue chocobo travel.
    BlueChocobo,
    /// Black chocobo travel.
    BlackChocobo,
    /// Gold chocobo travel.
    GoldChocobo,
    /// Highwind landing and grounded travel.
    Highwind,
    /// Tiny Bronco landing and grounded travel.
    TinyBronco,
    /// Buggy grounded travel.
    Buggy,
    /// Submarine travel through its permitted water and tunnel types.
    Submarine,
    /// Chocobo dismount eligibility.
    ChocoboDismount,
    /// Buggy dismount eligibility.
    BuggyDismount,
    /// Submarine dismount eligibility at a pen.
    SubmarineDismount,
    /// Rider placement beside the Tiny Bronco.
    TinyBroncoExit,
    /// Rider placement beside the Highwind or Buggy.
    LargeVehicleExit,
    /// Character and chocobo shadow visibility.
    Shadow,
    /// Chocobo sinking while idle.
    ChocoboSink,
    /// Shallow chocobo sinking while idle.
    ShallowChocoboSink,
    /// Bridge departure movement probes.
    BridgeApproach,
    /// Zolom contact and route terrain.
    Zolom,
    /// Crater terrain over which aircraft cannot descend.
    CraterDescent,
    /// Character footprint emission.
    Footprints,
    /// Walking terrain puff emission.
    WalkingPuff,
    /// Forest sprite emission.
    ForestSprite,
    /// Walking dust trail emission.
    WalkingTrail,
    /// Running chocobo dust and snow emission.
    ChocoboKick,
    /// Running chocobo water splash emission.
    ChocoboSplash,
}

impl TerrainAccess {
    /// Reports whether the operation accepts a terrain type.
    pub(crate) fn allows(&self, code: &TerrainType) -> bool {
        let permitted = match self {
            Self::OnFoot => ON_FOOT,
            Self::BridgeRecovery => BRIDGE_RECOVERY,
            Self::Chocobo => CHOCOBO,
            Self::GreenChocobo => GREEN_CHOCOBO,
            Self::BlueChocobo => BLUE_CHOCOBO,
            Self::BlackChocobo => BLACK_CHOCOBO,
            Self::GoldChocobo => GOLD_CHOCOBO,
            Self::Highwind => HIGHWIND,
            Self::TinyBronco => TINY_BRONCO,
            Self::Buggy => BUGGY,
            Self::Submarine => SUBMARINE,
            Self::ChocoboDismount => CHOCOBO_DISMOUNT,
            Self::BuggyDismount => BUGGY_DISMOUNT,
            Self::SubmarineDismount => SUBMARINE_DISMOUNT,
            Self::TinyBroncoExit => TINY_BRONCO_EXIT,
            Self::LargeVehicleExit => LARGE_VEHICLE_EXIT,
            Self::Shadow => SHADOW,
            Self::ChocoboSink => CHOCOBO_SINK,
            Self::ShallowChocoboSink => SHALLOW_CHOCOBO_SINK,
            Self::BridgeApproach => BRIDGE_APPROACH,
            Self::Zolom => ZOLOM,
            Self::CraterDescent => CRATER_DESCENT,
            Self::Footprints => FOOTPRINTS,
            Self::WalkingPuff => WALKING_PUFF,
            Self::ForestSprite => FOREST_SPRITE,
            Self::WalkingTrail => WALKING_TRAIL,
            Self::ChocoboKick => CHOCOBO_KICK,
            Self::ChocoboSplash => CHOCOBO_SPLASH,
        };
        permitted.contains(code)
    }
}
