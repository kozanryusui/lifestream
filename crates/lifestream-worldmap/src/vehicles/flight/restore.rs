//! Reconstructs airborne control from saved world position and script state.
//!
//! The native snapshot does not encode the flight blend. Scene acceptance uses
//! the saved physical height to select stable airborne camera framing.

use super::{FlightPhase, FlightState, FLIGHT_CLEARANCE};
use crate::{
    camera::WorldCameraMode, session::WorldSimulation, terrain::WorldTerrain, vehicles::VehicleKind,
};

impl WorldSimulation {
    /// Recreates a saved aircraft's airborne mode from its world position.
    pub(crate) fn restore_flight(&mut self, terrain: &WorldTerrain, permitted: bool) {
        if self.flight.is_some() {
            return;
        }
        let Some(actor) = self.controlled.as_ref().and_then(|id| self.actors.get(id)) else {
            return;
        };
        let Some(kind) = actor.model.as_ref().and_then(VehicleKind::from_model) else {
            return;
        };
        if !matches!(kind, VehicleKind::Highwind | VehicleKind::TinyBronco)
            || (kind == VehicleKind::TinyBronco && !permitted)
        {
            return;
        }
        let Some(ground) = terrain.sample(&actor.position, actor.position.y) else {
            return;
        };
        if !actor.airborne && actor.position.y - ground.height < FLIGHT_CLEARANCE {
            return;
        }
        let ceiling = if kind == VehicleKind::Highwind {
            4000.0
        } else {
            2000.0
        };
        self.flight = Some(FlightState {
            kind,
            phase: FlightPhase::Airborne,
            blend: 256,
            velocity: 0,
            ground_height: ground.height,
            ceiling,
            previous_mode: self.camera.mode,
            transition_yaw: 0,
            speed: 0.0,
            altitude_input: 0,
            lateral: false,
            exit_hold: 0,
            bank: 0,
            pitch: 0,
        });
        if let Some(actor) = self
            .controlled
            .as_ref()
            .and_then(|id| self.actors.get_mut(id))
        {
            actor.airborne = true;
            actor.terrain = Some(ground);
        }
        self.camera.mode = WorldCameraMode::Flight;
        self.camera.current.flight_blend = 1.0;
        self.camera.previous.flight_blend = 1.0;
    }
}
