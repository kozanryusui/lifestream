//! Plays the ending presentation between combat and the result screen.
//!
//! When the ending becomes ready, the result decides the presentation:
//!
//! | Result | Party stream | Hold | Extras |
//! | --- | --- | --- | --- |
//! | Victory, formation flag `0x08` | `0x0c` (victory pose) | `0x31` frames | Fanfare (track `0x2e`), victory camera |
//! | Escape, end flag `0x04` (held page buttons) | `0x0e` (run away) | 8 frames | |
//! | Escape, end flag `0x08` (escape command or item, removed party) | none | none | |
//! | Defeat | none | `0x1e` frames | Game over music (track `0x3a`) |
//! | Timeout | none | none | |
//!
//! Source rules can skip the victory poses or the fanfare. A Battle Square battle
//! (mode bit `0x40`) skips the escape and defeat rows. After the hold, the
//! screen ramps to black over [`RAMP_FRAMES`] battle frames while the poses
//! continue; the victory marker and defeat add one frame before the ramp. The
//! result screen waits until the ramp ends.

use crate::{
    action::result::ResultMessage,
    actor::{
        placement::FormationArrangement,
        pose::IdlePose,
        program::{self, AnimationBinding},
    },
    camera::{runtime::CameraRuntime, CameraContinuation},
    combatant::{state::AiActor, status::StatusState},
    effect::screen::ScreenRamp,
    message,
    mode::BattleMode,
    random::BattleRandom,
    state::BattleRules,
    turn::clock::TimerHolds,
};
use lifestream_media::audio::AudioCommandMessage;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use lifestream_state::BattleResult;
use lifestream_vm_battle::actor::ActorSlot;
use log::error;
use rand::RngExt;

/// Party actor stream for the victory pose.
const VICTORY_STREAM: u8 = 0x0c;

/// Party actor stream for a successful escape.
const ESCAPE_STREAM: u8 = 0x0e;

/// Victory fanfare music ID.
const FANFARE_TRACK: u16 = 0x2e;

/// Game over music ID that a defeat starts.
const DEFEAT_TRACK: u16 = 0x3a;

/// Battle frames the darkening ramp runs before the result screen opens.
const RAMP_FRAMES: u16 = 16;

/// Holds the result screen until the ending presentation finishes.
///
/// Ending readiness inserts it on the scene root; [`advance`] counts it down once
/// per battle frame, starts the darkening ramp when the pose hold ends, and result
/// initialization waits for the ramp to finish.
#[derive(Component)]
pub(crate) struct EndingPresentation {
    /// Remaining battle frames of the current phase.
    pub(crate) remaining: u16,
    /// Whether the darkening ramp phase runs; false during the pose hold.
    pub(crate) ramping: bool,
    /// Extra battle frame before the ramp, for the victory marker or defeat.
    marker: bool,
}

impl EndingPresentation {
    /// Reports whether the ending presentation has finished.
    pub(crate) fn finished(&self) -> bool {
        self.ramping && self.remaining == 0
    }
}

/// Starts the ending presentation for the result and inserts its hold.
///
/// `removal` reports normalized end flag `0x08`; it takes precedence over every
/// row with poses or a hold.
pub(super) fn start(
    world: &mut World,
    root: Entity,
    result: &BattleResult,
    removal: bool,
) -> Result<()> {
    let rules = world.get::<BattleRules>(root).cloned().unwrap_or_default();
    let poses = world
        .get::<FormationArrangement>(root)
        .is_some_and(|arrangement| arrangement.victory_pose)
        && !rules.skip_victory_pose;
    let square = world
        .get::<BattleMode>(root)
        .is_some_and(|mode| mode.square().is_some());
    let defeat = matches!(result, BattleResult::Defeat) && !square && !removal;
    let (stream, remaining) = match result {
        _ if removal => (None, 0),
        BattleResult::Victory if poses => (Some(VICTORY_STREAM), 0x31),
        BattleResult::Victory => (None, 0),
        BattleResult::Escape | BattleResult::Defeat if square => (None, 0),
        BattleResult::Escape => (Some(ESCAPE_STREAM), 8),
        BattleResult::Defeat => (None, 0x1e),
        BattleResult::Timeout => (None, 0),
    };
    world.entity_mut(root).insert(EndingPresentation {
        remaining,
        ramping: false,
        marker: defeat || matches!(result, BattleResult::Victory) && poses,
    });
    if defeat {
        // Battle text 8 reads "Game over..". It names no actor, so lane zero stands in as its source.
        message::announce(
            world,
            ActorSlot::try_from(0)?,
            &ResultMessage {
                entry: 8,
                parameters: Vec::new(),
                duration: None,
                delay: 0,
                sound: false,
            },
            None,
        )?;
        if let Some(mut messages) = world.get_resource_mut::<Messages<AudioCommandMessage>>() {
            messages.write(AudioCommandMessage::PlayMusic {
                track: DEFEAT_TRACK,
            });
        }
    }
    if let Some(stream) = stream {
        let mut actors =
            world.query_filtered::<(Entity, &AiActor, &StatusState), With<AnimationBinding>>();
        let party: Vec<_> = actors
            .iter(world)
            .filter(|(_, ai, statuses)| {
                usize::from(&ai.slot) < 3
                    && !statuses.current.contains(&StatusEffect::Death)
                    && !statuses.current.contains(&StatusEffect::Petrify)
            })
            .map(|(entity, ..)| entity)
            .collect();
        for actor in party {
            // The idle selector keeps the pose stream after the first pass.
            if let Some(mut idle) = world.get_mut::<IdlePose>(actor) {
                idle.selector = stream;
            }
            if let Err(failure) = program::start(world, actor, stream) {
                error!("Battle ending pose stream {stream:#x} failed: {failure:#}");
            }
        }
    }
    if matches!(result, BattleResult::Victory) && poses {
        world.entity_mut(root).remove::<CameraRuntime>();
        let lane = world
            .get_mut::<BattleRandom>(root)
            .map_or(0, |mut random| random.rng.random::<u8>() % 3);
        if let Some(mut camera) = world.get_mut::<CameraContinuation>(root) {
            *camera = CameraContinuation::Result { lane };
        }
        if !rules.skip_victory_music {
            if let Some(mut messages) = world.get_resource_mut::<Messages<AudioCommandMessage>>() {
                messages.write(AudioCommandMessage::PlayMusic {
                    track: FANFARE_TRACK,
                });
            }
        }
    }
    Ok(())
}

/// Counts the presentation down once per battle frame in [`FixedUpdate`].
///
/// When the pose hold ends, it starts the persistent darkening ramp under the scene
/// root and holds [`RAMP_FRAMES`] more frames. Pause holds the count. The final
/// duel holds the same frames without the ramp, so the screen keeps the effect
/// image of the last action.
pub(crate) fn advance(
    mut commands: Commands,
    mut roots: Query<(
        Entity,
        &mut EndingPresentation,
        Option<&TimerHolds>,
        Option<&BattleMode>,
    )>,
) {
    for (root, mut presentation, holds, mode) in &mut roots {
        if holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        presentation.remaining = presentation.remaining.saturating_sub(1);
        if presentation.remaining == 0 && !presentation.ramping {
            presentation.ramping = true;
            presentation.remaining = RAMP_FRAMES + u16::from(presentation.marker);
            if matches!(mode, Some(BattleMode::FinalDuel(_))) {
                continue;
            }
            commands.spawn((
                ScreenRamp::default(),
                Transform::default(),
                Visibility::default(),
                ChildOf(root),
            ));
        }
    }
}
