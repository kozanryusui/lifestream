//! Binds resolved action occurrences to indexed definition recipients.
//!
//! Fixed startup reads immutable results, scene roster identities and published
//! actor placements. Binding retains distinct actor slots and the occurrences of
//! the primary groups or of a reflected group in resolution order. Transfer
//! presentation owns its later result groups.
//!
//! The invocation position is the target-mask center: the midpoint of the
//! distinct target actors' native placement X and Z ranges, each truncated
//! toward zero, at native Y 0. Effect setups of every family compute this
//! center from the selected target mask; effects that need another point
//! sample actor points or frames instead.

use crate::{
    action::result::VisualGroupKind,
    actor::ModelPoints,
    catalog::BATTLE_SCALE,
    combatant::BattleRoster,
    effect::{
        runtime::{binding::ResultBindings, invocation::EffectPlacement},
        sprite::Billboard,
    },
    presentation::action::ActionPlayback,
};

use anyhow::{anyhow, bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;

/// Retains occurrence identities and their corresponding invocation placement.
pub(super) struct BoundRecipients {
    /// Startup-captured world center, actor identities and visual seed.
    pub placement: EffectPlacement,
    /// Action-owned source generation and immutable result occurrence identities.
    pub results: ResultBindings,
}

/// Binds a group's occurrences and distinct sound contributors after fixed publication.
///
/// `living` lists the living targets in ascending identity order for effects that address every live actor.
/// Group zero binds every primary group with the acting actor as source origin.
/// Other indices must select a [`VisualGroupKind::Reflected`] group, whose
/// reflecting actor becomes the source origin.
pub(super) fn bind(
    playback: &ActionPlayback,
    roster: &BattleRoster,
    points: &Query<&ModelPoints>,
    seed: u64,
    group: usize,
    living: Vec<Entity>,
) -> Result<BoundRecipients> {
    let outcome = playback
        .resolved
        .outcome
        .as_ref()
        .map_err(|failure| anyhow!("{failure}"))?;
    let mut actors = Vec::new();
    let mut recipients = Vec::new();
    let mut results = Vec::new();
    let origin = if group == 0 {
        playback.source.actor
    } else {
        let Some(VisualGroupKind::Reflected { source }) =
            outcome.groups.get(group).map(|group| &group.kind)
        else {
            bail!("effect group {group} is not a reflected group");
        };
        *roster
            .actors
            .get(source)
            .context("effect reflecting actor is absent")?
    };
    for group in outcome
        .groups
        .iter()
        .enumerate()
        .filter(|(index, candidate)| match &candidate.kind {
            VisualGroupKind::Primary => group == 0,
            _ => *index == group,
        })
        .map(|(_, group)| group)
    {
        for hit in &group.hits {
            let entity = *roster
                .actors
                .get(&hit.target)
                .context("effect result target is absent")?;
            if !actors.contains(&entity) {
                actors.push(entity);
            }
            recipients.push(entity);
            results.push(hit.id.clone());
        }
    }
    ensure!(
        !recipients.is_empty() && actors.len() <= 10,
        "indexed effect requires occurrences from 1..=10 actors"
    );
    let mut range: Option<(IVec2, IVec2)> = None;
    for actor in &actors {
        let placement = points
            .get(*actor)
            .context("effect target model points are absent")?
            .placement_fixed
            .as_ref()
            .context("effect target placement is absent")?
            .translation();
        ensure!(
            placement.is_finite() && placement.abs().max_element() < 32768.0 * BATTLE_SCALE,
            "effect target placement is outside the native range"
        );
        // Bevy (x, z) is native (x, -z) at the battle scale.
        let native = IVec2::new(
            (placement.x / BATTLE_SCALE).round() as i32,
            (-placement.z / BATTLE_SCALE).round() as i32,
        );
        range = Some(range.map_or((native, native), |(low, high)| {
            (low.min(native), high.max(native))
        }));
    }
    // Integer division truncates toward zero as the original's signed midpoint does.
    let center = range.map_or(IVec2::ZERO, |(low, high)| (low + high) / 2);
    let center = Vec3::new(center.x as f32, 0.0, -center.y as f32) * BATTLE_SCALE;
    Ok(BoundRecipients {
        placement: EffectPlacement {
            captured: Billboard {
                anchor: center,
                offset: Vec3::ZERO,
                radial: 0.0,
                roll: 0.0,
                scale: Vec2::ONE,
            },
            actors,
            seed,
        },
        results: ResultBindings {
            origin,
            source: playback.source,
            results,
            recipients,
            living,
        },
    })
}
