//! Owns world music selection and accepted audio requests.
//!
//! The VM validates and queues script audio requests. The audio plugin applies
//! them before its late backend dispatch and owns scene music state.

mod music;

mod plugin;

pub(crate) use music::track_for;
pub(crate) use plugin::WorldAudioPlugin;

use crate::{input::WorldIntent, model::WorldModel, session::WorldSimulation};
use lifestream_media::audio::{AudioCommandMessage, PlaySound, SoundEffect, StopSound};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_state::WorldMusicProfile;
use lifestream_types::{SoundChannel, SoundPan};
use lifestream_vm_world::host::presentation::MusicSelection;
use std::time::Duration;

/// Keeps the early main theme on the surface world map after game moment
/// 1000.
///
/// Plugins write it at any time; the world map reads it when a world scene
/// starts, so a change applies from the next world entry. The vanilla game
/// leaves it off.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WorldEarlyMainTheme {
    /// Whether the surface world map plays the early main theme.
    pub enabled: bool,
}

/// Carries a validated script audio request to the scene audio owner.
pub(crate) enum AudioCommand {
    /// Selects a music state from the scene's track table.
    Music(MusicSelection),
    /// Selects a music state for a vehicle change.
    ///
    /// Unlike [`Self::Music`], it leaves the automatic-selection latch unchanged,
    /// so it plays only while automatic music is enabled.
    VehicleMusic(MusicSelection),
    /// Selects the Highwind music state on boarding.
    ///
    /// It applies only while the current music state is below 6, so scripted
    /// event music keeps playing.
    BoardingMusic(MusicSelection),
    /// Sets backend music volume in display-byte units.
    Volume(u8),
    /// Plays a sound effect selected by its native ID.
    Sound(u16),
}

/// Retains music intent and pending playback until the accepted scene dispatches it.
/// The audio plugin creates it at scene entry and applies script requests before late dispatch.
#[derive(Resource)]
pub struct WorldAudio {
    /// Track table selected when the scene was created.
    pub profile: WorldMusicProfile,
    /// Whether automatic movement and scene owners may select music.
    pub enabled: bool,
    /// Current world music selection retained across script passes.
    pub current: MusicSelection,
    /// Ordered backend commands accepted since the last late dispatch.
    pub commands: Vec<AudioCommandMessage>,
    /// Ordered system sound requests accepted since the last late dispatch.
    pub sounds: Vec<PlaySound>,
    /// Ordered channel stops accepted since the last late dispatch.
    pub stops: Vec<StopSound>,
    /// Whether the vehicle movement channel needs a stop on release.
    pub drive_active: bool,
    /// Whether the bridge sound plays; it latches from its start to its stop.
    pub bridge_active: bool,
}

/// Looping creak of the rope bridges near Wutai.
const BRIDGE_SOUND: u16 = 0xcb;

impl WorldAudio {
    /// Starts a scene with its selected music table and a full music volume request.
    ///
    /// Every world entry sets the music volume to `0x7f` before the world
    /// scripts run, so a field fade to 0 does not silence the world music.
    pub fn new(profile: WorldMusicProfile) -> Self {
        Self {
            profile,
            enabled: false,
            current: MusicSelection::Stop,
            commands: vec![AudioCommandMessage::SetMusicVolume { value: 0x7f }],
            sounds: Vec::new(),
            stops: Vec::new(),
            drive_active: false,
            bridge_active: false,
        }
    }

    /// Activates the script-selected entry music after the first world script pass.
    pub(crate) fn start_scene(&mut self) -> Result<()> {
        self.enabled = matches!(
            self.current,
            MusicSelection::Stop | MusicSelection::Primary | MusicSelection::Other { index: 1..=4 }
        );
        let selection = if self.current == MusicSelection::Stop {
            MusicSelection::Primary
        } else {
            self.current
        };
        self.select(selection)
    }

    /// Releases the movement loop when vehicle control or scene ownership ends.
    ///
    /// Queued movement plays that have not reached the audio backend are
    /// dropped, so a release cannot be followed by a restart.
    pub fn release_vehicle(&mut self) -> Option<StopSound> {
        let queued = self.sounds.len();
        self.sounds
            .retain(|sound| sound.channel != SoundChannel::Channel4);
        let active = self.drive_active || self.sounds.len() != queued;
        self.drive_active = false;
        active.then_some(StopSound {
            channel: SoundChannel::Channel4,
        })
    }

    /// Starts the bridge sound while a direction is held on a rope bridge and ends it when a bridge settles.
    ///
    /// The sound loops on channel 1. It starts once and plays until a bridge
    /// amplitude decays to 1, up to 100 world updates after the input ends;
    /// further input while it plays does not restart it.
    pub(crate) fn bridge(&mut self, creaking: bool, settled: bool) {
        if creaking && !self.bridge_active {
            self.sounds.push(PlaySound {
                sound_id: SoundEffect::Id(BRIDGE_SOUND),
                channel: SoundChannel::Channel1,
                pan: SoundPan::center(),
            });
            self.bridge_active = true;
        }
        if settled {
            if let Some(stop) = self.release_bridge() {
                self.stops.push(stop);
            }
        }
    }

    /// Ends the bridge sound when the world scene stops simulating.
    ///
    /// A queued bridge start that has not reached the audio backend is dropped.
    pub fn release_bridge(&mut self) -> Option<StopSound> {
        let queued = self.sounds.len();
        self.sounds.retain(|sound| {
            sound.channel != SoundChannel::Channel1
                || sound.sound_id != SoundEffect::Id(BRIDGE_SOUND)
        });
        let active = self.bridge_active || self.sounds.len() != queued;
        self.bridge_active = false;
        active.then_some(StopSound {
            channel: SoundChannel::Channel1,
        })
    }

    /// Publishes the Buggy or Tiny Bronco movement sound from held movement intent.
    pub(crate) fn drive(&mut self, model: Option<&WorldModel>, intent: &WorldIntent) {
        let moving = intent.direction != IVec2::ZERO
            || intent.stick.is_some()
            || intent.thrust
            || intent.lateral;
        let requested = if moving {
            match model {
                Some(WorldModel::Buggy) => Some(0x1ec),
                Some(WorldModel::TinyBronco) => Some(0x1ed),
                _ => None,
            }
        } else {
            None
        };
        if requested.is_none() {
            if let Some(stop) = self.release_vehicle() {
                self.stops.push(stop);
            }
        }
        if let Some(sound) = requested {
            self.sounds.push(PlaySound {
                sound_id: SoundEffect::Id(sound),
                channel: SoundChannel::Channel4,
                pan: SoundPan::center(),
            });
        }
        self.drive_active = requested.is_some();
    }

    /// Selects a track while retaining state when automatic playback is disabled.
    pub fn select(&mut self, state: MusicSelection) -> Result<()> {
        if self.enabled {
            let track = track_for(&self.profile, &state)?;
            self.commands.push(if let Some(track) = track {
                if state == MusicSelection::Primary {
                    AudioCommandMessage::CrossfadeMusic {
                        track,
                        fade_out: Duration::from_secs_f64(4.0 / 120.0),
                        fade_in: Duration::from_secs_f64(4.0 / 60.0),
                    }
                } else {
                    AudioCommandMessage::PlayMusic { track }
                }
            } else {
                AudioCommandMessage::StopMusic
            });
        }
        self.current = state;
        Ok(())
    }
}

/// Dispatches accepted audio after scripts without consuming requests while paused.
pub(super) fn dispatch(
    simulation: Res<WorldSimulation>,
    mut audio: ResMut<WorldAudio>,
    mut commands: MessageWriter<AudioCommandMessage>,
    mut sounds: MessageWriter<PlaySound>,
    mut stops: MessageWriter<StopSound>,
) {
    if !simulation.running() {
        return;
    }
    commands.write_batch(audio.commands.drain(..));
    sounds.write_batch(audio.sounds.drain(..));
    stops.write_batch(audio.stops.drain(..));
}

/// Returns the music state that a vehicle dismount selects.
///
/// Leaving a chocobo returns to state 1. Leaving another vehicle selects
/// state 2, the chocobo theme, when the restored actor is a chocobo, and
/// state 1 otherwise.
pub(crate) fn dismount_music(
    vehicle: &WorldModel,
    restored: Option<&WorldModel>,
) -> MusicSelection {
    if !vehicle.carries_rider() && restored.is_some_and(WorldModel::carries_rider) {
        MusicSelection::Other { index: 1 }
    } else {
        MusicSelection::Primary
    }
}
