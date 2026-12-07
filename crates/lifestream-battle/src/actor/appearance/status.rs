//! Samples displayed status color pulses, model scale and the Confusion spin.
//!
//! Actor entities own pulse phase and fixed tint samples. Result delivery and
//! timer publication supply displayed status bits. Fixed sampling chooses the
//! highest-priority color; material presentation interpolates it underneath
//! appearance-worker tint. Explicit pause and effect-owned status freezes hold
//! phase and clear sample deltas.
//! Effect fade leases read the pulse step for their own fade word and restore
//! the pulse state that they saved when they end.
//! Small, effect-owned growth workers and script-requested size changes supply
//! the model scale consumed by motion publication. Confusion turns the
//! displayed facing of idle actors.

use crate::action::result::ActionId;
use crate::effect::runtime::result::LastSample;
use crate::{
    actor::{
        placement::ActorHome,
        pose::IdlePose,
        program::{ActorProgram, ProgramState, ReleaseLevel},
        staging::FrozenStatus,
    },
    presentation::{resources::DisplayedActor, TransformSamples},
    turn::clock::TimerHolds,
};
use lifestream_fixed::{Angle, Q12};

use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use std::collections::VecDeque;

/// Status priority and native eight-bit display RGB colors.
const COLORS: [(StatusEffect, [u8; 3]); 8] = [
    (StatusEffect::Numb, [0x8f, 0x8f, 0x8f]),
    (StatusEffect::Petrify, [0x8f, 0x8f, 0x8f]),
    (StatusEffect::Poison, [0x00, 0xff, 0x00]),
    (StatusEffect::Berserk, [0xff, 0x00, 0x00]),
    (StatusEffect::Peerless, [0xff, 0xff, 0x00]),
    (StatusEffect::Darkness, [0x00, 0x00, 0x00]),
    (StatusEffect::Regenerate, [0xf0, 0x60, 0x14]),
    (StatusEffect::Manipulate, [0x00, 0xff, 0xff]),
];

/// Retains status pulse samples for material presentation until actor teardown.
#[derive(Component, Default, Debug)]
pub(crate) struct StatusTint {
    /// Fixed sampler's preceding normalized RGB and blend weight, in display color space.
    pub previous: Vec4,
    /// Fixed sampler's current normalized RGB and blend weight, in display color space.
    pub current: Vec4,
    /// Sampler-selected combat status bit; zero disables the pulse.
    selected: u32,
    /// Last [`DisplayedActor::refreshes`] value the sampler observed.
    refreshes: u32,
    /// Sampler-owned flag that holds the fade; Petrify shows its color without a pulse.
    held: bool,
    /// Sampler-owned phase in the wrapping zero-through-thirty-one pulse cycle.
    ///
    /// Effect fade leases restore the value that they saved at birth.
    pub(super) phase: u8,
    /// Sampler-owned blend weight in Q12 units; an active pulse spans `0x080..=0x880`.
    ///
    /// Effect fade leases restore the value that they saved at birth.
    pub(super) fade: u16,
}

impl StatusTint {
    /// Returns the signed Q12 step that the next unpaused pulse update adds to the fade.
    ///
    /// Phases 0..=15 add `0x80` and phases 16..=31 subtract it. Without a
    /// pulsing status the step is zero.
    pub(super) fn pulse_step(&self) -> i16 {
        match (self.selected, self.held, self.phase) {
            (0, _, _) | (_, true, _) => 0,
            (_, _, 0..16) => 0x80,
            _ => -0x80,
        }
    }
}

/// Retains the displayed model scale until actor teardown.
///
/// Motion publication scales the model by `current + growth`.
#[derive(Component, Debug)]
pub(crate) struct StatusScale {
    /// Sampler-owned Small scale ratio in `0.5..=1.0`; construction starts at one.
    pub(crate) current: f32,
    /// Growth-owned dimensionless scale added to `current`; construction starts at zero.
    ///
    /// [`ScaleGrowth`] workers change it, and it stays until actor teardown.
    pub(crate) growth: f32,
}

impl Default for StatusScale {
    /// Initializes the model at its ordinary scale.
    fn default() -> Self {
        Self {
            current: 1.0,
            growth: 0.0,
        }
    }
}

/// Adds an effect-owned scale step to actors on each eligible battle frame.
///
/// Effect execution creates this beneath the invocation. The steps applied
/// stay after the worker retires through expiry or owner cancellation.
#[derive(Component)]
pub(crate) struct ScaleGrowth {
    /// Birth-captured combat entities.
    pub actors: Vec<Entity>,
    /// Definition-owned dimensionless scale change per eligible battle frame.
    pub step: f32,
    /// Worker-owned remaining steps; zero retires the worker on its next update.
    pub remaining: u16,
}

/// Queues script-requested model size changes on the scene root until playback reaches them.
///
/// Actor scripts produce entries when they change AI status field `0x13`.
/// [`crate::presentation::action::advance`] starts each entry as a
/// [`ResizeWorker`] once the actions resolved before the script have played,
/// and starts no further action until that worker retires.
#[derive(Component, Default)]
pub(crate) struct ModelResizes {
    /// Requests in script order.
    pub entries: VecDeque<ModelResize>,
}

/// Requests a model size change for an actor.
pub(crate) struct ModelResize {
    /// Combat entity whose model scale changes.
    pub actor: Entity,
    /// Requested size in sixteenths of the ordinary size; `0x10` is the ordinary size.
    pub size: u8,
    /// Last resolved action pending when the script ran; the change starts after it
    /// plays, or before the next action when [`None`].
    pub after: Option<ActionId>,
}

/// Marks a [`ScaleGrowth`] worker that plays a [`ModelResize`]; later actions wait until it retires.
#[derive(Component)]
pub(crate) struct ResizeWorker;

/// Applies effect-owned growth steps before Small sampling in [`FixedUpdate`].
///
/// Explicit pause holds the workers. A worker retires on the update after its
/// last step, as the original's scale worker does.
pub(crate) fn advance_growth(
    mut commands: Commands,
    scenes: Query<&TimerHolds>,
    mut workers: Query<(Entity, &mut ScaleGrowth)>,
    mut scales: Query<&mut StatusScale>,
) {
    if scenes.single().is_ok_and(|holds| holds.paused) {
        return;
    }
    for (entity, mut worker) in &mut workers {
        if worker.remaining == 0 {
            commands.entity(entity).despawn();
            continue;
        }
        for actor in &worker.actors {
            if let Ok(mut scale) = scales.get_mut(*actor) {
                scale.growth += worker.step;
            }
        }
        worker.remaining -= 1;
    }
}

/// Samples Small scale before motion publication in [`FixedUpdate`].
///
/// Model-local scale
/// shrinks or grows by `0x80 / 0x1000` per unpaused tick, reaching half
/// or ordinary size after sixteen ticks. Reversal proceeds from the current size.
/// Motion publication scales body and weapon root displacements with this ratio.
/// Placement, formation facing and appearance-worker placement scale stay authoritative.
pub(crate) fn advance_scale(
    scenes: Query<&TimerHolds>,
    mut actors: Query<(&DisplayedActor, &mut StatusScale)>,
) {
    if scenes.single().is_ok_and(|holds| holds.paused) {
        return;
    }
    for (displayed, mut scale) in &mut actors {
        let target = if displayed.snapshot.statuses.contains(&StatusEffect::Small) {
            0.5
        } else {
            1.0
        };
        // Native scale steps of 0x80 become 1/32 of the default Q12 scale 0x1000.
        scale.current += (target - scale.current).clamp(-1.0 / 32.0, 1.0 / 32.0);
    }
}

/// Samples displayed status pulses after result delivery in [`FixedUpdate`].
///
/// Priority changes and presentation refreshes ([`DisplayedActor::refreshes`])
/// restart phase zero at fade `0x800`. Each unpaused tick
/// adds [`StatusTint::pulse_step`] before decrementing phase, so the first step
/// gives `0x880`, the next 16 fall to `0x080` and the next 16 rise to `0x880`.
/// Petrify holds `0x800`. Appearance workers retain their independent tint;
/// rendering composes both samples. Effect fade leases advance before this
/// system in the same update and read the step it applies. Actors that a
/// [`FrozenStatus`] lease selects keep their phase, fade, tint and status
/// color selection until the lease ends.
pub(crate) fn advance(
    scenes: Query<&TimerHolds>,
    freezes: Query<&FrozenStatus>,
    mut actors: Query<(Entity, &DisplayedActor, &mut StatusTint)>,
) {
    let paused = scenes.single().is_ok_and(|holds| holds.paused);
    for (entity, displayed, mut tint) in &mut actors {
        tint.previous = tint.current;
        if paused || freezes.iter().any(|freeze| freeze.actors.contains(&entity)) {
            continue;
        }
        let Some((effect, color)) = COLORS
            .iter()
            .find(|(effect, _)| displayed.snapshot.statuses.contains(effect))
        else {
            tint.selected = 0;
            tint.current.w = 0.0;
            continue;
        };
        let selected = 1u32 << (*effect as u8);
        // Every presentation refresh restarts the pulse, also for an unchanged status.
        if tint.selected != selected || tint.refreshes != displayed.refreshes {
            tint.selected = selected;
            tint.refreshes = displayed.refreshes;
            tint.phase = 0;
            tint.fade = 0x800;
        }
        tint.held = *effect == StatusEffect::Petrify;
        if !tint.held {
            tint.fade = tint.fade.saturating_add_signed(tint.pulse_step());
            tint.phase = tint.phase.wrapping_sub(1) & 31;
        }
        // Native RGB bytes normalize by 255; Q12 blend weights normalize by 0x1000.
        tint.current = Vec4::new(
            f32::from(color[0]) / 255.0,
            f32::from(color[1]) / 255.0,
            f32::from(color[2]) / 255.0,
            Q12(i32::from(tint.fade)).to_f32(),
        );
    }
}

/// Turns Confused and Manipulated actors in their idle stream after placement tracks in [`FixedUpdate`].
///
/// Each unpaused battle frame, for an actor whose idle stream runs and whose
/// displayed statuses do not hold Petrify:
/// - Confusion adds native yaw `0x100` (a sixteenth turn) to the displayed
///   facing; a full turn takes 16 frames.
/// - Manipulate then sets the displayed facing to native yaw `0x800` when the
///   base facing is yaw 0, and to yaw 0 otherwise, so the actor faces away from
///   its formation side.
///
/// The facing stays where it is when the status ends; the next stream that
/// sets the facing restores it.
pub(crate) fn spin(
    scenes: Query<&TimerHolds>,
    mut actors: Query<(
        &DisplayedActor,
        &IdlePose,
        &ActorHome,
        Option<&ActorProgram>,
        Option<&ProgramState>,
        &mut TransformSamples,
    )>,
) {
    if scenes.single().is_ok_and(|holds| holds.paused) {
        return;
    }
    // Native yaw converts to a negated Bevy Y rotation, as placement turns do.
    let step = Quat::from_rotation_y(-(0x100 as f32) * Angle::RADIANS_PER_UNIT);
    for (displayed, idle, home, program, state, mut pose) in &mut actors {
        let statuses = &displayed.snapshot.statuses;
        if statuses.contains(&StatusEffect::Petrify)
            || matches!(state, Some(ProgramState::Fault { .. }))
        {
            continue;
        }
        // Actors without a program show the startup idle stream 0.
        let idle_stream = program.map_or(idle.selector == 0, |program| {
            program.release == ReleaseLevel::Completed && program.cursor.stream == idle.selector
        });
        if !idle_stream {
            continue;
        }
        if statuses.contains(&StatusEffect::Confusion) {
            pose.current.rotation = step * pose.current.rotation;
        }
        if statuses.contains(&StatusEffect::Manipulate) {
            // A base facing of native yaw 0 is the identity rotation; 0x800 is a half turn.
            pose.current.rotation = if home.facing.angle_between(Quat::IDENTITY) < 1e-3 {
                Quat::from_rotation_y(-(0x800 as f32) * Angle::RADIANS_PER_UNIT)
            } else {
                Quat::IDENTITY
            };
        }
    }
}

impl LastSample for ScaleGrowth {
    fn last_sample(&self) -> bool {
        self.remaining == 0
    }
}
