//! Binds actor motion requests to scene-owned body and weapon assets.
//!
//! Selection checks bank domains and track lengths before changing playback.
//! Both tracks retain the body's frame clock. Optional limit banks require their
//! later asset owner; unsupported slots retain their catalog diagnostics.

use super::step::MotionSelection;
use crate::actor::{
    animation::AnimationAssets,
    limit_banks::BODY_RECORDS,
    motion::{ActorMotion, MotionClock, MotionJoint, MotionPlayback},
    placement::ActorRole,
};

use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::prelude::*;

/// Binds a finite body clip and its selected weapon track to the actor clock.
///
/// Asset checks finish before either track changes. Party slots `0x2c..=0x33`
/// select bodies 0 through 7 of the bank of `limit`, the Limit effect the actor
/// plays; their weapon tracks follow the eight bodies. Ordinary weapon tracks
/// start [`ActorRole::weapon_track_offset`] slots after their body.
///
/// A slot at or past the model's body count, or a slot whose record defines no
/// pose, holds the current pose and counts as a finished motion, so the stream
/// continues on the next step. Reno's escape stream (enemy 48, stream 11)
/// selects motion 16 of 13 before it hides him; Helletic Hojo's right arm
/// (enemy 307) selects motions 47 and 48, which read undefined memory in the
/// original.
pub(in crate::actor) fn select(
    animation: &AnimationAssets,
    role: &ActorRole,
    selection: &MotionSelection,
    motions: &Assets<ActorMotion>,
    player: &mut MotionPlayback,
    weapon: Option<Mut<MotionJoint>>,
    limit: Option<u8>,
) -> Result<()> {
    let slot = usize::from(selection.slot);
    if slot >= animation.body_count {
        player.clock = MotionClock::Held;
        return Ok(());
    }
    let (records, body_slot, weapon_slot) =
        if matches!(role, ActorRole::Party) && (0x2c..=0x33).contains(&slot) {
            let limit = limit.context("party Limit motion has no active Limit")?;
            let bank = animation
                .limits
                .iter()
                .find(|bank| bank.effect == limit)
                .with_context(|| format!("Limit effect {limit:#x} has no motion bank"))?;
            (&bank.records, slot - 0x2c, slot - 0x2c + BODY_RECORDS)
        } else {
            (&animation.motions, slot, slot + role.weapon_track_offset())
        };
    let body = records
        .get(body_slot)
        .context("body motion is absent")?
        .as_ref()
        .map_err(|reason| anyhow!("{reason}"))?;
    let body_frames = motions
        .get(body)
        .context("body motion asset is absent")?
        .frames
        .len();
    // A clip without frames holds the current pose and counts as finished.
    if body_frames == 0 {
        player.clock = MotionClock::Held;
        return Ok(());
    }
    let track = if weapon.is_some() {
        let track = records
            .get(weapon_slot)
            .context("weapon motion is absent")?
            .as_ref()
            .map_err(|reason| anyhow!("{reason}"))?;
        ensure!(
            motions
                .get(track)
                .context("weapon motion asset is absent")?
                .frames
                .len()
                == body_frames,
            "body and weapon frame counts differ"
        );
        Some(track.clone())
    } else {
        None
    };
    if let Some(mut weapon) = weapon {
        weapon.track = track;
    }
    player.motion = body.clone();
    player.slot = slot;
    player.clock = MotionClock::Once {
        next_frame: usize::from(selection.advance).min(body_frames.saturating_sub(1)),
        finished: false,
    };
    Ok(())
}
