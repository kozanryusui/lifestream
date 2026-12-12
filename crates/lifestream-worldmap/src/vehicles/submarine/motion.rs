//! Advances submarine input and preserves underwater depth during terrain acceptance.
//!
//! Horizontal travel uses the submarine terrain mask while world Y remains
//! controlled by depth input and seabed clearance.
//!
//! | Input | Underwater effect |
//! | --- | --- |
//! | Ok | Thrust forward by native 60 per tick |
//! | Up, Down | Dive, rise by native 60 per tick; halve the turn rate |
//! | Left, Right | Turn at half rate unless the shoulder of that side is held |
//! | Shoulders | Turn |
//!
//! The model faces the target camera yaw.

use crate::{
    coordinates, movement, session::WorldSimulation, terrain::WorldTerrain, WorldModel,
    WorldPhysicalEntity,
};
use bevy::prelude::*;
use lifestream_app::player_input::{FixedPlayerInput, InputButton};
use lifestream_vm_world::entity::EntityRef;
use std::f32::consts::{PI, TAU};

/// Native submarine movement at the default multiplier, in world units per fixed tick.
const TRAVEL_STEP: f32 = 60.0;
/// Native yaw units per turn input: `tick multiplier 2 * 8`.
const YAW_STEP: i32 = 16;
/// Native yaw units per full turn.
const YAW_TURN: f32 = 4096.0;
/// Native shallow depth bound in world Y units.
pub(super) const SHALLOW_DEPTH: f32 = -3000.0;
/// Native deep depth bound in world Y units.
const DEEP_DEPTH: f32 = -5000.0;
/// Seabed clearance in native world Y units.
const SEABED_CLEARANCE: f32 = 200.0;

impl WorldSimulation {
    /// Stages controlled underwater movement before terrain accepts the new X/Z.
    ///
    /// The model heading follows the target camera yaw: native `0x800 - yaw`,
    /// which is `PI - yaw` in radians.
    pub(crate) fn apply_submarine_input(&mut self, input: &FixedPlayerInput) {
        let Some(identity) = self.controlled else {
            return;
        };
        let Some(actor) = self.actors.get_mut(&identity) else {
            return;
        };
        if actor.model.as_ref() != Some(&WorldModel::Submarine) {
            return;
        }
        let up = input.is_movement_held(InputButton::Up);
        let down = input.is_movement_held(InputButton::Down);
        // Both checks read the depth before either step, so each can overshoot
        // its bound by one step, and Up and Down held together both apply.
        let depth = actor.position.y;
        if up
            && depth > DEEP_DEPTH
            && actor
                .terrain
                .as_ref()
                .is_some_and(|hit| depth > hit.height + SEABED_CLEARANCE)
        {
            actor.position.y -= TRAVEL_STEP;
        }
        if down && depth < SHALLOW_DEPTH {
            actor.position.y += TRAVEL_STEP;
        }
        // Each side counts its direction button and its shoulder. Up or Down
        // halves the rate, and a side whose shoulder is not held halves it again.
        let turn = |button: InputButton, shoulder: InputButton| {
            let shoulder = input.is_held(shoulder);
            let count = i32::from(input.is_movement_held(button)) + i32::from(shoulder);
            let rate = YAW_STEP * count * if up || down { 1 } else { 2 };
            if shoulder {
                rate
            } else {
                rate >> 1
            }
        };
        let units = turn(InputButton::Right, InputButton::PageNext)
            - turn(InputButton::Left, InputButton::PagePrevious);
        let yaw = (self.camera.target_yaw + units as f32 * TAU / YAW_TURN).rem_euclid(TAU);
        self.camera.target_yaw = yaw;
        let heading = (PI - yaw).rem_euclid(TAU);
        actor.target_heading = heading;
        actor.movement_heading = heading;
        // Native movement rotates the forward vector `(0, -60)` by the negative
        // camera yaw, which `Mat2::from_angle(yaw)` performs in the X/Z plane.
        let delta = if input.is_held(InputButton::Ok) {
            Mat2::from_angle(yaw) * Vec2::new(0.0, -TRAVEL_STEP)
        } else {
            Vec2::ZERO
        };
        movement::stage(&identity, delta, &mut self.actors);
    }

    /// Resolves X/Z through submarine terrain while retaining its independent depth.
    pub(crate) fn resolve_submarine(
        &self,
        identity: &EntityRef,
        origin: Vec3,
        terrain: &WorldTerrain,
    ) -> Option<WorldPhysicalEntity> {
        let actor = self.actors.get(identity)?;
        let mut accepted = movement::resolve(
            identity,
            actor,
            &WorldModel::Submarine,
            origin,
            &self.actors,
            terrain,
            None,
        );
        accepted.airborne = true;
        accepted.position.y = actor.position.y;
        // Low clearance moves the submarine to the clearance height, but never
        // above the shallow bound.
        if let Some(hit) = accepted.terrain.as_ref() {
            let floor = hit.height + SEABED_CLEARANCE;
            if accepted.position.y <= floor {
                accepted.position.y = floor.min(SHALLOW_DEPTH);
            }
        }
        accepted.position = coordinates::canonical(&accepted.position);
        Some(accepted)
    }
}
