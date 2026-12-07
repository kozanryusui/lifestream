//! Resolves grounded actor displacement against terrain and physical footprints.
//!
//! Simulation stages tentative positions before terrain acceptance. These
//! operations use physical actors and terrain without renderer state.

mod collision;
mod terrain;

use crate::model::WorldModel;
use crate::{
    coordinates::{self, NearbyImage},
    terrain::{ground_offset, TerrainAccess, WorldTerrain},
    WorldPhysicalEntity,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_vm_world::entity::EntityRef;
use lifestream_vm_world::host::presentation::environment::ChocoboColor;
use std::collections::BTreeMap;

/// Places a grounded actor and clears stale contact and interpolation state.
/// The model must identify the actor receiving the placement.
pub fn place(
    actor: &mut WorldPhysicalEntity,
    model: &WorldModel,
    position: Vec3,
    world: &WorldTerrain,
) -> Result<()> {
    let hit = terrain::footprint(world, &position, position.y, None, model, None)
        .context("no walkable floor at world placement")?;
    actor.ground_offset = if model == &WorldModel::Submarine {
        -240.0
    } else {
        ground_offset(&hit.attributes.terrain)
    };
    actor.chocobo_sink = 0.0;
    actor.position = coordinates::canonical(&position);
    actor.position.y = hit.height + actor.ground_offset;
    actor.previous_position = actor.position;
    actor.previous_heading = actor.heading;
    actor.target_heading = actor.heading;
    actor.movement_heading = actor.heading;
    actor.terrain = Some(hit);
    actor.contact = None;
    actor.pending_position = None;
    actor.animation.reset();
    Ok(())
}

/// Stages a bounded input displacement while preserving previous terrain feedback.
pub fn stage(
    identity: &EntityRef,
    delta: Vec2,
    actors: &mut BTreeMap<EntityRef, WorldPhysicalEntity>,
) {
    let Some(actor) = actors.get(identity) else {
        return;
    };
    let position = coordinates::canonical(&actor.position);
    let next = coordinates::canonical(&Vec3::new(
        position.x + delta.x,
        position.y,
        position.z + delta.y,
    ));
    let blocked = collision::contact(identity, actor, &position, &next, actors)
        .is_some_and(|contact| contact.blocks);
    if let Some(actor) = actors.get_mut(identity) {
        actor.pending_position = blocked.then_some(next);
        if !blocked {
            actor.position = next;
        }
    }
}

/// Reports whether a rider's exit approaches another actor footprint.
pub(crate) fn blocks_actor(
    identity: &EntityRef,
    actor: &WorldPhysicalEntity,
    from: &Vec3,
    to: &Vec3,
    actors: &BTreeMap<EntityRef, WorldPhysicalEntity>,
) -> bool {
    collision::contact(identity, actor, from, to, actors).is_some_and(|contact| contact.blocks)
}

/// Resolves staged movement in at most 60-unit substeps with symmetric sliding.
/// The returned actor retains its frame snapshot for rendering and script queries.
/// The model must identify the actor receiving the movement.
pub fn resolve(
    identity: &EntityRef,
    actor: &WorldPhysicalEntity,
    model: &WorldModel,
    origin: Vec3,
    actors: &BTreeMap<EntityRef, WorldPhysicalEntity>,
    world: &WorldTerrain,
    chocobo_color: Option<&ChocoboColor>,
) -> WorldPhysicalEntity {
    let mut accepted = actor.clone();
    let delta = coordinates::displacement(
        &origin,
        &actor.pending_position.unwrap_or(actor.position),
        NearbyImage::Collision,
    );
    accepted.position = origin;
    accepted.pending_position = None;
    accepted.contact = None;
    let steps = (delta.length() / 60.0).ceil().max(1.0) as i32;
    let mut consumed = Vec2::ZERO;
    for step in 1..=steps {
        let endpoint = delta * (step as f32 / steps as f32);
        let intended = endpoint - consumed;
        consumed = endpoint;
        let raw_height = accepted
            .terrain
            .as_ref()
            .map_or(accepted.position.y, |hit| hit.height);
        let previous = accepted.terrain.as_ref().map(|hit| &hit.attributes.terrain);
        let mut result = None;
        // Matched deflections remove persistent side preference. Equal candidates
        // choose positive rotation; projecting onto the tangent prevents speed gain.
        for angle in [0.0_f32, 22.5, -22.5, 45.0, -45.0, 67.5, -67.5] {
            let radians = angle.to_radians();
            let movement = Mat2::from_angle(radians) * intended * radians.cos();
            if intended != Vec2::ZERO && (movement == Vec2::ZERO || movement.dot(intended) <= 0.0) {
                continue;
            }
            let to = coordinates::canonical(
                &(accepted.position + Vec3::new(movement.x, 0.0, movement.y)),
            );
            let contact = collision::contact(identity, &accepted, &accepted.position, &to, actors);
            if contact.as_ref().is_some_and(|contact| contact.blocks) {
                if accepted.contact.is_none() {
                    accepted.contact = contact.map(|contact| contact.entity);
                }
                continue;
            }
            if let Some(hit) =
                terrain::footprint(world, &to, raw_height, previous, model, chocobo_color)
            {
                result = Some((to, hit, contact.map(|contact| contact.entity)));
                break;
            }
        }
        let Some((position, hit, contact)) = result else {
            break;
        };
        accepted.position = position;
        // A blocking actor met before a slide stays the contact, so walking into
        // the Highwind or a vehicle at an angle still reaches its boarding event.
        accepted.contact = contact.or(accepted.contact);
        accepted.terrain = Some(hit);
    }
    if let Some(hit) = &accepted.terrain {
        if model == &WorldModel::RiddenChocobo
            && TerrainAccess::ChocoboSink.allows(&hit.attributes.terrain)
        {
            let moving = accepted.position.x != accepted.previous_position.x
                || accepted.position.z != accepted.previous_position.z;
            if moving {
                accepted.chocobo_sink = (accepted.chocobo_sink + 20.0).min(0.0);
            } else {
                let target = if TerrainAccess::ShallowChocoboSink.allows(&hit.attributes.terrain) {
                    -50.0
                } else {
                    -250.0
                };
                accepted.chocobo_sink = (accepted.chocobo_sink - 10.0).max(target);
            }
            accepted.ground_offset = accepted.chocobo_sink;
        } else {
            accepted.chocobo_sink = 0.0;
            let target = if model == &WorldModel::Submarine {
                -240.0
            } else {
                ground_offset(&hit.attributes.terrain)
            };
            // The offset applies in full; the controlled actor's forest limiter smooths jumps.
            accepted.ground_offset = target;
        }
        accepted.position.y = hit.height + accepted.ground_offset;
    }
    accepted
}
