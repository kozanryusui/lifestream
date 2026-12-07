//! Advances aircraft thrust, altitude, and camera blend on fixed world ticks.
//!
//! Input stages horizontal motion before scripts. Camera control advances height
//! before the script phase, while terrain resolution retains the accepted floor.
//!
//! # Flight controls
//!
//! | Input | Normal flight | With Switch held |
//! | --- | --- | --- |
//! | Left, Right, shoulders | Turn by native 32 per input, 16 while Up or Down is held | No turn |
//! | Ok | Thrust forward | No effect |
//! | Up, Down | Descend, climb by native 100 | Move forward, backward |
//! | Left, Right | Bank target `+0x80`, `-0x80` while Ok is held | Move left, right |
//!
//! The model always faces the target camera yaw.

use super::{FlightPhase, WorldSimulation, FLIGHT_CLEARANCE};
use crate::{
    angle,
    camera::WorldCameraMode,
    input::WorldIntent,
    movement,
    terrain::{TerrainAccess, WorldTerrain},
};
use bevy::prelude::*;
use lifestream_fixed::Angle;
use std::f32::consts::{PI, TAU};

/// Native blend endpoint for airborne camera and altitude.
const FLIGHT_BLEND_MAX: i32 = 0x100;
/// Native blend velocity change per update at the normal tick multiplier 2.
const FLIGHT_BLEND_ACCELERATION: i32 = 2;
/// Native altitude change for held Up or Down at the normal tick multiplier.
const ALTITUDE_STEP: f32 = 2.0 * 50.0;
/// Lowest native height from which Up descends.
const DESCENT_FLOOR: f32 = 501.0;
/// Native yaw step for one turn input: `tick multiplier 2 * 8 * 2`.
const FLIGHT_YAW_STEP: f32 = 32.0;
/// Native bank target while turning with thrust.
const BANK_TARGET: i32 = 0x80;
/// Native model pitch target while the altitude changes.
const PITCH_TARGET: i32 = 10;

impl WorldSimulation {
    /// Stages a controlled aircraft's thrust, turn and bank before script execution.
    ///
    /// Runs in every flight phase, so the aircraft steers and moves during
    /// takeoff and landing too. The model heading follows the target camera
    /// yaw: native `0x800 - yaw`, which is `PI - yaw` in radians.
    pub(crate) fn apply_flight_input(&mut self, intent: &WorldIntent) {
        let Some(flight) = self.flight.as_mut() else {
            return;
        };
        flight.lateral = intent.lateral;
        if !intent.lateral {
            // Left and the left shoulder count against Right and the right
            // shoulder; Up or Down halves the rate.
            let step = if intent.direction.y != 0 {
                FLIGHT_YAW_STEP / 2.0
            } else {
                FLIGHT_YAW_STEP
            };
            let turn = (intent.direction.x + intent.orbit) as f32 * step;
            self.camera.target_yaw =
                (self.camera.target_yaw + Angle::radians_from_units(turn)).rem_euclid(TAU);
        }
        // With Switch held the directions drive the speed; otherwise Ok does.
        let thrusting = if intent.lateral {
            intent.direction != IVec2::ZERO
        } else {
            intent.thrust
        };
        let desired = if thrusting { flight.kind.speed() } else { 0.0 };
        // The native speed is an integer: `(3 * speed + desired) >> 2`.
        flight.speed = ((flight.speed * 3.0 + desired) / 4.0).floor();
        flight.altitude_input = if intent.lateral {
            0
        } else {
            intent.direction.y.clamp(-1, 1)
        };
        // Left banks positive and Right negative, only while Ok is held. The
        // bank eases in with shift 5 and out with shift 3, rounding to nearest.
        let target = if intent.thrust {
            -intent.direction.x.signum() * BANK_TARGET
        } else {
            0
        };
        let shift = if target != 0 { 5 } else { 3 };
        flight.bank = (((1 << shift) - 1) * flight.bank + target + (1 << (shift - 1))) >> shift;
        if target == 0 && flight.bank.abs() < 5 {
            flight.bank = 0;
        }
        let yaw = self.camera.target_yaw;
        // Native movement rotates `(x, z)` by the negative camera yaw: forward
        // is `(0, -speed)`, and with Switch held Left/Right and Up/Down select
        // each axis. `Mat2::from_angle(yaw)` performs that rotation in the
        // native X/Z plane.
        let local = if intent.lateral {
            Vec2::new(intent.direction.x as f32, intent.direction.y as f32)
        } else {
            Vec2::new(0.0, -1.0)
        };
        let delta = Mat2::from_angle(yaw) * local * flight.speed;
        if let Some(controlled) = self.controlled.as_ref() {
            if let Some(actor) = self.actors.get_mut(controlled) {
                let heading = (PI - yaw).rem_euclid(TAU);
                actor.target_heading = heading;
                actor.movement_heading = heading;
            }
            movement::stage(controlled, delta, &mut self.actors);
        }
    }

    /// Advances takeoff, free flight, and landing before camera targets and scripts.
    pub(crate) fn advance_flight(&mut self, terrain: &WorldTerrain) {
        let Some(flight) = self.flight.as_mut() else {
            return;
        };
        let Some(actor) = self
            .controlled
            .as_ref()
            .and_then(|id| self.actors.get_mut(id))
        else {
            return;
        };
        let ground = terrain.sample(&actor.position, flight.ground_height);
        let mut landed = false;
        let mut pitch_target = 0;
        match flight.phase {
            FlightPhase::TakingOff | FlightPhase::Landing { .. } => {
                // The velocity grows below the blend midpoint and shrinks above it
                // in both directions, and the transition ends when it returns to
                // zero, not at a blend endpoint. With acceleration 2 a takeoff
                // from 0 ends at blend 242 and a landing from 256 at blend 14,
                // each after 22 updates.
                let fixed_ground_mode = matches!(
                    flight.previous_mode,
                    WorldCameraMode::Distant | WorldCameraMode::Fixed
                );
                if flight.velocity == 0 {
                    // The first update saves the target yaw as a signed native
                    // angle in `-0x800..0x800`.
                    let yaw = i32::from(angle::to_native(self.camera.target_yaw));
                    flight.transition_yaw = if yaw > 0x7ff { yaw - 0x1000 } else { yaw };
                }
                flight.velocity += if flight.blend < FLIGHT_BLEND_MAX / 2 {
                    FLIGHT_BLEND_ACCELERATION
                } else {
                    -FLIGHT_BLEND_ACCELERATION
                };
                if flight.velocity != 0 {
                    flight.blend = (flight.blend + flight.velocity).clamp(0, FLIGHT_BLEND_MAX);
                    // From a fixed-axis ground mode the yaw follows the blend:
                    // a takeoff keeps yaw 0 and a landing turns back to 0.
                    if fixed_ground_mode {
                        self.camera.target_yaw = angle::from_native(
                            ((flight.blend * flight.transition_yaw) >> 8) as f32,
                        )
                        .rem_euclid(TAU);
                    }
                    // Transition updates set the camera distance and the
                    // vertical projection center from the blend: distance
                    // `10000 - (b * 6000 >> 8)`, center `120 - (b * 30 >> 8)`
                    // from the distant mode and `160 - (b * 70 >> 8)` from the
                    // others. The offset counts from the 120-row center.
                    self.camera.current.distance = (10000 - ((flight.blend * 6000) >> 8)) as f32;
                    self.camera.current.projection_offset =
                        if flight.previous_mode == WorldCameraMode::Distant {
                            -((flight.blend * 30) >> 8)
                        } else {
                            40 - ((flight.blend * 70) >> 8)
                        } as f32;
                    actor.position.y = flight.ground_height
                        + (flight.ceiling - flight.ground_height)
                            * (flight.blend as f32 / FLIGHT_BLEND_MAX as f32);
                } else if flight.phase == FlightPhase::TakingOff {
                    flight.phase = FlightPhase::Airborne;
                } else {
                    actor.position.y = flight.ground_height;
                    actor.airborne = false;
                    actor.terrain = ground;
                    self.camera.mode = flight.previous_mode;
                    // The fixed-axis ground modes move along the map axes, so
                    // their view must face yaw 0.
                    if fixed_ground_mode {
                        self.camera.target_yaw = 0.0;
                    }
                    landed = true;
                }
            }
            FlightPhase::Airborne => {
                if let Some(hit) = ground.as_ref() {
                    let height = actor.position.y;
                    let clearance = hit.height + FLIGHT_CLEARANCE;
                    // Up descends while above the clearance and native 500,
                    // except over the Northern Cave; a height above the
                    // ceiling always descends. Down climbs below the ceiling.
                    let descend = !flight.lateral
                        && ((flight.altitude_input < 0
                            && height >= DESCENT_FLOOR
                            && height > clearance
                            && !TerrainAccess::CraterDescent.allows(&hit.attributes.terrain))
                            || height > flight.ceiling);
                    let climb = !flight.lateral
                        && !descend
                        && flight.altitude_input > 0
                        && height < flight.ceiling - ALTITUDE_STEP;
                    if descend {
                        actor.position.y -= ALTITUDE_STEP;
                        pitch_target = PITCH_TARGET;
                    } else if climb {
                        actor.position.y += ALTITUDE_STEP;
                        pitch_target = -PITCH_TARGET;
                    }
                    actor.position.y = actor.position.y.max(clearance);
                }
            }
        }
        // The native pitch is an integer that floors: `(3 * pitch + target) >> 2`.
        flight.pitch = (3 * flight.pitch + pitch_target) >> 2;
        self.camera.current.flight_blend = flight.blend as f32 / FLIGHT_BLEND_MAX as f32;
        // A landing back to the distant mode eases toward its pitch and distance.
        self.camera.framing = (matches!(flight.phase, FlightPhase::Landing { .. })
            && flight.previous_mode == WorldCameraMode::Distant)
            .then_some(WorldCameraMode::Distant);
        self.camera.current.bank = Angle::radians_from_units(flight.bank as f32);
        let exit_requested = matches!(flight.phase, FlightPhase::Landing { exit: true });
        let model = actor.model;
        if landed {
            self.camera.current.bank = 0.0;
            self.camera.framing = None;
            self.flight = None;
            if exit_requested {
                if let (Some(model), Some(rider)) = (model, self.dismount_vehicle(terrain)) {
                    self.completed_vehicle_dismount = Some((model, rider));
                } else {
                    self.start_takeoff(terrain);
                }
            }
        } else if self.camera.mode != WorldCameraMode::Flight {
            self.camera.mode = WorldCameraMode::Flight;
        }
    }
}
