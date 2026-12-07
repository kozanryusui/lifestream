//! Sound-effect channel state, active playback ownership, volume updates, pan updates, and tempo updates.
//!
//! # Banks
//!
//! The field, the battle and the menu each own a bank of channel
//! configurations ([`SoundBank`]). Requests address the active bank, so a
//! battle sound never replaces or changes a field sound on the same channel
//! number. [`apply_sound_bank`] switches banks: entering the battle or menu
//! bank resets it, and returning to the field
//! bank keeps their channel configuration. The original shares five channels
//! between field and battle; the banks keep field loops intact through a
//! battle or a menu instead.
//!
//! # Owners
//!
//! Every playback records the scene that was active when it started
//! ([`SoundChannelPlayback::owner`]). [`follow_scene_stack`] pauses lasting
//! sounds while their owner is suspended under a battle or a menu, resumes them
//! when it is active again, and stops them when the owner leaves the scene
//! stack, so a world loop never carries into a field. One-shot sounds on
//! [`SoundChannel::Menu`] and [`SoundChannel::System`], such as cursor clicks or
//! the battle swirl, finish across every change.

use bevy::{
    audio::{AudioSinkPlayback, SpatialAudioSink, Volume},
    ecs::message::MessageReader,
    prelude::*,
};
use lifestream_app::scene::{Scene, SceneActivity, SceneStack};
use lifestream_types::{SoundChannel, SoundPan, SoundTempo};
use log::trace;
use std::time::Duration;

/// Horizontal Bevy world span used for normalized sound pan.
const SOUND_PAN_EMITTER_WIDTH: f32 = 1.0;

/// Forward Bevy world offset used to keep spatial SFX in front of the listener.
const SOUND_PAN_EMITTER_DEPTH: f32 = 0.5;

/// Scale from SFX pan-space units to Bevy spatial-audio world units.
///
/// A value of `0.25` keeps every emitter-to-ear distance below Rodio's
/// inverse-square attenuation threshold for the pan range used by
/// [`sound_pan_position`].
pub(crate) const SOUND_PAN_SPATIAL_SCALE: f32 = 0.25;

/// Linear gain that offsets Rodio's `0.75` gain for a centered spatial source.
pub(crate) const SOUND_PAN_VOLUME_COMPENSATION: f32 = 4.0 / 3.0;

/// A local audio message that updates a sound-channel volume.
#[derive(Message, Debug, Clone)]
pub struct AudioSetSoundChannelVolumeMessage {
    /// The sound channel that should be updated.
    pub channel: SoundChannel,
    /// The new linear volume ratio for that channel.
    pub value: f32,
}

/// A local audio message that starts a sound-channel volume transition.
#[derive(Message, Debug, Clone)]
pub struct AudioTransitionSoundChannelVolumeMessage {
    /// The sound channel that should be updated.
    pub channel: SoundChannel,
    /// The transition duration in wall-clock time.
    pub duration: Duration,
    /// The target linear volume ratio for that channel.
    pub value: f32,
}

/// A local audio message that updates a sound-channel pan.
#[derive(Message, Debug, Clone)]
pub struct AudioSetSoundChannelPanMessage {
    /// The sound channel that should be updated.
    pub channel: SoundChannel,
    /// The new normalized stereo pan for that channel.
    pub pan: SoundPan,
}

/// A local audio message that starts a sound-channel pan transition.
#[derive(Message, Debug, Clone)]
pub struct AudioTransitionSoundChannelPanMessage {
    /// The sound channel that should be updated.
    pub channel: SoundChannel,
    /// The transition duration in wall-clock time.
    pub duration: Duration,
    /// The target normalized stereo pan for that channel.
    pub pan: SoundPan,
}

/// A local audio message that updates a sound-channel tempo.
#[derive(Message, Debug, Clone)]
pub struct AudioSetSoundChannelTempoMessage {
    /// The sound channel that should be updated.
    pub channel: SoundChannel,
    /// The new playback speed ratio for that channel.
    pub tempo: SoundTempo,
}

/// A local audio message that starts a sound-channel tempo transition.
#[derive(Message, Debug, Clone)]
pub struct AudioTransitionSoundChannelTempoMessage {
    /// The sound channel that should be updated.
    pub channel: SoundChannel,
    /// The transition duration in wall-clock time.
    pub duration: Duration,
    /// The target playback speed ratio for that channel.
    pub tempo: SoundTempo,
}

/// Selects a set of channel configurations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SoundBank {
    /// Channels of the field and every other non-battle scene.
    #[default]
    Field,
    /// Channels of the active battle.
    Battle,
    /// Channels of the main menu and the other menu scenes.
    Menu,
}

/// Requests that sound requests address another [`SoundBank`].
///
/// The scene integration sends it when a battle or menu becomes or stops
/// being the active scene; [`apply_sound_bank`] applies it.
#[derive(Message, Debug, Clone)]
pub struct SelectSoundBank {
    /// The bank that later requests address.
    pub bank: SoundBank,
}

/// Metadata for a currently playing sound-effect entity.
#[derive(Component, Debug, Clone)]
pub struct SoundChannelPlayback {
    /// The bank that was active when the playback started.
    pub bank: SoundBank,
    /// The sound channel that owns this playback entity.
    pub channel: SoundChannel,
    /// The 1-based sound effect ID from `audio.fmt`.
    pub sound_id: u16,
    /// The scene that was active when the playback started.
    pub owner: Scene,
    /// Pauses with a suspended owner and stops when the owner leaves the stack.
    ///
    /// Set for looping and repeating sounds and for every sound on channels 1
    /// through 4; one-shots on the menu, system and extension channels finish
    /// instead.
    pub lasting: bool,
}

impl SoundChannelPlayback {
    /// Creates the metadata of a playback that starts on `channel` under `stack`.
    pub(crate) fn new(
        bank: SoundBank,
        channel: SoundChannel,
        sound_id: u16,
        loops: bool,
        stack: Option<&SceneStack>,
    ) -> Self {
        let lasting = loops
            || !matches!(
                channel,
                SoundChannel::Menu | SoundChannel::System | SoundChannel::Extension
            );
        Self {
            bank,
            channel,
            sound_id,
            owner: stack.map_or_else(Scene::default, |stack| stack.active.clone()),
            lasting,
        }
    }

    /// Reports whether the playback pauses because its owner is suspended.
    pub(crate) fn held(&self, stack: &SceneStack) -> bool {
        self.lasting && stack.activity(&self.owner) == Some(SceneActivity::Suspended)
    }
}

/// Runtime configuration for a sound channel.
#[derive(Debug, Clone)]
pub struct SoundChannelConfiguration {
    /// Current linear volume ratio.
    volume: f32,
    /// Current normalized stereo pan.
    pan: SoundPan,
    /// Current playback speed ratio.
    tempo: SoundTempo,
    /// The entity currently playing on this channel, if any.
    pub(crate) active_entity: Option<Entity>,
}

impl Default for SoundChannelConfiguration {
    fn default() -> Self {
        Self {
            volume: 1.0,
            pan: SoundPan::center(),
            tempo: SoundTempo::native(),
            active_entity: None,
        }
    }
}

impl SoundChannelConfiguration {
    /// Returns the current linear volume ratio.
    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// Returns the current normalized stereo pan.
    pub fn pan(&self) -> &SoundPan {
        &self.pan
    }

    /// Returns the current playback speed ratio.
    pub fn tempo(&self) -> &SoundTempo {
        &self.tempo
    }

    /// Stores the new linear volume ratio.
    fn set_volume(&mut self, volume: f32) {
        self.volume = volume;
    }

    /// Stores the new normalized stereo pan.
    fn set_pan(&mut self, pan: SoundPan) {
        self.pan = pan;
    }

    /// Stores the new playback speed ratio.
    fn set_tempo(&mut self, tempo: SoundTempo) {
        self.tempo = tempo;
    }
}

/// Advances real-time progress for volume, pan and tempo transitions.
#[derive(Debug, Clone)]
struct TransitionClock {
    /// Requested transition duration in real seconds, supplied by its message.
    duration: Duration,
    /// Accumulated real seconds, bounded by the requested duration.
    elapsed: Duration,
}

impl TransitionClock {
    /// Advances by real elapsed seconds and returns normalized endpoint progress.
    fn advance(&mut self, delta: Duration) -> f32 {
        self.elapsed = self.elapsed.saturating_add(delta).min(self.duration);
        if self.duration.is_zero() {
            1.0
        } else {
            self.elapsed.as_secs_f32() / self.duration.as_secs_f32()
        }
    }

    /// Reports whether the requested duration has elapsed, including zero-duration transitions.
    fn finished(&self) -> bool {
        self.elapsed >= self.duration
    }
}

/// Runtime state for an in-flight sound-channel volume transition.
#[derive(Debug, Clone)]
pub struct SoundChannelVolumeTransition {
    /// The sound channel whose volume is being interpolated.
    pub channel: SoundChannel,
    /// The linear volume ratio at transition start.
    pub start: f32,
    /// The linear volume ratio at transition completion.
    pub target: f32,
    /// Real-time progress owned by this channel transition.
    clock: TransitionClock,
}

/// Runtime state for an in-flight sound-channel pan transition.
#[derive(Debug, Clone)]
pub struct SoundChannelPanTransition {
    /// The sound channel whose normalized stereo pan is being interpolated.
    pub channel: SoundChannel,
    /// The normalized stereo pan at transition start.
    pub start: SoundPan,
    /// The normalized stereo pan at transition completion.
    pub target: SoundPan,
    /// Real-time progress owned by this channel transition.
    clock: TransitionClock,
}

/// Runtime state for an in-flight sound-channel tempo transition.
#[derive(Debug, Clone)]
pub struct SoundChannelTempoTransition {
    /// The sound channel whose playback speed ratio is being interpolated.
    pub channel: SoundChannel,
    /// The playback speed ratio at transition start.
    pub start: SoundTempo,
    /// The playback speed ratio at transition completion.
    pub target: SoundTempo,
    /// Real-time progress owned by this channel transition.
    clock: TransitionClock,
}

/// Runtime configuration for all engine-visible sound channels.
#[derive(Resource, Debug, Clone)]
pub struct SoundChannels {
    /// Channel configuration slots indexed by [`sound_channel_index`].
    channels: [SoundChannelConfiguration; 7],
    /// Channel configuration slots of the inactive bank.
    inactive: [SoundChannelConfiguration; 7],
    /// Bank that requests address.
    active: SoundBank,
    /// Playback of the streamed sound, which plays with the channel 1 settings.
    ///
    /// Channel requests for other sounds leave it playing; a stop on any
    /// channel or the next streamed sound ends it. See
    /// [`SoundEffectCache::streams`](super::SoundEffectCache::streams).
    pub(crate) stream: Option<Entity>,
}

impl Default for SoundChannels {
    fn default() -> Self {
        Self {
            channels: default_bank(),
            inactive: default_bank(),
            active: SoundBank::Field,
            stream: None,
        }
    }
}

/// Returns the channel configurations of a fresh bank.
fn default_bank() -> [SoundChannelConfiguration; 7] {
    let mut channels: [SoundChannelConfiguration; 7] =
        std::array::from_fn(|_| SoundChannelConfiguration::default());
    // The system/menu channel uses fixed volume 0x40 = 64/127.
    channels[sound_channel_index(SoundChannel::Menu)].set_volume(0.5);
    channels
}

impl SoundChannels {
    /// Returns the bank that requests address.
    pub fn active_bank(&self) -> &SoundBank {
        &self.active
    }

    /// Makes `bank` the active bank; entering the battle or menu bank resets it.
    ///
    /// The inactive slots keep the field bank while the battle or menu bank
    /// is active, so a switch always passes through the field bank.
    fn select_bank(&mut self, bank: &SoundBank) {
        if self.active == *bank {
            return;
        }
        std::mem::swap(&mut self.channels, &mut self.inactive);
        self.active = *bank;
        if *bank != SoundBank::Field {
            self.channels = default_bank();
        }
    }

    /// Returns the current volume ratio for a sound channel.
    pub fn volume(&self, channel: SoundChannel) -> f32 {
        self.configuration(channel).volume()
    }

    /// Returns the current normalized stereo pan for a sound channel.
    pub fn pan(&self, channel: SoundChannel) -> &SoundPan {
        self.configuration(channel).pan()
    }

    /// Returns the current playback speed ratio for a sound channel.
    pub fn tempo(&self, channel: SoundChannel) -> &SoundTempo {
        self.configuration(channel).tempo()
    }

    /// Returns the channel configuration.
    pub fn configuration(&self, channel: SoundChannel) -> &SoundChannelConfiguration {
        &self.channels[sound_channel_index(channel)]
    }

    /// Returns the mutable channel configuration.
    pub fn configuration_mut(&mut self, channel: SoundChannel) -> &mut SoundChannelConfiguration {
        &mut self.channels[sound_channel_index(channel)]
    }

    /// Stores the new volume ratio for a sound channel.
    pub fn set_volume(&mut self, channel: SoundChannel, value: f32) {
        self.configuration_mut(channel).set_volume(value);
    }

    /// Stores the new normalized stereo pan for a sound channel.
    pub fn set_pan(&mut self, channel: SoundChannel, pan: SoundPan) {
        self.configuration_mut(channel).set_pan(pan);
    }

    /// Stores the new playback speed ratio for a sound channel.
    pub fn set_tempo(&mut self, channel: SoundChannel, tempo: SoundTempo) {
        self.configuration_mut(channel).set_tempo(tempo);
    }

    /// Stores the active playback entity for a sound channel.
    pub fn set_active_entity(&mut self, channel: SoundChannel, entity: Entity) {
        self.configuration_mut(channel).active_entity = Some(entity);
    }

    /// Returns the active playback entity for a sound channel, if any.
    pub fn active_entity(&self, channel: SoundChannel) -> Option<Entity> {
        self.configuration(channel).active_entity
    }

    /// Clears the active playback entity for a sound channel in either bank,
    /// and the streamed sound, if it still points at `entity`.
    pub fn clear_active_entity_for_channel(&mut self, channel: SoundChannel, entity: Entity) {
        if self.stream == Some(entity) {
            self.stream = None;
        }
        let index = sound_channel_index(channel);
        for configuration in [&mut self.channels[index], &mut self.inactive[index]] {
            if configuration.active_entity == Some(entity) {
                configuration.active_entity = None;
            }
        }
    }
}

/// Runtime state for all in-flight sound-channel volume transitions.
#[derive(Resource, Debug, Default)]
pub struct SoundChannelVolumeTransitions {
    /// Active volume transitions keyed by sound channel.
    transitions: Vec<SoundChannelVolumeTransition>,
}

/// Runtime state for all in-flight sound-channel pan transitions.
#[derive(Resource, Debug, Default)]
pub struct SoundChannelPanTransitions {
    /// Active pan transitions keyed by sound channel.
    transitions: Vec<SoundChannelPanTransition>,
}

/// Runtime state for all in-flight sound-channel tempo transitions.
#[derive(Resource, Debug, Default)]
pub struct SoundChannelTempoTransitions {
    /// Active tempo transitions keyed by sound channel.
    transitions: Vec<SoundChannelTempoTransition>,
}

impl SoundChannelPanTransitions {
    /// Replaces any existing transition for `channel` with `transition`.
    pub fn start(&mut self, transition: SoundChannelPanTransition) {
        self.transitions
            .retain(|existing| existing.channel != transition.channel);
        self.transitions.push(transition);
    }

    /// Clears any in-flight transition for `channel`.
    pub fn clear(&mut self, channel: &SoundChannel) {
        self.transitions
            .retain(|existing| &existing.channel != channel);
    }
}

impl SoundChannelTempoTransitions {
    /// Replaces any existing transition for `channel` with `transition`.
    pub fn start(&mut self, transition: SoundChannelTempoTransition) {
        self.transitions
            .retain(|existing| existing.channel != transition.channel);
        self.transitions.push(transition);
    }

    /// Clears any in-flight transition for `channel`.
    pub fn clear(&mut self, channel: &SoundChannel) {
        self.transitions
            .retain(|existing| &existing.channel != channel);
    }
}

impl SoundChannelVolumeTransitions {
    /// Replaces any existing transition for `channel` with `transition`.
    pub fn start(&mut self, transition: SoundChannelVolumeTransition) {
        self.transitions
            .retain(|existing| existing.channel != transition.channel);
        self.transitions.push(transition);
    }

    /// Clears any in-flight transition for `channel`.
    pub fn clear(&mut self, channel: &SoundChannel) {
        self.transitions
            .retain(|existing| &existing.channel != channel);
    }
}

/// Applies sound-channel volume messages to the shared sound-channel state.
pub(crate) fn apply_sound_channel_volumes(
    mut sound_channel_volume_messages: MessageReader<AudioSetSoundChannelVolumeMessage>,
    mut sound_channels: ResMut<SoundChannels>,
    mut transitions: ResMut<SoundChannelVolumeTransitions>,
    mut active_sfx: Query<
        (
            Option<&mut SpatialAudioSink>,
            &mut PlaybackSettings,
            &mut Transform,
        ),
        With<SoundChannelPlayback>,
    >,
) {
    for message in sound_channel_volume_messages.read() {
        transitions.clear(&message.channel);
        apply_channel_volume(
            &message.channel,
            message.value,
            &mut sound_channels,
            &mut active_sfx,
        );
    }
}

/// Stores new sound-channel volume transitions in the shared audio state.
pub(crate) fn apply_sound_channel_volume_transition_messages(
    mut transition_messages: MessageReader<AudioTransitionSoundChannelVolumeMessage>,
    sound_channels: Res<SoundChannels>,
    mut transitions: ResMut<SoundChannelVolumeTransitions>,
) {
    for message in transition_messages.read() {
        transitions.start(SoundChannelVolumeTransition {
            channel: message.channel,
            start: sound_channels.volume(message.channel),
            target: message.value,
            clock: TransitionClock {
                duration: message.duration,
                elapsed: Duration::ZERO,
            },
        });
    }
}

/// Advances in-flight sound-channel volume transitions and applies them to any
/// currently playing sound on the affected channel.
///
/// A transition that completes at zero volume stops the active channel entity.
pub(crate) fn apply_sound_channel_volume_transitions(
    mut commands: Commands,
    time: Res<Time>,
    mut sound_channels: ResMut<SoundChannels>,
    mut transitions: ResMut<SoundChannelVolumeTransitions>,
    mut active_sfx: Query<
        (
            Option<&mut SpatialAudioSink>,
            &mut PlaybackSettings,
            &mut Transform,
        ),
        With<SoundChannelPlayback>,
    >,
) {
    let delta = time.delta();

    for transition in &mut transitions.transitions {
        let factor = transition.clock.advance(delta);
        let volume = transition.start + (transition.target - transition.start) * factor;
        apply_channel_volume(
            &transition.channel,
            volume,
            &mut sound_channels,
            &mut active_sfx,
        );

        if transition.clock.finished() && transition.target == 0.0 {
            let channel = transition.channel;
            if let Some(entity) = sound_channels.active_entity(channel) {
                commands.entity(entity).try_despawn();
                sound_channels.clear_active_entity_for_channel(channel, entity);
                trace!(
                    "stopped SFX entity {:?} on {:?} after volume transition reached zero",
                    entity,
                    channel
                );
            }
        }
    }

    transitions
        .transitions
        .retain(|transition| !transition.clock.finished());
}

/// Applies sound-channel pan messages to the shared sound-channel state.
pub(crate) fn apply_sound_channel_pans(
    mut sound_channel_pan_messages: MessageReader<AudioSetSoundChannelPanMessage>,
    mut sound_channels: ResMut<SoundChannels>,
    mut transitions: ResMut<SoundChannelPanTransitions>,
    mut active_sfx: Query<
        (Option<&mut SpatialAudioSink>, &mut Transform),
        With<SoundChannelPlayback>,
    >,
) {
    for message in sound_channel_pan_messages.read() {
        transitions.clear(&message.channel);
        apply_channel_pan(
            &message.channel,
            message.pan,
            &mut sound_channels,
            &mut active_sfx,
        );
    }
}

/// Stores new sound-channel pan transitions in the shared audio state.
pub(crate) fn apply_sound_channel_pan_transition_messages(
    mut transition_messages: MessageReader<AudioTransitionSoundChannelPanMessage>,
    sound_channels: Res<SoundChannels>,
    mut transitions: ResMut<SoundChannelPanTransitions>,
) {
    for message in transition_messages.read() {
        transitions.start(SoundChannelPanTransition {
            channel: message.channel,
            start: *sound_channels.pan(message.channel),
            target: message.pan,
            clock: TransitionClock {
                duration: message.duration,
                elapsed: Duration::ZERO,
            },
        });
    }
}

/// Advances in-flight sound-channel pan transitions and applies them to any
/// currently playing sound on the affected channel.
pub(crate) fn apply_sound_channel_pan_transitions(
    time: Res<Time>,
    mut sound_channels: ResMut<SoundChannels>,
    mut transitions: ResMut<SoundChannelPanTransitions>,
    mut active_sfx: Query<
        (Option<&mut SpatialAudioSink>, &mut Transform),
        With<SoundChannelPlayback>,
    >,
) {
    let delta = time.delta();

    for transition in &mut transitions.transitions {
        let factor = transition.clock.advance(delta);
        let pan = transition.start.as_f32()
            + (transition.target.as_f32() - transition.start.as_f32()) * factor;
        apply_channel_pan(
            &transition.channel,
            SoundPan::from_normalized(pan),
            &mut sound_channels,
            &mut active_sfx,
        );
    }

    transitions
        .transitions
        .retain(|transition| !transition.clock.finished());
}

/// Applies sound-channel tempo messages to the shared sound-channel state.
pub(crate) fn apply_sound_channel_tempos(
    mut sound_channel_tempo_messages: MessageReader<AudioSetSoundChannelTempoMessage>,
    mut sound_channels: ResMut<SoundChannels>,
    mut transitions: ResMut<SoundChannelTempoTransitions>,
    mut active_sfx: Query<
        (Option<&SpatialAudioSink>, &mut PlaybackSettings),
        With<SoundChannelPlayback>,
    >,
) {
    for message in sound_channel_tempo_messages.read() {
        transitions.clear(&message.channel);
        apply_channel_tempo(
            &message.channel,
            message.tempo,
            &mut sound_channels,
            &mut active_sfx,
        );
    }
}

/// Stores new sound-channel tempo transitions in the shared audio state.
pub(crate) fn apply_sound_channel_tempo_transition_messages(
    mut transition_messages: MessageReader<AudioTransitionSoundChannelTempoMessage>,
    sound_channels: Res<SoundChannels>,
    mut transitions: ResMut<SoundChannelTempoTransitions>,
) {
    for message in transition_messages.read() {
        transitions.start(SoundChannelTempoTransition {
            channel: message.channel,
            start: *sound_channels.tempo(message.channel),
            target: message.tempo,
            clock: TransitionClock {
                duration: message.duration,
                elapsed: Duration::ZERO,
            },
        });
    }
}

/// Advances in-flight sound-channel tempo transitions and applies them to any
/// currently playing sound on the affected channel.
pub(crate) fn apply_sound_channel_tempo_transitions(
    time: Res<Time>,
    mut sound_channels: ResMut<SoundChannels>,
    mut transitions: ResMut<SoundChannelTempoTransitions>,
    mut active_sfx: Query<
        (Option<&SpatialAudioSink>, &mut PlaybackSettings),
        With<SoundChannelPlayback>,
    >,
) {
    let delta = time.delta();

    for transition in &mut transitions.transitions {
        let factor = transition.clock.advance(delta);
        let speed = transition.start.as_speed()
            + (transition.target.as_speed() - transition.start.as_speed()) * factor;
        apply_channel_tempo(
            &transition.channel,
            SoundTempo::from_speed(speed),
            &mut sound_channels,
            &mut active_sfx,
        );
    }

    transitions
        .transitions
        .retain(|transition| !transition.clock.finished());
}

/// Returns the array index for a sound channel.
fn sound_channel_index(channel: SoundChannel) -> usize {
    match channel {
        SoundChannel::System => 0,
        SoundChannel::Channel1 => 1,
        SoundChannel::Channel2 => 2,
        SoundChannel::Channel3 => 3,
        SoundChannel::Channel4 => 4,
        SoundChannel::Menu => 5,
        SoundChannel::Extension => 6,
    }
}

/// Applies bank selections in [`Update`] before the frame's requests address a bank.
pub(crate) fn apply_sound_bank(
    mut selections: MessageReader<SelectSoundBank>,
    mut sound_channels: ResMut<SoundChannels>,
) {
    let Some(selection) = selections.read().last() else {
        return;
    };
    sound_channels.select_bank(&selection.bank);
}

/// Pauses, resumes and stops lasting sounds by their owner in [`Update`] when the scene stack changes.
///
/// Runs before the frame's requests start new playbacks. A sound whose owner is
/// suspended pauses, a sound whose owner is active resumes, and a sound whose
/// owner left the stack stops and frees its channel.
pub(crate) fn follow_scene_stack(
    mut commands: Commands,
    stack: Res<State<SceneStack>>,
    mut sound_channels: ResMut<SoundChannels>,
    playbacks: Query<(Entity, Option<&SpatialAudioSink>, &SoundChannelPlayback)>,
) {
    for (entity, sink, playback) in &playbacks {
        if !playback.lasting {
            continue;
        }
        match stack.activity(&playback.owner) {
            None => {
                commands.entity(entity).try_despawn();
                sound_channels.clear_active_entity_for_channel(playback.channel, entity);
                trace!(
                    "stopped sound {} on {:?}: owner {:?} left the scene stack",
                    playback.sound_id,
                    playback.channel,
                    playback.owner
                );
            }
            Some(SceneActivity::Suspended) => {
                if let Some(sink) = sink {
                    sink.pause();
                }
            }
            Some(SceneActivity::Active) => {
                if let Some(sink) = sink {
                    sink.play();
                }
            }
        }
    }
}

/// Stores the channel tempo and updates the active playback entity, if any.
fn apply_channel_tempo(
    channel: &SoundChannel,
    tempo: SoundTempo,
    sound_channels: &mut SoundChannels,
    active_sfx: &mut Query<
        (Option<&SpatialAudioSink>, &mut PlaybackSettings),
        With<SoundChannelPlayback>,
    >,
) {
    sound_channels.set_tempo(*channel, tempo);

    let Some(entity) = sound_channels.active_entity(*channel) else {
        return;
    };

    let Ok((sink, mut playback_settings)) = active_sfx.get_mut(entity) else {
        sound_channels.clear_active_entity_for_channel(*channel, entity);
        return;
    };

    let speed = tempo.as_speed();
    if let Some(sink) = sink {
        sink.set_speed(speed);
    }
    playback_settings.speed = speed;
}

/// Stores the channel volume and updates the active playback entity, if any.
fn apply_channel_volume(
    channel: &SoundChannel,
    value: f32,
    sound_channels: &mut SoundChannels,
    active_sfx: &mut Query<
        (
            Option<&mut SpatialAudioSink>,
            &mut PlaybackSettings,
            &mut Transform,
        ),
        With<SoundChannelPlayback>,
    >,
) {
    sound_channels.set_volume(*channel, value);

    let Some(entity) = sound_channels.active_entity(*channel) else {
        return;
    };

    let Ok((sink, mut playback_settings, _transform)) = active_sfx.get_mut(entity) else {
        sound_channels.clear_active_entity_for_channel(*channel, entity);
        return;
    };

    let volume = Volume::Linear(value.max(0.0) * SOUND_PAN_VOLUME_COMPENSATION);
    if let Some(mut sink) = sink {
        sink.set_volume(volume);
    }
    playback_settings.volume = volume;
}

/// Stores the channel pan and updates the active spatial playback entity, if any.
fn apply_channel_pan(
    channel: &SoundChannel,
    pan: SoundPan,
    sound_channels: &mut SoundChannels,
    active_sfx: &mut Query<
        (Option<&mut SpatialAudioSink>, &mut Transform),
        With<SoundChannelPlayback>,
    >,
) {
    sound_channels.set_pan(*channel, pan);

    let Some(entity) = sound_channels.active_entity(*channel) else {
        return;
    };

    let Ok((sink, mut transform)) = active_sfx.get_mut(entity) else {
        sound_channels.clear_active_entity_for_channel(*channel, entity);
        return;
    };

    let position = sound_pan_position(&pan);
    if let Some(sink) = sink {
        sink.set_emitter_position(position * SOUND_PAN_SPATIAL_SCALE);
    }
    transform.translation = position;
}

/// Returns the Bevy spatial-audio emitter position for a normalized sound pan.
pub(crate) fn sound_pan_position(pan: &SoundPan) -> Vec3 {
    Vec3::new(
        pan.as_f32() * SOUND_PAN_EMITTER_WIDTH,
        0.0,
        SOUND_PAN_EMITTER_DEPTH,
    )
}
