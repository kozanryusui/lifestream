//! Routes synchronous camera and environmental intent to their scene owners.
//!
//! Rendering consumes retained state after scripts. Requests requiring a missing
//! timed owner fail before the interpreter can wait for invented completion.

use super::Host;
use crate::angle;
use crate::audio::{track_for, AudioCommand};
use crate::camera::{CameraControl, WorldCameraMode};
use crate::effects::{plan_burst, EffectCommand};
use crate::entrance::show_refusal;
use crate::fade::FadeCommand;
use crate::navigation::NavigationMode;
use crate::WorldMapKind;

use anyhow::{anyhow, Result};
use bevy::prelude::Vec2;
use lifestream_types::WindowId;
use lifestream_vm_world::entity::EntityRef;
use lifestream_vm_world::host::presentation::{
    camera::{CameraAutomation, CameraCommand, MinimapMode},
    environment::EnvironmentCommand,
    window::WindowCommand,
    PresentationCommand,
};

/// World message of the Highwind event at the crater barrier, a line of Cid.
/// The text of [`crate::WorldCraterBarrier`] replaces it.
const BOUNCE_MESSAGE: i32 = 54;

impl Host<'_> {
    /// Applies camera or environment changes and rejects unavailable presentation owners.
    pub(super) fn present(
        &mut self,
        entity: &EntityRef,
        command: PresentationCommand,
    ) -> Result<()> {
        match command {
            PresentationCommand::Effect(kind) => {
                let actor = self
                    .simulation
                    .actors
                    .get(entity)
                    .ok_or_else(|| anyhow!("missing world effect actor {entity:?}"))?;
                self.commands.effects.push(EffectCommand::Burst(plan_burst(
                    kind,
                    actor,
                    &self.simulation.camera.mode,
                    self.rng,
                )));
                Ok(())
            }
            PresentationCommand::RepeatingEffect {
                slot,
                effect,
                period,
            } => {
                let model = self
                    .simulation
                    .actors
                    .get(entity)
                    .and_then(|actor| actor.model)
                    .ok_or_else(|| anyhow!("missing world emitter model {entity:?}"))?;
                self.commands.effects.push(EffectCommand::Repeat {
                    slot,
                    effect,
                    period,
                    model,
                });
                Ok(())
            }
            PresentationCommand::StopEffect(slot) => {
                self.commands.effects.push(EffectCommand::Stop(slot));
                Ok(())
            }
            PresentationCommand::Music(state) => {
                track_for(&self.state.configuration.selection.music, &state)?;
                self.commands.audio.push(AudioCommand::Music(state));
                Ok(())
            }
            PresentationCommand::Volume(value) => {
                self.commands.audio.push(AudioCommand::Volume(value));
                Ok(())
            }
            PresentationCommand::Sound(sound) => {
                let sound = u16::try_from(sound)?;
                if matches!(sound, 0x0b | 0x1b1) {
                    self.commands.fade.push(FadeCommand::Flash);
                }
                if sound == 0x1b1 {
                    self.state.battle_flash = true;
                }
                self.commands.audio.push(AudioCommand::Sound(sound));
                Ok(())
            }
            PresentationCommand::Fade {
                rate,
                toward_maximum,
            } => {
                self.commands.fade.push(FadeCommand::Fade {
                    rate,
                    toward_maximum,
                });
                Ok(())
            }
            PresentationCommand::Window(WindowCommand::Message(BOUNCE_MESSAGE))
                if self.state.crater_barrier.text.is_some() =>
            {
                if let Some(text) = &self.state.crater_barrier.text {
                    show_refusal(self.dialogs, &WindowId::FIRST, text);
                }
                Ok(())
            }
            PresentationCommand::Window(command) => self.dialog.apply(self.dialogs, command),
            PresentationCommand::Camera(command) => self.camera(command),
            PresentationCommand::Environment(EnvironmentCommand::TerrainStage(stage)) => {
                self.simulation.replace_stage(self.terrain, stage)
            }
            PresentationCommand::Environment(EnvironmentCommand::ChocoboColor(color)) => {
                self.state.chocobo_color = Some(color);
                Ok(())
            }
            PresentationCommand::Environment(EnvironmentCommand::SubmarineColor(color)) => {
                self.state.submarine_color = Some(color);
                Ok(())
            }
            PresentationCommand::Environment(command) => self.environment.apply(command),
        }
    }

    /// Updates script camera targets without altering interpolated render transforms.
    fn camera(&mut self, command: CameraCommand) -> Result<()> {
        let camera = &mut self.simulation.camera;
        match command {
            CameraCommand::Modes {
                camera: mode,
                minimap,
            } => {
                camera.mode = WorldCameraMode::from_script(mode);
                // The fixed-axis modes face yaw 0, except on the Glacier map.
                if matches!(
                    camera.mode,
                    WorldCameraMode::Distant | WorldCameraMode::Fixed
                ) && self.terrain.family != WorldMapKind::Glacier
                {
                    camera.target_yaw = 0.0;
                }
                *self.navigation = match minimap {
                    MinimapMode::Compact => NavigationMode::Compact,
                    MinimapMode::Expanded => NavigationMode::Expanded,
                    MinimapMode::Hidden => NavigationMode::Hidden,
                    MinimapMode::HiddenAlternate => NavigationMode::HiddenAlternate,
                };
            }
            CameraCommand::Automation(mode) => match mode {
                CameraAutomation::Follow => camera.control = CameraControl::Follow,
                CameraAutomation::Manual => camera.manual(0.0, 0.0),
                CameraAutomation::Frozen => camera.control = CameraControl::Frozen,
            },
            CameraCommand::Yaw {
                angle: heading,
                snap,
            } => camera.yaw(angle::from_native(f32::from(heading)), snap),
            CameraCommand::YawStep(step) => camera.yaw_step = angle::from_native(step as f32),
            CameraCommand::TiltStep(step) => {
                if let CameraControl::Manual { pitch_step, .. } = &mut camera.control {
                    *pitch_step = angle::from_native(step as f32);
                }
            }
            CameraCommand::DistanceStep(step) => {
                if let CameraControl::Manual { distance_step, .. } = &mut camera.control {
                    *distance_step = step as f32;
                }
            }
            CameraCommand::Shake(enabled) => {
                self.state.shake = enabled;
                if !enabled {
                    camera.shake = Vec2::ZERO;
                }
            }
        }
        Ok(())
    }
}
