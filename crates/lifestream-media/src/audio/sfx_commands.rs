//! Sound effect command dispatch.
//!
//! Other engine modules send [`PlaySound`] to request a [`SoundEffect`]. The
//! [`handle_sfx_commands`] system resolves its clip from the
//! [`SoundEffectCache`], applies channel volume, and spawns a spatial
//! [`AudioPlayer`] entity. [`RepeatSound`] starts a loop that restarts a sound
//! at a fixed period inside the audio stream.

use bevy::{
    audio::{
        AudioSinkPlayback, PlaybackSettings, SpatialAudioSink, SpatialListener, SpatialScale,
        Volume,
    },
    ecs::message::MessageReader,
    prelude::*,
};
use lifestream_app::scene::SceneStack;
use lifestream_types::{SoundChannel, SoundPan};
use log::{trace, warn};
use std::time::Duration;

use super::{
    channel::{
        sound_pan_position, SoundChannelPlayback, SoundChannels, SOUND_PAN_SPATIAL_SCALE,
        SOUND_PAN_VOLUME_COMPENSATION,
    },
    sfx_cache::SoundEffectCache,
    sfx_clip::SfxClip,
};

/// Distance between Bevy spatial-audio listener ears in SFX pan space.
const SOUND_PAN_LISTENER_GAP: f32 = 2.0;

/// Identifies a named engine sound or a runtime sound-effect ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundEffect {
    /// Sound `1`: cursor move or menu navigation click.
    Cursor,
    /// Sound `0xD0`: boot-menu confirmation.
    Confirm,
    /// Sound `0x108`: completed shop purchase or sale.
    Transaction,
    /// Sound `0x1C3`: PHS command confirmation.
    PhsConfirm,
    /// Sound `4`: name-entry delete and menu cancellation.
    Back,
    /// Sound `3`: invalid action.
    Error,
    /// Sound `0x1BF`: equipment change confirmation.
    EquipmentChanged,
    /// Selects a runtime `audio.fmt` sound-effect ID.
    Id(
        /// 1-based ID supplied by field data or the field VM.
        u16,
    ),
}

impl SoundEffect {
    /// Returns the one-based sound-effect ID.
    pub const fn sound_id(&self) -> u16 {
        match self {
            Self::Cursor => 1,
            Self::Confirm => 208,
            Self::Transaction => 0x108,
            Self::PhsConfirm => 0x1C3,
            Self::Back => 4,
            Self::Error => 3,
            Self::EquipmentChanged => 0x1BF,
            Self::Id(sound_id) => *sound_id,
        }
    }
}

/// Requests sound-effect playback on the addressed sound channel.
#[derive(Message, Debug, Clone)]
pub struct PlaySound {
    /// Sound effect selected by the producer.
    pub sound_id: SoundEffect,
    /// Sound channel that owns this playback request.
    pub channel: SoundChannel,
    /// Normalized stereo pan for this playback request.
    pub pan: SoundPan,
}

impl PlaySound {
    /// Creates a centered menu-channel request for `sound_effect`.
    pub fn menu(sound_effect: SoundEffect) -> Self {
        Self {
            sound_id: sound_effect,
            channel: SoundChannel::Menu,
            pan: SoundPan::center(),
        }
    }
}

/// Requests a sound effect that restarts every `period` on the addressed channel.
///
/// The repetition runs inside the audio stream with sample-exact spacing. A
/// [`StopSound`] lets the current repetition ring out at full length; another
/// request on the channel replaces it at once. A repeated request for the same
/// sound and period keeps the running loop.
#[derive(Message, Debug, Clone)]
pub struct RepeatSound {
    /// Sound effect selected by the producer.
    pub sound_id: SoundEffect,
    /// Sound channel that owns this playback.
    pub channel: SoundChannel,
    /// Normalized stereo pan for this playback.
    pub pan: SoundPan,
    /// Time between restarts.
    pub period: Duration,
}

/// Marks a channel playback started by [`RepeatSound`] with its restart period.
#[derive(Component)]
pub(crate) struct SoundRepeat {
    /// Time between restarts.
    period: Duration,
    /// Repeating clip whose release lets the playback ring out.
    clip: Handle<SfxClip>,
}

/// Requests a stop on the addressed sound channel.
#[derive(Message, Debug, Clone)]
pub struct StopSound {
    /// Stores the sound channel whose active playback should stop.
    pub channel: SoundChannel,
}

/// Spawns the fixed listener used by SFX panning.
///
/// The ears sit on the X axis with the left ear at `+X`. The spatial mixer
/// raises each output channel by the emitter's distance to that channel's ear
/// minus its distance to the other ear, so the channel of the farther ear plays
/// louder. Swapping the ears makes an emitter at `+X`, a pan to the right,
/// play louder in the right channel.
pub(crate) fn spawn_sound_pan_listener(mut commands: Commands) {
    commands.spawn((
        SpatialListener {
            left_ear_offset: Vec3::X * SOUND_PAN_LISTENER_GAP / 2.0,
            right_ear_offset: Vec3::X * SOUND_PAN_LISTENER_GAP / -2.0,
        },
        Transform::default(),
        GlobalTransform::default(),
    ));
}

/// Runs during the audio update and stops the active sound on each requested channel.
///
/// A [`RepeatSound`] playback is released instead: it plays its current repetition
/// to the end of the clip, and cleanup removes it once the sink is empty.
/// A stop on any channel also ends the streamed sound, as sound 0 does in the
/// original.
pub fn handle_sfx_stop_commands(
    mut commands: Commands,
    mut stop_messages: MessageReader<StopSound>,
    mut sound_channels: ResMut<SoundChannels>,
    repeats: Query<&SoundRepeat>,
    sfx_clips: Res<Assets<SfxClip>>,
) {
    for message in stop_messages.read() {
        if let Some(streamed) = sound_channels.stream.take() {
            commands.entity(streamed).try_despawn();
            trace!(
                "stopped streamed SFX entity {:?} on a stop of {:?}",
                streamed,
                message.channel
            );
        }
        let config = sound_channels.configuration_mut(message.channel);
        if let Some(old_entity) = config.active_entity.take() {
            if let Some(clip) = repeats
                .get(old_entity)
                .ok()
                .and_then(|repeat| sfx_clips.get(&repeat.clip))
            {
                clip.release();
                continue;
            }
            commands.entity(old_entity).try_despawn();
            trace!(
                "stopped previous SFX entity {:?} on {:?}",
                old_entity,
                message.channel
            );
        }
    }
}

/// Runs during the audio update and turns [`PlaySound`] messages into Bevy audio players.
///
/// This system resolves the clip from [`SoundEffectCache`], applies the
/// current per-channel volume from [`SoundChannels`], preserves repeated
/// loop requests on the same channel, and updates channel ownership for the
/// spawned playback entity.
pub fn handle_sfx_commands(
    mut commands: Commands,
    mut sfx_messages: MessageReader<PlaySound>,
    mut sfx_cache: ResMut<SoundEffectCache>,
    mut sfx_clips: ResMut<Assets<SfxClip>>,
    mut sound_channels: ResMut<SoundChannels>,
    active_sfx: Query<(&SoundChannelPlayback, &SpatialAudioSink)>,
    stack: Option<Res<State<SceneStack>>>,
) {
    for message in sfx_messages.read() {
        let sound_id = message.sound_id.sound_id();
        let handle = match sfx_cache.resolve(sound_id, &mut sfx_clips) {
            Some(h) => h,
            None => {
                warn!(
                    "sound ID {} could not be resolved, skipping playback",
                    sound_id
                );
                continue;
            }
        };
        let loops = match sfx_clips.get(&handle) {
            Some(clip) => clip.loops(),
            None => {
                warn!(
                    "sound ID {} resolved without a loaded clip handle, skipping playback",
                    sound_id
                );
                continue;
            }
        };

        sound_channels.set_pan(message.channel, message.pan);

        if let Some(active_entity) = sound_channels.active_entity(message.channel) {
            if let Ok((playback, sink)) = active_sfx.get(active_entity) {
                if playback.sound_id == sound_id && loops && !sink.empty() {
                    trace!(
                        "kept looping SFX entity {:?} for sound {} on {:?}",
                        active_entity,
                        sound_id,
                        message.channel
                    );
                    continue;
                }
            }

            commands.entity(active_entity).try_despawn();
            sound_channels.clear_active_entity_for_channel(message.channel, active_entity);
            trace!(
                "stopped previous SFX entity {:?} on {:?}",
                active_entity,
                message.channel
            );
        }

        let entity = spawn_playback(
            &mut commands,
            &sound_channels,
            &message.pan,
            SoundChannelPlayback::new(
                *sound_channels.active_bank(),
                message.channel,
                sound_id,
                loops,
                stack.as_deref().map(State::get),
            ),
            handle,
        );
        sound_channels.set_active_entity(message.channel, entity);
    }
}

/// Spawns a spatial player for `handle` on the playback's channel with the channel's volume and tempo.
fn spawn_playback(
    commands: &mut Commands,
    sound_channels: &SoundChannels,
    pan: &SoundPan,
    playback: SoundChannelPlayback,
    handle: Handle<SfxClip>,
) -> Entity {
    let channel = playback.channel;
    let sound_id = playback.sound_id;
    let channel_volume = sound_channels.volume(channel);
    let channel_tempo = sound_channels.tempo(channel).as_speed();
    let emitter_position = sound_pan_position(pan);
    let playback_volume = Volume::Linear(channel_volume.max(0.0) * SOUND_PAN_VOLUME_COMPENSATION);
    let entity = commands
        .spawn((
            playback,
            AudioPlayer(handle),
            PlaybackSettings {
                mode: bevy::audio::PlaybackMode::Despawn,
                volume: playback_volume,
                speed: channel_tempo,
                spatial: true,
                spatial_scale: Some(SpatialScale::new(SOUND_PAN_SPATIAL_SCALE)),
                ..default()
            },
            Transform::from_translation(emitter_position),
            GlobalTransform::default(),
        ))
        .id();
    trace!(
        "spawned SFX player {:?} for sound {} on {:?} (vol={:.2}, speed={:.2})",
        entity,
        sound_id,
        channel,
        channel_volume,
        channel_tempo
    );
    entity
}

/// Runs during the audio update after [`handle_sfx_commands`] and starts [`RepeatSound`] loops.
///
/// A request matching the channel's running loop keeps it; any other request
/// replaces the channel's active playback.
pub fn handle_sfx_repeat_commands(
    mut commands: Commands,
    mut repeat_messages: MessageReader<RepeatSound>,
    mut sfx_cache: ResMut<SoundEffectCache>,
    mut sfx_clips: ResMut<Assets<SfxClip>>,
    mut sound_channels: ResMut<SoundChannels>,
    active: Query<(&SoundChannelPlayback, &SoundRepeat)>,
    stack: Option<Res<State<SceneStack>>>,
) {
    for message in repeat_messages.read() {
        let sound_id = message.sound_id.sound_id();
        sound_channels.set_pan(message.channel, message.pan);
        if let Some(active_entity) = sound_channels.active_entity(message.channel) {
            if active.get(active_entity).is_ok_and(|(playback, repeat)| {
                playback.sound_id == sound_id && repeat.period == message.period
            }) {
                continue;
            }
            commands.entity(active_entity).try_despawn();
            sound_channels.clear_active_entity_for_channel(message.channel, active_entity);
        }
        let Some(base) = sfx_cache.resolve(sound_id, &mut sfx_clips) else {
            warn!(
                "sound ID {} could not be resolved, skipping repetition",
                sound_id
            );
            continue;
        };
        let Some(clip) = sfx_clips
            .get(&base)
            .map(|clip| clip.repeating(message.period))
        else {
            warn!(
                "sound ID {} resolved without a loaded clip, skipping repetition",
                sound_id
            );
            continue;
        };
        let handle = sfx_clips.add(clip);
        let entity = spawn_playback(
            &mut commands,
            &sound_channels,
            &message.pan,
            SoundChannelPlayback::new(
                *sound_channels.active_bank(),
                message.channel,
                sound_id,
                true,
                stack.as_deref().map(State::get),
            ),
            handle.clone(),
        );
        commands.entity(entity).insert(SoundRepeat {
            period: message.period,
            clip: handle,
        });
        sound_channels.set_active_entity(message.channel, entity);
    }
}

/// Removes finished SFX entities and clears their channel-ownership slot.
///
/// [`SoundChannels`] stays authoritative for which entity is active on each
/// sound channel. This cleanup keeps that state aligned with Bevy sink lifetime
/// after non-looping clips finish.
pub fn cleanup_finished_sfx(
    mut commands: Commands,
    sfx_query: Query<(Entity, &SpatialAudioSink, &SoundChannelPlayback)>,
    mut sound_channels: ResMut<SoundChannels>,
) {
    for (entity, sink, playback) in &sfx_query {
        if sink.empty() {
            commands.entity(entity).despawn();
            sound_channels.clear_active_entity_for_channel(playback.channel, entity);
        }
    }
}
