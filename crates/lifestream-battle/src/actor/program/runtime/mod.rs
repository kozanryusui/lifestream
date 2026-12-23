//! Selects actor streams and executes motion, placement and control instructions.
//!
//! Selection establishes checked model-table entries. Fixed execution runs before
//! motion advancement and resumes fetching after the preceding clip completes.
//! Raw marker scans retain byte-counter behavior. Unsupported operations mark
//! the invocation for fixed recovery, which logs and releases failed execution.
//!
//! # Instruction families
//!
//! | Module | Instructions |
//! | --- | --- |
//! | this module | Stream selection, the fetch loop, home latches, display restore and motion selection |
//! | `control` | Child streams, model replacement, camera gates and effect waits |
//! | `movement` | Cover, links, target and arrangement placement and movement tracks |
//! | `presentation` | Display, sound, palette, screen, cue, appearance and camera operations |

mod control;
mod movement;
mod presentation;

use super::state::{
    ActorProgram, ActorReleased, ActorWait, AnimationBinding, ChildStreams, MotionPhase,
    ProgramCursor, ProgramId, ProgramPhase, ProgramState, ReleaseLevel, WaitPreset,
};
use super::step::{self, stream_entry, ProgramYield};
use super::{binding, internal};
use crate::actor::placement::{PlacementData, PlacementDataItem, PlacementDataReadOnlyItem};
use crate::{
    action::target::FormationGroup,
    actor::{
        appearance::ActorDisplay,
        assets::ActorModels,
        motion::{ActorMotion, MotionClock, MotionJoint, MotionPlayback},
        placement::{cover::CoverSubject, ActorExtent, ActorRole, FormationArrangement},
        points::PointBindings,
        pose::IdlePose,
        staging::FrozenStatus,
        substream, tracks,
    },
    camera::CameraGate,
    combatant::{status::StatusState, ActorIdentity, ActorSource},
    effect::{
        control::EffectControl,
        dispatch::visual::{VisualModePlayback, VisualModeRequest},
        runtime::{completion::EffectDrained, invocation::EffectFault},
    },
    menu::hud::label::LabelHold,
    presentation::{
        action::{ActionPlayback, PlaybackActor, PlaybackBindings},
        cue::{ResultCueFlag, ResultDelivery},
        resources::{DisplayedActor, RemovalSettled},
        selection::EffectFamily,
    },
    turn::clock::TimerHolds,
};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::{
    ecs::{query::QueryData, system::SystemParam},
    prelude::*,
};
use lifestream_formats::{battle::StreamSlot, StatusEffect};

/// Lists the actor components that stream execution reads and changes.
#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct ActorData {
    entity: Entity,
    identity: &'static ActorIdentity,
    binding: &'static AnimationBinding,
    points: &'static PointBindings,
    program: &'static mut ActorProgram,
    wait: &'static mut ActorWait,
    phase: &'static mut MotionPhase,
    state: &'static mut ProgramState,
    idle: Option<&'static IdlePose>,
    statuses: Option<&'static StatusState>,
}

/// Supplies the components and resources that actor instructions read and change.
#[derive(SystemParam)]
pub(crate) struct ProgramParams<'w, 's> {
    /// Spawns requests and inserts instruction results.
    commands: Commands<'w, 's>,
    /// Announces the first release of an invocation.
    releases: MessageWriter<'w, ActorReleased>,
    /// Supplies motion clips for motion selection.
    motions: Res<'w, Assets<ActorMotion>>,
    /// Supplies displayed actor values for appearance instructions.
    displayed: Query<'w, 's, &'static DisplayedActor>,
    /// Supplies actor extents for placement.
    extents: Query<'w, 's, &'static ActorExtent>,
    /// Supplies and changes actor display controls.
    displays: Query<'w, 's, &'static mut ActorDisplay>,
    /// Supplies and changes weapon motion joints.
    joints: Query<'w, 's, &'static mut MotionJoint>,
    /// Supplies the playback scope of acting actors.
    participants: Query<'w, 's, &'static PlaybackActor>,
    /// Supplies the cover state of covering actors.
    cover_subjects: Query<'w, 's, &'static CoverSubject>,
    /// Supplies the animated actors that accept child streams, including idle actors.
    child_streams: Query<
        'w,
        's,
        (Entity, &'static ActorIdentity),
        (With<ChildStreams>, With<AnimationBinding>),
    >,
    /// Supplies playback scopes and changes their result cues.
    scopes: Query<
        'w,
        's,
        (
            &'static PlaybackBindings,
            &'static ActionPlayback,
            &'static mut ResultCueFlag,
            &'static mut ResultDelivery,
        ),
    >,
    /// Supplies and changes actor placements.
    placements: Query<'w, 's, PlacementData>,
    /// Selects actors whose removal from the battle has settled.
    removed: Query<'w, 's, (), With<RemovalSettled>>,
    /// Supplies and changes effect controls of playback scopes.
    effects: Query<'w, 's, &'static mut EffectControl>,
    /// Supplies the playback scopes of strike visuals that have not drained.
    strike_visuals: Query<
        'w,
        's,
        &'static ChildOf,
        (
            Or<(With<VisualModeRequest>, With<VisualModePlayback>)>,
            Without<EffectDrained>,
            Without<EffectFault>,
        ),
    >,
    /// Supplies and changes camera gates of playback scopes.
    camera_gates: Query<'w, 's, &'static mut CameraGate>,
}

/// Holds the scene root state that instruction handlers read and change.
struct Root<'a> {
    /// Scene root entity.
    entity: Entity,
    /// Actor model catalog with program arenas and motion banks.
    catalog: &'a ActorModels,
    /// Motion stagger counter that persists across battles.
    phase: Mut<'a, ProgramPhase>,
    /// Scene wait preset.
    wait_preset: Mut<'a, WaitPreset>,
    /// Formation arrangement of the battle.
    arrangement: &'a FormationArrangement,
    /// Battle timer holds; absent outside timed scenes.
    holds: Option<Mut<'a, TimerHolds>>,
    /// Whether the first arrangement movement played its run sound.
    run_sound: bool,
    /// Target label hold; absent before the HUD exists.
    label_hold: Option<Mut<'a, LabelHold>>,
    /// Whether no enemy remains on the first outer side of a pincer arrangement.
    first_side_cleared: bool,
}

/// Holds the running actor's values and invocation state.
struct Running<'a> {
    /// Actor placement entity.
    actor: Entity,
    /// Actor lane; party lanes are zero through three.
    lane: usize,
    /// Actor identity.
    identity: &'a ActorIdentity,
    /// Actor statuses; absent for previews.
    statuses: Option<&'a StatusState>,
    /// Model binding of the actor.
    binding: &'a AnimationBinding,
    /// Model point bindings of the actor.
    points: &'a PointBindings,
    /// Idle pose of the actor.
    idle: Option<&'a IdlePose>,
    /// Invocation cursor and release state.
    program: Mut<'a, ActorProgram>,
    /// Wait counters.
    wait: Mut<'a, ActorWait>,
    /// Motion phase offsets.
    preset: Mut<'a, MotionPhase>,
}

/// Holds the actor order and the released invocations of the update.
struct ActorOrder {
    /// Actor lanes and entities in lane order.
    ordered: Vec<(usize, Entity)>,
    /// Invocations that released their actor.
    released: Vec<ProgramId>,
}

///
/// Selection checks the entry before replacing state. The returned identity stays
/// authoritative until another selection changes the actor generation.
pub(crate) fn start(world: &mut World, actor: Entity, stream: u8) -> Result<ProgramId> {
    let binding = world
        .get::<AnimationBinding>(actor)
        .context("actor animation binding is absent")?;
    let model = binding.model;
    let player = binding.player;
    let generation = binding
        .generation
        .checked_add(1)
        .context("actor program generation exhausted")?;
    let mut catalogs = world.query::<&ActorModels>();
    let catalog = catalogs.single(world).context("actor catalog is absent")?;
    let scripts = catalog
        .models
        .get(model)
        .and_then(|model| model.animation.program.as_ref())
        .context("actor package has no program")?;
    let role = world
        .get::<ActorRole>(actor)
        .context("actor placement role is absent")?;
    let internal = internal::select(stream, role);
    ensure!(
        internal.is_some() || !matches!(stream, 0x2e..=0x32 | 0x34..=0x3b),
        "actor response {stream:#x} requires its engine instruction definition"
    );
    let entry = if internal.is_some() {
        0
    } else {
        stream_entry(scripts, stream)?
    };
    ensure!(
        world.get::<MotionPlayback>(player).is_some(),
        "actor motion player is absent"
    );
    let id = ProgramId { actor, generation };
    if let Some(mut binding) = world.get_mut::<AnimationBinding>(actor) {
        binding.generation = generation;
    }
    if let Some(mut playback) = world.get_mut::<MotionPlayback>(player) {
        playback.clock = MotionClock::Held;
    }
    world.entity_mut(actor).insert((
        ActorProgram {
            id,
            release: ReleaseLevel::Bound,
            child: false,
            cursor: ProgramCursor {
                stream,
                entry,
                internal,
                pc: 0,
                continuation: None,
            },
        },
        ActorWait::default(),
        ProgramState::Running,
    ));
    if world.get::<MotionPhase>(actor).is_none() {
        world.entity_mut(actor).insert(MotionPhase::default());
    }
    Ok(id)
}

/// Marks an actor whose stream another actor started in this update.
///
/// The start-child instruction inserts it when its queued start applies. The
/// catch-up pass of [`advance`] runs only marked actors, so a child selects its
/// first motion in the update of the start, together with its parent, and
/// [`clear_child_starts`] removes the marker after that pass.
#[derive(Component)]
pub(crate) struct ChildStart;

/// Removes the [`ChildStart`] markers after the catch-up pass of [`advance`].
pub(crate) fn clear_child_starts(mut commands: Commands, started: Query<Entity, With<ChildStart>>) {
    for actor in &started {
        commands.entity(actor).remove::<ChildStart>();
    }
}

/// Executes ready actor streams before motion advancement in FixedUpdate.
///
/// Motion completion from the preceding update permits instruction fetching.
/// Writes become visible to motion advancement and later point publication.
/// Explicit scene pause preserves cursors, wait counters and release latches.
/// Actors that a [`FrozenStatus`] lease selects keep their cursor, wait counters
/// and motion preset until the lease ends.
///
/// `CATCH_UP` selects the pass. The main pass runs every actor. The catch-up
/// pass runs after the queued child starts of the main pass apply and runs only
/// actors with [`ChildStart`]. A child stream therefore starts in the update of
/// its start instruction, whether its lane comes before or after its parent;
/// a child one update late drifts from the parent motion it must follow, such
/// as a chain that carries an enemy or a helicopter that carries a rider.
pub(crate) fn advance<const CATCH_UP: bool>(
    mut catalogs: Query<(
        Entity,
        &ActorModels,
        &mut WaitPreset,
        &FormationArrangement,
        Option<&mut TimerHolds>,
        Has<tracks::ArrangementRunSound>,
        Option<&mut LabelHold>,
    )>,
    mut actors: Query<ActorData>,
    mut players: Query<&mut MotionPlayback>,
    mut params: ProgramParams,
    phase: ResMut<ProgramPhase>,
    freezes: Query<&FrozenStatus>,
    started: Query<(), With<ChildStart>>,
) {
    if CATCH_UP && started.is_empty() {
        return;
    }
    let frozen: Vec<Entity> = freezes
        .iter()
        .flat_map(|freeze| freeze.actors.iter().copied())
        .collect();
    let Ok((root, catalog, wait_preset, arrangement, holds, run_sound, label_hold)) =
        catalogs.single_mut()
    else {
        return;
    };
    if holds.as_ref().is_some_and(|holds| holds.paused) {
        return;
    }
    // Pincer arrangement movement runs toward the first outer side once no enemy remains there.
    let first_side_cleared = !params.placements.iter().any(
        |PlacementDataReadOnlyItem {
             entity,
             role,
             relations,
             ..
         }| {
            // Removals and deaths count once their action has ended.
            matches!(role, ActorRole::Enemy)
                && !params.removed.contains(entity)
                && relations.is_some_and(|relations| relations.group == FormationGroup::FirstOuter)
                && actors
                    .get(entity)
                    .is_ok_and(|ActorDataReadOnlyItem { statuses, .. }| {
                        !statuses
                            .is_some_and(|statuses| statuses.settled.contains(&StatusEffect::Death))
                    })
        },
    );
    let mut ordered: Vec<_> = actors
        .iter()
        .map(
            |ActorDataReadOnlyItem {
                 entity, identity, ..
             }| {
                let lane = match &identity.source {
                    ActorSource::Preview => 0,
                    ActorSource::Party { slot, .. } => slot.index(),
                    ActorSource::Enemy { slot, .. } => usize::from(*slot) + 4,
                };
                (lane, entity)
            },
        )
        .collect();
    ordered.sort_unstable_by_key(|(lane, entity)| (*lane, entity.to_bits()));
    let released: Vec<_> = actors
        .iter()
        .filter_map(|ActorDataReadOnlyItem { program, .. }| {
            (program.release != ReleaseLevel::Bound).then_some(program.id)
        })
        .collect();
    let mut root = Root {
        entity: root,
        catalog,
        phase: phase.into(),
        wait_preset,
        arrangement,
        holds,
        run_sound,
        label_hold,
        first_side_cleared,
    };
    let mut order = ActorOrder { ordered, released };
    for (lane, actor) in order.ordered.clone() {
        let Ok(ActorDataItem {
            identity,
            binding,
            points,
            program,
            wait,
            phase: mut preset,
            mut state,
            idle,
            statuses,
            ..
        }) = actors.get_mut(actor)
        else {
            continue;
        };
        if !matches!(*state, ProgramState::Running)
            || frozen.contains(&actor)
            || (CATCH_UP && !started.contains(actor))
        {
            continue;
        }
        let Ok(mut player) = players.get_mut(binding.player) else {
            *state = ProgramState::Fault {
                description: "actor motion player is absent".to_owned(),
            };
            continue;
        };
        if !matches!(
            player.clock,
            MotionClock::Held | MotionClock::Once { finished: true, .. }
        ) {
            preset.preset = preset.preset.wrapping_add(1);
            continue;
        }
        let mut running = Running {
            actor,
            lane,
            identity,
            statuses,
            binding,
            points,
            idle,
            program,
            wait,
            preset,
        };
        let outcome = run(
            &mut params,
            &mut root,
            &mut running,
            &mut player,
            &mut order,
        );
        match outcome {
            Ok(
                ProgramYield::Continue
                | ProgramYield::Release
                | ProgramYield::LatchHome
                | ProgramYield::RestoreDisplay
                | ProgramYield::Movement { .. }
                | ProgramYield::Presentation { .. }
                | ProgramYield::Control { .. }
                | ProgramYield::RenderStream { .. },
            ) => {
                player.clock = MotionClock::Held;
                *state = ProgramState::Fault {
                    description: "actor driver returned an immediate instruction outcome"
                        .to_owned(),
                };
            }
            Ok(ProgramYield::Hold) => {
                player.clock = MotionClock::Held;
                *state = ProgramState::Held;
            }
            Ok(ProgramYield::End) => {
                player.clock = MotionClock::Held;
                *state = ProgramState::Ended;
            }
            Ok(ProgramYield::Wait | ProgramYield::Ready) => player.clock = MotionClock::Held,
            Ok(ProgramYield::Motion { .. }) => {
                running.preset.preset = running.preset.preset.wrapping_add(1)
            }
            Err(error) => {
                player.clock = MotionClock::Held;
                *state = ProgramState::Fault {
                    description: format!("{error:#}"),
                }
            }
        }
    }
}

/// Fetches and executes the actor's instructions until a motion, wait, hold or release yields.
///
/// The fetch loop stops after 256 immediate instructions with an error.
fn run(
    params: &mut ProgramParams,
    root: &mut Root,
    running: &mut Running,
    player: &mut MotionPlayback,
    order: &mut ActorOrder,
) -> Result<ProgramYield> {
    let Running {
        actor,
        lane,
        identity,
        statuses,
        binding,
        points,
        idle,
        ref mut program,
        ref mut wait,
        ref mut preset,
    } = *running;
    let catalog = root.catalog;
    let animation = &catalog
        .models
        .get(binding.model)
        .context("actor model is absent")?
        .animation;
    let scripts = animation
        .program
        .as_ref()
        .context("actor package has no program")?;
    for _ in 0..256 {
        // A released program that reaches the start of another stream ends and
        // keeps its pose. The following bytes belong to the next pass of the
        // command (2x-Cut's second strike), which only stream replacement may run.
        let position = program.cursor.entry + usize::from(program.cursor.pc);
        if program.release != ReleaseLevel::Bound
            && program.cursor.internal.is_none()
            && position != program.cursor.entry
            && scripts
                .streams
                .iter()
                .any(|slot| matches!(slot, StreamSlot::Entry { offset } if *offset == position))
        {
            return Ok(ProgramYield::End);
        }
        let yielded = step::execute(
            scripts,
            &mut program.cursor,
            wait,
            &mut root.wait_preset,
            preset,
            &mut root.phase,
            idle.map_or(0, |pose| pose.selector),
            statuses.is_some_and(|status| status.settled.contains(&StatusEffect::Small)),
            lane > 3,
        )?;
        if matches!(yielded, ProgramYield::Release | ProgramYield::Hold) {
            program.child = false;
            let bound = program.release == ReleaseLevel::Bound;
            program.release = ReleaseLevel::Completed;
            if bound {
                order.released.push(program.id);
                params.releases.write(ActorReleased {
                    program: program.id,
                });
            }
        }
        match &yielded {
            ProgramYield::Continue | ProgramYield::Release => continue,
            ProgramYield::RenderStream { bytes } => {
                params
                    .commands
                    .entity(actor)
                    .insert(substream::RenderSubstream::new(bytes.clone()));
                continue;
            }
            ProgramYield::LatchHome => {
                let PlacementDataItem {
                    mut home,
                    samples: pose,
                    ..
                } = params
                    .placements
                    .get_mut(actor)
                    .context("actor home placement is absent")?;
                home.position.x = pose.current.translation.x;
                home.position.z = pose.current.translation.z;
                continue;
            }
            ProgramYield::RestoreDisplay => {
                params
                    .displays
                    .get_mut(actor)
                    .context("actor display state is absent")?
                    .eligible = true;
                // A revived enemy accepts child streams again, as Hojo's samples do
                // for the red fade of his death.
                params.commands.entity(actor).insert(ChildStreams);
                continue;
            }
            ProgramYield::Control { operation } => {
                if let Some(yielded) =
                    control::control(params, scripts, program, order, actor, lane, operation)?
                {
                    return Ok(yielded);
                }
                continue;
            }
            ProgramYield::Movement { operation } => {
                movement::movement(params, root, program, actor, operation)?;
                continue;
            }
            ProgramYield::Presentation { operation } => {
                presentation::presentation(
                    params, root, program, actor, lane, identity, statuses, operation,
                )?;
                continue;
            }
            _ => {}
        }
        if let ProgramYield::Motion {
            selection,
            camera_gate,
        } = &yielded
        {
            if *camera_gate {
                let participant = params
                    .participants
                    .get(actor)
                    .context("actor camera motion has no playback scope")?;
                params
                    .camera_gates
                    .get_mut(participant.scope)
                    .context("actor camera gate is absent")?
                    .held = true;
            }
            let PlacementDataReadOnlyItem { role, .. } = params
                .placements
                .get(actor)
                .context("actor placement is absent")?;
            let weapon = if let Some(entity) = points.weapon {
                Some(
                    params
                        .joints
                        .get_mut(entity)
                        .context("weapon motion binding is absent")?,
                )
            } else {
                None
            };
            // A Limit's own action selects the motion bank of its effect.
            let limit = params
                .participants
                .get(actor)
                .ok()
                .and_then(|participant| params.scopes.get(participant.scope).ok())
                .filter(|(_, playback, ..)| {
                    playback.source.actor == actor
                        && matches!(playback.plan.family, EffectFamily::Limit)
                })
                .and_then(|(_, playback, ..)| playback.plan.effect);
            binding::select(
                animation,
                role,
                selection,
                &params.motions,
                player,
                weapon,
                limit,
            )?;
        }
        return Ok(yielded);
    }
    bail!(
        "actor stream {} exceeds the immediate instruction budget at PC {:#x}",
        program.cursor.stream,
        program.cursor.pc
    )
}
