//! Registers actor assets and binds their source-ordered motion joints.
//!
//! Construction runs after arena registration and binds scene actor identities
//! to their home poses. Model assets are registered per package; instances share
//! geometry and motion handles and own their visible materials. Skeleton entities
//! remain beneath the accepted scene root. A formation transition appends the
//! actors of the following formation to the registered models and the roster.

use super::{
    appearance::{
        status::{StatusScale, StatusTint},
        ActorDisplay, ActorMotionOffset, ActorTint,
    },
    assets::{self, ActorModels, ModelAssets, WeaponAssets},
    instance,
    motion::{ActorMotion, MotionClock, MotionTick},
    placement::{ActorHome, ActorRole, ApproachFacing, KeepsFacing},
    points::ModelPoints,
    prepare::{ActorInstance, PreparedActors},
    program::{AnimationBinding, WaitPreset},
    replace::ModelForms,
    substream, weapon,
};
use crate::{
    combatant::{ActorIdentity, ActorSource, BattleRoster},
    presentation::TransformSamples,
};
use lifestream_render::model::ModelMaterial;

use bevy::prelude::*;
use log::warn;
use std::collections::BTreeMap;

/// Registers prepared actor assets beneath scene root `scene` during scene construction in [`Last`].
pub(crate) fn spawn(
    In((scene, mut prepared)): In<(Entity, PreparedActors)>,
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
    mut motions: ResMut<Assets<ActorMotion>>,
) {
    let models: Vec<_> = prepared
        .models
        .drain(..)
        .map(|model| {
            assets::register(
                model,
                &mut images,
                &mut meshes,
                &mut materials,
                &mut motions,
            )
        })
        .collect();
    let mut weapons = Vec::new();
    for prepared in prepared.weapons.drain(..) {
        match assets::register_weapon(prepared, &models, &mut meshes, &mut materials) {
            Ok(weapon) => weapons.push(weapon),
            Err(error) => {
                warn!("Weapon registration failed: {error:#}");
                return;
            }
        }
    }
    let mut roster = BattleRoster {
        actors: BTreeMap::new(),
    };
    for instance in prepared.actors.drain(..) {
        let id = instance.id;
        if let Some(placement) = place(
            &mut commands,
            scene,
            instance,
            &models,
            &weapons,
            &motions,
            &mut materials,
        ) {
            roster.actors.insert(id, placement);
        }
    }
    commands.entity(scene).insert((
        ActorModels {
            models,
            weapons,
            frog: prepared.frog,
        },
        roster,
        MotionTick::default(),
        WaitPreset::default(),
    ));
}

/// Registers the actors of a following formation and spawns them beneath `scene`.
///
/// The formation transition calls this after it removes the preceding enemies.
/// New models append to `models`, so the model indices of present actors stay
/// valid. Identities continue after the largest identity in `roster`, so they
/// never repeat an earlier actor. New weapons append to the weapon assets in the
/// same way; an actor whose weapon fails to register displays without it.
/// Returns the new placements with their sources in preparation order; their
/// combat components follow separately.
pub(crate) fn append(
    commands: &mut Commands,
    scene: Entity,
    mut prepared: PreparedActors,
    models: &mut ActorModels,
    roster: &mut BattleRoster,
    images: &mut Assets<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
    motions: &mut Assets<ActorMotion>,
) -> Vec<(Entity, ActorSource)> {
    let model_base = models.models.len();
    let id_base = roster
        .actors
        .keys()
        .next_back()
        .map_or(0, |id| id.value.saturating_add(1));
    for model in prepared.models.drain(..) {
        models
            .models
            .push(assets::register(model, images, meshes, materials, motions));
    }
    // Prepared weapon indices map to registered indices; failed weapons map to `None`.
    let mut weapon_indices = Vec::new();
    for mut weapon in prepared.weapons.drain(..) {
        weapon.model = weapon.model.saturating_add(model_base);
        match assets::register_weapon(weapon, &models.models, meshes, materials) {
            Ok(weapon) => {
                weapon_indices.push(Some(models.weapons.len()));
                models.weapons.push(weapon);
            }
            Err(error) => {
                warn!("Weapon registration failed: {error:#}");
                weapon_indices.push(None);
            }
        }
    }
    let mut placements = Vec::new();
    for mut instance in prepared.actors.drain(..) {
        instance.id.value = instance.id.value.saturating_add(id_base);
        instance.model = instance.model.saturating_add(model_base);
        for form in &mut instance.replacements {
            *form = form.saturating_add(model_base);
        }
        instance.weapon = instance
            .weapon
            .and_then(|index| weapon_indices.get(index).cloned().flatten());
        let id = instance.id;
        let source = instance.source.clone();
        if let Some(placement) = place(
            commands,
            scene,
            instance,
            &models.models,
            &models.weapons,
            &*motions,
            materials,
        ) {
            roster.actors.insert(id, placement);
            placements.push((placement, source));
        }
    }
    placements
}

/// Spawns an actor placement with its skeleton beneath `scene` and returns the placement.
///
/// `models` and `weapons` hold the registered assets that the instance indices
/// select. A missing model or a failed skeleton returns `None` and logs a warning.
fn place(
    commands: &mut Commands,
    scene: Entity,
    instance: ActorInstance,
    models: &[ModelAssets],
    weapons: &[WeaponAssets],
    motions: &Assets<ActorMotion>,
    materials: &mut Assets<ModelMaterial>,
) -> Option<Entity> {
    let Some(actor) = models.get(instance.model) else {
        warn!("Prepared actor has a missing model {}", instance.model);
        return None;
    };
    let role = match &instance.source {
        ActorSource::Party { .. } => ActorRole::Party,
        ActorSource::Enemy { .. } => ActorRole::Enemy,
        ActorSource::Preview => actor.role,
    };
    let placement = commands
        .spawn((
            instance.home,
            // The actor stays hidden until display publication shows it on the
            // first battle frame, after its first pose sample.
            Visibility::Hidden,
            ChildOf(scene),
            role,
            ApproachFacing::default(),
            ActorHome {
                position: instance.home.translation,
                facing: instance.base_facing,
            },
            ActorIdentity {
                id: instance.id,
                source: instance.source,
            },
            TransformSamples {
                previous: instance.home,
                current: instance.home,
            },
            ModelPoints::default(),
            ActorTint::default(),
            StatusTint::default(),
            StatusScale::default(),
            ActorMotionOffset::default(),
            ActorDisplay {
                eligible: instance.eligible,
                suppressed: !instance.visible,
            },
        ))
        .id();
    if let Some(metadata) = &actor.metadata {
        commands.entity(placement).insert((
            metadata.camera.clone(),
            metadata.shadow,
            metadata.attachments.clone(),
            metadata.extent,
            metadata.markers,
            metadata.appearance.clone(),
        ));
        if metadata.keeps_facing {
            commands.entity(placement).insert(KeepsFacing);
        }
    }
    let model = match instance::spawn(
        commands,
        placement,
        actor,
        motions,
        materials,
        MotionClock::Loop,
    ) {
        Ok(model) => model,
        Err(error) => {
            warn!("Actor construction failed: {error:#}");
            commands.entity(placement).despawn();
            return None;
        }
    };
    let player = model.player;
    let mut bindings = model.bindings;
    let mut visible_materials = model.materials;
    if let Some(selected) = instance.weapon.and_then(|index| weapons.get(index)) {
        let weapon_slot = actor
            .animation
            .initial
            .checked_add(actor.role.weapon_track_offset());
        let Some(track) = weapon_slot
            .and_then(|slot| actor.animation.motions.get(slot))
            .and_then(|outcome| outcome.as_ref().ok())
        else {
            warn!("Prepared initial weapon motion is unavailable");
            return Some(placement);
        };
        bindings.weapon = weapon::spawn(
            commands,
            placement,
            player,
            selected,
            track,
            motions,
            materials,
            &mut visible_materials,
        );
    }
    commands.entity(placement).insert((
        bindings,
        visible_materials,
        AnimationBinding {
            model: instance.model,
            player,
            generation: 0,
        },
    ));
    if let Some(scripts) = &actor.animation.program {
        match substream::startup(scripts) {
            Ok(Some(substream)) => {
                commands.entity(placement).insert(substream);
            }
            Ok(None) => {}
            Err(error) => warn!("Idle render substream is invalid: {error:#}"),
        }
    }
    // Every actor can change model through Frog; only some party actors have forms.
    commands.entity(placement).insert(ModelForms {
        original: instance.model,
        weapon: instance.weapon,
        forms: instance.replacements,
        selected: 0x0a,
    });
    Some(placement)
}
