//! Loads indexed script assets when actor requests reach the effect runtime.
//!
//! The battle root owns the cache. IO workers decode script sources; polling in
//! [`bevy::prelude::Update`] constructs Bevy handles. Fixed startup consumes ready entries.
//! Failed loads remain failed for this scene so repeated requests release their holds.

use super::IndexedCatalog;
use crate::{
    actor::ActorMotion,
    effect::{
        asset::script::EffectAssets,
        runtime::invocation::Effect,
        schema::{EffectDefinition, EffectScript},
    },
    state::{BattleSceneRoot, BattleSession},
};
use lifestream_app::vfs::VFS;
use lifestream_render::model::ModelMaterial;

use anyhow::{bail, Result};
use bevy::{
    prelude::*,
    tasks::{futures_lite::future, IoTaskPool, Task},
};
use std::{
    collections::BTreeMap,
    sync::Arc,
    time::{Duration, Instant},
};

/// Bounds an IO request's continuation hold in elapsed wall-clock seconds.
const LOAD_DEADLINE: Duration = Duration::from_secs(30);

/// Retains an effect's loading state for the current battle.
pub(crate) enum AssetState {
    /// Waits for file decoding without blocking presentation.
    Loading {
        /// IO-pool task canceled when this cache entry leaves the scene.
        task: Task<Result<(Arc<EffectDefinition>, EffectAssets)>>,
        /// Wall-clock start used to release requests if loading stalls.
        started: Instant,
    },
    /// Retains executable entries and constructed asset handles.
    Ready(
        /// Scene-owned definition and runtime bindings.
        Effect,
    ),
    /// Retains a diagnostic for subsequent requests in this scene.
    Failed(
        /// Loader-owned error description.
        String,
    ),
}

impl IndexedCatalog {
    /// Starts decoding on first request and reports the cache's current state.
    pub(super) fn request(
        &mut self,
        script: &'static EffectScript,
        vfs: &VFS,
    ) -> Result<Option<&Effect>> {
        let state = self.entries.entry(script.name).or_insert_with(|| {
            let vfs = vfs.clone();
            AssetState::Loading {
                task: IoTaskPool::get().spawn(async move {
                    let definition = Arc::new(EffectDefinition::load(script)?);
                    let assets = EffectAssets::load(&vfs, script.assets)?;
                    Ok((definition, assets))
                }),
                started: Instant::now(),
            }
        });
        match state {
            AssetState::Loading { .. } => Ok(None),
            AssetState::Ready(entry) => Ok(Some(entry)),
            AssetState::Failed(description) => bail!("effect {}: {description}", script.name),
        }
    }
}

/// Installs an empty asset cache after battle root creation in [`Last`].
pub(crate) fn register(
    mut commands: Commands,
    session: Option<Res<BattleSession>>,
    roots: Query<Entity, (With<BattleSceneRoot>, Without<IndexedCatalog>)>,
) {
    if session.is_some() {
        for root in &roots {
            commands.entity(root).insert(IndexedCatalog {
                entries: BTreeMap::new(),
            });
        }
    }
}

/// Finishes scene asset loads in [`Update`] even while action playback is paused.
///
/// Polling owns handle construction and deadlines independently of pending requests.
/// Scene teardown drops the tasks; completed entries remain cached for later casts.
pub(crate) fn poll(
    mut catalogs: Query<&mut IndexedCatalog>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
    mut motions: ResMut<Assets<ActorMotion>>,
) {
    for mut catalog in &mut catalogs {
        for state in catalog.entries.values_mut() {
            let AssetState::Loading { task, started } = state else {
                continue;
            };
            if let Some(result) = future::block_on(future::poll_once(task)) {
                *state = match result.and_then(|(definition, assets)| {
                    let bindings =
                        assets.register(&mut images, &mut meshes, &mut materials, &mut motions)?;
                    Effect::new(definition, bindings)
                }) {
                    Ok(entry) => AssetState::Ready(entry),
                    Err(error) => AssetState::Failed(format!("{error:#}")),
                };
            } else if started.elapsed() >= LOAD_DEADLINE {
                *state = AssetState::Failed("effect asset loading exceeded 30 seconds".to_owned());
            }
        }
    }
}
