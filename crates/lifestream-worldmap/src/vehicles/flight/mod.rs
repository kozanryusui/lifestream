//! Owns controlled aircraft transitions and altitude.
//!
//! A flight phase belongs to the scene's controlled actor. The script flag only
//! permits Tiny Bronco takeoff; physical completion follows fixed world ticks.

mod motion;
mod restore;

use super::{VehicleKind, WorldSimulation};
use crate::{camera::WorldCameraMode, movement, terrain::WorldTerrain};

/// Minimum aircraft clearance above the sampled surface in world units.
const FLIGHT_CLEARANCE: f32 = 200.0;

/// Names the physical takeoff, free-flight, and landing phases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FlightPhase {
    /// Camera and actor height blend toward flight.
    TakingOff,
    /// The controlled actor accepts thrust and altitude input.
    Airborne,
    /// Camera and actor height blend toward an accepted ground surface.
    Landing {
        /// Whether the rider leaves the vehicle when the landing completes.
        exit: bool,
    },
}

/// Retains the controlled aircraft's fixed physical transition state.
#[derive(Debug, Clone)]
pub(crate) struct FlightState {
    /// Vehicle policy selected from the controlled model.
    pub kind: VehicleKind,
    /// Authoritative phase for input and landing eligibility.
    pub phase: FlightPhase,
    /// Native blend in 0..=256.
    pub blend: i32,
    /// Signed blend increment in 0..=256 units accumulated each fixed tick.
    pub velocity: i32,
    /// World Y at the accepted ground surface for this transition.
    pub ground_height: f32,
    /// World Y ceiling selected by the vehicle model.
    pub ceiling: f32,
    /// Ground mode restored after landing finishes.
    pub previous_mode: WorldCameraMode,
    /// Signed target camera yaw in native angle units (`0x1000` per turn,
    /// `-0x800..0x800`), saved on the first update of a takeoff or landing.
    pub transition_yaw: i32,
    /// Smoothed horizontal thrust in world units per fixed tick.
    pub speed: f32,
    /// Signed altitude request in -1..=1 for the next fixed tick: Down asks to
    /// climb (`1`) and Up asks to descend (`-1`).
    pub altitude_input: i32,
    /// Whether the latest input moved the aircraft laterally, which freezes
    /// turning and altitude.
    pub lateral: bool,
    /// Consecutive fixed ticks with Cancel held, saturating; a release after
    /// 1 to 14 ticks requests the exit.
    pub exit_hold: u8,
    /// Smoothed camera and model bank in native angle units (`0x1000` per
    /// turn); positive while turning left.
    pub bank: i32,
    /// Smoothed model pitch in native model angle units (256 per turn);
    /// positive while descending.
    pub pitch: i32,
}

impl WorldSimulation {
    /// Starts a controlled aircraft's takeoff from its current grounded pose.
    pub(crate) fn start_takeoff(&mut self, terrain: &WorldTerrain) -> bool {
        if self.flight.is_some() {
            return false;
        }
        let Some(actor) = self
            .controlled
            .as_ref()
            .and_then(|id| self.actors.get_mut(id))
        else {
            return false;
        };
        let Some(kind) = actor.model.as_ref().and_then(VehicleKind::from_model) else {
            return false;
        };
        if !matches!(kind, VehicleKind::Highwind | VehicleKind::TinyBronco) {
            return false;
        }
        let Some(ground) = actor
            .terrain
            .clone()
            .or_else(|| terrain.sample(&actor.position, actor.position.y))
        else {
            return false;
        };
        let airborne = actor.position.y - ground.height >= FLIGHT_CLEARANCE;
        let ceiling = if kind == VehicleKind::Highwind {
            4000.0
        } else {
            2000.0
        };
        self.flight = Some(FlightState {
            kind,
            phase: if airborne {
                FlightPhase::Airborne
            } else {
                FlightPhase::TakingOff
            },
            blend: if airborne { 256 } else { 0 },
            velocity: 0,
            ground_height: ground.height,
            ceiling,
            previous_mode: if self.camera.mode == WorldCameraMode::Flight {
                WorldCameraMode::Distant
            } else {
                self.camera.mode
            },
            transition_yaw: 0,
            speed: 0.0,
            altitude_input: 0,
            lateral: false,
            exit_hold: 0,
            bank: 0,
            pitch: 0,
        });
        actor.airborne = true;
        actor.terrain = Some(ground);
        self.camera.mode = WorldCameraMode::Flight;
        if airborne {
            self.camera.current.flight_blend = 1.0;
            self.camera.previous.flight_blend = 1.0;
        }
        true
    }

    /// Starts landing only where the complete vehicle footprint accepts terrain.
    pub(crate) fn request_landing(&mut self, terrain: &WorldTerrain, exit: bool) -> bool {
        let Some(flight) = self.flight.as_mut() else {
            return false;
        };
        if flight.phase != FlightPhase::Airborne {
            return false;
        }
        let Some(actor) = self.controlled.as_ref().and_then(|id| self.actors.get(id)) else {
            return false;
        };
        let mut grounded = actor.clone();
        grounded.airborne = false;
        let Some(model) = actor.model.as_ref() else {
            return false;
        };
        if movement::place(&mut grounded, model, actor.position, terrain).is_err() {
            return false;
        }
        flight.ground_height = grounded.position.y;
        flight.ceiling = actor.position.y;
        flight.phase = FlightPhase::Landing { exit };
        flight.velocity = 0;
        flight.altitude_input = 0;
        true
    }
}
