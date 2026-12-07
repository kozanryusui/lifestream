//! Executes the host calls of field scripts.
//!
//! [`FieldHostParams`] answers script reads from the fixed-tick input, the
//! shown movie frame, the music state and the field model bodies. Requests
//! that change state in the same tick, or whose message other systems also
//! write, apply in a domain module. The other requests go to their consumers
//! as [`FieldScript`] streams.

mod animation;
mod background;
mod battle;
mod movie;
mod party;

pub(crate) use background::field_vm_publish_palettes;
pub(crate) use party::field_vm_apply_party_recoveries;
pub(crate) use ui::field_vm_apply_memory_menus;
mod camera;
mod map;
mod movement;
mod sound;
mod ui;

use crate::animation::FieldAnimationSetSpeedMessage;
use crate::background::FieldBackgroundVisibilityChanged;
use crate::camera::{
    position::FieldCameraWindow, shake::FieldCameraShakeMessage,
    view_height::FieldCameraViewHeightMessage,
};
use crate::vm::{FieldScript, FieldScriptSignal};
use crate::{
    input::FieldInputStatus,
    movie::{FieldMoviePlayMessage, FieldMovieShownFrame, FieldMovieStopMessage},
    simulation::{FieldSimulation, ScriptFadeSlot},
};
use lifestream_app::player_input::{FixedPlayerInput, InputButton};
use lifestream_media::audio::AudioPlaybackState;
use lifestream_ui::fade::{
    FadeColor, FadeLayer, FadeMessage, FadeOwner, FadeRequest, FadeRequestMessage,
};

use bevy::{ecs::system::SystemParam, prelude::*};
use lifestream_types::FadeProfile;
use lifestream_vm_field::{
    AnimationCommand, BackgroundCommand, BattleCommand, CameraCommand, EntityCommand,
    EntityCompletion, EntityIndex, EntityPosition, FadeCommand, FieldHost, FieldKey,
    FieldOperation, FieldRotation, HeldFieldKeys, KawaiCommand, MapCommand, MovementCommand,
    MovieCommand, OperationCommand, OperationStatus, PartyCommand, QuirkCommand, ScriptSignal,
    SoundCommand, TriggerRequest, UiCommand, VmSignal,
};

/// Semantic button-to-[`FieldKey`] mapping table for the field VM input latch.
const BUTTON_MAP: &[(InputButton, FieldKey)] = &[
    (InputButton::Up, FieldKey::Up),
    (InputButton::Down, FieldKey::Down),
    (InputButton::Left, FieldKey::Left),
    (InputButton::Right, FieldKey::Right),
    (InputButton::Ok, FieldKey::Confirm),
    (InputButton::Cancel, FieldKey::Cancel),
    (InputButton::Menu, FieldKey::Menu),
    (InputButton::Switch, FieldKey::Switch),
    (InputButton::Start, FieldKey::Start),
    (InputButton::PagePrevious, FieldKey::PageUp),
    (InputButton::PageNext, FieldKey::PageDown),
    (InputButton::Camera, FieldKey::Camera),
    (InputButton::Target, FieldKey::Target),
    (InputButton::Assist, FieldKey::Assist),
];

/// Executes the host calls of field scripts against the engine.
///
/// [`super::field_vm_tick`] passes it to the VM tick; field load replays the
/// recorded calls of init scripts through it. Reads reflect the engine at the
/// moment a script runs; requests land in [`FieldSimulation`] or in engine
/// messages that the apply phase of the same tick consumes.
#[derive(SystemParam)]
pub(crate) struct FieldHostParams<'w, 's> {
    /// Input latched for the current fixed tick.
    input: Res<'w, FixedPlayerInput>,
    /// Field input ownership; a modal owner hides the keys from scripts.
    input_status: ResMut<'w, FieldInputStatus>,
    /// Movie frame shown on screen.
    movie_frame: Res<'w, FieldMovieShownFrame>,
    /// Music playback state of the audio backend.
    audio: Res<'w, AudioPlaybackState>,
    /// Script-visible field state.
    simulation: ResMut<'w, FieldSimulation>,
    /// Camera window whose movement keeps a scroll running.
    camera_window: Option<Res<'w, FieldCameraWindow>>,
    /// Camera shake requests.
    shakes: MessageWriter<'w, FieldCameraShakeMessage>,
    /// Camera view-height requests.
    view_heights: MessageWriter<'w, FieldCameraViewHeightMessage>,
    /// Fade requests for the script fade layer.
    fades: MessageWriter<'w, FadeMessage>,
    /// Bodies and movement subsystem requests.
    movements: movement::FieldMovementCommandTargets<'w, 's>,
    /// Command streams for consumers that need no host work.
    scripts: FieldScriptWriters<'w>,
    /// Map subsystem requests.
    map_writers: map::FieldMapCommandWriters<'w>,
    /// Background visibility requests.
    backgrounds: MessageWriter<'w, FieldBackgroundVisibilityChanged>,
    /// Movie playback requests.
    movie_plays: MessageWriter<'w, FieldMoviePlayMessage>,
    /// Movie stop requests.
    movie_stops: MessageWriter<'w, FieldMovieStopMessage>,
    /// Encounter settings and battle requests.
    battles: battle::FieldBattleCommandTargets<'w>,
    /// Audio requests.
    sounds: sound::FieldSoundCommandWriters<'w>,
    /// Window, menu and tutorial requests.
    uis: ui::FieldUiCommandWriters<'w>,
    /// Animation speed requests.
    animation_speeds: MessageWriter<'w, FieldAnimationSetSpeedMessage>,
    /// Signals of patched scripts.
    script_signals: MessageWriter<'w, FieldScriptSignal>,
}

/// Groups the writers of the [`FieldScript`] command streams.
#[derive(SystemParam)]
struct FieldScriptWriters<'w> {
    /// Entity commands.
    entity: MessageWriter<'w, FieldScript<EntityCommand>>,
    /// Animation commands except speed changes.
    animation: MessageWriter<'w, FieldScript<AnimationCommand>>,
    /// Model effect commands.
    kawai: MessageWriter<'w, FieldScript<KawaiCommand>>,
    /// Background depth and scroll commands.
    background: MessageWriter<'w, FieldScript<BackgroundCommand>>,
    /// Exit trigger and map display commands.
    map: MessageWriter<'w, FieldScript<MapCommand>>,
    /// Quirk commands.
    quirk: MessageWriter<'w, FieldScript<QuirkCommand>>,
    /// Operation cancels.
    operation: MessageWriter<'w, FieldScript<OperationCommand>>,
    /// Movement commands except placements, facing and control changes.
    movement: MessageWriter<'w, FieldScript<MovementCommand>>,
}

impl FieldHost for FieldHostParams<'_, '_> {
    fn held_keys(&mut self) -> HeldFieldKeys {
        let mut builder = HeldFieldKeys::builder();
        if self.input_status.vm_input_allowed() {
            for (button, field_key) in BUTTON_MAP {
                if self.input.is_held(*button) {
                    builder = builder.hold(*field_key);
                }
            }
        }
        builder.build()
    }

    fn movie_frame(&mut self) -> u16 {
        self.movie_frame.value
    }

    fn music_playing(&mut self) -> bool {
        self.audio.music_playing
    }

    fn camera(&mut self, command: CameraCommand) {
        camera::apply(
            command,
            &mut self.simulation,
            &mut self.shakes,
            &mut self.view_heights,
        );
    }

    fn fade(&mut self, command: FadeCommand) {
        let FadeCommand::Fade { r, g, b, profile } = command;
        // Types 0 and 4 complete in the frame of the request, so a following
        // `FADEW` does not wait and a map jump after it starts in the same frame.
        let instant = matches!(
            profile,
            FadeProfile::ClearInstant | FadeProfile::InstantBlack
        );
        self.fades.write(FadeMessage {
            layer: FadeLayer::FieldVm,
            owner: FadeOwner::Script,
            request: FadeRequestMessage::Request {
                request: FadeRequest {
                    color: FadeColor { r, g, b },
                    profile,
                },
            },
        });
        self.simulation.fade = if instant {
            ScriptFadeSlot::Idle
        } else {
            ScriptFadeSlot::Script
        };
    }

    fn movement(&mut self, command: MovementCommand) {
        movement::apply(
            command,
            &mut self.movements,
            &mut self.simulation,
            &mut self.scripts.movement,
        );
    }

    fn operation(&mut self, command: OperationCommand) {
        self.scripts.operation.write(FieldScript(command));
    }

    fn quirk(&mut self, command: QuirkCommand) {
        self.scripts.quirk.write(FieldScript(command));
    }

    fn map(&mut self, command: MapCommand) {
        map::apply(command, &mut self.map_writers, &mut self.scripts.map);
    }

    fn ui(&mut self, command: UiCommand) {
        ui::apply(
            &command,
            &mut self.simulation,
            &mut self.input_status,
            &mut self.uis,
        );
    }

    fn sound(&mut self, command: SoundCommand) {
        sound::apply(&command, &mut self.sounds);
    }

    fn party(&mut self, command: PartyCommand) {
        party::apply(&command, &mut self.simulation);
    }

    fn movie(&mut self, command: MovieCommand) {
        movie::apply(
            &command,
            &mut self.simulation,
            &mut self.movie_plays,
            &mut self.movie_stops,
        );
    }

    fn battle(&mut self, command: BattleCommand) {
        battle::apply(&command, &mut self.battles);
    }

    fn background(&mut self, command: BackgroundCommand) {
        background::apply(
            command,
            &mut self.simulation,
            &mut self.backgrounds,
            &mut self.scripts.background,
        );
    }

    fn entity(&mut self, command: EntityCommand) {
        self.scripts.entity.write(FieldScript(command));
    }

    fn kawai(&mut self, command: KawaiCommand) {
        self.scripts.kawai.write(FieldScript(command));
    }

    fn script_signal(&mut self, signal: ScriptSignal) {
        self.script_signals.write(FieldScriptSignal(signal));
    }

    fn animation(&mut self, command: AnimationCommand) {
        animation::apply(
            command,
            &mut self.animation_speeds,
            &mut self.scripts.animation,
        );
    }

    fn status(&mut self, operation: FieldOperation) -> OperationStatus {
        match operation {
            FieldOperation::CameraScroll => {
                let moving = self
                    .camera_window
                    .as_ref()
                    .is_some_and(|window| window.movement.is_some());
                if self.simulation.camera.move_request.is_some() || moving {
                    OperationStatus::Running
                } else {
                    OperationStatus::Done
                }
            }
            FieldOperation::Fade => match self.simulation.fade {
                ScriptFadeSlot::Idle => OperationStatus::Done,
                ScriptFadeSlot::LoadFadeIn | ScriptFadeSlot::Script => OperationStatus::Running,
            },
        }
    }

    fn entity_completions(&mut self) -> Vec<EntityCompletion> {
        self.simulation.take_completions()
    }

    fn signals(&mut self) -> Vec<VmSignal> {
        self.simulation.take_signals()
    }

    fn triggers(&mut self) -> Vec<TriggerRequest> {
        self.simulation.take_triggers()
    }

    fn entity_position(&self, entity: &EntityIndex) -> Option<EntityPosition> {
        movement::position(entity, &self.movements, &self.simulation)
    }

    fn entity_direction(&self, entity: &EntityIndex) -> FieldRotation {
        movement::direction(entity, &self.movements, &self.simulation)
    }
}

impl FieldHostParams<'_, '_> {
    /// Forgets the direction commands of the previous tick; runs before each
    /// field VM tick.
    pub(crate) fn begin_tick(&mut self) {
        movement::begin_tick(&mut self.movements);
    }
}
