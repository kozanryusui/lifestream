//! Latches root return, visual drainage and audio drainage on effect owners.
//!
//! Fixed execution publishes root return while child visuals retain their own
//! clocks. Visual drainage permits finite audio, resource and battle lock
//! tails; total drainage requires no children. Looping voices are no tails: visual drainage
//! stops them. Callers retain these markers until consumption or scope removal;
//! removing the owner cancels its child hierarchy at either boundary.

use super::invocation::EffectFault;
use crate::{
    effect::lock::BattleLock,
    presentation::sound::{SoundRequest, VoiceMode},
};
use lifestream_media::audio::SoundVoice;

use bevy::prelude::*;

/// Marks an effect root that has returned while its visual owner remains alive.
///
/// The executor inserts this after the final successful operation batch. Callers
/// consume it through the invocation entity returned at startup. It stays
/// authoritative until the caller removes that entity or its parent scope.
#[derive(Component)]
pub(crate) struct EffectReturned;

/// Marks a resource child that retires after its owner's visual tails drain.
///
/// Capture births attach this marker. [`drain`] excludes these children from
/// visual drainage; resource controllers then remove them before total drainage.
#[derive(Component)]
pub(crate) struct EffectResource;

/// Marks a returned or aborted effect owner whose child visuals have retired.
///
/// [`drain`] inserts this after root return or abortion when only audio, resource or battle lock children
/// remain, and despawns the owner's looping sound requests and voices at that point. Removing the owner also cancels those audio tails. The marker stays
/// authoritative until teardown.
#[derive(Component)]
pub(crate) struct EffectVisualsDrained;

/// Marks a returned or aborted effect whose visual and audio children have retired.
///
/// [`drain`] publishes this after child removal. Callers retaining audio tails
/// consume it before removing the owner. It stays authoritative until teardown.
#[derive(Component)]
pub(crate) struct EffectDrained;

/// Latches drainage after effect execution and deferred child commands.
///
/// Run after sequence retirement and invocation execution in [`FixedUpdate`].
/// Child creation and removal must be applied before querying returned owners.
/// Stopped loops leave the hierarchy with the deferred commands, so total
/// drainage follows on a later update.
pub(crate) fn drain(
    mut commands: Commands,
    owners: Query<
        (Entity, Option<&Children>, Option<&EffectVisualsDrained>),
        (
            Or<(With<EffectReturned>, With<EffectFault>)>,
            Without<EffectDrained>,
        ),
    >,
    tails: Query<(
        Option<&SoundRequest>,
        Option<&SoundVoice>,
        Has<EffectResource>,
        Has<BattleLock>,
    )>,
) {
    for (entity, children, visuals) in &owners {
        let mut loops = Vec::new();
        let drained = visuals.is_none()
            && children.is_none_or(|children| {
                children.iter().all(|child| match tails.get(child) {
                    Ok((request, voice, resource, lock)) => {
                        let mode = request
                            .map(|request| &request.mode)
                            .or(voice.map(|voice| &voice.mode));
                        if mode == Some(&VoiceMode::Loop) {
                            loops.push(child);
                        }
                        mode.is_some() || resource || lock
                    }
                    Err(_) => false,
                })
            });
        if drained {
            for child in loops {
                commands.entity(child).despawn();
            }
            commands.entity(entity).insert(EffectVisualsDrained);
        }
        if children.is_none_or(|children| children.is_empty()) {
            commands.entity(entity).insert(EffectDrained);
        }
    }
}
