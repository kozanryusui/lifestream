//! Builds JOKER2's finish: `STOP` signs and `HARI` hands in front of the first recipient.
//!
//! On finish age 0 the finish saves the first recipient's attachment 0 `P`,
//! its native yaw `y` and its native extent, and plays sound `0x57` at the
//! recipients' center. With `R = min(extent + 0x100, 0x76c)`,
//! `S = min(R, 0x4f2)`, `A = trunc(S * 4096 / 1000)` and
//! `B = trunc(S * 4096 / 1120)`, five meshes draw at `P + Ry(y) * (0, 0, -d)`
//! with native Euler `(0, y, z)` and Q12 scale `s` until finish age 35.
//!
//! | Mesh | Start `d` | Start `s`, `z` | Draw ages | Changes after a draw |
//! | --- | --- | --- | --- | --- |
//! | `STOP_1` | `R` | 0, 0 | 0..=35 | Ages 0..=3: `s += trunc(A / 4)`. |
//! | `STOP_2` pair | `R ± trunc(S * 200 / 1000)` | 0, 0 | 3..=35 | Ages 3..=10: `s += trunc(B / 8)`. |
//! | `HARI_1` pair | `R ± trunc(S * 264 / 1000)` | `2A`, `0x800` | 15..=35 | Ages 15..=22: `z += 0x100`, `s -= trunc(A / 8)`. |
//!
//! On ages 25..=35 every mesh also turns `z += 0x80` and shrinks by
//! `trunc(A / 10)` (`STOP_1`, `HARI_1`) or `trunc(B / 10)` (`STOP_2`); the
//! pairs move toward the recipient by a tenth of their offset. `STOP_1` draws
//! the opaque descriptor at full color, `STOP_2` the additive descriptor.
//! The first recipient's result reveals on finish age 25.
//!
//! # Hand copies
//!
//! On each draw of a `HARI_1` hand, copy `k` of four draws the additive
//! descriptor at Z angle `seed[k] + (age - 15) * 0x100` when that angle is
//! in `0x801..=0xfff`, with seeds `0x700, 0x600, 0x500, 0x400`. The copies
//! of a draw start from the hand's scale and grow it by `trunc(A / 8)` each,
//! capped at `2A`. Their Q12 controls `0x800, 0xc00, 0xd00, 0xe00` scale the
//! RGB by `(255 - (control >> 4)) / 255`.

use super::{inverse_mix, FacingPose};
use crate::native::word;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::behavior::Timeline;
use lifestream_battle::authoring::{
    behavior::EffectContext,
    recipe::{EffectOperation, MeshAssetId, MeshSample, SoundPlacement, SoundRecipe},
};

use anyhow::Result;

/// Identifies the opaque `HARI_1` descriptor.
pub(super) const HAND: MeshAssetId = MeshAssetId(2);

/// Identifies the additive `HARI_1` descriptor.
pub(super) const HAND_COPY: MeshAssetId = MeshAssetId(3);

/// Identifies the opaque `STOP_1` descriptor.
pub(super) const SIGN: MeshAssetId = MeshAssetId(4);

/// Identifies the additive `STOP_2` descriptor.
pub(super) const SIGN_PAIR: MeshAssetId = MeshAssetId(5);

/// Lists the hand copies' Z angle seeds and Q12 controls.
const COPIES: [(i32, i32); 4] = [
    (0x700, 0x800),
    (0x600, 0xc00),
    (0x500, 0xd00),
    (0x400, 0xe00),
];

/// Defines the last finish age that the meshes draw.
const LAST_AGE: i32 = 35;

/// Defines the finish age that reveals the first recipient.
const REVEAL_AGE: u32 = 25;

/// Holds a mesh's native distance, Z angle and Q12 scale.
struct State {
    /// Native distance in front of the recipient.
    distance: i32,
    /// Native Z angle in `0x1000` units per turn.
    angle: i32,
    /// Q12 scale.
    scale: i32,
}

/// Starts the operations of finish age `age` and reports whether the finish has ended.
///
/// `now` is the owner age; delayed clips go to `pending` with their owner start ages.
pub(super) fn tick(
    context: &mut EffectContext,
    age: u32,
    now: u32,
    pending: &mut Timeline,
) -> Result<bool> {
    if age == 0 {
        let pose = FacingPose::first(context)?;
        let reach = (pose.extent + 0x100).min(0x76c);
        let size = reach.min(0x4f2);
        let a = word(Q12::ratio(size, 1000).0);
        let b = word(Q12::ratio(size, 1120).0);
        let sign_offset = size * 200 / 1000;
        let hand_offset = size * 264 / 1000;
        let mut branch = context.branch(Some(0), 0);
        branch.start(EffectOperation::sound(SoundRecipe {
            sound: 0x57,
            placement: SoundPlacement::Recipients,
        }))?;
        branch.start(super::world_clip(SIGN, sign(&pose, reach, a)))?;
        for side in [1, -1] {
            pending.at(
                now + 3,
                Some(0),
                super::world_clip(
                    SIGN_PAIR,
                    sign_pair(&pose, reach, side * sign_offset, sign_offset / 10, b),
                ),
            );
            let (hand, copies) = hand(&pose, reach + side * hand_offset, hand_offset / 10, a);
            pending.at(now + 15, Some(0), super::world_clip(HAND, hand));
            for (start, samples) in copies {
                pending.at(now + start, Some(0), super::world_clip(HAND_COPY, samples));
            }
        }
    }
    if age == REVEAL_AGE {
        context.reveal_recipients()?;
    }
    Ok(age > LAST_AGE as u32)
}

/// Builds the central `STOP_1` samples of ages `0..=35`.
fn sign(pose: &FacingPose, reach: i32, a: i32) -> Vec<MeshSample> {
    let mut state = State {
        distance: reach,
        angle: 0,
        scale: 0,
    };
    (0..=LAST_AGE)
        .map(|age| {
            // Inverse control 0 keeps full color.
            let sample = pose.sample(state.distance, state.angle, state.scale);
            if age < 4 {
                state.scale = word(state.scale + a / 4);
            } else if age >= 25 {
                state.angle = word(state.angle + 0x80);
                state.scale = word(state.scale - a / 10);
            }
            sample
        })
        .collect()
}

/// Builds a `STOP_2` sample list of ages `3..=35` at signed offset `offset` from `reach`.
fn sign_pair(pose: &FacingPose, reach: i32, offset: i32, step: i32, b: i32) -> Vec<MeshSample> {
    let mut state = State {
        distance: reach + offset,
        angle: 0,
        scale: 0,
    };
    (3..=LAST_AGE)
        .map(|age| {
            let sample = pose.sample(state.distance, state.angle, state.scale);
            if age <= 10 {
                state.scale = word(state.scale + b / 8);
            } else if age >= 25 {
                state.angle = word(state.angle + 0x80);
                state.scale = word(state.scale - b / 10);
                state.distance = word(state.distance - step);
            }
            sample
        })
        .collect()
}

/// Builds a `HARI_1` sample list of ages `15..=35` at `distance` and its copies with their finish start ages.
fn hand(
    pose: &FacingPose,
    distance: i32,
    step: i32,
    a: i32,
) -> (Vec<MeshSample>, Vec<(u32, Vec<MeshSample>)>) {
    let cap = 2 * a;
    let mut state = State {
        distance,
        angle: 0x800,
        scale: cap,
    };
    let mut copies: Vec<(u32, Vec<MeshSample>)> = Vec::new();
    let mut hand = Vec::new();
    for age in 15..=LAST_AGE {
        hand.push(pose.sample(state.distance, state.angle, state.scale));
        // The copies' scale grows from the hand's scale within this draw only.
        let mut scale = state.scale;
        for (index, (seed, control)) in COPIES.iter().enumerate() {
            let angle = seed + (age - 15) * 0x100;
            if angle > 0x800 && angle < 0x1000 {
                scale = (scale + a / 8).min(cap);
                let sample = MeshSample {
                    display_mix: inverse_mix(*control),
                    ..pose.sample(state.distance, angle, scale)
                };
                match copies.get_mut(index) {
                    Some((_, samples)) => samples.push(sample),
                    None => copies.push((age as u32, vec![sample])),
                }
            }
        }
        if age <= 22 {
            state.angle = word(state.angle + 0x100);
            state.scale = word(state.scale - a / 8);
        } else if age >= 25 {
            state.angle = word(state.angle + 0x80);
            state.scale = word(state.scale - a / 10);
            state.distance = word(state.distance - step);
        }
    }
    (hand, copies)
}
