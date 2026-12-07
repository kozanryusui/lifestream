//! Applies fade requests for the field layers and sends fixed-clock completion to the VM.
//!
//! The field lifecycle resets overlays and seeds load fades. The menu crate
//! applies the menu overlay. Presentation and
//! material updates remain owned by the renderer.

use crate::{
    movie::FieldMovieState,
    quirks,
    simulation::{FieldSimulation, ScriptFadeSlot},
    vm::FieldVmResource,
    FieldDataLoadedSystems, FieldFrameSystems, FieldPhase, FieldVmSystems,
};
use bevy::ecs::message::{MessageReader, MessageWriter, Messages};
use bevy::prelude::*;
use lifestream_app::scene::FieldScene;
use lifestream_types::{FadeProfile, TimedFadeKind};
use lifestream_types::{FrameDuration, FRAME};
use lifestream_ui::fade::{
    fade_overlay_sync_materials, FadeColor, FadeCompletionMessage, FadeLayer, FadeMessage,
    FadeOverlay, FadeOwner, FadeRequest, FadeRequestMessage, FadeSystems,
};
use log::info;

/// FF7 frame count of the engine-driven fade-in seeded at every field
/// load. The engine uses a 32-frame alpha fade-in after the field has
/// finished loading.
const FIELD_ENGINE_FADE_IN_FRAMES: u16 = 32;

/// Registers field lifecycle resets and fixed request/completion ordering.
pub(super) fn configure(app: &mut App) {
    app.add_systems(
        OnEnter(FieldPhase::Load),
        (fade_reset_field_for_load, fade_overlay_sync_materials)
            .chain()
            .in_set(FieldDataLoadedSystems::ClearTransient),
    )
    .add_systems(OnEnter(FieldPhase::Ready), fade_emit_field_engine_fade_in)
    .add_systems(
        OnExit(FieldScene),
        (fade_clear_unloaded_field, fade_overlay_sync_materials).chain(),
    )
    .add_systems(
        FixedUpdate,
        fade_apply_messages
            .in_set(FieldVmSystems::VmApply)
            .in_set(FadeSystems::ApplyRequests)
            .run_if(in_state(FieldPhase::Ready).or_else(in_state(FieldPhase::Paused))),
    )
    .add_systems(
        FixedUpdate,
        (fade_advance_field_layers, fade_finalize_completions)
            .chain()
            .in_set(FieldFrameSystems::StateUpdate)
            .in_set(FadeSystems::FinalizeCompletion)
            .run_if(in_state(FieldPhase::Ready).or_else(in_state(FieldPhase::Paused))),
    );
}

/// Emits the engine-driven fade-in from black after a field finishes
/// loading.
///
/// The fade-in takes the script fade slot, so a `FADEW` in the first frames
/// waits for it. Field `bigwheel` depends on this: at the start of Tifa's
/// date, Cloud's main script places him while entity `dic` waits in `FADEW`,
/// before it requests his first move.
fn fade_emit_field_engine_fade_in(
    mut fade_writer: MessageWriter<FadeMessage>,
    mut simulation: ResMut<FieldSimulation>,
) {
    info!("Emitting engine fade-in for newly loaded field");
    simulation.fade = ScriptFadeSlot::LoadFadeIn;

    fade_writer.write(FadeMessage {
        layer: FadeLayer::FieldOverlay,
        owner: FadeOwner::FieldLoad,
        request: FadeRequestMessage::FieldLoadFadeIn {
            duration: FrameDuration(FIELD_ENGINE_FADE_IN_FRAMES),
        },
    });
}

/// Resets field fade state when a new field enters the load pass.
///
/// Runs in [`FieldDataLoadedSystems::ClearTransient`], before init scripts
/// dispatch their commands. A later run would discard init-script fades, such
/// as the instant black fade that `md1stin` sets before its opening movie.
///
/// Pending messages of the previous field are dropped. A fade that still runs
/// ends with a completion for its owner, so a menu transition that waits for
/// its field fade-in ends with the field it covered.
fn fade_reset_field_for_load(
    mut fade_messages: ResMut<Messages<FadeMessage>>,
    mut fade_completions: ResMut<Messages<FadeCompletionMessage>>,
    mut overlays: Query<&mut FadeOverlay>,
) {
    fade_messages.clear();
    fade_completions.clear();
    for mut overlay in overlays.iter_mut() {
        let ended = match overlay.layer {
            FadeLayer::FieldOverlay => overlay.state.reset_for_field_load(),
            FadeLayer::FieldVm | FadeLayer::MenuOverlay => overlay.state.reset_transparent(),
        };
        if let Some(owner) = ended {
            fade_completions.write(FadeCompletionMessage {
                layer: overlay.layer,
                owner,
            });
        }
    }
}

/// Clears field overlays on entering [`FieldPhase::Inactive`] so title rendering is visible.
///
/// A fade that still runs ends with a completion for its owner, so a menu
/// transition that waits for its field fade-in ends when the field exits.
fn fade_clear_unloaded_field(
    mut overlays: Query<&mut FadeOverlay>,
    mut completions: MessageWriter<FadeCompletionMessage>,
) {
    for mut overlay in &mut overlays {
        if matches!(overlay.layer, FadeLayer::FieldVm | FadeLayer::FieldOverlay) {
            if let Some(owner) = overlay.state.reset_transparent() {
                completions.write(FadeCompletionMessage {
                    layer: overlay.layer,
                    owner,
                });
            }
        }
    }
}

/// Applies incoming [`FadeMessage`]s for the field layers in the fixed field frame.
///
/// A script fade-in of types 1, 5, 7 or 9 that starts while a field movie
/// plays clears at once, because the original ends these fades on their first
/// step while a movie runs. Field `bugin1c` relies on this: its fade-in after
/// the instant black at movie frame 1169 shows the models over the movie at once.
///
/// "Instant" profiles (clear and instant-black) emit a
/// [`FadeCompletionMessage`] in the same fixed frame they arrive so
/// blocking script waits for those profiles unblock without waiting for a
/// timed fade. A request that replaces the running fade of another owner
/// emits the completion of that fade in the same frame.
fn fade_apply_messages(
    mut messages: MessageReader<FadeMessage>,
    mut completions: MessageWriter<FadeCompletionMessage>,
    mut overlays: Query<&mut FadeOverlay>,
    field_vm: Res<FieldVmResource>,
    movie: Res<FieldMovieState>,
    mut simulation: ResMut<FieldSimulation>,
) {
    let field_name = field_vm.field_name().to_owned();

    for message in messages.read() {
        if !matches!(message.layer, FadeLayer::FieldVm | FadeLayer::FieldOverlay) {
            continue;
        }
        let Some(mut overlay) = overlays
            .iter_mut()
            .find(|overlay| overlay.layer == message.layer)
        else {
            continue;
        };

        let ended = match &message.request {
            FadeRequestMessage::Request { request }
                if message.layer == FadeLayer::FieldVm
                    && (quirks::fade::request_is_hardcoded_clear(&field_name, request)
                        || (movie.is_active()
                            && matches!(
                                &request.profile,
                                FadeProfile::Timed {
                                    kind: TimedFadeKind::ColorOverlayFadeIn
                                        | TimedFadeKind::AdditiveOverlayFadeIn
                                        | TimedFadeKind::InverseOverlayFadeIn
                                        | TimedFadeKind::InverseAdditiveFadeIn,
                                    ..
                                }
                            ))) =>
            {
                overlay.state.apply_message(
                    &message.owner,
                    &FadeRequestMessage::Request {
                        request: FadeRequest {
                            color: FadeColor { r: 0, g: 0, b: 0 },
                            profile: FadeProfile::ClearInstant,
                        },
                    },
                )
            }
            request => overlay.state.apply_message(&message.owner, request),
        };

        for owner in ended {
            complete_script_fade(&owner, &mut simulation);
            completions.write(FadeCompletionMessage {
                layer: message.layer,
                owner,
            });
        }
    }
}

/// Advances the field fade layers by a 30 Hz frame before their completion check.
fn fade_advance_field_layers(mut overlays: Query<&mut FadeOverlay>) {
    for mut overlay in &mut overlays {
        if matches!(overlay.layer, FadeLayer::FieldVm | FadeLayer::FieldOverlay) {
            overlay.state.tick(FRAME);
        }
    }
}

/// Emits completion messages for the field layers from the fixed field frame.
fn fade_finalize_completions(
    mut overlays: Query<&mut FadeOverlay>,
    mut completions: MessageWriter<FadeCompletionMessage>,
    mut simulation: ResMut<FieldSimulation>,
) {
    for mut overlay in overlays.iter_mut() {
        if !matches!(overlay.layer, FadeLayer::FieldVm | FadeLayer::FieldOverlay) {
            continue;
        }
        if let Some(owner) = overlay.state.finalize_completion() {
            complete_script_fade(&owner, &mut simulation);
            completions.write(FadeCompletionMessage {
                layer: overlay.layer,
                owner,
            });
        }
    }
}

/// Ends the script fade status when the fade of `owner` that holds it ends.
///
/// A [`FadeOwner::Script`] fade ends the status. A [`FadeOwner::FieldLoad`]
/// fade ends it only while no script fade has replaced the load fade-in.
/// Fades of other owners leave it unchanged.
fn complete_script_fade(owner: &FadeOwner, simulation: &mut FieldSimulation) {
    match owner {
        FadeOwner::Script => simulation.fade = ScriptFadeSlot::Idle,
        FadeOwner::FieldLoad if matches!(simulation.fade, ScriptFadeSlot::LoadFadeIn) => {
            simulation.fade = ScriptFadeSlot::Idle;
        }
        FadeOwner::FieldLoad | FadeOwner::MapJump | FadeOwner::Menu => {}
    }
}
