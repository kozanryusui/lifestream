//! Checks scene asset ownership and publishes model-point diagnostics.
//!
//! Offscreen inspection calls this after capture, when fixed and presented
//! transforms are available. Endpoint comparisons use Bevy battle world units.
//! They run only when presentation reaches the latest battle frame sample. On
//! the first fixed tick of a battle frame, fixed fraction 1.0 presents halfway
//! between the two latest 15 Hz samples, so moving poses legitimately differ.

use super::animation;
use crate::{
    actor::{
        self,
        placement::{link::TransformLink, ActorRole},
    },
    arena::carry::StageCarriers,
    clock::BattleTime,
    combatant::{party::PartyMember, ActorIdentity, ActorSource, BattleRoster},
    presentation::TransformSamples,
    shadow::{ActorShadow, ShadowShape},
};

use anyhow::{anyhow, bail, ensure, Context as ContextExt, Result};
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use std::collections::HashSet;

/// Prints each actor's transform and visibility after capture.
pub(super) fn report_poses(world: &mut World) {
    for (identity, transform, visibility) in world
        .query::<(&ActorIdentity, &Transform, &Visibility)>()
        .iter(world)
    {
        println!(
            "actor pose: id={} translation={:?} rotation={:?} scale={:?} visibility={visibility:?}",
            identity.id.value, transform.translation, transform.rotation, transform.scale
        );
    }
}

/// Checks material isolation and prints model points for the captured pose.
pub(super) fn report(world: &mut World) -> Result<()> {
    animation::report(world)?;
    let endpoint = world
        .run_system_once(|time: BattleTime| time.overstep_fraction() == 1.0)
        .map_err(|error| anyhow!("battle frame fraction: {error:?}"))?;
    let mut catalogs = world.query::<(&actor::ActorModels, &BattleRoster)>();
    let (catalog, roster) = catalogs.single(world).context("actor catalog")?;
    println!(
        "{} actors, {} model packages, {} weapon members",
        roster.actors.len(),
        catalog.models.len(),
        catalog.weapons.len()
    );
    let mut party = world.query::<(&ActorIdentity, &PartyMember)>();
    for (identity, member) in party.iter(world) {
        let ActorSource::Party { character, .. } = &identity.source else {
            bail!("party snapshot has no party identity");
        };
        ensure!(
            character == &member.initial.identity,
            "party snapshot identity differs from roster"
        );
        println!(
            "actor {} loadout: record {:?}, level {}, HP {}/{}, MP {}/{}, row {:?}, weapon {:?}",
            identity.id.value,
            member.initial.character_id,
            member.initial.level,
            member.initial.hp_current,
            member.initial.hp_max,
            member.initial.mp_current,
            member.initial.mp_max,
            member.initial.row,
            member
                .initial
                .weapon
                .weapon_model
                .as_ref()
                .map(|model| (model.body_variant, model.mesh))
        );
    }
    let mut roots = world.query::<&StageCarriers>();
    let tracks = roots
        .iter(world)
        .next()
        .map(|carriers| (carriers.party, carriers.enemy));
    // Presented shadow poses at the battle frame endpoint equal the fixed poses composed
    // with the current sample of their carrier track. Model points include the track.
    let carrier = |world: &World, actor: Entity| -> GlobalTransform {
        let track = match (tracks.as_ref(), world.get::<ActorRole>(actor)) {
            (Some((party, _)), Some(ActorRole::Party)) => Some(*party),
            (Some((_, enemy)), Some(ActorRole::Enemy)) => Some(*enemy),
            _ => None,
        };
        track
            .and_then(|track| world.get::<TransformSamples>(track))
            .map(|samples| GlobalTransform::from(samples.current))
            .unwrap_or_default()
    };
    let mut material_ids = HashSet::new();
    let mut models = world.query::<(
        &ActorIdentity,
        &actor::assets::ActorMaterials,
        &actor::ModelPoints,
    )>();
    for (identity, materials, points) in models.iter(world) {
        for material in &materials.parts {
            ensure!(
                material_ids.insert(material.id()),
                "actors share mutable material"
            );
        }
        let source = match &identity.source {
            ActorSource::Preview => "preview".to_owned(),
            ActorSource::Party { slot, character } => {
                format!("{character:?}, party slot {}", slot.index())
            }
            ActorSource::Enemy { slot, enemy } => {
                format!("enemy {enemy}, formation slot {slot}")
            }
        };
        println!("actor {}: {source}", identity.id.value);
        let fixed = points
            .fixed
            .as_ref()
            .context("fixed model points unavailable")?;
        let presented = points
            .presented
            .as_ref()
            .context("presented model points unavailable")?;
        ensure!(
            fixed.len() == presented.len(),
            "model point count differs between clocks"
        );
        ensure!(
            points.weapon_fixed.is_some() == points.weapon_presented.is_some(),
            "weapon point availability differs between clocks"
        );
        if let (Some(fixed), Some(presented)) = (&points.weapon_fixed, &points.weapon_presented) {
            println!(
                "weapon: fixed {:?}, presented {:?}",
                fixed.translation(),
                presented.translation()
            );
            if endpoint {
                ensure!(
                    fixed.to_matrix().abs_diff_eq(presented.to_matrix(), 0.0001),
                    "weapon fixed and presented endpoint differ"
                );
            }
        }
        for (index, (fixed, presented)) in fixed.iter().zip(presented).enumerate() {
            println!(
                "point {index}: fixed {:?}, presented {:?}",
                fixed.translation(),
                presented.translation()
            );
            if endpoint {
                ensure!(
                    fixed.to_matrix().abs_diff_eq(presented.to_matrix(), 0.0001),
                    "point {index}: fixed and presented endpoint differ"
                );
            }
        }
    }
    let mut links = world.query::<(&ActorIdentity, &TransformLink, &TransformSamples)>();
    for (identity, link, samples) in links.iter(world) {
        let owner = world
            .get::<ActorIdentity>(link.owner)
            .context("linked owner is missing")?;
        println!(
            "placement link: actor={} owner={} point={} position={:?}",
            identity.id.value, owner.id.value, link.point, samples.current.translation
        );
        if let Some(point) = world
            .get::<actor::ModelPoints>(link.owner)
            .and_then(|points| points.fixed.as_ref())
            .and_then(|points| points.get(link.point))
        {
            ensure!(
                samples
                    .current
                    .translation
                    .abs_diff_eq(point.translation(), 0.0001),
                "linked actor differs from its owner point"
            );
        }
    }
    let mut shapes = world.query::<&ShadowShape>();
    let shape_count = shapes.iter(world).count();
    let mut shadows = world.query::<(&ActorShadow, &TransformSamples, &GlobalTransform)>();
    ensure!(
        shadows.iter(world).count() == shape_count,
        "shadow binding count differs from actor shapes"
    );
    for (shadow, samples, presented) in shadows.iter(world) {
        let identity = world
            .get::<ActorIdentity>(shadow.actor)
            .context("shadow actor is missing")?;
        ensure!(
            samples.current.to_matrix().is_finite(),
            "shadow pose is not finite"
        );
        let shape = world
            .get::<ShadowShape>(shadow.actor)
            .context("shadow actor has no shape")?;
        println!(
            "actor {} shadow: scale {:?}, position {:?}",
            identity.id.value,
            shape.scale,
            presented.translation()
        );
        if endpoint {
            ensure!(
                carrier(world, shadow.actor)
                    .mul_transform(samples.current)
                    .to_matrix()
                    .abs_diff_eq(presented.to_matrix(), 0.0001),
                "shadow endpoint differs between clocks"
            );
        }
    }
    Ok(())
}
