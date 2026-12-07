//! Captures combat actors for effect-owned placement and visibility tracks.
//!
//! Batch preparation resolves definition slots or action recipients, then expands
//! matching enemy positions when requested. It publishes unique birth poses in
//! formation identity order and leaves result bindings unchanged.

use super::anchors::{ActorPoints, AnchorSampler};
use crate::{
    actor::staging::pose::StagedBirth,
    combatant::{ActorIdentity, ActorSource},
    effect::{
        recipe::{ActorGroup, StageCoincident, StageSelection},
        runtime::binding::EffectResults,
    },
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use std::{
    array,
    collections::{BTreeMap, BTreeSet},
};

/// Reports whether a combat actor belongs to a formation group.
fn in_group(group: &ActorGroup, source: &ActorSource) -> bool {
    matches!(
        (group, source),
        (
            ActorGroup::Party | ActorGroup::All,
            ActorSource::Party { .. }
        ) | (
            ActorGroup::Enemies | ActorGroup::All,
            ActorSource::Enemy { .. }
        )
    )
}

/// Returns the action's result recipients.
fn recipients(results: Option<&EffectResults>) -> Result<&[Entity]> {
    Ok(&results
        .context("actor staging recipient bindings are absent")?
        .bindings
        .recipients)
}

/// Captures selected birth poses after fixed actor publication and before staging submission.
///
/// `coincident` adds every enemy whose birth X/Z equals a selected enemy's X/Z;
/// [`StageCoincident::Seed`] links each added enemy to the matched enemy's
/// poses. `recipient` is the operation's recipient branch. Births carry their attachment
/// offsets and model-point height bounds.
pub(super) fn resolve(
    selection: &StageSelection,
    coincident: &StageCoincident,
    sampler: &AnchorSampler,
    identities: &Query<(Entity, &ActorIdentity)>,
) -> Result<Vec<StagedBirth>> {
    let recipient = sampler.recipient;
    let placement = sampler.placement;
    let results = sampler.results;
    let actors = sampler.actors;
    let seeds: Vec<Entity> = match selection {
        StageSelection::Group(group) => identities
            .iter()
            .filter(|(_, identity)| in_group(group, &identity.source))
            .map(|(entity, _)| entity)
            .collect(),
        StageSelection::Actors(slots) => slots
            .iter()
            .map(|slot| {
                placement
                    .actors
                    .get(slot.0)
                    .cloned()
                    .context("staged actor slot is absent")
            })
            .collect::<Result<_>>()?,
        StageSelection::Recipients => recipients(results)?.to_vec(),
        StageSelection::Recipient => vec![*recipients(results)?
            .get(recipient.context("actor staging requires a recipient branch")?)
            .context("staged recipient is absent")?],
        StageSelection::Outside(group) => {
            let mut inside: BTreeSet<Entity> = recipients(results)?.iter().cloned().collect();
            if !matches!(coincident, StageCoincident::Exclude) {
                inside.extend(expand(&inside, identities, actors)?.into_keys());
            }
            identities
                .iter()
                .filter(|(entity, identity)| {
                    in_group(group, &identity.source) && !inside.contains(entity)
                })
                .map(|(entity, _)| entity)
                .collect()
        }
        StageSelection::Others(group) => {
            let source = results
                .context("actor staging source bindings are absent")?
                .bindings
                .origin;
            identities
                .iter()
                .filter(|(entity, identity)| in_group(group, &identity.source) && *entity != source)
                .map(|(entity, _)| entity)
                .collect()
        }
        StageSelection::Index(index) => identities
            .iter()
            .filter(|(_, identity)| identity.source.original_index() == Some(*index))
            .map(|(entity, _)| entity)
            .collect(),
        StageSelection::Source => vec![
            results
                .context("actor staging source bindings are absent")?
                .bindings
                .origin,
        ],
    };
    let mut selected = BTreeSet::new();
    for entity in seeds {
        let (_, identity) = identities
            .get(entity)
            .context("staged combat actor identity is absent")?;
        ensure!(
            matches!(
                identity.source,
                ActorSource::Party { .. } | ActorSource::Enemy { .. }
            ),
            "actor staging requires a combat actor"
        );
        let (_, _, _, pose) = actors.get(entity).context("staged actor pose is absent")?;
        ensure!(
            pose.current.translation.is_finite(),
            "staged actor position is non-finite"
        );
        selected.insert(entity);
    }
    // Maps each added coincident enemy to the selected enemy it matched.
    let added = if matches!(
        (selection, coincident),
        (StageSelection::Outside(_), _) | (_, StageCoincident::Exclude)
    ) {
        BTreeMap::new()
    } else {
        expand(&selected, identities, actors)?
    };
    let mut births = selected
        .iter()
        .chain(added.keys())
        .map(|entity| {
            let (_, identity) = identities
                .get(*entity)
                .context("staged actor identity is absent")?;
            let (points, _, attachments, pose) =
                actors.get(*entity).context("staged actor pose is absent")?;
            // Unpublished model points leave the offsets and heights absent; phases
            // that need them fault at evaluation.
            let published = points
                .placement_fixed
                .as_ref()
                .map(GlobalTransform::to_scale_rotation_translation)
                .zip(points.fixed.as_ref());
            // Published offsets turn back into placement axes and then into the
            // birth facing, so active staging does not skew them.
            let offsets: [Option<Vec3>; 16] = array::from_fn(|selector| {
                let ((_, rotation, translation), points) = published.as_ref()?;
                let index = attachments?.selectors.get(selector).cloned().flatten()?;
                let point = points.get(index)?;
                Some(
                    pose.current.rotation
                        * (rotation.inverse() * (point.translation() - *translation)),
                )
            });
            ensure!(
                offsets.iter().flatten().all(|offset| offset.is_finite()),
                "staged actor attachment offset is non-finite"
            );
            let heights = published.as_ref().map(|((_, _, translation), points)| {
                points.iter().fold(
                    Vec2::new(f32::INFINITY, f32::NEG_INFINITY),
                    |heights, point| {
                        let height = point.translation().y - translation.y;
                        Vec2::new(heights.x.min(height), heights.y.max(height))
                    },
                )
            });
            Ok((identity.id.value, *entity, pose.current, offsets, heights))
        })
        .collect::<Result<Vec<_>>>()?;
    births.sort_unstable_by_key(|(id, _, _, _, _)| *id);
    let order: Vec<Entity> = births.iter().map(|(_, entity, _, _, _)| *entity).collect();
    births
        .into_iter()
        .map(|(_, entity, pose, attachments, heights)| {
            let seed = match (coincident, added.get(&entity)) {
                (StageCoincident::Seed, Some(seed)) => Some(
                    order
                        .iter()
                        .position(|entity| entity == seed)
                        .context("staged coincident seed is absent")?,
                ),
                _ => None,
            };
            Ok(StagedBirth {
                entity,
                pose,
                attachments,
                heights,
                seed,
            })
        })
        .collect()
}

/// Maps the enemies at a selected enemy's birth X/Z, outside the selection, to that enemy.
fn expand(
    selected: &BTreeSet<Entity>,
    identities: &Query<(Entity, &ActorIdentity)>,
    actors: &ActorPoints,
) -> Result<BTreeMap<Entity, Entity>> {
    let mut positions = Vec::new();
    for entity in selected {
        let (_, identity) = identities
            .get(*entity)
            .context("staged combat actor identity is absent")?;
        if matches!(identity.source, ActorSource::Enemy { .. }) {
            let (_, _, _, pose) = actors.get(*entity).context("staged actor pose is absent")?;
            positions.push((pose.current.translation.xz(), *entity));
        }
    }
    let mut added = BTreeMap::new();
    for (entity, identity) in identities.iter() {
        if !matches!(identity.source, ActorSource::Enemy { .. }) || selected.contains(&entity) {
            continue;
        }
        let (_, _, _, pose) = actors.get(entity).context("staged enemy pose is absent")?;
        if let Some((_, seed)) = positions
            .iter()
            .find(|(position, _)| *position == pose.current.translation.xz())
        {
            added.insert(entity, *seed);
        }
    }
    Ok(added)
}
