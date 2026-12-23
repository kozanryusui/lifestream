//! Converts battle sound requests into scoped audio voices.
//!
//! Result delivery, actor execution, camera programs and effect programs select
//! sound cues and the slot that plays them. Render-time submission samples actor
//! attachments or projects captured positions through the current camera for
//! stereo pan. Audio playback owns each voice until completion, action-scope
//! teardown or replacement in its slot. A looping voice ends only through
//! teardown, replacement or a channel [`stop`].
//!
//! # Slots
//!
//! | Producer | Slot |
//! | --- | --- |
//! | Result sounds, actor-stream sounds, camera sounds, default effect sounds | Channel 1 |
//! | Actor fade sounds | Channel 3 |
//! | Menu reel and battle square reel sounds ([`centered`]) | Channel 4 |
//! | Effect sounds that address a channel | Channel 1..=4 |
//! | Effect sound groups | Preloaded |
//!
//! Channel playback is shared by the whole battle: a sound on a channel ends
//! the earlier sound on it, whichever owner started it. Each request receives
//! a [`SoundOrder`] when its spawn applies, and audio starts voices in that
//! order. Of two requests for a channel in a frame, the one issued later keeps
//! the channel, also when the requests come from different producers. Menu
//! cursor sounds use [`PlaySound`](lifestream_media::audio::PlaySound) on the menu
//! channel, which no request addresses.

use super::action::PlaybackFault;
use crate::{
    actor::{ActorAttachments, ModelPoints},
    state::BattleSceneRoot,
};
use lifestream_media::audio::{
    AudioSetSoundChannelVolumeMessage, SfxClip, SoundOrder, SoundVoice, StopSound,
};
use lifestream_render::layer::SceneLayer;

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_types::{SoundChannel, SoundPan};
use log::{debug, error};

/// Selects whether a sound request plays once or loops until its owner stops it.
pub(crate) use lifestream_media::audio::VoiceMode;

/// Selects the sound channel or preloaded buffer that plays a sound request.
pub(crate) use lifestream_media::audio::VoiceSlot;

/// Maximum owner ancestry walked before a sound request is cancelled.
const MAX_OWNER_DEPTH: usize = 64;

pub(crate) mod delayed;
pub(crate) mod result;

/// Selects captured or render-time stereo placement for a scoped sound request.
#[derive(Debug)]
pub(crate) enum SoundAnchor {
    /// Samples an actor's presented attachment when the cue submits.
    Actor {
        /// Scene-owned actor supplying the current presented model point.
        actor: Entity,
    },
    /// Projects a cue-captured world position when the cue submits.
    World {
        /// Producer-captured position in Bevy battle world units.
        position: Vec3,
    },
    /// Retains an explicit stereo position through voice playback.
    Fixed {
        /// Producer-selected dimensionless normalized stereo pan.
        pan: SoundPan,
    },
}

/// Requests a scoped sound until render-time submission consumes it.
///
/// Result delivery, actor sound workers, menus and effect execution attach this
/// to their identity-transform ownership scope. The required [`SoundOrder`]
/// records the issue order when the spawn applies. [`submit`] replaces the
/// request with a voice on the same entity, retaining cancellation ownership
/// and the order through playback.
#[derive(Component)]
#[require(SoundOrder)]
pub(crate) struct SoundRequest {
    /// Producer-selected position source authoritative until sound submission.
    pub anchor: SoundAnchor,
    /// Producer-selected sound identifier in the sound atlas.
    pub sound: u16,
    /// Producer-selected playback length, passed to the voice on submission.
    pub mode: VoiceMode,
    /// Producer-selected slot, passed to the voice on submission.
    pub slot: VoiceSlot,
}

/// Returns a centered request for `sound` on `channel`.
///
/// A looping sound, such as the reel spin `0x1d3`, repeats until another sound
/// replaces it on the channel. Menus parent it to the battle scene root, so it
/// plays at most until the scene ends.
pub(crate) fn centered(sound: u16, channel: SoundChannel) -> SoundRequest {
    SoundRequest {
        anchor: SoundAnchor::Fixed {
            pan: SoundPan::center(),
        },
        sound,
        mode: VoiceMode::Atlas,
        slot: VoiceSlot::Channel(channel),
    }
}

/// Ends the playback of a sound channel and resets the channel volume to full.
///
/// Effect execution queues this as a command in operation order, so requests
/// issued before the stop end and requests issued after it play. Pending
/// [`SoundRequest`]s and unstarted [`SoundVoice`]s on the channel despawn
/// whatever their owner. The active playback ends through [`StopSound`] in the
/// next audio update, before voices submitted later start. Channel volume
/// `0x7f` is the linear ratio `0x7f / 127 = 1.0`.
pub(crate) fn stop(world: &mut World, channel: SoundChannel) {
    // Effect voices play on channel 1.
    let stops = |other: &VoiceSlot| {
        *other == VoiceSlot::Channel(channel)
            || (channel == SoundChannel::Channel1 && *other == VoiceSlot::Effect)
    };
    let mut requests = world.query::<(Entity, &SoundRequest)>();
    let mut stopped: Vec<Entity> = requests
        .iter(world)
        .filter(|(_, request)| stops(&request.slot))
        .map(|(entity, _)| entity)
        .collect();
    let mut voices = world.query_filtered::<(Entity, &SoundVoice), Without<AudioPlayer<SfxClip>>>();
    stopped.extend(
        voices
            .iter(world)
            .filter(|(_, voice)| stops(&voice.slot))
            .map(|(entity, _)| entity),
    );
    for entity in stopped {
        world.despawn(entity);
    }
    debug!("Battle sound channel {channel:?} stops");
    if let Some(mut messages) = world.get_resource_mut::<Messages<StopSound>>() {
        messages.write(StopSound { channel });
    }
    if let Some(mut messages) =
        world.get_resource_mut::<Messages<AudioSetSoundChannelVolumeMessage>>()
    {
        messages.write(AudioSetSoundChannelVolumeMessage {
            channel,
            value: 1.0,
        });
    }
}

/// Submits cue pan after model-point publication and camera updates in [`PostUpdate`].
///
/// Each request becomes a [`SoundVoice`] with the request's [`VoiceMode`] and
/// [`VoiceSlot`] under its ownership scope. Projection failure uses centered pan. Offscreen positions clamp to the
/// stereo endpoints; the sampled pan stays fixed throughout the voice lifetime.
pub(crate) fn submit(
    mut commands: Commands,
    requests: Query<(Entity, &SoundRequest, &ChildOf)>,
    parents: Query<&ChildOf>,
    roots: Query<Option<&PlaybackFault>, With<BattleSceneRoot>>,
    actors: Query<(&ActorAttachments, &ModelPoints)>,
    cameras: Query<(&Camera, &GlobalTransform, &RenderLayers), With<Camera3d>>,
) {
    let battle_layer = RenderLayers::layer(SceneLayer::Battle.id());
    let camera = cameras
        .iter()
        .find(|(camera, _, layers)| camera.is_active && layers.intersects(&battle_layer));
    for (entity, request, parent) in &requests {
        let mut ancestor = parent.parent();
        let mut scene_fault = None;
        for _ in 0..MAX_OWNER_DEPTH {
            if let Ok(fault) = roots.get(ancestor) {
                scene_fault = Some(fault.is_some());
                break;
            }
            let Ok(parent) = parents.get(ancestor) else {
                break;
            };
            ancestor = parent.parent();
        }
        let Some(faulted) = scene_fault else {
            error!(
                "Battle sound {} aborted: ownership does not reach a scene",
                request.sound
            );
            commands.entity(entity).despawn();
            continue;
        };
        if faulted {
            continue;
        }
        let pan = (|| -> Option<SoundPan> {
            if let SoundAnchor::Fixed { pan } = &request.anchor {
                return Some(*pan);
            }
            let (camera, camera_transform, _) = camera?;
            let affine = camera_transform.affine();
            let determinant = affine.matrix3.determinant();
            if !affine.is_finite()
                || !determinant.is_finite()
                || determinant.abs() <= f32::EPSILON
                || !camera.clip_from_view().is_finite()
            {
                return None;
            }
            let viewport = camera.logical_viewport_rect()?;
            let width = viewport.width();
            if !width.is_finite() || width <= 0.0 {
                return None;
            }
            let anchor = match &request.anchor {
                SoundAnchor::Actor { actor } => {
                    let (attachments, points) = actors.get(*actor).ok()?;
                    let index = attachments.selectors.first().and_then(|index| *index)?;
                    points.presented.as_ref()?.get(index)?.translation()
                }
                SoundAnchor::World { position } => *position,
                SoundAnchor::Fixed { .. } => return None,
            };
            if !anchor.is_finite() {
                return None;
            }
            let projected = camera.world_to_viewport(camera_transform, anchor).ok()?;
            if !projected.is_finite() {
                return None;
            }
            // Viewport X becomes normalized stereo pan with center at half the viewport width.
            Some(SoundPan::from_normalized(
                (projected.x - viewport.min.x) / width * 2.0 - 1.0,
            ))
        })()
        .unwrap_or_else(SoundPan::center);
        debug!(
            "Battle sound {:#x} submits: slot={:?} mode={:?}",
            request.sound, request.slot, request.mode
        );
        commands
            .entity(entity)
            .remove::<SoundRequest>()
            .insert(SoundVoice {
                sound: request.sound,
                pan,
                mode: request.mode,
                slot: request.slot.clone(),
            });
    }
}
