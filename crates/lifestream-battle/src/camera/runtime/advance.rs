//! Starts action cameras, publishes fixed views and releases finite playback.
//!
//! This system runs after actor points publish and before action completion.
//! Action scopes own running lane state. The scene root owns the opening, wave
//! and victory programs and every finished program, which keeps its lanes and
//! live tracking and holds its view:
//!
//! | Finished program | Held view ends |
//! | --- | --- |
//! | Action camera | When its action retires; the view then blends toward the formation pose, except on stage `0x4e`. |
//! | Preset (opening, wave, actor preset) | When another camera selection replaces it. |
//! | Victory | Never; the victory view keeps priority over every action. |
//!
//! An action without a camera (camera id `-1`) stops held programs and blends
//! toward the selected formation pose; camera id `-4` keeps the held program.
//! While the player selects recipients and no battle lock holds, the rig blends
//! toward the formation pose although a program runs or holds; the program keeps
//! its clocks and its view returns when selection ends, except after an action
//! retired.
//! Faults cancel camera execution and release its continuation while combat
//! presentation continues.

use super::{
    binding::{CameraActors, CameraBindings, CameraSubject},
    lane::{self, LaneState},
    motion::CameraMotion,
    CameraProgram, CameraRuntime,
};
use crate::{
    actor::program::ActorProgram,
    camera::{
        presets,
        scene::{CameraCatalog, CameraPose, CameraRig},
        CameraContinuation, CameraGate,
    },
    combatant::BattleRoster,
    effect::screen,
    menu::state::MenuState,
    presentation::{
        action::{
            ActionPlayback, ActivePlayback, PlaybackBindings, PlaybackFault, PlaybackSubject,
        },
        sound::{SoundAnchor, SoundRequest, VoiceMode, VoiceSlot},
    },
    turn::clock::TimerHolds,
};
use lifestream_app::game::GameMemory;
use lifestream_render::model::ModelMaterial;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_state::CameraMode;
use lifestream_types::{SoundChannel, SoundPan};
use log::error;
use std::mem;

/// Advances scope and opening cameras after fixed actor publication and before action retirement.
///
/// Pause and actor camera gates hold the program. Missing bindings, unsupported
/// instructions or invalid view vectors log, remove runtime state and permit
/// camera continuation. Fixed camera settings retain formation presentation
/// while program clocks still advance to release ownership. Mandatory action
/// views, presets and stage `0x4e` override that setting. A program finishes
/// when both lanes are terminal or held by a negative wait and no motion
/// remains; it then releases continuation and moves to the root as a held
/// program. An action camera program removes the root's opening or held
/// program. Unlocked recipient selection replaces the program view with the
/// formation blend; see [`step`].
pub(crate) fn advance(
    mut commands: Commands,
    memory: Option<Res<GameMemory>>,
    mut roots: Query<
        (
            Entity,
            &mut CameraRig,
            &CameraCatalog,
            &BattleRoster,
            &mut CameraContinuation,
            Option<&mut CameraRuntime>,
            Option<&ActivePlayback>,
            Option<&mut TimerHolds>,
            Option<&PlaybackFault>,
            Option<&MenuState>,
        ),
        Without<ActionPlayback>,
    >,
    mut scopes: Query<(
        Entity,
        &ActionPlayback,
        &PlaybackBindings,
        &mut CameraContinuation,
        &CameraGate,
        Option<&mut CameraRuntime>,
    )>,
    actors: CameraActors,
    programs: Query<&ActorProgram>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) {
    let fixed = memory
        .as_deref()
        .is_some_and(|memory| memory.memory.config().settings.camera_mode() == CameraMode::Fixed);
    for (
        root,
        mut rig,
        catalog,
        roster,
        mut opening,
        mut opening_runtime,
        active,
        mut holds,
        fault,
        menu,
    ) in &mut roots
    {
        rig.samples.previous = rig.samples.current;
        rig.previous_distance = rig.pose.eye.distance(rig.pose.focus);
        if fault.is_some() || holds.as_ref().is_some_and(|holds| holds.paused) {
            continue;
        }
        let selecting = matches!(menu, Some(MenuState::Targets { .. }))
            && !holds.as_ref().is_some_and(|holds| holds.battle_locked());
        // The victory view takes priority over every action camera.
        let victory = matches!(*opening, CameraContinuation::Result { .. })
            || opening_runtime
                .as_ref()
                .is_some_and(|runtime| runtime.camera == CameraProgram::Victory);
        let scope = active
            .filter(|_| !victory)
            .and_then(|active| scopes.get_mut(active.scope).ok());
        if let Some((scope, playback, bindings, mut continuation, gate, mut runtime)) = scope {
            if rig.scope != Some(scope) {
                // The first tick of an action applies its camera selection.
                rig.scope = Some(scope);
                match *continuation {
                    CameraContinuation::Previous => *continuation = CameraContinuation::KeepCurrent,
                    CameraContinuation::KeepCurrent => {
                        // Camera id -1 stops the running and held programs.
                        *opening = CameraContinuation::KeepCurrent;
                        if opening_runtime.take().is_some() {
                            commands.entity(root).remove::<CameraRuntime>();
                        }
                    }
                    _ => {}
                }
            }
            let selection = match &*continuation {
                CameraContinuation::Selected { camera } => {
                    Some((CameraProgram::Action(*camera), None))
                }
                CameraContinuation::Preset { selector } => {
                    Some((CameraProgram::Preset, Some(*selector)))
                }
                // Victory scripts run on the scene root only.
                CameraContinuation::KeepCurrent
                | CameraContinuation::Previous
                | CameraContinuation::Result { .. } => None,
            };
            if let Some((camera, preset)) = selection {
                if gate.held {
                    continue;
                }
                if !matches!(*opening, CameraContinuation::KeepCurrent) || opening_runtime.is_some()
                {
                    *opening = CameraContinuation::KeepCurrent;
                    commands.entity(root).remove::<CameraRuntime>();
                }
                let result = (|| -> Result<Option<CameraRuntime>> {
                    let program = programs
                        .get(playback.source.actor)
                        .context("camera source actor program is absent")?;
                    ensure!(
                        program.id == playback.source,
                        "camera source invocation was replaced"
                    );
                    let mut created = if runtime.is_none() {
                        // A preset has a single eye and focus script; ordinary cameras pick a lane.
                        let (eye, focus) = match preset {
                            Some(selector) => presets::scripts(selector)?,
                            None => {
                                let CameraProgram::Action(index) = &camera else {
                                    bail!("camera program {camera:?} has no action camera");
                                };
                                let pair = catalog
                                    .bank
                                    .ordinary
                                    .get(usize::from(*index))
                                    .context("camera identity exceeds selected bank")?;
                                let lane = (playback.resolved.id.sequence % 3) as usize;
                                (
                                    pair.eye
                                        .get(lane)
                                        .context("camera eye lane is absent")?
                                        .clone(),
                                    pair.focus
                                        .get(lane)
                                        .context("camera focus lane is absent")?
                                        .clone(),
                                )
                            }
                        };
                        Some(CameraRuntime {
                            eye: LaneState::new(&eye, rig.pose.eye),
                            focus: LaneState::new(&focus, rig.pose.focus),
                            selected: match &bindings.subject {
                                PlaybackSubject::Actor(actor) => CameraSubject::Actor(*actor),
                                PlaybackSubject::Group => CameraSubject::Targets,
                            },
                            age: 0,
                            camera: camera.clone(),
                            held: false,
                        })
                    } else {
                        None
                    };
                    let instance = runtime
                        .as_deref_mut()
                        .or(created.as_mut())
                        .context("camera runtime state is absent")?;
                    let context = CameraBindings {
                        playback,
                        actors: bindings,
                        roster,
                    };
                    let complete = step(
                        instance,
                        &mut rig,
                        &mut holds,
                        catalog,
                        Some(&context),
                        &actors,
                        fixed,
                        selecting,
                    )?;
                    if mem::take(&mut instance.eye.flash) {
                        flash(&mut commands, scope, &mut meshes, &mut materials);
                    }
                    if complete {
                        return Ok(Some(instance.hold()));
                    }
                    if let Some(created) = created {
                        commands.entity(scope).insert(created);
                    }
                    Ok(None)
                })();
                match result {
                    Ok(None) => {}
                    Ok(Some(held)) => {
                        // The finished program keeps publishing from the root until
                        // another camera selection or, for action cameras, the
                        // action's retirement ends it.
                        *continuation = CameraContinuation::KeepCurrent;
                        commands.entity(scope).remove::<CameraRuntime>();
                        commands.entity(root).insert(held);
                    }
                    Err(failure) => {
                        error!("Battle camera {camera:?} aborted: {failure:#}");
                        *continuation = CameraContinuation::KeepCurrent;
                        commands.entity(scope).remove::<CameraRuntime>();
                        blend(&mut rig, catalog);
                    }
                }
                continue;
            }
        }
        // The root runs the opening, wave and victory programs and the held programs.
        let (camera, selector, lane) = match &*opening {
            CameraContinuation::Preset { selector } => (CameraProgram::Preset, *selector, None),
            CameraContinuation::Result { lane } => {
                (CameraProgram::Victory, u8::MAX, Some(usize::from(*lane)))
            }
            _ => {
                let Some(held) = opening_runtime.as_deref_mut() else {
                    blend(&mut rig, catalog);
                    continue;
                };
                // A held action view lasts while its action runs; afterwards it
                // blends toward the formation pose, except on stage 0x4e.
                let blending = match held.camera {
                    CameraProgram::Victory => false,
                    CameraProgram::Preset => selecting,
                    CameraProgram::Action(_) => {
                        selecting || (active.is_none() && !catalog.always_auto)
                    }
                };
                let result = step(
                    held, &mut rig, &mut holds, catalog, None, &actors, fixed, blending,
                );
                match result {
                    Ok(_) => {
                        if mem::take(&mut held.eye.flash) {
                            flash(&mut commands, root, &mut meshes, &mut materials);
                        }
                    }
                    Err(failure) => {
                        error!("Battle held camera {:?} aborted: {failure:#}", held.camera);
                        commands.entity(root).remove::<CameraRuntime>();
                        blend(&mut rig, catalog);
                    }
                }
                continue;
            }
        };
        let result = (|| -> Result<bool> {
            let mut created = if opening_runtime.is_none() {
                let (eye, focus) = match lane {
                    Some(lane) => (
                        catalog
                            .bank
                            .result
                            .eye
                            .get(lane)
                            .context("result camera eye lane is absent")?
                            .clone(),
                        catalog
                            .bank
                            .result
                            .focus
                            .get(lane)
                            .context("result camera focus lane is absent")?
                            .clone(),
                    ),
                    None => presets::scripts(selector)?,
                };
                Some(CameraRuntime {
                    eye: LaneState::new(&eye, rig.pose.eye),
                    focus: LaneState::new(&focus, rig.pose.focus),
                    selected: CameraSubject::Targets,
                    age: 0,
                    camera: camera.clone(),
                    held: false,
                })
            } else {
                None
            };
            let instance = opening_runtime
                .as_deref_mut()
                .or(created.as_mut())
                .context("opening camera runtime state is absent")?;
            let complete = step(
                instance,
                &mut rig,
                &mut holds,
                catalog,
                None,
                &actors,
                fixed,
                // The victory view keeps priority over recipient selection.
                selecting && camera != CameraProgram::Victory,
            )?;
            if mem::take(&mut instance.eye.flash) {
                flash(&mut commands, root, &mut meshes, &mut materials);
            }
            // The finished program stays on the root and holds its view.
            instance.held = complete;
            if let Some(created) = created {
                commands.entity(root).insert(created);
            }
            Ok(complete)
        })();
        match result {
            Ok(false) => {}
            Ok(true) => *opening = CameraContinuation::KeepCurrent,
            Err(failure) => {
                error!("Battle opening camera {selector} aborted: {failure:#}");
                *opening = CameraContinuation::KeepCurrent;
                commands.entity(root).remove::<CameraRuntime>();
                blend(&mut rig, catalog);
            }
        }
        // The first battle frame shows the opening camera after its first step,
        // without interpolating from the scene's initial view.
        if !rig.entered {
            rig.samples.previous = rig.samples.current;
            rig.previous_distance = rig.pose.eye.distance(rig.pose.focus);
            rig.entered = true;
        }
    }
}

/// Starts a camera flash under `owner`: a pale screen quad for the current update and sound `0x10c`.
///
/// Raw RGB `0xfa` per channel gives the quad color `250 / 255`; the sound plays at centered pan.
fn flash(
    commands: &mut Commands,
    owner: Entity,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
) {
    screen::spawn(
        commands,
        owner,
        Vec3::splat(250.0 / 255.0),
        false,
        meshes,
        materials,
    );
    commands.spawn((
        SoundRequest {
            anchor: SoundAnchor::Fixed {
                pan: SoundPan::center(),
            },
            sound: 0x10c,
            mode: VoiceMode::Once,
            slot: VoiceSlot::Channel(SoundChannel::Channel1),
        },
        ChildOf(owner),
    ));
}

/// Executes a camera program tick and publishes its view to `rig`.
///
/// The program's camera identity selects the view: the Fixed setting
/// publishes the formation pose, except for presets, stage `0x4e` and the
/// mandatory action views. `blending` publishes the formation blend in place
/// of the program view while the program advances; callers set it for
/// unlocked recipient selection and for held action views after their action
/// retires. Returns whether the program finished. Held programs have no
/// execution age limit.
#[allow(clippy::too_many_arguments)]
fn step(
    instance: &mut CameraRuntime,
    rig: &mut CameraRig,
    holds: &mut Option<Mut<TimerHolds>>,
    catalog: &CameraCatalog,
    bindings: Option<&CameraBindings>,
    actors: &CameraActors,
    fixed: bool,
    blending: bool,
) -> Result<bool> {
    if !instance.held {
        ensure!(instance.age < 8192, "camera execution lifetime exhausted");
        instance.age += 1;
    }
    lane::fetch(
        &mut instance.eye,
        &mut instance.selected,
        rig,
        holds,
        catalog,
        bindings,
        actors,
    )?;
    lane::fetch(
        &mut instance.focus,
        &mut instance.selected,
        rig,
        holds,
        catalog,
        bindings,
        actors,
    )?;
    let focus = instance.focus.position;
    lane::advance_motions(&mut instance.eye, actors, focus)?;
    lane::advance_motions(&mut instance.focus, actors, focus)?;
    let cut = mem::take(&mut instance.eye.cut) | mem::take(&mut instance.focus.cut);
    if blending {
        // Recipient selection takes priority over the camera identity and the
        // Fixed setting; a battle lock leaves the program view in place.
        blend(rig, catalog);
    } else {
        let pose = if fixed
            && !catalog.always_auto
            && !matches!(
                instance.camera,
                CameraProgram::Preset
                    | CameraProgram::Action(0x3b | 0x3c | 0x45 | 0x59 | 0x6d | 0x77 | 0xcb)
            ) {
            catalog
                .poses
                .get(rig.formation)
                .context("fixed camera formation pose is absent")?
                .clone()
        } else {
            CameraPose {
                eye: instance.eye.position,
                focus: instance.focus.position,
            }
        };
        let transform = pose.transform()?;
        rig.pose = pose;
        // A cut shows the new view at once instead of blending from the old one.
        if cut {
            rig.samples.previous = transform;
            rig.previous_distance = rig.pose.eye.distance(rig.pose.focus);
        }
        rig.samples.current = transform;
    }
    // A negative wait or an endless follow holds its lane far beyond any action,
    // like a terminal hold.
    Ok((instance.eye.terminal || instance.eye.wait < 0)
        && (instance.focus.terminal || instance.focus.wait < 0)
        && instance
            .eye
            .motions
            .iter()
            .chain(&instance.focus.motions)
            .all(|motion| matches!(motion, CameraMotion::Follow { .. })))
}

/// Blends retained eye/focus toward the selected formation pose on an unpaused tick.
fn blend(rig: &mut CameraRig, catalog: &CameraCatalog) {
    let Some(destination) = catalog.poses.get(rig.formation) else {
        return;
    };
    let pose = CameraPose {
        eye: rig.pose.eye.lerp(destination.eye, 0.5),
        focus: rig.pose.focus.lerp(destination.focus, 0.5),
    };
    match pose.transform() {
        Ok(transform) => {
            rig.pose = pose;
            rig.samples.current = transform;
        }
        Err(failure) => {
            error!("Battle camera return aborted: {failure:#}");
            if let Ok(transform) = destination.transform() {
                rig.pose = destination.clone();
                rig.previous_distance = destination.eye.distance(destination.focus);
                rig.samples.previous = transform;
                rig.samples.current = transform;
            }
        }
    }
}
