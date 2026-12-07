//! Publishes effect-owned actor pose tracks over actor placement.
//!
//! Birth captures actor placement and evaluates finite hinge phases, actor-local
//! turns and scale into world poses. A track can carry its poses with a live
//! actor point: fixed updates sample the point and add its displacement from
//! birth. Phases with a parallel yaw read the followed actor's parallel Limit
//! motion every fixed update. Tracks belong to effect hierarchies and supply
//! fixed model-point, shadow and interpolated display placement. The youngest
//! track of an actor owns its pose. Removing a track restores the underlying
//! actor pose and shadow. New births affect rendering and the fixed points that
//! publish after effect invocation on their birth frame. Effect batches of the
//! birth pass read the points published before invocation.

use crate::effect::runtime::result::LastSample;
use lifestream_fixed::{Angle, Q12};

use crate::{
    actor::{
        limit_banks::BODY_RECORDS,
        motion::{ActorMotion, MotionPlayback},
        program::AnimationBinding,
        ActorModels, ModelPoints,
    },
    combatant::ActorIdentity,
    effect::{
        position::PositionBinding,
        recipe::{
            FollowPhase, StageCenter, StageFacing, StageOrigin, StageReach, StageRecipe,
            StageRelief, StageShadow, StageYaw,
        },
    },
    presentation::{action::PlaybackFault, TransformSamples},
    state::BattleSceneRoot,
    turn::clock::TimerHolds,
};

use crate::{catalog::BATTLE_SCALE, clock::BattleTime};
use anyhow::{ensure, Context as ContextExt, Result};

use bevy::{ecs::system::SystemParam, prelude::*};
use log::error;
use std::{collections::BTreeMap, sync::Arc};

/// Describes a selected actor's birth placement for staging.
pub(crate) struct StagedBirth {
    /// Scene-owned combat entity whose displayed pose receives the track.
    pub entity: Entity,
    /// Actor-owned birth world pose without active staging.
    pub pose: Transform,
    /// Birth world offsets from the root to the attachment selector points in the birth facing, in Bevy world units.
    pub attachments: [Option<Vec3>; 16],
    /// Lowest (`x`) and highest (`y`) published model-point heights above the placement, in Bevy world units; absent before point publication.
    pub heights: Option<Vec2>,
    /// Index of the birth whose poses this actor receives; absent for actors with their own poses.
    pub seed: Option<usize>,
}

/// Binds the live point that carries a track's origin.
pub(crate) struct FollowBinding {
    /// Birth-bound actor point sampled on followed updates.
    pub from: PositionBinding,
    /// Birth-bound second actor point and its weight in `0..=1`; absent for a single point.
    pub to: Option<(PositionBinding, f32)>,
    /// Followed position at birth in Bevy world units.
    pub birth: Vec3,
}

impl FollowBinding {
    /// Samples the followed position after the latest fixed point publication.
    fn sample(&self, actors: &Query<&ModelPoints>) -> Result<Vec3> {
        let from = self.from.sample(0, actors)?;
        Ok(match &self.to {
            Some((to, weight)) => from.lerp(to.sample(0, actors)?, *weight),
            None => from,
        })
    }
}

/// Selects the shadow of a staged sample.
#[derive(Clone)]
pub(crate) enum StagedShadow {
    /// Projects this pose onto the ground with the package shadow shape.
    Pose(
        /// Track-owned world pose in Bevy battle world units.
        Transform,
    ),
    /// Projects this pose onto a plane at its root height with the package shadow shape.
    Surface(
        /// Track-owned world pose in Bevy battle world units.
        Transform,
    ),
    /// Hides the shadow.
    Hidden,
    /// Places the shadow at world height zero below this translation in world axes with this pose's X/Z scale.
    Ground(
        /// Track-owned world translation and scale in Bevy battle world units.
        Transform,
    ),
}

/// Stores a staged pose of a 15 Hz track tick.
#[derive(Clone)]
struct StageSample {
    /// Birth-evaluated world pose before the follow offset.
    pose: Transform,
    /// Birth-selected shadow rule; poses exclude the follow offset.
    shadow: StagedShadow,
    /// Hides the selection pointer of the actor while this sample is current.
    hides_pointer: bool,
    /// Index of the phase that produced the sample.
    phase: usize,
    /// Phase-local tick age of the sample.
    age: u16,
    /// Phase duration in ticks.
    ticks: u16,
    /// Phase-owned use of the follow offset.
    follow: FollowPhase,
    /// Phase-owned yaw source; non-facing sources leave the yaw out of the pose.
    yaw: StageYaw,
    /// Phase-owned hard cut; the phase's first sample presents without interpolation.
    cut: bool,
}

/// Retains captured actor poses beneath an effect invocation until expiry.
#[derive(Component)]
pub(crate) struct StagedActor {
    /// Birth-owned scene root supplying pause and playback-fault state.
    root: Entity,
    /// Birth-selected combat entity whose displayed pose receives this track.
    actor: Entity,
    /// Birth-owned samples in 15 Hz display order, containing `1..=4096` entries.
    samples: Arc<[StageSample]>,
    /// Birth-owned live point carrying the poses; absent for fixed tracks.
    follow: Option<Arc<FollowBinding>>,
    /// Follow offsets of the preceding and current samples in Bevy world units.
    offsets: [Vec3; 2],
    /// Follow offset when the current release phase started, in Bevy world units.
    released: Vec3,
    /// World yaw turns that precede the preceding and current sample rotations.
    turns: [Quat; 2],
    /// Latest parallel yaw turn in world axes.
    latched: Quat,
    /// Fixed-owned display age in ticks, starting at zero on birth.
    age: usize,
}

/// Captures actor placement and evaluates hinge, turn and scale curves into finite world poses.
///
/// `origin` is the recipe's sampled world anchor or the follow point's birth
/// position. `births` contains unique actor entities and their birth poses.
/// Actor placement remains authoritative beneath these overrides and is never
/// mutated by staging.
pub(crate) fn bind(
    root: Entity,
    recipe: &StageRecipe,
    origin: Vec3,
    follow: Option<FollowBinding>,
    births: &[StagedBirth],
) -> Result<Vec<StagedActor>> {
    let axis = recipe
        .hinge
        .axis
        .try_normalize()
        .context("actor staging axis is degenerate")?;
    let frame = recipe.rotation.normalize();
    let follow = follow.map(Arc::new);
    let mut tracks: Vec<StagedActor> = Vec::new();
    for birth in births {
        let samples = match birth.seed {
            Some(seed) => tracks
                .get(seed)
                .map(|track| track.samples.clone())
                .context("staged coincident seed precedes its poses")?,
            None => evaluate(recipe, frame, axis, origin, birth)?,
        };
        tracks.push(StagedActor {
            root,
            actor: birth.entity,
            samples,
            follow: follow.clone(),
            offsets: [Vec3::ZERO; 2],
            released: Vec3::ZERO,
            turns: [Quat::IDENTITY; 2],
            latched: Quat::IDENTITY,
            age: 0,
        });
    }
    Ok(tracks)
}

/// Evaluates every phase tick of a birth into world samples.
fn evaluate(
    recipe: &StageRecipe,
    frame: Quat,
    axis: Vec3,
    origin: Vec3,
    birth: &StagedBirth,
) -> Result<Arc<[StageSample]>> {
    let pose = &birth.pose;
    let unturn = pose.rotation.inverse();
    let mut samples = Vec::new();
    // The last hinge position of an actor that has left the reach, across phases.
    let mut placed: Option<Vec3> = None;
    for (index, phase) in recipe.phases.iter().enumerate() {
        let offset = match &phase.center {
            StageCenter::Root => Vec3::ZERO,
            StageCenter::Attachment(selector) => birth
                .attachments
                .get(*selector)
                .cloned()
                .flatten()
                .context("staged actor center attachment is absent")?,
        };
        // Anchor origins replace the birth pose, so every actor starts at the anchor.
        let (start, base) = match recipe.origin {
            StageOrigin::Birth => (pose.translation + offset, pose.rotation),
            StageOrigin::Anchor => (origin, frame),
            StageOrigin::Moved => (origin, pose.rotation),
        };
        let birth_start = pose.translation + offset;
        for age in 0..phase.ticks {
            let angle = phase.angle.sample(age);
            let slide = phase.slide.sample(age);
            let (center, top, bottom, placement) = (
                phase.level.center.sample(age),
                phase.level.top.sample(age),
                phase.level.bottom.sample(age),
                phase.level.placement.sample(age),
            );
            let bounds = if top != 0.0 || bottom != 0.0 {
                birth.heights.context("staged actor heights are absent")?
            } else {
                Vec2::ZERO
            };
            let relief = match &phase.level.relief {
                Some(relief) => {
                    // Native horizontal distance in whole units; Bevy units convert by 100.
                    let distance =
                        ((pose.translation - origin).xz().length() / BATTLE_SCALE) as i32;
                    let height = match relief {
                        StageRelief::Rings {
                            spacing,
                            rings,
                            height,
                        } => {
                            let ring = usize::try_from(distance / spacing).unwrap_or(0);
                            let last = rings - 1;
                            let (ring, fraction) = if ring >= last {
                                (last - 1, 0x1000)
                            } else {
                                (ring, Q12::ratio(distance % spacing, *spacing).0)
                            };
                            Q12(fraction).lerp(height(age, ring), height(age, ring + 1))
                        }
                        StageRelief::Distance(height) => height(age, distance),
                    };
                    // Native Y points down; Bevy Y points up.
                    -height as f32 * BATTLE_SCALE
                }
                None => 0.0,
            };
            let rise = phase.rise.sample(age)
                + relief
                + center * offset.y
                + top * bounds.y
                + bottom * bounds.x
                + placement * pose.translation.y;
            let home = phase.home.sample(age);
            let scale = phase.scale.sample(age);
            ensure!(home.is_finite(), "actor staging home weight is non-finite");
            let (pitch, yaw, roll) = (
                phase.spin.pitch.sample(age),
                phase.spin.yaw.sample(age),
                phase.spin.roll.sample(age),
            );
            ensure!(
                [angle, slide, rise, scale, pitch, yaw, roll]
                    .iter()
                    .all(|value| value.is_finite()),
                "actor staging curve overflow"
            );
            ensure!(scale > 0.0, "actor staging scale is not positive");
            let rotation = Quat::from_axis_angle(axis, angle);
            let local = frame.inverse() * (start.lerp(birth_start, home) - origin);
            let relative = local - recipe.hinge.pivot + recipe.hinge.slide_axis * slide;
            let reached = match recipe.hinge.reach {
                StageReach::All => true,
                StageReach::BehindPlane => relative.dot(recipe.hinge.slide_axis) < 0.0,
            };
            let center = if reached {
                let hinged = origin + frame * (recipe.hinge.pivot + rotation * relative);
                placed = Some(hinged);
                hinged
            } else {
                placed.unwrap_or(start.lerp(birth_start, home))
            } + frame * (Vec3::Y * rise + phase.shift);
            let facing = match &recipe.hinge.facing {
                StageFacing::Follow => frame * rotation * frame.inverse() * base,
                StageFacing::Counter => frame * rotation.inverse() * frame.inverse() * base,
                StageFacing::Fixed(world) => world.normalize(),
            };
            // Parallel yaw sources replace the facing yaw at runtime; their phases carry the root.
            let turned = match phase.yaw {
                StageYaw::Facing => facing * Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll),
                StageYaw::Parallel => Quat::from_euler(EulerRot::YXZ, 0.0, pitch, roll),
                StageYaw::Latched => Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll),
            };
            // The root keeps the center point's birth offset in the turned actor axes.
            let translation = center - turned * unturn * offset;
            let unturned = center - facing * unturn * offset;
            ensure!(
                translation.is_finite() && unturned.is_finite() && turned.is_finite(),
                "actor staging pose is non-finite"
            );
            let staged = Transform {
                translation,
                rotation: turned,
                scale: pose.scale * scale,
            };
            let shadow = match phase.shadow {
                StageShadow::Follow => StagedShadow::Pose(staged),
                StageShadow::Surface => StagedShadow::Surface(staged),
                StageShadow::Hidden | StageShadow::HiddenWithPointer => StagedShadow::Hidden,
                StageShadow::Path => StagedShadow::Ground(Transform {
                    translation: unturned,
                    rotation: Quat::IDENTITY,
                    scale: staged.scale,
                }),
            };
            samples.push(StageSample {
                pose: staged,
                shadow,
                hides_pointer: matches!(phase.shadow, StageShadow::HiddenWithPointer),
                phase: index,
                age,
                ticks: phase.ticks,
                follow: phase.follow,
                yaw: phase.yaw,
                cut: phase.cut,
            });
        }
    }
    ensure!(!samples.is_empty(), "actor staging has no poses");
    Ok(samples.into())
}

/// Interpolates two staged shadows or poses with the track's follow offsets and yaw turns.
fn blend(
    previous: &Transform,
    current: &Transform,
    track: &StagedActor,
    fraction: f32,
) -> Transform {
    let [from, to] = &track.offsets;
    let [before, after] = &track.turns;
    Transform {
        translation: (previous.translation + *from).lerp(current.translation + *to, fraction),
        rotation: (*before * previous.rotation).slerp(*after * current.rotation, fraction),
        scale: previous.scale.lerp(current.scale, fraction),
    }
}

/// Reads the native yaw that a followed actor's parallel Limit motion supplies, in Bevy world axes.
///
/// The actor's selected Limit body record `n` pairs with record `n + 8` of
/// the same bank. Its current frame's root Z angle in `0x1000` units per turn
/// converts to whole degrees, and that degree count is the native yaw in
/// `0x1000` units per turn. Bevy Y rotation negates native yaw.
fn parallel_yaw(
    actor: Entity,
    catalogs: &Query<&ActorModels>,
    bindings: &Query<&AnimationBinding>,
    players: &Query<&MotionPlayback>,
    motions: &Assets<ActorMotion>,
) -> Result<Quat> {
    let binding = bindings
        .get(actor)
        .context("parallel yaw actor animation is absent")?;
    let player = players
        .get(binding.player)
        .context("parallel yaw motion player is absent")?;
    let catalog = catalogs.single().context("actor catalog is absent")?;
    let model = catalog
        .models
        .get(binding.model)
        .context("parallel yaw actor package is absent")?;
    let parallel = model
        .animation
        .limits
        .iter()
        .find_map(|bank| {
            let body =
                bank.records.iter().take(BODY_RECORDS).position(|record| {
                    record.as_ref().is_ok_and(|motion| *motion == player.motion)
                })?;
            bank.records.get(body + BODY_RECORDS)?.as_ref().ok()
        })
        .context("parallel yaw requires a selected Limit body")?;
    let rotation = motions
        .get(parallel)
        .and_then(|motion| motion.frames.get(player.frame))
        .and_then(|pose| pose.rotations.first())
        .context("parallel yaw frame is absent")?;
    // Motion preparation turns native Z by its negative in Bevy axes.
    let (_, _, roll) = rotation.to_euler(EulerRot::YXZ);
    let units = Angle::units_from_radians(-roll);
    let degrees = (units * 360.0 / 4096.0).trunc();
    ensure!(degrees.is_finite(), "parallel yaw is non-finite");
    Ok(Quat::from_rotation_y(-degrees * Angle::RADIANS_PER_UNIT))
}

/// Supplies staged actor placement to fixed points and render publication.
#[derive(SystemParam)]
pub(crate) struct StageViews<'w, 's> {
    /// Effect-owned tracks authoritative while their hierarchy remains alive.
    tracks: Query<'w, 's, (Entity, &'static StagedActor)>,
}

impl StageViews<'_, '_> {
    /// Returns the actor's youngest track and its preceding and current samples.
    ///
    /// Tracks of the same age or absent samples return an error so consumers
    /// cannot publish an arbitrary or stale pose.
    fn current(&self, actor: Entity) -> Result<Option<(&StagedActor, &StageSample, &StageSample)>> {
        // The youngest track owns the pose until fixed advancement retires the older ones.
        let tracks: Vec<&StagedActor> = self
            .tracks
            .iter()
            .filter(|(_, track)| track.actor == actor)
            .map(|(_, track)| track)
            .collect();
        let Some(track) = tracks.iter().min_by_key(|track| track.age).cloned() else {
            return Ok(None);
        };
        ensure!(
            tracks.iter().filter(|other| other.age == track.age).count() == 1,
            "staging tracks of the same age own the actor pose"
        );
        let current = track
            .samples
            .get(track.age)
            .context("current staging pose is absent")?;
        // A hard cut presents the phase's first pose over the whole tick.
        let previous = if current.cut && current.age == 0 {
            current
        } else {
            track
                .samples
                .get(track.age.saturating_sub(1))
                .context("preceding staging pose is absent")?
        };
        Ok(Some((track, previous, current)))
    }

    /// Reports whether the actor's current staged sample hides its selection pointer.
    ///
    /// Actors without a track, and tracks that cannot supply a current sample,
    /// keep the pointer.
    pub fn hides_pointer(&self, actor: Entity) -> bool {
        matches!(self.current(actor), Ok(Some((_, _, current))) if current.hides_pointer)
    }

    /// Composes a staged world pose at a finite interpolation fraction in `0..=1`.
    ///
    /// Absence preserves actor placement.
    pub fn sample(&self, actor: Entity, fraction: f32) -> Result<Option<Transform>> {
        Ok(self.current(actor)?.map(|(track, previous, current)| {
            blend(&previous.pose, &current.pose, track, fraction)
        }))
    }

    /// Composes a staged shadow at a finite interpolation fraction in `0..=1`.
    ///
    /// Absence preserves the shadow below actor placement. A shadow rule change
    /// between samples selects the current sample's rule.
    pub fn shadow(&self, actor: Entity, fraction: f32) -> Result<Option<StagedShadow>> {
        Ok(self.current(actor)?.map(|(track, previous, current)| {
            match (&previous.shadow, &current.shadow) {
                (StagedShadow::Pose(previous), StagedShadow::Pose(current)) => {
                    StagedShadow::Pose(blend(previous, current, track, fraction))
                }
                (StagedShadow::Ground(previous), StagedShadow::Ground(current)) => {
                    StagedShadow::Ground(blend(previous, current, track, fraction))
                }
                (StagedShadow::Surface(previous), StagedShadow::Surface(current)) => {
                    StagedShadow::Surface(blend(previous, current, track, fraction))
                }
                (_, StagedShadow::Pose(current)) => {
                    StagedShadow::Pose(blend(current, current, track, 1.0))
                }
                (_, StagedShadow::Ground(current)) => {
                    StagedShadow::Ground(blend(current, current, track, 1.0))
                }
                (_, StagedShadow::Surface(current)) => {
                    StagedShadow::Surface(blend(current, current, track, 1.0))
                }
                (_, StagedShadow::Hidden) => StagedShadow::Hidden,
            }
        }))
    }
}

/// Advances existing pose tracks before actor point publication in [`FixedUpdate`].
///
/// Pause holds age and follow offsets. Following tracks sample their point from
/// the latest fixed publication, which reflects the preceding update. A
/// younger track of the same actor supersedes older tracks, which retire.
/// Expiry, missing actors, missing follow points, missing scene roots, playback
/// faults and tracks of the same age remove the affected overrides and release
/// drainage.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>), With<BattleSceneRoot>>,
    actors: Query<(), (With<ActorIdentity>, With<Transform>, With<TransformSamples>)>,
    points: Query<&ModelPoints>,
    catalogs: Query<&ActorModels>,
    bindings: Query<&AnimationBinding>,
    players: Query<&MotionPlayback>,
    motions: Res<Assets<ActorMotion>>,
    mut tracks: Query<(Entity, &mut StagedActor)>,
) {
    // The youngest track of an actor owns its pose; older tracks retire.
    let mut youngest: BTreeMap<Entity, (usize, usize)> = BTreeMap::new();
    for (_, track) in &tracks {
        let entry = youngest.entry(track.actor).or_insert((track.age, 0));
        if track.age < entry.0 {
            *entry = (track.age, 1);
        } else if track.age == entry.0 {
            entry.1 += 1;
        }
    }
    for (entity, mut track) in &mut tracks {
        match youngest.get(&track.actor) {
            Some((age, _)) if track.age > *age => {
                commands.entity(entity).despawn();
                continue;
            }
            Some((_, count)) if *count > 1 => {
                error!("Battle actor staging aborted: tracks of the same age own the actor pose");
                commands.entity(entity).despawn();
                continue;
            }
            _ => {}
        }
        let Ok((holds, fault)) = roots.get(track.root) else {
            error!("Battle actor staging aborted: scene is absent");
            commands.entity(entity).despawn();
            continue;
        };
        if fault.is_some() || !actors.contains(track.actor) {
            commands.entity(entity).despawn();
            continue;
        }
        if holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        if track.age + 1 >= track.samples.len() {
            commands.entity(entity).despawn();
            continue;
        }
        track.age += 1;
        let Some(sample) = track.samples.get(track.age).cloned() else {
            commands.entity(entity).despawn();
            continue;
        };
        let latest = track.offsets[1];
        let entering = track
            .samples
            .get(track.age - 1)
            .is_none_or(|previous| previous.phase != sample.phase);
        if entering {
            track.released = latest;
        }
        let offset = match (&sample.follow, &track.follow) {
            (FollowPhase::Track, Some(follow)) => match follow.sample(&points) {
                Ok(position) => position - follow.birth,
                Err(failure) => {
                    error!("Battle actor staging aborted: {failure:#}");
                    commands.entity(entity).despawn();
                    continue;
                }
            },
            (FollowPhase::Release, _) => {
                // The offset reaches zero on the phase's last tick.
                let remaining = 1.0 - f32::from(sample.age + 1) / f32::from(sample.ticks);
                track.released * remaining
            }
            _ => latest,
        };
        track.offsets = [latest, offset];
        let turn = match (&sample.yaw, &track.follow) {
            (StageYaw::Facing, _) => Quat::IDENTITY,
            (StageYaw::Latched, _) => track.latched,
            (StageYaw::Parallel, Some(follow)) => {
                let PositionBinding::Actor {
                    entity: followed, ..
                } = &follow.from
                else {
                    error!("Battle actor staging aborted: parallel yaw requires a followed actor");
                    commands.entity(entity).despawn();
                    continue;
                };
                match parallel_yaw(*followed, &catalogs, &bindings, &players, &motions) {
                    Ok(turn) => turn,
                    Err(failure) => {
                        error!("Battle actor staging aborted: {failure:#}");
                        commands.entity(entity).despawn();
                        continue;
                    }
                }
            }
            (StageYaw::Parallel, None) => {
                error!("Battle actor staging aborted: parallel yaw requires a followed actor");
                commands.entity(entity).despawn();
                continue;
            }
        };
        if matches!(sample.yaw, StageYaw::Parallel) {
            track.latched = turn;
        }
        let previous = track.turns[1];
        track.turns = [previous, turn];
    }
}

/// Applies interpolated staged placement after base interpolation in [`Update`].
///
/// Model-point publication consumes the propagated hierarchy afterward. Pause
/// publishes current poses. Faults log and remove the actor's staging tracks.
pub(crate) fn present(
    mut commands: Commands,
    time: BattleTime,
    roots: Query<Option<&TimerHolds>, With<BattleSceneRoot>>,
    views: StageViews,
    mut actors: Query<(Entity, &mut Transform), With<ActorIdentity>>,
) {
    for (actor, mut transform) in &mut actors {
        let Some((_, track)) = views.tracks.iter().find(|(_, track)| track.actor == actor) else {
            continue;
        };
        let fraction = if roots
            .get(track.root)
            .is_ok_and(|holds| holds.is_some_and(|holds| holds.paused))
        {
            1.0
        } else {
            time.overstep_fraction()
        };
        match views.sample(actor, fraction) {
            Ok(Some(pose)) => *transform = pose,
            Ok(None) => {}
            Err(failure) => {
                error!("Battle actor staging aborted: {failure:#}");
                for (entity, track) in &views.tracks {
                    if track.actor == actor {
                        commands.entity(entity).despawn();
                    }
                }
            }
        }
    }
}

impl LastSample for StagedActor {
    fn last_sample(&self) -> bool {
        self.age.saturating_add(1) >= self.samples.len()
    }
}
