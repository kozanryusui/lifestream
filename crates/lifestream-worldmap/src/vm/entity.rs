//! Applies physical script mutations before the next instruction can query them.
//!
//! Script placement enters physical state before terrain acceptance. Terrain acceptance belongs
//! to the terrain phase; presentation offsets never alter the ground query.

use super::Host;
use crate::model::WorldModel;
use crate::{
    angle, coordinates,
    model::animation::{AnimationEnd, AnimationSelection},
    terrain::ground_offset,
    vehicles::RiderState,
};

use anyhow::{bail, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_vm_world::{entity::EntityRef, host::entity::EntityCommand};
use std::f32::consts::TAU;

impl Host<'_> {
    /// Mutates the selected actor without a deferred command queue.
    pub(super) fn mutate(&mut self, entity: &EntityRef, command: EntityCommand) -> Result<()> {
        let restore = matches!(command, EntityCommand::RestoreRider(_));
        match command {
            EntityCommand::ReturnPosition => {
                let position = self
                    .simulation
                    .remembered_return_position
                    .context("world return position is absent")?;
                let controlled = self
                    .simulation
                    .controlled
                    .as_ref()
                    .context("world return has no controlled actor")?;
                let actor = self
                    .simulation
                    .actors
                    .get_mut(controlled)
                    .context("world return actor is absent")?;
                actor.position = position;
                actor.previous_position = position;
                actor.terrain = self.terrain.sample(&position, position.y);
                // The remembered height already includes the terrain offset, so the
                // offset starts settled and the actor does not sink after a battle.
                if let Some(hit) = &actor.terrain {
                    actor.ground_offset = if actor.model.as_ref() == Some(&WorldModel::Submarine) {
                        -240.0
                    } else {
                        ground_offset(&hit.attributes.terrain)
                    };
                }
                actor.contact = None;
                actor.pending_position = None;
                return Ok(());
            }
            EntityCommand::Attach(rider) => {
                let ridden_chocobo = self
                    .simulation
                    .actors
                    .get(&rider)
                    .and_then(|actor| actor.model.as_ref())
                    == Some(&WorldModel::RiddenChocobo);
                self.simulation
                    .actors
                    .get_mut(&rider)
                    .context("missing retained rider")?
                    .retained = true;
                if self.simulation.controlled.as_ref() == Some(&rider) {
                    self.simulation.controlled = None;
                }
                let previous =
                    std::mem::replace(&mut self.simulation.riders, RiderState::Unattached);
                self.simulation.riders = match (ridden_chocobo, previous) {
                    (true, RiderState::Mounted { rider: leader }) => RiderState::Stacked {
                        chocobo: rider,
                        leader,
                    },
                    _ => RiderState::Mounted { rider },
                };
                self.simulation
                    .actors
                    .get_mut(entity)
                    .context("missing vehicle")?
                    .hidden = false;
                return Ok(());
            }
            EntityCommand::CopyPosition(source) | EntityCommand::RestoreRider(source) => {
                let source_actor = self
                    .simulation
                    .actors
                    .get(&source)
                    .context("missing source actor")?
                    .clone();
                let actor = self
                    .simulation
                    .actors
                    .get_mut(entity)
                    .context("missing target actor")?;
                actor.position = source_actor.position;
                actor.previous_position = source_actor.previous_position;
                actor.terrain = source_actor.terrain;
                actor.contact = None;
                if restore {
                    actor.retained = false;
                    actor.heading = source_actor.heading;
                    actor.previous_heading = source_actor.heading;
                    actor.target_heading = source_actor.target_heading;
                    actor.movement_heading = source_actor.movement_heading;
                    actor.contact = Some(source);
                    self.simulation.controlled = Some(*entity);
                    let previous =
                        std::mem::replace(&mut self.simulation.riders, RiderState::Unattached);
                    if let (Some(WorldModel::RiddenChocobo), RiderState::Stacked { leader, .. }) =
                        (actor.model.as_ref(), previous)
                    {
                        self.simulation.riders = RiderState::Mounted { rider: leader };
                    }
                }
                return Ok(());
            }
            EntityCommand::FaceModel { target, offset } => {
                let target = self
                    .simulation
                    .actors
                    .get(&target)
                    .context("missing facing target")?
                    .position;
                return self.face(entity, target, offset);
            }
            EntityCommand::FacePoint(index) => {
                let target = *self
                    .state
                    .points
                    .get(usize::from(index))
                    .context("point outside 0..3")?;
                return self.face(entity, target, 0);
            }
            EntityCommand::FaceZone(index) => {
                let target = self
                    .environment
                    .zones
                    .get(usize::try_from(index)?)
                    .context("zone outside 0..16")?
                    .position;
                return self.face(entity, target, 0);
            }
            _ => {}
        }
        let actor = self
            .simulation
            .actors
            .get_mut(entity)
            .context("missing selected world actor")?;
        match command {
            EntityCommand::Speed {
                value,
                times_sixteen,
            } => actor.speed = f32::from(value) * if times_sixteen { 16.0 } else { 1.0 },
            EntityCommand::Facing(heading) => {
                actor.target_heading = angle::from_native(f32::from(heading));
                actor.movement_heading = actor.target_heading;
            }
            EntityCommand::Mesh { x, z } => {
                actor.position = coordinates::replace_mesh(&actor.position, IVec2::new(x, z));
                actor.previous_position = actor.position;
                actor.terrain = None;
                actor.contact = None;
            }
            EntityCommand::Local { x, z } => {
                actor.position = coordinates::replace_local(
                    &actor.position,
                    Vec2::new(f32::from(x & 0x1fff), f32::from(z & 0x1fff)),
                );
                actor.previous_position = actor.position;
                actor.terrain = None;
                actor.contact = None;
            }
            EntityCommand::OffsetStep(step) => actor.offset_step = f32::from(step),
            EntityCommand::Offset(offset) => actor.render_offset = f32::from(offset),
            EntityCommand::RestorePosition => {
                let height = actor.position.y;
                actor.position = actor.previous_position;
                if actor.airborne {
                    actor.position.y = height;
                } else {
                    // Player input may have changed the sampled face earlier in this tick.
                    actor.terrain = self.terrain.sample(&actor.position, actor.position.y);
                }
                actor.pending_position = None;
            }
            EntityCommand::Animation { clip, repeat } => {
                actor.animation.selection = if clip == 0 {
                    AnimationSelection::Automatic
                } else {
                    AnimationSelection::Forced(clip.max(0) as usize)
                };
                actor.animation.end = if repeat {
                    AnimationEnd::Loop
                } else {
                    AnimationEnd::Hold
                };
                actor.animation.reset();
            }
            EntityCommand::Direction(heading) => {
                actor.movement_heading = angle::from_native(f32::from(heading))
            }
            EntityCommand::Hidden(hidden) => actor.hidden = hidden,
            EntityCommand::AltitudeStep(step) => {
                actor.altitude_step = f32::from(step);
                actor.airborne = true;
            }
            EntityCommand::Altitude(height) => {
                actor.position.y = height as f32;
                actor.airborne = true;
            }
            EntityCommand::Model(model) => {
                actor.model = Some(model);
            }
            EntityCommand::MakePlayer => {
                self.simulation.controlled = Some(*entity);
            }
            EntityCommand::SavePoint(index) => {
                *self
                    .state
                    .points
                    .get_mut(usize::from(index))
                    .context("point outside 0..3")? =
                    Vec3::new(actor.position.x, 0.0, actor.position.z);
            }
            // Standing on a town face (special 7) puts the player back on its previous
            // X/Z, and its previous Y on the ground, so vehicles cannot drive across
            // towns; the original's `007628b5` also clears the moved flag.
            EntityCommand::ResetSpecialMotion => {
                actor.pending_position = None;
                actor.position.x = actor.previous_position.x;
                actor.position.z = actor.previous_position.z;
                if !actor.airborne {
                    actor.position.y = actor.previous_position.y;
                }
            }
            other => bail!("physical operation was not routed: {other:?}"),
        }
        Ok(())
    }

    /// Faces a raw target delta, retaining the native distinction from wrapped distance.
    fn face(&mut self, entity: &EntityRef, target: Vec3, offset: i16) -> Result<()> {
        let actor = self
            .simulation
            .actors
            .get(entity)
            .context("missing facing actor")?;
        let heading = ((target.x - actor.position.x).atan2(target.z - actor.position.z)
            + angle::from_native(f32::from(offset)))
        .rem_euclid(TAU);
        let actor = self
            .simulation
            .actors
            .get_mut(entity)
            .context("missing facing actor")?;
        actor.target_heading = heading;
        actor.movement_heading = heading;
        Ok(())
    }
}
