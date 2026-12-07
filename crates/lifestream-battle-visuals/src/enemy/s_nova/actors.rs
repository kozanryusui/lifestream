//! Changes the actor display flags of Super Nova.
//!
//! The main counter writes actor flags during the primary callbacks. Actor
//! streams and actor drawing run earlier in the same frame, so each write
//! shows on the next battle frame. Visibility fades use the scene wait preset,
//! which battle setup sets to `0x0e` (14 frames); no actor stream in formation
//! 924 changes it.
//!
//! | Main counter | Original write | Lifestream, from the next frame |
//! | --- | --- | --- |
//! | 1 | Disappear request (`+0x11b6 \| 2`) for the acting actor | [`ActorVisibility::Vanish`] for the source on counter 2 |
//! | 100 | Mesh hide (`+0x119d \| 4`) and party status freeze (`\| 2`) for all ten actors | [`ActorLeaseKind::Hide`] and [`ActorLeaseKind::FreezeStatus`] on counters 101..=1378 |
//! | 1378 | Restores the flag bytes saved at the start and sets the appear request (`+0x11b6 \| 4`) for all ten actors | The leases end; [`ActorVisibility::Appear`] on counter 1379 |
//! | 1538..=1636 | Moves the displayed native Z of actors 0..=2 to their Z saved on 1538 plus `5 * n ± 10`, `n = counter - 1538` | [`EffectOperation::StageActors`] on counters 1539..=1637 |
//! | 1637 | Restores the saved Z after that counter's write | The staging ends; counter 1638 shows the base placement |
//!
//! # Party offsets
//!
//! On counter `1538 + n`, actor `i` gets `-10` when `0x8c + n + i` is even
//! and `+10` otherwise, so the three party slots alternate against each other
//! and against the previous frame while they drift by native Z `+500`. Native
//! Z converts to Bevy Z `-z * BATTLE_SCALE` in the world-axis stage frame.

use super::stage;

use lifestream_battle::authoring::{
    recipe::{
        ActorGroup, ActorLease, ActorLeaseKind, ActorVisibility, ActorVisibilityFade, EffectAnchor,
        EffectOperation, StageCoincident, StageFollow, StageHinge, StageOrigin, StagePhase,
        StageRecipe, StageSelection,
    },
    BATTLE_SCALE,
};

use bevy::prelude::*;
use std::borrow::Cow;

/// Defines the visibility fade duration in battle frames, the scene wait preset `0x0e`.
const FADE_TICKS: u8 = 0x0e;

/// Defines the first main counter with hidden actors.
const HIDE_COUNTER: u32 = 101;

/// Defines the main counter of the appear requests.
const APPEAR_COUNTER: u32 = 1379;

/// Defines the source vanish lease cap in battle frames, from counter 2 through
/// the end of the appear fade: `1379 - 2 + 14 = 1391`.
const VANISH_LEASE_TICKS: u16 = (APPEAR_COUNTER - 2) as u16 + FADE_TICKS as u16;

/// Defines the first main counter that shows a party offset.
const OFFSET_COUNTER: u32 = 1539;

/// Defines the main counters with a party offset write, 1538..=1636.
const OFFSET_TICKS: u16 = 99;

/// Returns the party offset staging of party slot `slot`.
fn offsets(slot: u16) -> EffectOperation {
    let phases = (0..i32::from(OFFSET_TICKS))
        .map(|n| {
            let jitter = if (0x8c + n + i32::from(slot)) % 2 == 0 {
                -10
            } else {
                10
            };
            // Native Z offset 5 * n + jitter converts to Bevy Z with the opposite sign.
            let z = (5 * n + jitter) as f32 * BATTLE_SCALE;
            StagePhase {
                shift: Vec3::new(0.0, 0.0, -z),
                ..StagePhase::HOLD
            }
        })
        .collect();
    EffectOperation::StageActors(StageRecipe {
        selection: StageSelection::Index(slot),
        coincident: StageCoincident::Exclude,
        anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
        origin: StageOrigin::Birth,
        rotation: Quat::IDENTITY,
        hinge: StageHinge::DEFAULT,
        follow: StageFollow::Off,
        phases: Cow::Owned(phases),
    })
}

/// Returns the actor operations of a main counter.
pub(super) fn operations(counter: u32) -> Vec<EffectOperation> {
    let all = || StageSelection::Group(ActorGroup::All);
    match counter {
        // The lease keeps the source hidden until the appear fade on
        // `APPEAR_COUNTER` shows it; an aborted effect shows it at once.
        2 => vec![EffectOperation::ActorVisibility(ActorVisibility::Vanish {
            fade: ActorVisibilityFade {
                selection: StageSelection::Source,
                coincident: StageCoincident::Exclude,
                ticks: FADE_TICKS,
            },
            lease: Some(VANISH_LEASE_TICKS),
        })],
        HIDE_COUNTER => {
            let ticks = (APPEAR_COUNTER - HIDE_COUNTER) as u16;
            vec![
                EffectOperation::LeaseActors {
                    kind: ActorLeaseKind::Hide,
                    lease: ActorLease {
                        selection: all(),
                        coincident: StageCoincident::Exclude,
                        ticks,
                    },
                },
                // Flag 2 freezes the status pulse of party slots only.
                EffectOperation::LeaseActors {
                    kind: ActorLeaseKind::FreezeStatus,
                    lease: ActorLease {
                        selection: StageSelection::Group(ActorGroup::Party),
                        coincident: StageCoincident::Exclude,
                        ticks,
                    },
                },
            ]
        }
        APPEAR_COUNTER => vec![EffectOperation::ActorVisibility(ActorVisibility::Appear(
            ActorVisibilityFade {
                selection: all(),
                coincident: StageCoincident::Exclude,
                ticks: FADE_TICKS,
            },
        ))],
        OFFSET_COUNTER => (0..3).map(offsets).collect(),
        _ => Vec::new(),
    }
}
