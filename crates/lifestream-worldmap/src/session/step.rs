//! Advances physical world phases without requiring a renderer.
//!
//! Bevy systems gate activation and pause before calling these operations in
//! the declared fixed-phase order.

use super::{InputResolution, WorldSimulation};
use crate::{
    coordinates::{self, NearbyImage},
    entity::WorldPhysicalEntity,
    input::WorldIntent,
    model::{animation::AnimationSelection, ModelCatalog, WorldAppearance, WorldModel},
    movement,
    terrain::{ground_offset, TerrainStage, TerrainType, WorldTerrain},
    vehicles::VehicleKind,
    WorldMapKind,
};

use anyhow::Result;
use bevy::math::Vec3;
use lifestream_state::HighwindModel;
use lifestream_vm_world::host::presentation::environment::ChocoboColor;

impl WorldSimulation {
    /// Retains accepted positions and camera state before input or scripts mutate them.
    pub fn snapshot(&mut self) {
        self.camera.previous = self.camera.current.clone();
        self.input_resolution = None;
        for actor in self.actors.values_mut() {
            actor.previous_position = actor.position;
            actor.previous_heading = actor.heading;
            actor.previous_display_angles = actor.display_angles;
            actor.pending_position = None;
        }
    }

    /// Follows the preceding accepted controlled height before movement.
    pub(crate) fn follow_height(&mut self) {
        if let Some(actor) = self.controlled.as_ref().and_then(|id| self.actors.get(id)) {
            self.camera.follow(actor.position.y, self.moved);
        }
    }

    /// Stages player motion for terrain acceptance before script execution.
    ///
    /// Facing follows requested movement in every ground camera mode. Idle
    /// camera rotation retains the actor's last target heading. `glacier`
    /// selects the Great Glacier controls, whose movement follows the storm's
    /// camera yaw.
    pub(crate) fn apply_input(&mut self, intent: &WorldIntent, glacier: bool) {
        if self.flight.is_some() {
            self.apply_flight_input(intent);
            return;
        }
        let Some(controlled) = &self.controlled else {
            return;
        };
        let model = self.actors.get(controlled).and_then(|actor| actor.model);
        let speed = model
            .as_ref()
            .and_then(VehicleKind::from_model)
            .as_ref()
            .map_or(
                if matches!(
                    model.as_ref(),
                    Some(WorldModel::Chocobo | WorldModel::RiddenChocobo)
                ) {
                    120.0
                } else {
                    60.0
                },
                VehicleKind::speed,
            );
        let (delta, heading) = intent.movement(&mut self.camera, speed, glacier);
        if let Some(actor) = self.actors.get_mut(controlled) {
            if let Some(heading) = heading {
                actor.movement_heading = heading;
                actor.target_heading = heading;
            }
        }
        movement::stage(controlled, delta, &mut self.actors);
    }

    /// Accepts controlled ground movement before scripts inspect terrain contact.
    pub(crate) fn resolve_input(
        &mut self,
        terrain: &WorldTerrain,
        chocobo_color: Option<&ChocoboColor>,
    ) {
        let Some(id) = self.controlled else {
            return;
        };
        let Some(actor) = self.actors.get(&id) else {
            return;
        };
        let Some(model) = actor.model.as_ref() else {
            return;
        };
        let submerged =
            terrain.family == WorldMapKind::Underwater && model == &WorldModel::Submarine;
        if actor.retained
            || (actor.airborne && !submerged)
            || !(model.is_leader() || model.is_boardable())
        {
            return;
        }
        let previous = actor.previous_position;
        let accepted = if submerged {
            self.resolve_submarine(&id, previous, terrain)
        } else {
            Some(movement::resolve(
                &id,
                actor,
                model,
                previous,
                &self.actors,
                terrain,
                chocobo_color,
            ))
        };
        let Some(mut accepted) = accepted else { return };
        if !submerged {
            let terrain = accepted.terrain.as_ref().map(|hit| hit.attributes.terrain);
            self.limit_forest_height(&mut accepted, terrain.as_ref(), &previous);
        }
        let accepted_position = accepted.position;
        let identity = id;
        self.actors.insert(identity, accepted);
        self.input_resolution = Some(InputResolution {
            identity,
            previous,
            accepted: accepted_position,
        });
    }

    /// Limits height jumps of the controlled actor around forests after input acceptance.
    ///
    /// The terrain of the accepted triangle arms the limiter: forest
    /// terrain (1 and 25) sets it to 30 moving updates, mountain terrain (2 and
    /// 12) clears it. While it runs on the ground, a height change above 50 world
    /// units holds the previous height and then approaches the new one in steps
    /// of 1, 2, 4 and so on, doubling with each moving update. Idle updates hold
    /// the height, and a reversal clears the step.
    fn limit_forest_height(
        &mut self,
        accepted: &mut WorldPhysicalEntity,
        terrain: Option<&TerrainType>,
        previous: &Vec3,
    ) {
        match terrain {
            Some(TerrainType::Forest | TerrainType::Jungle) => self.forest_hold = 30,
            Some(TerrainType::Mountain | TerrainType::Cliff) => self.forest_hold = 0,
            _ => {}
        }
        if accepted.airborne || self.forest_hold == 0 {
            self.forest_step = 0;
            self.forest_hold = 0;
            return;
        }
        let moved = accepted.position.x != previous.x || accepted.position.z != previous.z;
        if moved {
            self.forest_hold -= 1;
        }
        // World units are whole native units, so the comparisons use truncated heights.
        let previous_y = previous.y.trunc();
        let delta = accepted.position.y.trunc() - previous_y;
        let step = self.forest_step as f32;
        if self.forest_step == 0 {
            if delta.abs() > 50.0 {
                accepted.position.y = previous.y;
                self.forest_step = if delta < 0.0 { -1 } else { 1 };
            }
        } else if (delta > 0.0) == (self.forest_step > 0) {
            if !moved {
                accepted.position.y = previous.y;
            } else if delta.abs() > step.abs() {
                accepted.position.y = previous_y + step;
                self.forest_step <<= 1;
            } else {
                self.forest_step = 0;
            }
        } else {
            self.forest_step = 0;
            accepted.position.y = previous.y;
        }
    }

    /// Publishes scripted terrain movement and contacts after the script phase.
    pub fn resolve(&mut self, terrain: &WorldTerrain, chocobo_color: Option<&ChocoboColor>) {
        let grounded_actors: Vec<_> = self
            .actors
            .iter()
            .filter_map(|(id, actor)| {
                (!actor.retained
                    && (!actor.airborne
                        || (terrain.family == WorldMapKind::Underwater
                            && actor.model.as_ref() == Some(&WorldModel::Submarine)
                            && self.controlled.as_ref() == Some(id)))
                    && actor.model.as_ref().is_some_and(|model| {
                        model.is_leader()
                            || (model.is_boardable() && self.controlled.as_ref() == Some(id))
                    }))
                .then_some(*id)
            })
            .collect();
        for id in &grounded_actors {
            let Some(actor) = self.actors.get(id) else {
                continue;
            };
            let Some(model) = actor.model.as_ref() else {
                continue;
            };
            let input = self
                .input_resolution
                .as_ref()
                .filter(|input| &input.identity == id && input.previous == actor.previous_position);
            // Input already settled this actor; resolving it again would advance ground offsets twice.
            if input.is_some_and(|input| {
                actor.position == input.accepted && actor.pending_position.is_none()
            }) {
                if terrain.family == WorldMapKind::Underwater && model == &WorldModel::Submarine {
                    continue;
                }
                // Bridge geometry changes after input acceptance, so follow the floor
                // change without another movement step. Only the change applies, so the
                // forest limiter's held height stays.
                let floor = actor.terrain.as_ref().map(|hit| hit.height);
                let height = floor.unwrap_or(actor.position.y);
                if let Some(hit) = terrain.sample(&actor.position, height) {
                    if let Some(actor) = self.actors.get_mut(id) {
                        actor.position.y = match floor {
                            Some(floor) => actor.position.y + hit.height - floor,
                            None => hit.height + actor.ground_offset,
                        };
                        actor.terrain = Some(hit);
                    }
                }
                continue;
            }
            // Script placement changes the snapshot; otherwise resolve only motion after input.
            let origin = input.map_or(actor.previous_position, |input| {
                if actor.position == input.previous {
                    input.previous
                } else {
                    input.accepted
                }
            });
            let accepted =
                if terrain.family == WorldMapKind::Underwater && model == &WorldModel::Submarine {
                    self.resolve_submarine(id, origin, terrain)
                } else {
                    Some(movement::resolve(
                        id,
                        actor,
                        model,
                        origin,
                        &self.actors,
                        terrain,
                        chocobo_color,
                    ))
                };
            if let Some(accepted) = accepted {
                self.actors.insert(*id, accepted);
            }
        }
        for (id, actor) in &mut self.actors {
            if actor.retained || actor.model.is_none() || grounded_actors.contains(id) {
                continue;
            }
            if let Some(hit) = terrain.sample(&actor.position, actor.position.y) {
                if !actor.airborne {
                    let offset = match actor.model.as_ref() {
                        Some(WorldModel::Warship) => -15.0,
                        Some(WorldModel::Submarine) => -240.0,
                        Some(WorldModel::Rock) => 0.0,
                        _ => ground_offset(&hit.attributes.terrain),
                    };
                    actor.position.y = hit.height + offset;
                    actor.ground_offset = offset;
                }
                actor.terrain = Some(hit);
            }
        }
        self.update_vehicle_pose(terrain);
    }

    /// Replaces terrain at a fixed boundary and re-places grounded actors.
    /// A placement failure stops the requesting script pass.
    pub(crate) fn replace_stage(
        &mut self,
        terrain: &mut WorldTerrain,
        stage: TerrainStage,
    ) -> Result<()> {
        terrain.set_stage(stage);
        for actor in self.actors.values_mut() {
            let mut placement = actor.position;
            if let Some(hit) = &actor.terrain {
                // Ground offsets must not select a different physical layer on stage replacement.
                placement.y = hit.height;
            }
            actor.terrain = None;
            actor.contact = None;
            actor.previous_position = actor.position;
            if !actor.airborne {
                let Some(model) = actor.model else {
                    continue;
                };
                let animation = actor.animation.clone();
                movement::place(actor, &model, placement, terrain)?;
                actor.animation = animation;
                actor.animation.seek(actor.animation.phase)?;
            }
        }
        self.moved = false;
        if let Some(actor) = self.controlled.as_ref().and_then(|id| self.actors.get(id)) {
            self.camera.current.height = actor.position.y;
            self.camera.previous = self.camera.current.clone();
        }
        Ok(())
    }

    /// Advances camera targets before the script phase.
    ///
    /// The camera has no terrain collision: like the original, it can pass through
    /// slopes and walls next to the player.
    pub(crate) fn update_camera(&mut self, terrain: &WorldTerrain) {
        self.advance_flight(terrain);
        self.camera.advance();
    }

    /// Advances clips from accepted displacement in the late phase without turning actors.
    pub(crate) fn animate(&mut self, catalog: &ModelCatalog, appearance: &WorldAppearance) {
        // An attached rider animates from its carrier's movement.
        let riders: Vec<_> = self
            .actors
            .keys()
            .filter_map(|id| {
                let carrier = self.carrier(id)?;
                Some((*id, (carrier.previous_position, carrier.position)))
            })
            .collect();
        // The Buggy's moving clip follows the controlled actor's terrain.
        let terrain = self
            .controlled
            .as_ref()
            .and_then(|id| self.actors.get(id))
            .and_then(|actor| actor.terrain.as_ref())
            .map(|hit| hit.attributes.terrain);
        for (id, actor) in self.actors.iter_mut() {
            let carried = riders.iter().find(|(rider, _)| rider == id);
            let (previous, current) =
                carried.map_or((actor.previous_position, actor.position), |(_, pose)| *pose);
            let delta = coordinates::displacement(&previous, &current, NearbyImage::Collision);
            if let Some(assets) = actor
                .model
                .as_ref()
                .and_then(|id| catalog.select(id, appearance))
            {
                let squared = delta.length_squared();
                if actor.model.as_ref() == Some(&WorldModel::Buggy) {
                    // A parked Buggy shows clip 0; a moving one steps through drive,
                    // propeller deployment, water and retraction, restarting each clip.
                    let clip = if squared > 99.0 {
                        let frame = actor.animation.phase.floor();
                        let previous = self.buggy_clip;
                        self.buggy_clip = match (previous, &terrain) {
                            (1, Some(TerrainType::Riverside)) => 2,
                            (2, _) if frame > 5.0 => 3,
                            (4, _) if frame > 5.0 => 1,
                            (3, Some(TerrainType::RiverCrossing | TerrainType::Riverside)) => 3,
                            (3, _) => 4,
                            (1..=4, _) => previous,
                            _ => 1,
                        };
                        if self.buggy_clip != previous {
                            actor.animation.reset();
                        }
                        self.buggy_clip
                    } else {
                        0
                    };
                    actor.animation.selection = AnimationSelection::Forced(clip);
                }
                actor
                    .animation
                    .advance(squared, carried.is_some(), &assets.frames);
                // The original Highwind spins its rear propeller only while it moves
                // more than `sqrt(199)` units in a tick, looping over the propeller clip.
                if actor.model.as_ref() == Some(&WorldModel::Highwind)
                    && appearance.highwind == HighwindModel::Original
                {
                    if let Some(tail) = catalog.definitions.get(&WorldModel::Tail) {
                        if squared > 199.0 {
                            actor.propeller.advance(squared, false, &tail.frames);
                        } else {
                            actor.propeller.previous = actor.propeller.phase;
                        }
                    }
                }
            }
        }
        // A rider has no frame counter of its own: it shows the frame of its
        // chocobo. The actor map may visit the rider first, so this runs after
        // every actor advanced.
        let poses: Vec<_> = riders
            .iter()
            .filter_map(|(id, _)| Some((*id, self.carrier(id)?.animation.clone())))
            .collect();
        for (id, pose) in poses {
            if let Some(rider) = self.actors.get_mut(&id) {
                rider.animation.follow(&pose);
            }
        }
        self.moved = self
            .controlled
            .as_ref()
            .and_then(|id| self.actors.get(id))
            .is_some_and(|actor| actor.position != actor.previous_position);
    }
}
