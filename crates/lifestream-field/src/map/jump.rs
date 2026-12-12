//! Field map-jump transition systems.
//!
//! VM map commands and FLD exit triggers are routed into [`FieldMapJumpMessage`].
//! Field destinations prepare their archive and placement before the map fade.
//! World destinations wait for that fade before requesting a candidate scene.
//! [`FieldDeparture`] holds the accepted departure. A map or world jump holds
//! the source in [`FieldPhase::Paused`] until the fade completes.

use super::FieldMapList;
use crate::input::FieldInputStatus;
use crate::{
    body::FieldBody,
    data::{load_field, FieldDataTransforms},
    entity::FieldEntity,
    field_insert_loaded_data,
    map::walkmesh::{FieldWalkmesh, WalkmeshID},
    model::FieldModel,
    movement::{
        rotation::{FieldRotationQuatExt, FieldVmDirectionAuthorityFrame},
        FieldMovementControlMessage,
    },
    movie::FieldMovieCompletionMessage,
    vm::FieldVmResource,
    FieldExitFrame, FieldPhase, FieldStart,
};
use lifestream_app::game::entrance::WorldEntranceShuffle;
use lifestream_app::game::{scene::WorldArrival, GameMemory};
use lifestream_app::vfs::VFS;
use lifestream_ui::fade::{
    FadeCompletionMessage, FadeLayer, FadeMessage, FadeOverlay, FadeOwner, FadeRequestMessage,
};

use bevy::{
    ecs::message::{MessageReader, MessageWriter},
    prelude::*,
};
use lifestream_formats::FLD;
use lifestream_types::FrameDuration;
use lifestream_vm_field::FieldRotation;
use log::{info, warn};

/// Field-frame duration for the engine map-transition fade-out.
///
/// Map transitions use a `0x22` field-frame fade before handing
/// control to the destination field loader.
const FIELD_MAP_JUMP_FADE_OUT_FRAMES: u16 = 0x22;

/// Highest map id that targets a world-map transition.
pub const WORLD_MAP_MAX_MAP_ID: u16 = 64;

/// Requires native saved placement to validate before field activation.
/// The save service installs this marker; spawn application consumes it after init gating.
#[derive(Resource)]
pub struct ValidateSavedPlacement;

/// Placement rule for a map-jump spawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldMapJumpPlacement {
    /// Applies X/Y/walkmesh only when post-init movement control is enabled.
    GatedByMovementControl,
    /// Applies X/Y/walkmesh regardless of post-init movement-control state.
    Always,
}

/// Stores the spawn point requested by an accepted map jump.
///
/// This resource is written before the old map fades out and remains present
/// through [`FieldPhase::Paused`], [`FieldPhase::Exit`], and
/// [`FieldPhase::Load`]. The data-loaded startup pass consumes it after
/// init script calls have assigned the player-controlled field entity for the
/// target field. The raw facing direction is always applied. The
/// X/Y/walkmesh fields are controlled by [`FieldMapJumpPlacement`]. Z is
/// projected from X/Y on the target walkmesh triangle.
#[derive(Resource, Debug, Clone)]
pub struct FieldMapJumpSpawn {
    /// Target X coordinate in field units in Bevy field space.
    pub x: i16,
    /// Target Y coordinate in field units in Bevy field space.
    pub y: i16,
    /// Target walkmesh triangle id from the map-jump request.
    pub walkmesh: u16,
    /// Target facing direction using the raw `0..=255` full-turn representation.
    pub direction: FieldRotation,
    /// Rule deciding whether X/Y/walkmesh placement and projected Z apply after init scripts.
    pub placement: FieldMapJumpPlacement,
}

/// Holds how the field leaves, from the accepted request until the next field
/// or scene takes over.
///
/// While it exists, the field accepts no further map jump.
///
/// | Variant | Inserted by | Ends |
/// |---|---|---|
/// | [`Self::Map`] | [`field_map_jump_apply_messages`] | [`field_map_jump_finalize_cleanup`] when [`FieldPhase::Exit`] starts |
/// | [`Self::WorldFade`] | [`field_map_jump_apply_messages`] | [`field_map_jump_complete_pending`] replaces it with [`Self::HandedOff`] |
/// | [`Self::HandedOff`] | the world fade completion, a world jump after a movie, a minigame request | [`field_release_handoff`] when the field leaves the scene stack |
///
/// A field data load removes a [`Self::Map`] or [`Self::WorldFade`]
/// departure. The `lifestream` save service reads the insertion of
/// [`Self::Map`] to mark a field autosave.
#[derive(Resource, Debug)]
pub enum FieldDeparture {
    /// Map jump accepted; the target [`crate::Field`] data is staged. A
    /// [`FieldMapJumpSpawn`] resource is present only when the source requested
    /// explicit destination placement.
    Map {
        /// Target field archive name loaded from [`FieldMapList`].
        target_field_name: String,
        /// Transition behavior selected when the map jump was accepted.
        transition: FieldMapJumpTransition,
    },
    /// World map jump waiting for the field overlay fade to black.
    WorldFade {
        /// Incoming world destination passed to the world arrival after the fade.
        destination: u16,
    },
    /// The world map or a minigame took the window. The field frame stops, so
    /// fixed catch-up ticks before the director applies the scene request in
    /// [`Last`] do not change memory.
    HandedOff(FieldHandoff),
}

/// Names the scene that took the window from the field.
#[derive(Debug, PartialEq, Eq)]
pub enum FieldHandoff {
    /// The world map accepted a world arrival.
    World,
    /// A minigame scene was requested.
    Minigame,
}

/// Stores whether a map jump was accepted during the current fixed frame.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub(crate) struct FieldMapJumpStartedFrame {
    /// Whether [`field_map_jump_apply_messages`] accepted a map jump this fixed frame.
    pub(crate) started: bool,
}

/// Transition behavior used by an accepted map jump.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldMapJumpTransition {
    /// Waits for the engine overlay fade-to-black before cleanup starts.
    FadeToBlack,
    /// Starts cleanup without requesting an engine overlay fade-to-black.
    Immediate,
}

/// Requests a map jump from the loaded field to another field.
///
/// Produced by the field script host and FLD exit trigger system. The
/// message is transient; accepted jumps store their target field data in
/// [`crate::Field`], their optional spawn point in [`FieldMapJumpSpawn`], and
/// their fade wait in [`FieldDeparture`].
#[derive(Message, Debug, Clone)]
pub struct FieldMapJumpMessage {
    /// Target map id indexed into [`FieldMapList`].
    pub field: u16,
    /// Target spawn placement, or [`None`] when destination init scripts place the player.
    pub spawn: Option<FieldMapJumpSpawn>,
}

/// Applies accepted map-jump requests by selecting and starting the transition.
///
/// A map jump that pauses the field marks the [`FieldExitFrame`] and requests
/// [`FieldPhase::Paused`]. Every accepted jump, from a script or an exit line,
/// stores the current map id as the previous field id that `LSTMP` reads in the
/// destination field. Requests are ignored while a [`FieldDeparture`] exists.
/// A jump to the world map arrives where [`WorldEntranceShuffle::arrival`]
/// sends it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn field_map_jump_apply_messages(
    mut commands: Commands,
    mut messages: MessageReader<FieldMapJumpMessage>,
    map_list: Res<FieldMapList>,
    departure: Option<Res<FieldDeparture>>,
    vfs_res: Res<VFS>,
    transforms: Res<FieldDataTransforms>,
    mut fade_writer: MessageWriter<FadeMessage>,
    mut control_writer: MessageWriter<FieldMovementControlMessage>,
    mut movie_completions: MessageReader<FieldMovieCompletionMessage>,
    mut started_frame: ResMut<FieldMapJumpStartedFrame>,
    mut exit: ResMut<FieldExitFrame>,
    mut next_state: ResMut<NextState<FieldPhase>>,
    mut memory: ResMut<GameMemory>,
    field_vm: Option<Res<FieldVmResource>>,
    mut overlays: Query<&mut FadeOverlay>,
    (mut completions, shuffle): (
        MessageWriter<FadeCompletionMessage>,
        Res<WorldEntranceShuffle>,
    ),
) -> Result {
    let current_field_id = field_vm.map(|field_vm| field_vm.vm.current_field_id());

    let mut movie_completed = false;
    for _message in movie_completions.read() {
        movie_completed = true;
    }

    if let Some(departure) = departure {
        for message in messages.read() {
            warn!(
                "Ignored MapJump to map id {} during the departure {:?}",
                message.field, *departure
            );
        }
        return Ok(());
    }

    let mut map_jump_started = false;
    for message in messages.read() {
        if message.field <= WORLD_MAP_MAX_MAP_ID {
            let destination = shuffle.arrival(message.field);
            if destination != message.field {
                info!(
                    "Shuffled world arrival {} arrives at {destination}",
                    message.field
                );
            }
            if !map_jump_started {
                if let Some(current_field_id) = current_field_id {
                    memory.memory.set_last_field_id(current_field_id);
                }
                if movie_completed || skip_map_jump_fade(&mut overlays, &mut completions) {
                    commands.insert_resource(WorldArrival::Field { destination });
                    commands.insert_resource(FieldDeparture::HandedOff(FieldHandoff::World));
                    next_state.set(FieldPhase::Exit);
                } else {
                    commands.insert_resource(FieldDeparture::WorldFade { destination });
                    fade_writer.write(FadeMessage {
                        layer: FadeLayer::FieldOverlay,
                        owner: FadeOwner::MapJump,
                        request: FadeRequestMessage::FieldMapTransitionToBlack {
                            duration: FrameDuration(FIELD_MAP_JUMP_FADE_OUT_FRAMES),
                        },
                    });
                    next_state.set(FieldPhase::Paused);
                    started_frame.started = true;
                    exit.requested = true;
                }
                map_jump_started = true;
            }
            continue;
        }

        if map_jump_started {
            warn!(
                "Ignored additional MapJump to map id {} because a map jump already started this frame",
                message.field
            );
            continue;
        }

        let target_field_name = map_list.field_name_for_map_id(message.field)?;
        let target_field = load_field(&vfs_res, &target_field_name, &memory.memory, &transforms)?;
        let transition = if movie_completed || skip_map_jump_fade(&mut overlays, &mut completions) {
            FieldMapJumpTransition::Immediate
        } else {
            FieldMapJumpTransition::FadeToBlack
        };

        field_insert_loaded_data(&mut commands, &vfs_res, target_field, message.field, None)?;
        if let Some(current_field_id) = current_field_id {
            memory.memory.set_last_field_id(current_field_id);
        }
        if let Some(spawn) = &message.spawn {
            commands.insert_resource(spawn.clone());
        }
        commands.insert_resource(FieldDeparture::Map {
            target_field_name: target_field_name.clone(),
            transition,
        });

        control_writer.write(FieldMovementControlMessage { enabled: false });
        if transition == FieldMapJumpTransition::FadeToBlack {
            fade_writer.write(FadeMessage {
                layer: FadeLayer::FieldOverlay,
                owner: FadeOwner::MapJump,
                request: FadeRequestMessage::FieldMapTransitionToBlack {
                    duration: FrameDuration(FIELD_MAP_JUMP_FADE_OUT_FRAMES),
                },
            });
        }
        next_state.set(FieldPhase::Paused);
        started_frame.started = true;
        exit.requested = true;

        info!(
            "Started MapJump to {} from map id {} with {:?} transition",
            target_field_name, message.field, transition
        );
        map_jump_started = true;
    }
    Ok(())
}

/// Returns whether a held script fade skips the transition fade of a starting map jump.
///
/// Runs once per started map jump. When the fade is skipped, the field overlay
/// turns black at once, so the paused frames before the next field loads show
/// the load black instead of the field under a script fade that has not drawn
/// yet. The completion of a fade that the reset ends is written for its owner.
fn skip_map_jump_fade(
    overlays: &mut Query<&mut FadeOverlay>,
    completions: &mut MessageWriter<FadeCompletionMessage>,
) -> bool {
    let skip = overlays
        .iter_mut()
        .find(|overlay| overlay.layer == FadeLayer::FieldVm)
        .is_some_and(|mut overlay| overlay.state.skips_map_jump_fade());
    if !skip {
        return false;
    }
    for mut overlay in overlays.iter_mut() {
        if overlay.layer != FadeLayer::FieldOverlay {
            continue;
        }
        if let Some(owner) = overlay.state.reset_for_field_load() {
            completions.write(FadeCompletionMessage {
                layer: FadeLayer::FieldOverlay,
                owner,
            });
        }
    }
    true
}

/// Clears the accepted-map-jump marker before transition selection runs.
pub(crate) fn field_map_jump_reset_started_frame(
    mut started_frame: ResMut<FieldMapJumpStartedFrame>,
) {
    started_frame.started = false;
}

/// Completes a field cleanup or submits a world candidate after the fade.
///
/// Runs in [`FieldPhase::Paused`]. An immediate map jump enters
/// [`FieldPhase::Exit`] at once. A map jump with a fade enters it on the
/// completion of its [`FadeOwner::MapJump`] fade. A world jump inserts the world arrival on that
/// completion, hands the field to the world map and enters [`FieldPhase::Exit`].
pub(crate) fn field_map_jump_complete_pending(
    mut commands: Commands,
    mut messages: MessageReader<FadeCompletionMessage>,
    departure: Option<Res<FieldDeparture>>,
    mut next_state: ResMut<NextState<FieldPhase>>,
) {
    let Some(departure) = departure else {
        return;
    };
    if let FieldDeparture::Map {
        transition: FieldMapJumpTransition::Immediate,
        ..
    } = *departure
    {
        messages.clear();
        next_state.set(FieldPhase::Exit);
        return;
    }

    let mut fade_completed = false;
    for message in messages.read() {
        if message.owner == FadeOwner::MapJump {
            fade_completed = true;
        }
    }
    if !fade_completed {
        return;
    }
    match *departure {
        FieldDeparture::Map { .. } => next_state.set(FieldPhase::Exit),
        FieldDeparture::WorldFade { destination } => {
            commands.insert_resource(WorldArrival::Field { destination });
            commands.insert_resource(FieldDeparture::HandedOff(FieldHandoff::World));
            next_state.set(FieldPhase::Exit);
        }
        FieldDeparture::HandedOff(_) => {}
    }
}

/// Finalizes a pending map jump after the outgoing field scene is removed.
///
/// Runs when [`FieldPhase::Exit`] is entered. The old field scene is
/// removed by state-scoped entity cleanup in the same transition, and this
/// system updates map-owned resources before the next
/// [`FieldPhase::Load`] setup pass starts. A field that handed the window to
/// the world map or a minigame stays in [`FieldPhase::Exit`] until the next
/// scene replaces it on the scene stack.
pub(crate) fn field_map_jump_finalize_cleanup(
    mut commands: Commands,
    departure: Option<Res<FieldDeparture>>,
    mut start: FieldStart,
) {
    // A field that hands over to the world map or a minigame waits in this
    // phase; it releases its departure when it leaves the scene stack.
    let Some(FieldDeparture::Map {
        target_field_name, ..
    }) = departure.as_deref()
    else {
        return;
    };

    info!("Completing map jump to {target_field_name}");

    commands.remove_resource::<FieldDeparture>();
    start.enter_load();
}

/// Removes the departure when the field leaves the scene stack.
///
/// The world map or a minigame can replace the field before it reaches
/// [`FieldPhase::Exit`]; the next field must start without a departure.
pub(crate) fn field_release_handoff(
    mut commands: Commands,
    departure: Option<Res<FieldDeparture>>,
) {
    let Some(departure) = departure else {
        return;
    };
    match &*departure {
        FieldDeparture::HandedOff(FieldHandoff::World) => {
            info!("Field handed over to the world map")
        }
        FieldDeparture::HandedOff(FieldHandoff::Minigame) => {
            info!("Field handed over to a minigame")
        }
        FieldDeparture::Map { .. } | FieldDeparture::WorldFade { .. } => {}
    }
    commands.remove_resource::<FieldDeparture>();
}

/// Clears map-jump transition resources before a field data load.
///
/// A [`FieldDeparture::HandedOff`] departure stays, so the field frame stays
/// stopped until the field leaves the scene stack.
pub(crate) fn field_map_jump_clear_pending(commands: &mut Commands) {
    // The check runs when the command queue applies, so a departure that an
    // earlier command of the same queue inserted is seen.
    commands.queue(|world: &mut World| {
        if !matches!(
            world.get_resource::<FieldDeparture>(),
            Some(FieldDeparture::HandedOff(_))
        ) {
            world.remove_resource::<FieldDeparture>();
        }
    });
    commands.remove_resource::<FieldMapJumpSpawn>();
}

/// Builds a startup spawn at the center of a loaded field walkmesh triangle.
///
/// The requested walkmesh id defaults to `0`. Values past the loaded
/// walkmesh range clamp to the highest available triangle id and produce a
/// warning. Returns [`None`] when the target field has no walkmesh triangles,
/// leaving field init scripts as the only placement authority.
pub fn field_map_jump_spawn_from_walkmesh_center(
    field_name: &str,
    field: &FLD,
    requested_walkmesh: Option<u16>,
) -> Option<FieldMapJumpSpawn> {
    let requested_walkmesh = requested_walkmesh.unwrap_or_default();
    let Some(highest_index) = field.walkmesh.len().checked_sub(1) else {
        warn!(
            "Startup field {} has no walkmesh triangles, so no generated spawn was created",
            field_name
        );
        return None;
    };

    let mut selected_index = usize::from(requested_walkmesh);
    if selected_index > highest_index {
        warn!(
            "Startup field {} requested walkmesh {} but only ids 0..{} exist; using {}",
            field_name, requested_walkmesh, highest_index, highest_index
        );
        selected_index = highest_index;
    }

    let Ok(selected_walkmesh) = u16::try_from(selected_index) else {
        warn!(
            "Startup field {} selected walkmesh index {} cannot be represented as u16",
            field_name, selected_index
        );
        return None;
    };
    let Some(sector) = field.walkmesh.get(selected_index) else {
        warn!(
            "Startup field {} selected missing walkmesh index {}",
            field_name, selected_index
        );
        return None;
    };

    let vertices = &sector.area.vertices;
    let center_x =
        (i32::from(vertices[0].x) + i32::from(vertices[1].x) + i32::from(vertices[2].x)) / 3;
    let center_y =
        (i32::from(vertices[0].y) + i32::from(vertices[1].y) + i32::from(vertices[2].y)) / 3;
    let Ok(x) = i16::try_from(center_x) else {
        warn!(
            "Startup field {} walkmesh {} center X {} is outside i16",
            field_name, selected_walkmesh, center_x
        );
        return None;
    };
    let Ok(y) = i16::try_from(center_y) else {
        warn!(
            "Startup field {} walkmesh {} center Y {} is outside i16",
            field_name, selected_walkmesh, center_y
        );
        return None;
    };

    Some(FieldMapJumpSpawn {
        x,
        y,
        walkmesh: selected_walkmesh,
        direction: FieldRotation::from_raw(0),
        placement: FieldMapJumpPlacement::Always,
    })
}

/// Applies a pending map-jump spawn point to the player-controlled field model.
///
/// Runs during the data-loaded startup [`crate::FieldDataLoadedSystems::VmApply`] phase.
/// Runs after init script calls have placed entities. When a transition carries
/// no [`FieldMapJumpSpawn`], destination init-script placement remains
/// authoritative. Transition spawns always apply facing, but X/Y/walkmesh and
/// projected Z are skipped when [`FieldMapJumpPlacement::GatedByMovementControl`]
/// is used and init scripts leave movement control disabled.
pub(crate) fn field_map_jump_apply_spawn(
    mut commands: Commands,
    spawn: Option<Res<FieldMapJumpSpawn>>,
    input_status: Res<FieldInputStatus>,
    mut vm_direction_authority: ResMut<FieldVmDirectionAuthorityFrame>,
    mut field_models: Query<(&FieldEntity, &mut FieldBody), With<FieldModel>>,
    walkmeshes: Res<FieldWalkmesh>,
    validate: Option<Res<ValidateSavedPlacement>>,
    mut next_state: ResMut<NextState<FieldPhase>>,
) {
    let Some(spawn) = spawn else {
        return;
    };

    let apply_position = match &spawn.placement {
        FieldMapJumpPlacement::GatedByMovementControl => input_status.movement_control_enabled(),
        FieldMapJumpPlacement::Always => true,
    };
    let walkmesh_id = WalkmeshID::from_raw_u16(spawn.walkmesh);
    let walkmesh = walkmeshes.triangle(&walkmesh_id);

    let x = f32::from(spawn.x);
    let y = f32::from(spawn.y);

    if validate.is_some() {
        commands.remove_resource::<ValidateSavedPlacement>();
        if apply_position
            && walkmesh
                .and_then(|triangle| triangle.project_z_from_xy(x, y))
                .is_none()
        {
            warn!(
                "Saved placement cannot project onto walkmesh {}",
                spawn.walkmesh
            );
            next_state.set(FieldPhase::Failed);
            return;
        }
    }

    let Some((field_entity, mut body)) = field_models
        .iter_mut()
        .find(|(field_entity, _)| field_entity.player_controlled)
    else {
        if validate.is_some() && apply_position {
            warn!("Saved placement has no player-controlled model");
            next_state.set(FieldPhase::Failed);
        }
        return;
    };

    if apply_position {
        let mut position = body.position;
        position.x = x;
        position.y = y;

        match walkmesh {
            Some(triangle) => {
                body.walkmesh = Some(walkmesh_id);
                match triangle.project_z_from_xy(x, y) {
                    Some(z) => position.z = z,
                    None => {
                        position.z = 0.0;
                        warn!(
                            "Placed map-jump target for entity {} on walkmesh {} with fallback Z because the triangle is vertical",
                            field_entity.entity_index,
                            spawn.walkmesh
                        );
                    }
                }
            }
            None => {
                body.walkmesh = None;
                position.z = 0.0;
                warn!(
                    "Placed map-jump target for entity {} without walkmesh {} because the triangle is missing",
                    field_entity.entity_index, spawn.walkmesh
                );
            }
        }
        body.place(position);
    }

    body.face(spawn.direction.to_quat());
    vm_direction_authority
        .entity_indices
        .push(field_entity.entity_index.clone());

    commands.remove_resource::<FieldMapJumpSpawn>();
}
