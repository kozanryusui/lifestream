//! Applies script audio requests and forwards accepted commands to the backend.
//!
//! Scene entry creates the music state from its selected track table. Fixed
//! requests apply before the late backend dispatch in each 30 Hz world frame.

use super::{dispatch, AudioCommand, WorldAudio};
use crate::schedule::WorldFixedUpdate;
use crate::{vm::WorldRuntime, WorldFrameSystems, WorldPhase};
use lifestream_media::audio::{AudioCommandMessage, PlaySound, SoundEffect, StopSound};

use bevy::prelude::*;
use lifestream_types::SoundChannel;
use lifestream_vm_world::host::presentation::MusicSelection;
use log::error;

/// Registers world audio scene state and fixed command delivery.
pub(crate) struct WorldAudioPlugin;

impl Plugin for WorldAudioPlugin {
    /// Registers entry and ordered fixed audio systems.
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(WorldPhase::InitVm), initialize)
            .add_systems(
                WorldFixedUpdate,
                apply_requests.in_set(WorldFrameSystems::VmActions),
            )
            .add_systems(
                WorldFixedUpdate,
                dispatch
                    .in_set(WorldFrameSystems::Late)
                    .run_if(crate::simulation_running),
            );
    }
}

/// Creates scene audio state after the first script pass has selected music.
/// Success advances to [`WorldPhase::InitAudio`]; failure enters [`WorldPhase::Failed`].
fn initialize(
    mut commands: Commands,
    mut runtime: ResMut<WorldRuntime>,
    mut next: ResMut<NextState<WorldPhase>>,
) {
    let mut audio = WorldAudio::new(runtime.state.configuration.selection.music);
    if let Err(error) = drain_requests(&mut runtime, &mut audio) {
        error!("world audio initialization failed: {error:#}");
        next.set(WorldPhase::Failed);
        return;
    }
    if let Err(error) = audio.start_scene() {
        error!("world entry music failed: {error:#}");
        next.set(WorldPhase::Failed);
        return;
    }
    commands.insert_resource(audio);
    next.set(WorldPhase::InitAudio);
}

/// Applies script audio requests before the late backend dispatch.
fn apply_requests(mut runtime: ResMut<WorldRuntime>, mut audio: ResMut<WorldAudio>) {
    if let Err(error) = drain_requests(&mut runtime, &mut audio) {
        error!("world audio request failed: {error:#}");
    }
}

/// Consumes audio requests in instruction order.
fn drain_requests(runtime: &mut WorldRuntime, audio: &mut WorldAudio) -> anyhow::Result<()> {
    let commands = std::mem::take(&mut runtime.commands.audio);
    let mut failure = None;
    for command in commands {
        match command {
            AudioCommand::Music(state) => {
                audio.enabled = true;
                let automatic = state == MusicSelection::Stop;
                if failure.is_none() {
                    if let Err(error) = audio.select(state) {
                        failure = Some(error);
                    }
                }
                audio.enabled = automatic;
            }
            // A vehicle change that keeps the current state leaves the track playing.
            AudioCommand::VehicleMusic(state) => {
                if failure.is_none() && audio.current != state {
                    if let Err(error) = audio.select(state) {
                        failure = Some(error);
                    }
                }
            }
            AudioCommand::BoardingMusic(state) => {
                let current = match &audio.current {
                    MusicSelection::Stop => 0,
                    MusicSelection::Primary => 1,
                    MusicSelection::Other { index } => index + 1,
                };
                if failure.is_none() && current < 6 && audio.current != state {
                    if let Err(error) = audio.select(state) {
                        failure = Some(error);
                    }
                }
            }
            AudioCommand::Volume(value) => {
                audio.commands.push(AudioCommandMessage::SetMusicVolume {
                    value: u16::from(value),
                });
            }
            // Sound 0 stops the script sound channel, which ends looping sounds such
            // as Ultima Weapon's crash.
            AudioCommand::Sound(0) => {
                audio.stops.push(StopSound {
                    channel: SoundChannel::Menu,
                });
            }
            AudioCommand::Sound(sound) => {
                audio.sounds.push(PlaySound::menu(SoundEffect::Id(sound)));
            }
        }
    }
    match failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}
