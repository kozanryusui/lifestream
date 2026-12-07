//! Prepares actor program arenas and motion banks for scene-owned playback.
//!
//! Preparation converts poses into Bevy coordinates and preserves motion slot
//! identities. Unsupported records retain diagnostics until selected. Registration
//! owns handles until scene teardown; body and weapon selections share a clock.

use super::{
    limit_banks::LimitBank,
    motion::{self, ActorMotion},
};

use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::{ActorScripts, MotionBank, MotionPayload};
use std::sync::Arc;

/// Retains animation inputs before accepted scene registration.
pub(super) struct PreparedAnimation {
    /// Motion outcomes in package slot order, including appended weapon tracks.
    pub(super) motions: Vec<Result<ActorMotion, String>>,
    /// Descriptor-owned count separating body slots from appended weapon slots.
    pub(super) body_count: usize,
    /// Initial body slot checked during preparation.
    pub(super) initial: usize,
    /// Actor-owned instruction arena; absence means the package has no program.
    pub(super) program: Option<Arc<ActorScripts>>,
    /// Limit motion banks loaded for party packages; empty for other packages.
    pub(super) limits: Vec<LimitBank<ActorMotion>>,
}

/// Owns registered motion banks and actor programs for a model package.
pub(crate) struct AnimationAssets {
    /// Motion outcomes in package slot order, authoritative until teardown.
    pub(crate) motions: Vec<Result<Handle<ActorMotion>, String>>,
    /// Descriptor-owned body slot count, excluding appended weapon tracks.
    pub(crate) body_count: usize,
    /// Initial body slot supplied by development or formation preparation.
    pub(crate) initial: usize,
    /// Actor-owned instruction arena, authoritative until model replacement.
    pub(crate) program: Option<Arc<ActorScripts>>,
    /// Limit motion banks by effect identity, owned throughout the scene.
    pub(crate) limits: Vec<LimitBank<Handle<ActorMotion>>>,
}

/// Converts body and appended weapon poses while retaining unsupported slots.
///
/// Body slots use the descriptor skeleton. Appended tracks use an implicit root.
/// The initial body slot must decode before the scene can accept the package.
pub(super) fn prepare(
    bank: MotionBank,
    body_count: usize,
    joints: usize,
    initial: usize,
    program: Option<ActorScripts>,
) -> Result<PreparedAnimation> {
    ensure!(
        body_count <= bank.records.len(),
        "body motion count exceeds the bank"
    );
    ensure!(
        initial < body_count,
        "initial body motion exceeds the descriptor count"
    );
    let motions: Vec<_> = bank
        .records
        .iter()
        .enumerate()
        .map(|(slot, source)| {
            match motion::prepare(source, if slot < body_count { joints } else { 0 }) {
                Ok(motion) => Ok(motion),
                // A four-byte record whose pose leaves the bank has no defined pose
                // (enemy 307, motions 47 and 48); an empty clip holds the current pose.
                Err(_) if matches!(source.payload, MotionPayload::Short { .. }) => {
                    Ok(ActorMotion { frames: Vec::new() })
                }
                Err(error) => Err(format!("motion slot {slot}: {error:#}")),
            }
        })
        .collect();
    motions
        .get(initial)
        .context("initial motion is absent")?
        .as_ref()
        .map_err(|reason| anyhow!("{reason}"))?;
    Ok(PreparedAnimation {
        motions,
        body_count,
        initial,
        program: program.map(Arc::new),
        limits: Vec::new(),
    })
}

/// Registers supported poses and preserves per-slot selection diagnostics.
pub(super) fn register(
    prepared: PreparedAnimation,
    motions: &mut Assets<ActorMotion>,
) -> AnimationAssets {
    AnimationAssets {
        motions: prepared
            .motions
            .into_iter()
            .map(|outcome| outcome.map(|motion| motions.add(motion)))
            .collect(),
        body_count: prepared.body_count,
        initial: prepared.initial,
        program: prepared.program,
        limits: prepared
            .limits
            .into_iter()
            .map(|bank| LimitBank {
                effect: bank.effect,
                records: bank
                    .records
                    .into_iter()
                    .map(|outcome| outcome.map(|motion| motions.add(motion)))
                    .collect(),
            })
            .collect(),
    }
}
