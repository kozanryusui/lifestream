//! Selects physical surfaces before applying ground-traversal permissions.
//!
//! Five probes constrain a candidate footprint. Failure never selects another
//! vertical layer merely because that layer would permit movement.

use crate::{
    coordinates,
    model::WorldModel,
    terrain::{TerrainAccess, TerrainHit, TerrainType, WorldTerrain},
    vehicles::VehicleKind,
};

use bevy::prelude::*;
use lifestream_vm_world::host::presentation::environment::ChocoboColor;

/// Samples a model-specific footprint using the controlled model's terrain permissions.
pub(super) fn footprint(
    terrain: &WorldTerrain,
    position: &Vec3,
    height: f32,
    previous: Option<&TerrainType>,
    model: &WorldModel,
    chocobo_color: Option<&ChocoboColor>,
) -> Option<TerrainHit> {
    let vehicle = VehicleKind::from_model(model);
    let access = if vehicle.is_none()
        && previous.is_some_and(|code| TerrainAccess::BridgeApproach.allows(code))
    {
        TerrainAccess::BridgeRecovery
    } else {
        match model {
            WorldModel::Chocobo => TerrainAccess::Chocobo,
            WorldModel::RiddenChocobo => match chocobo_color.unwrap_or(&ChocoboColor::Yellow) {
                ChocoboColor::Yellow => TerrainAccess::Chocobo,
                ChocoboColor::Green => TerrainAccess::GreenChocobo,
                ChocoboColor::Blue => TerrainAccess::BlueChocobo,
                ChocoboColor::Black => TerrainAccess::BlackChocobo,
                ChocoboColor::Gold => TerrainAccess::GoldChocobo,
            },
            WorldModel::Highwind
            | WorldModel::TinyBronco
            | WorldModel::Buggy
            | WorldModel::Submarine => vehicle.as_ref()?.terrain_access(),
            _ => TerrainAccess::OnFoot,
        }
    };
    let position = coordinates::canonical(position);
    let center = terrain.sample(&position, height)?;
    if !access.allows(&center.attributes.terrain) {
        return None;
    }
    let radius = vehicle.as_ref().map_or(200.0, VehicleKind::terrain_radius);
    for offset in [
        Vec3::new(radius, 0.0, 0.0),
        Vec3::new(-radius, 0.0, 0.0),
        Vec3::new(0.0, 0.0, radius),
        Vec3::new(0.0, 0.0, -radius),
    ] {
        let hit = terrain.sample(&(position + offset), height)?;
        if !access.allows(&hit.attributes.terrain) {
            return None;
        }
    }
    Some(center)
}
