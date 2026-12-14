//! Replaces the defeated enemies with the following formation inside the running battle.
//!
//! A formation can name a following formation. When combat ends in a victory,
//! the outcome controller calls [`start`] instead of the ending: end scripts,
//! victory poses and rewards do not run. The scene root keeps the stage, party,
//! inventory, timers and AI globals. [`advance`] then runs the transition on
//! battle frames:
//!
//! | Phase | Behavior |
//! | --- | --- |
//! | [`WaveTransition::Leaving`] | Camera preset `0x54` runs. Waits until no enemy disappearance runs. |
//! | Construction | Removes the old enemies, constructs the new ones hidden, runs their setup scripts and starts the `0x1e` battle-frame countdown. |
//! | [`WaveTransition::Loading`] | Waits a battle frame for the new models. |
//! | [`WaveTransition::Appearing`] | Fades the visible new enemies in. Combat continues when the countdown ends. |
//!
//! Timers, menus and AI turns hold from [`start`] until the countdown ends.
//! Rewards come from the enemies of the last formation only. Battle Square
//! rounds start the same transition through [`begin`] with a formation that the
//! round selects; the transition then drops all queued work and applies the
//! Battle Square enemy changes to the new formation.

use crate::{
    action,
    actor::{
        self,
        appearance::{ActorDisplay, ActorTint},
        placement::FormationArrangement,
        program::WaitPreset,
        ActorModels, ActorMotion, PreparedActors,
    },
    ai::{
        catalog::{self, AiPrograms},
        globals::AiGlobals,
        history::{AiHistory, ElementResponse},
        runtime::{self, FaultSource},
        spawn::AiFormation,
    },
    camera::{runtime::CameraRuntime, CameraContinuation},
    catalog::{formation_view, BattleCatalog, FormationId, FormationMode},
    checks::EnemyItemRemovals,
    checks::EnemyStatParameters,
    combatant::{affinities::ResponseCategory, status::StatusState},
    combatant::{
        enemy::{self, EnemyMember, EnemySetup},
        state::{ActorFlags, AiActor},
        ActorId, ActorIdentity, BattleRoster,
    },
    inventory::BattleInventory,
    mode::BattleMode,
    outcome::state::EndFlags,
    party_switch::SwitchLatch,
    presentation::appearance::{
        DisappearanceFade, DisappearanceRequest, ModelVisibilityFade, VisibilityDirection,
    },
    random::BattleRandom,
    shadow::ActorShadow,
    square::{self, ArenaFormations},
    state::BattleRules,
    status::{periodic::PeriodicHp, StatusTimers},
    turn::{
        atb::{AtbGauge, AtbState},
        clock::{EntryHold, TimerHolds},
        command::{PendingCommands, QueuedWork},
        escape::EscapeAttempt,
        ready::ReadyActors,
    },
};
use lifestream_app::vfs::VFS;
use lifestream_render::model::ModelMaterial;

use anyhow::{anyhow, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use lifestream_vm_battle::memory::MemoryAccess;
use log::{error, info};
use rand::RngExt;
use std::{
    collections::{BTreeSet, VecDeque},
    mem::{replace, take},
    num::NonZeroU8,
};

/// Holds the formation that follows a victory over the present enemies.
///
/// Enemy construction inserts it on the scene root when the formation names a
/// follower (raw id other than `0xffff`). [`start`] consumes it; the
/// construction of the follower inserts the follower's own successor. A
/// formation can name itself, which repeats it after each victory.
#[derive(Component)]
pub(crate) struct NextFormation {
    /// Logical formation id read from the formation configuration.
    pub id: FormationId,
}

/// Drives the formation transition on the scene root until combat continues.
///
/// [`start`] inserts it; [`advance`] removes it after the appear fades finish
/// and the countdown has released the timers. The outcome controller does not
/// sample end conditions while it is present.
#[derive(Component)]
pub(crate) enum WaveTransition {
    /// Waits for the disappearance of the defeated enemies before construction.
    Leaving {
        /// Formation constructed after the wait.
        next: FormationId,
    },
    /// Waits a battle frame for the models of the new enemies.
    Loading {
        /// New enemy placements whose formation slot is visible at startup.
        appear: Vec<Entity>,
    },
    /// Advances the appear fades of the new enemies.
    Appearing {
        /// Fades that have not finished, one per visible new enemy.
        fades: Vec<ModelVisibilityFade>,
    },
}

/// Battle camera preset that the transition selects while the enemies change.
const WAVE_CAMERA: u8 = 0x54;

/// Battle frames from construction until combat continues.
const WAVE_COUNTDOWN: u8 = 0x1e;

/// First scheduling class whose queued work an ordinary transition drops.
const DROPPED_CLASS: usize = 4;

/// Starts a transition when an ordinary victory ends a formation that has a follower.
///
/// The outcome controller calls this after it samples the end `flags` and
/// before end scripts run. A transition starts only without defeat, escape,
/// removal or timeout. Battle Square battles do not call
/// it. The transition starts through [`begin`] and the function returns `true`.
/// Otherwise it returns `false` and the ending continues.
pub(crate) fn start(world: &mut World, root: Entity, flags: &EndFlags) -> Result<bool> {
    if flags.interrupted() || flags.square {
        return Ok(false);
    }
    let Some(next) = world.entity_mut(root).take::<NextFormation>() else {
        return Ok(false);
    };
    begin(world, root, next.id)?;
    Ok(true)
}

/// Starts the transition to formation `next`.
///
/// Holds timers, clears the ended flag from the AI end flags and
/// selects camera preset `0x54`. [`advance`] continues the transition on later
/// battle frames.
pub(crate) fn begin(world: &mut World, root: Entity, next: FormationId) -> Result<()> {
    let mut flags = EndFlags::read(world, root)?;
    flags.ended = false;
    flags.write(world, root)?;
    world
        .get_mut::<TimerHolds>(root)
        .context("battle timer holds are absent")?
        .phase
        .wave = true;
    world
        .entity_mut(root)
        .insert((
            CameraContinuation::Preset {
                selector: WAVE_CAMERA,
            },
            WaveTransition::Leaving { next },
        ))
        // The next formation starts a new party switch latch.
        .remove::<(CameraRuntime, SwitchLatch)>();
    Ok(())
}

/// Advances the formation transition in [`FixedUpdate`] on battle frames after the outcome controller.
///
/// Pause holds the transition. A construction failure logs the error and
/// drops the transition; the next outcome pass then ends the battle with the
/// present enemies. A setup-script failure requests AI recovery.
pub(crate) fn advance(world: &mut World) {
    let mut roots = world.query::<(Entity, &WaveTransition, &TimerHolds)>();
    let Ok((root, _, holds)) = roots.single(world) else {
        return;
    };
    if holds.paused {
        return;
    }
    let Some(transition) = world.entity_mut(root).take::<WaveTransition>() else {
        return;
    };
    let next = match transition {
        WaveTransition::Leaving { next } => {
            if leaving(world) {
                WaveTransition::Leaving { next }
            } else {
                match construct(world, root, &next) {
                    Ok(appear) => {
                        info!("Battle continues with formation {}", next.value);
                        if let Err(failure) = runtime::setup_enemies(world, root) {
                            runtime::fault(world, failure, FaultSource::Dispatch);
                        }
                        WaveTransition::Loading { appear }
                    }
                    Err(failure) => {
                        error!("Formation {} transition failed: {failure:#}", next.value);
                        return;
                    }
                }
            }
        }
        WaveTransition::Loading { appear } => WaveTransition::Appearing {
            fades: appear_fades(world, root, &appear),
        },
        WaveTransition::Appearing { mut fades } => {
            let mut actors = world.query::<(&mut ActorTint, &mut ActorDisplay)>();
            fades.retain_mut(|fade| {
                let Ok((mut tint, mut display)) = actors.get_mut(world, fade.actor) else {
                    return false;
                };
                !fade.step(&mut tint, &mut display)
            });
            if fades.is_empty() && world.get::<EntryHold>(root).is_none() {
                if let Err(failure) = restore_readiness(world, root) {
                    error!("Battle readiness after the formation transition failed: {failure:#}");
                }
                return;
            }
            WaveTransition::Appearing { fades }
        }
    };
    world.entity_mut(root).insert(next);
}

/// Makes party members ready whose full gauge has no turn command or readiness.
///
/// A gauge that fills while the battle is decided, between the killing action
/// and the transition, does not make its member ready. When the transition ends,
/// every living member that the player controls, with a full gauge that no
/// submitted command holds and no queued turn command (class 5 or 6), becomes
/// ready again. Work of lower classes, such as the next-round effect of a
/// Battle Square handicap or a Poison countdown, does not use the turn.
fn restore_readiness(world: &mut World, root: Entity) -> Result<()> {
    let owners: BTreeSet<ActorId> = {
        let pending = world
            .get::<PendingCommands>(root)
            .context("battle command queue is absent")?;
        pending
            .lanes
            .iter()
            .skip(5)
            .flatten()
            .filter_map(|work| match work {
                QueuedWork::Command(command) => Some(command),
                _ => None,
            })
            .chain(
                pending
                    .deferred
                    .iter()
                    .filter(|command| usize::from(&command.class) > 4),
            )
            .map(|command| command.controller.unwrap_or(command.actor))
            .collect()
    };
    let mut actors = world.query::<(
        &ActorIdentity,
        &AiActor,
        &ActorFlags,
        &StatusState,
        &AtbState,
    )>();
    let stranded: Vec<ActorId> = actors
        .iter(world)
        .filter(|(identity, ai, flags, statuses, gauge)| {
            usize::from(&ai.slot) < 3
                && !flags.ai_controlled
                && gauge.gauge == AtbGauge::Ready
                && !owners.contains(&identity.id)
                && ![
                    StatusEffect::Death,
                    StatusEffect::Confusion,
                    StatusEffect::Berserk,
                ]
                .iter()
                .any(|status| statuses.settled.contains(status))
        })
        .map(|(identity, ..)| identity.id)
        .collect();
    let mut ready = world
        .get_mut::<ReadyActors>(root)
        .context("battle readiness is absent")?;
    for id in stranded {
        if !ready.player.contains(&id) && !ready.automatic.contains(&id) {
            ready.player.push_back(id);
        }
    }
    Ok(())
}

/// Reports whether a disappearance of a present enemy still runs.
fn leaving(world: &mut World) -> bool {
    let mut enemies = world.query_filtered::<Entity, With<EnemyMember>>();
    let enemies: BTreeSet<_> = enemies.iter(world).collect();
    let mut fades = world.query::<&DisappearanceFade>();
    let mut requests = world.query::<&DisappearanceRequest>();
    let mut visibility = world.query::<&ModelVisibilityFade>();
    fades.iter(world).any(|fade| enemies.contains(&fade.actor))
        || requests
            .iter(world)
            .any(|request| enemies.contains(&request.actor))
        || visibility
            .iter(world)
            .any(|fade| enemies.contains(&fade.actor))
}

/// Replaces the present enemies with those of formation `next` and returns the visible new placements.
///
/// Loading happens before removal, so a failed load keeps the present enemies.
/// A Battle Square battle applies its enemy changes to the new formation; the
/// stage and camera of the running scene stay.
fn construct(world: &mut World, root: Entity, next: &FormationId) -> Result<Vec<Entity>> {
    let square = world
        .get::<BattleMode>(root)
        .is_some_and(|mode| mode.square().is_some());
    let (mut view, actors, ai) = {
        let vfs = world
            .get_resource::<VFS>()
            .context("battle VFS is absent")?;
        let battle = world
            .get_resource::<BattleCatalog>()
            .context("battle catalog is absent")?;
        // The camera selection has no effect here, because the stage does not reload.
        let mode = if square {
            FormationMode::BattleSquare { camera: 0x60 }
        } else {
            FormationMode::Ordinary
        };
        let enemy_stats = world
            .get_resource::<EnemyStatParameters>()
            .cloned()
            .unwrap_or_default();
        let view = formation_view(vfs, battle, next, &mode, false, &enemy_stats)?;
        let actors = actor::prepare_models(vfs, &view.enemies, 0)?;
        let ai = catalog::prepare(battle, next, &view.layout)?;
        (view, actors, ai)
    };
    if world
        .get::<BattleRules>(root)
        .is_some_and(|rules| rules.disable_escape)
    {
        view.escapable = false;
    }
    remove_enemies(world, root, if square { 0 } else { DROPPED_CLASS })?;
    if square {
        // A Battle Square round starts with an empty player ready queue. The
        // command menu opens for every queued member and does not test the
        // gauge, so a member queued in the previous round would get the
        // command window with a gauge that is not full. When the round
        // appears, `restore_readiness` queues again every member whose gauge
        // is full. Members of the automatic queue keep their place, because
        // `restore_readiness` does not queue them again.
        let mut ready = world
            .get_mut::<ReadyActors>(root)
            .context("battle readiness is absent")?;
        ready.player.clear();
        square::next_round(world, root)?;
    }
    let members = take(&mut view.combat.members);
    let placements = world
        .run_system_cached_with(spawn_enemies, (root, actors, members))
        .map_err(|failure| anyhow!("{failure}"))??;
    // New gauges start at (0x80 + random(0x40)) << 8, from 0x8000 through 0xbf00.
    let mut gauges = Vec::new();
    {
        let mut random = world
            .get_mut::<BattleRandom>(root)
            .context("battle random stream is absent")?;
        for _ in &placements {
            gauges.push((0x80 + random.rng.random_range(0..0x40u16)) << 8);
        }
    }
    let mut appear = Vec::new();
    for ((placement, visible), fill) in placements.iter().zip(gauges) {
        let mut actor = world.entity_mut(*placement);
        let lane = actor
            .get::<AiActor>()
            .map(|ai| usize::from(&ai.slot))
            .context("new enemy has no AI lane")?;
        let home = actor
            .get::<Transform>()
            .cloned()
            .context("new enemy has no placement")?;
        let relations = {
            let mut flags = actor
                .get_mut::<ActorFlags>()
                .context("new enemy has no combat flags")?;
            action::spawn::relate(&view.layout, next, lane, &home, &mut flags)
        };
        actor.insert((
            relations,
            AtbState {
                gauge: AtbGauge::from_fill(fill),
                limit_boost: false,
            },
            StatusTimers::default(),
            PeriodicHp::default(),
            AiHistory::default(),
            ElementResponse {
                category: ResponseCategory::Normal.index() as u8,
            },
        ));
        if *visible {
            appear.push(*placement);
        }
    }
    let programs = world
        .get::<AiPrograms>(root)
        .context("AI programs are absent")?;
    let programs = AiPrograms {
        party: programs.party.clone(),
        enemy: ai.programs.enemy,
        formation: ai.programs.formation,
    };
    let mut globals = world
        .get_mut::<AiGlobals>(root)
        .context("AI globals are absent")?;
    MemoryAccess::Byte { byte: 4 }.write(&mut globals.bytes, u32::from(ai.layout as u8))?;
    MemoryAccess::Word { byte: 0x28 }.write(&mut globals.bytes, u32::from(next.value))?;
    let layout = {
        let mut arrangement = world
            .get_mut::<FormationArrangement>(root)
            .context("formation arrangement is absent")?;
        arrangement.escapable = view.escapable;
        arrangement.victory_pose = view.victory_pose;
        arrangement.layout
    };
    let mut entity = world.entity_mut(root);
    entity.insert((
        programs,
        ai.actions,
        AiFormation {
            id: *next,
            layout: ai.layout,
        },
        view.camera.catalog,
        EscapeAttempt::new(view.escape_counter, &layout),
        // Each formation of the chain shows its own layout message.
        EntryHold::new(WAVE_COUNTDOWN, &view.layout, next),
    ));
    // The entry countdown takes over the hold of the transition.
    if let Some(mut holds) = entity.get_mut::<TimerHolds>() {
        holds.phase.entry = true;
        holds.phase.wave = false;
    }
    if let Some(follower) = view.combat.next {
        entity.insert(NextFormation { id: follower });
    }
    if view.combat.arena.is_empty() {
        entity.remove::<ArenaFormations>();
    } else {
        entity.insert(ArenaFormations {
            ids: view.combat.arena,
        });
    }
    Ok(appear)
}

/// Despawns the present enemies with their shadows and drops their queued work.
///
/// Queued commands of scheduling class `first_class` and above drop for every actor
/// and return their item reservations. Ordinary transitions drop from class 4,
/// Battle Square rounds from class 0. A party member whose command drops, or
/// whose Manipulate attack drops, becomes ready again with its submission hold
/// released, because its gauge stays full until a command executes.
fn remove_enemies(world: &mut World, root: Entity, first_class: usize) -> Result<()> {
    let mut enemies = world.query_filtered::<(Entity, &ActorIdentity), With<EnemyMember>>();
    let (entities, ids): (BTreeSet<_>, Vec<_>) = enemies
        .iter(world)
        .map(|(entity, identity)| (entity, identity.id))
        .unzip();
    let mut shadows = world.query::<(Entity, &ActorShadow)>();
    let shadows: Vec<_> = shadows
        .iter(world)
        .filter(|(_, shadow)| entities.contains(&shadow.actor))
        .map(|(entity, _)| entity)
        .collect();
    for entity in entities.iter().chain(&shadows) {
        world.despawn(*entity);
    }
    if let Some(mut roster) = world.get_mut::<BattleRoster>(root) {
        roster.actors.retain(|id, _| !ids.contains(id));
    }
    let mut dropped = Vec::new();
    {
        let mut pending = world
            .get_mut::<PendingCommands>(root)
            .context("battle command queue is absent")?;
        for (class, lane) in pending.lanes.iter_mut().enumerate() {
            let mut kept = VecDeque::new();
            for work in lane.drain(..) {
                match work {
                    QueuedWork::Command(command)
                        if class >= first_class || ids.contains(&command.actor) =>
                    {
                        dropped.push(command);
                    }
                    work => kept.push_back(work),
                }
            }
            *lane = kept;
        }
        let (gone, deferred): (Vec<_>, Vec<_>) = pending
            .deferred
            .drain(..)
            .partition(|command| ids.contains(&command.actor));
        pending.deferred = deferred;
        dropped.extend(gone);
    }
    let mut inventory = world
        .get_mut::<BattleInventory>(root)
        .context("battle inventory is absent")?;
    for command in &mut dropped {
        if let Some(reservation) = command.reservation.take() {
            inventory.release(reservation);
        }
    }
    let mut ready = world
        .get_mut::<ReadyActors>(root)
        .context("battle readiness is absent")?;
    ready.automatic.retain(|id| !ids.contains(id));
    ready.player.retain(|id| !ids.contains(id));
    // A Manipulate attack belongs to the controlling party member's turn.
    let owners: BTreeSet<ActorId> = dropped
        .into_iter()
        .map(|command| command.controller.unwrap_or(command.actor))
        .filter(|owner| !ids.contains(owner))
        .collect();
    for owner in &owners {
        if !ready.player.contains(owner) {
            ready.player.push_back(*owner);
        }
    }
    // Submission holds the gauge until the command runs, so the owner can only
    // select again after the hold is released.
    let mut gauges = world.query::<(&ActorIdentity, &mut AtbState)>();
    for (identity, mut gauge) in gauges.iter_mut(world) {
        if owners.contains(&identity.id) && gauge.gauge == AtbGauge::Committed {
            gauge.gauge = AtbGauge::Ready;
        }
    }
    Ok(())
}

/// Registers the new enemy models and spawns their actors hidden with combat components.
///
/// Returns each new placement with its formation startup visibility.
fn spawn_enemies(
    In((root, mut actors, members)): In<(Entity, PreparedActors, Vec<EnemySetup>)>,
    mut commands: Commands,
    mut roots: Query<(&mut ActorModels, &mut BattleRoster)>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
    mut motions: ResMut<Assets<ActorMotion>>,
    removals: Res<EnemyItemRemovals>,
) -> Result<Vec<(Entity, bool)>> {
    let (mut models, mut roster) = roots
        .get_mut(root)
        .context("battle actor models are absent")?;
    // New enemies start hidden; the appear fade reveals those visible at formation startup.
    let visible: Vec<_> = actors
        .actors
        .iter_mut()
        .map(|actor| replace(&mut actor.visible, false))
        .collect();
    let placements = actor::append(
        &mut commands,
        root,
        actors,
        &mut models,
        &mut roster,
        &mut images,
        &mut meshes,
        &mut materials,
        &mut motions,
    );
    enemy::install(&mut commands, members.into_iter(), &placements, &removals);
    Ok(placements
        .into_iter()
        .zip(visible)
        .map(|((placement, _), visible)| (placement, visible))
        .collect())
}

/// Starts the appear fades of `appear` with the scene wait preset duration.
///
/// The fade is the model fade of the actor appear instruction.
fn appear_fades(world: &mut World, root: Entity, appear: &[Entity]) -> Vec<ModelVisibilityFade> {
    let Some(duration) = world
        .get::<WaitPreset>(root)
        .and_then(|preset| NonZeroU8::new(preset.duration))
    else {
        error!("Formation transition has no fade duration");
        for actor in appear {
            if let Some(mut display) = world.get_mut::<ActorDisplay>(*actor) {
                display.suppressed = false;
            }
        }
        return Vec::new();
    };
    let mut fades = Vec::new();
    let mut actors = world.query::<(&mut ActorTint, &mut ActorDisplay)>();
    for actor in appear {
        let Ok((mut tint, mut display)) = actors.get_mut(world, *actor) else {
            continue;
        };
        fades.push(ModelVisibilityFade::new(
            *actor,
            VisibilityDirection::Appear,
            duration,
            &mut tint,
            &mut display,
        ));
    }
    fades
}
