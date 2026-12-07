//! Groups particle clips by scripted, radial, terrain and vehicle emission.
//!
//! Each clip defines atlas frames and behavior consumed by the particle clock.

mod radial;
mod scripted;
mod terrain;
mod vehicle;

use super::{EffectDefinition, EffectKind};

impl EffectKind {
    /// Selects the predefined clip and display behavior for this effect.
    pub(super) fn definition(&self) -> &'static EffectDefinition {
        match self {
            Self::FootstepLeft => &terrain::FOOTSTEP_LEFT,
            Self::FootstepRight => &terrain::FOOTSTEP_RIGHT,
            Self::RisingSpark => &terrain::RISING_SPARK,
            Self::TerrainPuff => &terrain::TERRAIN_PUFF,
            Self::BroncoWake => &terrain::BRONCO_WAKE,
            Self::ForestSprite => &terrain::FOREST_SPRITE,
            Self::DustTrail => &terrain::DUST_TRAIL,
            Self::ChocoboFootprint => &terrain::CHOCOBO_FOOTPRINT,
            Self::ChocoboSnow => &terrain::CHOCOBO_SNOW,
            Self::ChocoboDust => &terrain::CHOCOBO_DUST,
            Self::ChocoboSplash => &terrain::CHOCOBO_SPLASH,
            Self::BuggyForest => &terrain::BUGGY_FOREST,
            Self::BuggySplash => &terrain::BUGGY_SPLASH,
            Self::BuggyDust => &terrain::BUGGY_DUST,
            Self::ShipWake => &terrain::SHIP_WAKE,
            Self::SubmarineBubble => &terrain::SUBMARINE_BUBBLE,
            Self::SubmarineWake0 => &terrain::SUBMARINE_WAKE_0,
            Self::SubmarineWake1 => &terrain::SUBMARINE_WAKE_1,
            Self::SubmarineWake2 => &terrain::SUBMARINE_WAKE_2,
            Self::SubmarineWake3 => &terrain::SUBMARINE_WAKE_3,
            Self::ScriptAirA => &scripted::SCRIPT_AIR_A,
            Self::ScriptAirB => &scripted::SCRIPT_AIR_B,
            Self::ScriptAirC => &scripted::SCRIPT_AIR_C,
            Self::ScriptAirD => &scripted::SCRIPT_AIR_D,
            Self::BoosterStraight0 => &vehicle::BOOSTER_STRAIGHT_0,
            Self::BoosterStraight1 => &vehicle::BOOSTER_STRAIGHT_1,
            Self::BoosterStraight2 => &vehicle::BOOSTER_STRAIGHT_2,
            Self::BoosterMirrored0 => &vehicle::BOOSTER_MIRRORED_0,
            Self::BoosterMirrored1 => &vehicle::BOOSTER_MIRRORED_1,
            Self::BoosterMirrored2 => &vehicle::BOOSTER_MIRRORED_2,
            Self::BoosterRear0 => &vehicle::BOOSTER_REAR_0,
            Self::BoosterRear1 => &vehicle::BOOSTER_REAR_1,
            Self::BoosterRear2 => &vehicle::BOOSTER_REAR_2,
            Self::BoosterGlow0 => &vehicle::BOOSTER_GLOW_0,
            Self::BoosterGlow1 => &vehicle::BOOSTER_GLOW_1,
            Self::BoosterGlow2 => &vehicle::BOOSTER_GLOW_2,
            Self::BoosterGlow3 => &vehicle::BOOSTER_GLOW_3,
            Self::BoosterGlow4 => &vehicle::BOOSTER_GLOW_4,
            Self::BoosterGlow5 => &vehicle::BOOSTER_GLOW_5,
            Self::RadialNorth => &radial::RADIAL_NORTH,
            Self::RadialNorthWest => &radial::RADIAL_NORTH_WEST,
            Self::RadialWest => &radial::RADIAL_WEST,
            Self::RadialSouthWest => &radial::RADIAL_SOUTH_WEST,
            Self::RadialSouth => &radial::RADIAL_SOUTH,
            Self::RadialSouthEast => &radial::RADIAL_SOUTH_EAST,
            Self::RadialEast => &radial::RADIAL_EAST,
            Self::RadialNorthEast => &radial::RADIAL_NORTH_EAST,
            Self::RisingSmoke => &scripted::RISING_SMOKE,
            Self::FallingTrail => &scripted::FALLING_TRAIL,
            Self::ScriptBurstA => &scripted::SCRIPT_BURST_A,
            Self::ScriptBurstB => &scripted::SCRIPT_BURST_B,
        }
    }
}
