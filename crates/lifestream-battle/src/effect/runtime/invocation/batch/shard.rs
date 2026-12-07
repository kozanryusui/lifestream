//! Binds shard pools to an actor's fixed model points.
//!
//! Preparation poses every joint face of the declared geometry with the
//! actor's published joint frames through [`pose`], starts the path and
//! updates draw zero.
//! Submitted pools own the later updates and drawing.

use super::{anchors::ActorPoints, EffectBindings, PreparedOperation};
use crate::{
    combatant::ActorIdentity,
    effect::{
        asset::joints::JointSurface,
        recipe::{ShardPose, ShardRecipe},
        shard::{pose, ShardBirth},
    },
};

use anyhow::{bail, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;

/// Poses the recipe's joint faces with the actor's fixed model points and starts the path.
///
/// Only the joints that the actor's model points cover take part, as the
/// original's loop over the actor's joint count. Live pools keep the actor and
/// the geometry to pose the faces again before each draw.
pub(super) fn prepare(
    recipe: &ShardRecipe,
    bindings: &EffectBindings,
    identities: &Query<(Entity, &ActorIdentity)>,
    actors: &ActorPoints,
    random: &mut SmallRng,
) -> Result<PreparedOperation> {
    let geometry = bindings
        .joints
        .get(&recipe.geometry)
        .context("shard pool geometry is absent")?;
    let (actor, _) = identities
        .iter()
        .find(|(_, identity)| identity.source.original_index() == Some(recipe.actor))
        .context("shard pool actor is absent")?;
    let (points, ..) = actors
        .get(actor)
        .context("shard pool actor has no model points")?;
    let frames = points
        .fixed
        .as_ref()
        .context("shard pool actor points are unpublished")?;
    let shards = pose(geometry, frames)?;
    // The posed joints are those that the actor's model points cover.
    let surfaces: Vec<_> = geometry
        .joints
        .iter()
        .take(frames.len().saturating_sub(1))
        .flatten()
        .map(|face| (face.surface.clone(), face.count))
        .collect();
    let textured = surfaces
        .iter()
        .any(|(surface, _)| matches!(surface, JointSurface::Textured { .. }));
    let mut shards = shards;
    let image = match (&recipe.texture, textured) {
        (Some(asset), true) => {
            let texture = bindings
                .textures
                .get(asset)
                .context("shard pool texture is absent")?;
            Some((texture.image.clone(), texture.size))
        }
        (None, true) => bail!("shard pool textured faces require a texture"),
        (_, false) => None,
    };
    recipe.path.start(&mut shards, random)?;
    let offset = recipe.path.update(&mut shards, 0)?;
    Ok(PreparedOperation::Shards(ShardBirth {
        shards,
        offset,
        surfaces,
        path: recipe.path,
        ticks: recipe.ticks,
        mix: recipe.mix,
        image,
        live: matches!(recipe.pose, ShardPose::Live).then(|| (actor, geometry.clone())),
    }))
}
