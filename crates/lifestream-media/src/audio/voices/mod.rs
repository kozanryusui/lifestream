//! Plays scoped sound effects on sound channels or preloaded sound buffers.
//!
//! Presentation owners spawn requests with a stereo pan, a [`VoiceMode`] and a
//! [`VoiceSlot`] and parent them to their lifetime hierarchy. Audio update
//! resolves the common sound cache and starts each voice. A finite voice ends
//! when its decoded duration has played, with or without an audio backend.
//! Owner teardown cancels a voice earlier and is the only end of a looping
//! voice.
//!
//! # Slots
//!
//! | Slot | Replacement | Volume and tempo |
//! | --- | --- | --- |
//! | [`VoiceSlot::Channel`] | A new voice ends the active playback of its channel, including [`PlaySound`](super::PlaySound) playback. A playing loop of the same sound absorbs the request. | Channel volume and tempo from [`SoundChannels`], updated live. |
//! | [`VoiceSlot::Effect`] | Ends the streamed sound, then plays on channel 1 as [`VoiceSlot::Channel`] does. | As [`VoiceSlot::Channel`]. |
//! | [`VoiceSlot::Preloaded`] | A new voice ends the earlier preloaded voice of the same sound. Other sounds overlap. | Full volume, native tempo. |
//!
//! A channel request for a sound that [`SoundEffectCache::streams`] plays on
//! channel 1 instead of the addressed channel and also ends the playback of
//! the addressed channel.
//!
//! Each update applies pending voices in ascending [`SoundOrder`], so of two
//! requests for a channel the one issued later keeps the channel.

mod lifetime;
mod order;

/// Ends finite voices on their decoded duration before preparing further voices.
pub use lifetime::advance;
/// Issue numbers of sound requests and their counter.
pub use order::{SoundOrder, SoundSequence};

use self::lifetime::VoiceLifetime;

use super::{
    channel::{
        sound_pan_position, SoundChannelPlayback, SoundChannels, SOUND_PAN_SPATIAL_SCALE,
        SOUND_PAN_VOLUME_COMPENSATION,
    },
    sfx_cache::SoundEffectCache,
    sfx_clip::SfxClip,
};

use bevy::{
    audio::{PlaybackMode, PlaybackSettings, SpatialScale, Volume},
    prelude::*,
};
use lifestream_app::scene::SceneStack;
use lifestream_types::{SoundChannel, SoundPan};
use log::{debug, error};

/// Selects how long a scoped voice plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceMode {
    /// Plays the decoded clip once and ends.
    Once,
    /// Plays the clip to its loop end, then repeats the loop region until the
    /// owner despawns the voice.
    ///
    /// The loop region is the sound atlas loop start and end of the sound. A
    /// sound without the atlas loop flag plays once and reports an error.
    Loop,
    /// Plays a sound with the atlas loop flag like [`VoiceMode::Loop`] and
    /// other sounds like [`VoiceMode::Once`].
    Atlas,
}

/// Selects the playback resource that a voice occupies and replaces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceSlot {
    /// Plays on a sound channel and ends the channel's earlier playback.
    Channel(
        /// Producer-selected channel that owns the playback.
        SoundChannel,
    ),
    /// Ends the streamed sound, then plays on channel 1.
    ///
    /// Effect sounds of actor scripts and hit results take this slot: the
    /// original stops a streamed sound before each of them. A channel request
    /// leaves the stream playing, so a long sound such as `0x11` (about 6.9 s)
    /// would otherwise play to its end.
    Effect,
    /// Plays the preloaded buffer of the sound and restarts an earlier voice of the same sound.
    Preloaded,
}

/// Requests a sound voice whose entity owns its playback lifetime.
///
/// Presentation creates this component. Audio update consumes requests lacking
/// an [`AudioPlayer`] and retains the metadata until completion, owner teardown
/// or replacement in its slot.
#[derive(Component)]
#[require(SoundOrder)]
pub struct SoundVoice {
    /// Producer-selected, one-based sound-effect ID from the common sound cache.
    pub sound: u16,
    /// Producer-sampled normalized stereo pan, authoritative throughout playback.
    pub pan: SoundPan,
    /// Producer-selected playback length, authoritative throughout playback.
    pub mode: VoiceMode,
    /// Producer-selected slot; audio update replaces it with the slot that plays the voice.
    pub slot: VoiceSlot,
}

/// Starts pending voices during audio [`Update`] in their slots.
///
/// Requests apply in ascending [`SoundOrder`], so of two requests for the
/// same channel in an update the one issued later keeps the channel.
/// Decoded samples retain application gain updates. A finite voice removes
/// loop metadata from its copy; the common cache keeps its original clip
/// unchanged. Missing sounds retire their request after reporting the failed ID.
/// A finite voice receives its decoded duration as playback clock for
/// [`advance`]; a looping voice has no end.
pub fn start(
    mut commands: Commands,
    mut requests: Query<(Entity, &mut SoundVoice, &SoundOrder), Without<AudioPlayer<SfxClip>>>,
    voices: Query<(Entity, &SoundVoice, &VoiceLifetime), With<AudioPlayer<SfxClip>>>,
    mut cache: ResMut<SoundEffectCache>,
    mut clips: ResMut<Assets<SfxClip>>,
    mut channels: ResMut<SoundChannels>,
    stack: Option<Res<State<SceneStack>>>,
) {
    // Preloaded voices started in this update, which the started-voice query does not contain yet.
    let mut preloaded: Vec<(Entity, u16)> = Vec::new();
    let mut pending: Vec<_> = requests.iter_mut().collect();
    pending.sort_by_key(|(_, _, order)| order.sequence);
    for (entity, mut request, _) in pending {
        let clip = cache
            .resolve(request.sound, &mut clips)
            .and_then(|handle| clips.get(&handle).cloned());
        let Some(clip) = clip else {
            error!(
                "Sound voice {} aborted: clip could not be resolved",
                request.sound
            );
            commands.entity(entity).despawn();
            continue;
        };
        let (clip, lifetime) = if request.mode != VoiceMode::Once && clip.loops() {
            (clip, VoiceLifetime::Looping)
        } else {
            if request.mode == VoiceMode::Loop {
                error!(
                    "Sound voice {} has no loop region and plays once",
                    request.sound
                );
            }
            let clip = clip.into_one_shot();
            let Some(remaining) = clip.total_duration else {
                error!(
                    "Sound voice {} aborted: decoded duration is unavailable",
                    request.sound
                );
                commands.entity(entity).despawn();
                continue;
            };
            (clip, VoiceLifetime::Once { remaining })
        };
        if request.slot == VoiceSlot::Effect {
            if let Some(previous) = channels.stream.take() {
                debug!("Effect sound voice {:#x} ends the stream", request.sound);
                commands.entity(previous).try_despawn();
            }
            request.slot = VoiceSlot::Channel(SoundChannel::Channel1);
        }
        let mut streamed = false;
        if let VoiceSlot::Channel(addressed) = request.slot.clone() {
            if cache.streams(request.sound) {
                // The stream releases the channel 1 buffers, the addressed channel's
                // buffers and the previous stream before it starts. Later channel
                // requests for other sounds leave it playing.
                for channel in [addressed, SoundChannel::Channel1] {
                    if let Some(active) = channels.active_entity(channel) {
                        debug!(
                            "Streamed sound voice {:#x} ends playback {active} on {channel:?}",
                            request.sound
                        );
                        commands.entity(active).try_despawn();
                        channels.clear_active_entity_for_channel(channel, active);
                    }
                }
                if let Some(previous) = channels.stream.take() {
                    commands.entity(previous).try_despawn();
                }
                request.slot = VoiceSlot::Channel(SoundChannel::Channel1);
                streamed = true;
            }
        }
        let (volume, speed) = match &request.slot {
            VoiceSlot::Channel(channel) => {
                if streamed {
                    channels.stream = Some(entity);
                } else if let Some(active) = channels.active_entity(*channel) {
                    // A repeated request for a playing loop keeps the loop running.
                    let playing_loop = voices.get(active).is_ok_and(|(_, voice, lifetime)| {
                        voice.sound == request.sound && matches!(lifetime, VoiceLifetime::Looping)
                    });
                    if playing_loop {
                        debug!(
                            "Sound voice {:#x} keeps the playing loop on {channel:?}",
                            request.sound
                        );
                        commands.entity(entity).despawn();
                        continue;
                    }
                    debug!(
                        "Sound voice {:#x} ends playback {active} on {channel:?}",
                        request.sound
                    );
                    commands.entity(active).try_despawn();
                    channels.clear_active_entity_for_channel(*channel, active);
                }
                if !streamed {
                    channels.set_active_entity(*channel, entity);
                }
                commands.entity(entity).insert(SoundChannelPlayback::new(
                    *channels.active_bank(),
                    *channel,
                    request.sound,
                    matches!(lifetime, VoiceLifetime::Looping),
                    stack.as_deref().map(State::get),
                ));
                (
                    channels.volume(*channel),
                    channels.tempo(*channel).as_speed(),
                )
            }
            VoiceSlot::Preloaded => {
                let earlier = voices
                    .iter()
                    .filter(|(_, voice, _)| voice.slot == VoiceSlot::Preloaded)
                    .map(|(other, voice, _)| (other, voice.sound))
                    .chain(preloaded.iter().map(|(other, sound)| (*other, *sound)));
                for (other, sound) in earlier {
                    if sound == request.sound {
                        debug!("Sound voice {sound:#x} restarts its preloaded buffer");
                        commands.entity(other).try_despawn();
                    }
                }
                preloaded.retain(|(_, sound)| *sound != request.sound);
                preloaded.push((entity, request.sound));
                (1.0, 1.0)
            }
            // The stream stop above turns an effect slot into channel 1.
            VoiceSlot::Effect => {
                error!(
                    "Sound voice {:#x} aborted: effect slot was not resolved",
                    request.sound
                );
                commands.entity(entity).despawn();
                continue;
            }
        };
        debug!(
            "Sound voice {:#x} starts on {:?}",
            request.sound, request.slot
        );
        commands.entity(entity).insert((
            AudioPlayer(clips.add(clip)),
            lifetime,
            PlaybackSettings {
                mode: PlaybackMode::Despawn,
                volume: Volume::Linear(volume.max(0.0) * SOUND_PAN_VOLUME_COMPENSATION),
                speed,
                spatial: true,
                spatial_scale: Some(SpatialScale::new(SOUND_PAN_SPATIAL_SCALE)),
                ..default()
            },
            Transform::from_translation(sound_pan_position(&request.pan)),
            GlobalTransform::default(),
        ));
    }
}
