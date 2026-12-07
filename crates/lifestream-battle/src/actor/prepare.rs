//! Joins actor setups to model assets before battle scene acceptance.
//!
//! Preparation loads each requested package once. Instances retain their source
//! identity, home and visibility while referencing package assets by checked
//! indices. Registration consumes this resource after lifecycle accepts the scene.

use super::{
    model::{self, ActorModel},
    weapon::{self, PreparedWeapon},
};
use crate::{
    catalog::ActorSetup,
    combatant::{ActorId, ActorSource},
};
use lifestream_app::vfs::VFS;

use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use log::warn;
use std::collections::BTreeMap;

/// Holds model assets and actor instances awaiting scene registration.
pub(crate) struct PreparedActors {
    /// Package assets in preparation order, owned until registration.
    pub models: Vec<ActorModel>,
    /// Actor instances with checked model references and scene-assigned identities.
    pub actors: Vec<ActorInstance>,
    /// Selected weapon assets deduplicated by body package and mesh index.
    pub weapons: Vec<PreparedWeapon>,
    /// Model index of the Frog package; absent when it fails to load.
    pub frog: Option<usize>,
}

/// Package number of the Frog model (`FROG.DAT`), which frogged actors display.
const FROG_PACKAGE: u16 = 460;

/// Supplies a scene actor's identity, placement and model binding.
pub(crate) struct ActorInstance {
    /// Scene-assigned identity, stable until the actor is retired.
    pub id: ActorId,
    /// Formation or development origin preserved by the roster.
    pub source: ActorSource,
    /// Zero-based model index checked against the prepared asset list.
    pub model: usize,
    /// Checked weapon asset index; absence displays the body alone.
    pub weapon: Option<usize>,
    /// Checked model indices that a model replacement can select, in selector order.
    pub replacements: Vec<usize>,
    /// Home pose in Bevy battle world units.
    pub home: Transform,
    /// Formation-owned base facing around Bevy Y before startup display adjustments.
    pub base_facing: Quat,
    /// Startup visibility supplied by the formation.
    pub visible: bool,
    /// Startup display eligibility supplied by the formation; a revival restores it.
    pub eligible: bool,
}

/// Loads distinct packages, binds their instances to the selected base motion and adds Frog.
pub(crate) fn prepare(vfs: &VFS, setups: &[ActorSetup], slot: u16) -> Result<PreparedActors> {
    let mut prepared = prepare_models(vfs, setups, slot)?;
    // A missing Frog model leaves frogged actors in their own model.
    prepared.frog = match prepared
        .actors
        .iter()
        .zip(setups)
        .find_map(|(actor, setup)| (setup.model == FROG_PACKAGE).then_some(actor.model))
    {
        Some(index) => Some(index),
        None => match model::prepare(vfs, FROG_PACKAGE, slot, &[]) {
            Ok(model) => {
                prepared.models.push(model);
                Some(prepared.models.len() - 1)
            }
            Err(failure) => {
                warn!("Frog model is unavailable: {failure:#}");
                None
            }
        },
    };
    Ok(prepared)
}

/// Loads distinct packages and binds their instances to the selected base motion.
///
/// The result has no Frog model; a scene that has a Frog model keeps it.
pub(crate) fn prepare_models(
    vfs: &VFS,
    setups: &[ActorSetup],
    slot: u16,
) -> Result<PreparedActors> {
    let mut models = Vec::new();
    let mut actors = Vec::new();
    let mut packages = BTreeMap::new();
    let mut weapons = Vec::new();
    let mut weapon_members = BTreeMap::new();
    for (index, setup) in setups.iter().enumerate() {
        let model = if let Some(index) = packages.get(&setup.model) {
            *index
        } else {
            let index = models.len();
            models.push(
                model::prepare(vfs, setup.model, slot, &setup.limit_effects)
                    .with_context(|| format!("actor package {}, motion {slot}", setup.model))?,
            );
            packages.insert(setup.model, index);
            index
        };
        let body = models.get(model).context("missing prepared body model")?;
        let metadata = body.metadata.as_ref();
        let draws_weapon = metadata.is_some_and(|metadata| metadata.draws_weapon);
        let weapon = if let Some(member) = setup.weapon.filter(|_| draws_weapon) {
            let key = (model, member);
            if let Some(index) = weapon_members.get(&key) {
                *index
            } else {
                let hp_color =
                    member == 15 && metadata.is_some_and(|metadata| metadata.hp_weapon_color);
                let prepared = weapon::prepare(vfs, setup.model, member, model, hp_color)?;
                let index = if let Some(prepared) = prepared {
                    let body_motion = body
                        .animation
                        .motions
                        .get(body.animation.initial)
                        .context("initial body motion is absent")?
                        .as_ref()
                        .map_err(|reason| anyhow!("{reason}"))?;
                    // Weapon tracks follow the role's body slots and share their frame clock.
                    let weapon_slot = body
                        .animation
                        .initial
                        .checked_add(body.role.weapon_track_offset())
                        .context("weapon motion slot overflow")?;
                    let weapon_motion = body
                        .animation
                        .motions
                        .get(weapon_slot)
                        .context("initial weapon motion is absent")?
                        .as_ref()
                        .map_err(|reason| anyhow!("{reason}"))?;
                    ensure!(
                        body_motion.frames.len() == weapon_motion.frames.len(),
                        "body and weapon frame counts differ"
                    );
                    let index = weapons.len();
                    weapons.push(prepared);
                    Some(index)
                } else {
                    None
                };
                weapon_members.insert(key, index);
                index
            }
        } else {
            None
        };
        let mut replacements = Vec::new();
        for package in &setup.replacements {
            replacements.push(if let Some(index) = packages.get(package) {
                *index
            } else {
                let index = models.len();
                models.push(
                    model::prepare(vfs, *package, slot, &[])
                        .with_context(|| format!("replacement package {package}"))?,
                );
                packages.insert(*package, index);
                index
            });
        }
        actors.push(ActorInstance {
            id: ActorId {
                value: u16::try_from(index)?,
            },
            source: setup.source.clone(),
            model,
            weapon,
            replacements,
            home: setup.home,
            base_facing: setup.base_facing,
            visible: setup.visible,
            eligible: setup.eligible,
        });
    }
    Ok(PreparedActors {
        models,
        actors,
        weapons,
        frog: None,
    })
}

/// Prepares a caller-selected model at the battle origin for development inspection.
pub(crate) fn preview(
    vfs: &VFS,
    model: u16,
    slot: u16,
    weapon: Option<u8>,
) -> Result<PreparedActors> {
    prepare(
        vfs,
        &[ActorSetup {
            source: ActorSource::Preview,
            model,
            weapon,
            home: Transform::default(),
            base_facing: Quat::IDENTITY,
            visible: true,
            eligible: true,
            limit_effects: Vec::new(),
            replacements: Vec::new(),
        }],
        slot,
    )
}
