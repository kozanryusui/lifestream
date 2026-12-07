//! Defines the trails, bursts and hits of Beat Rush, Somersault and Waterkick.
//!
//! The behaviors play entries `beat_rush` through `waterkick` of [`super::TIFA`]. Ages
//! are owner ages in battle frames.
//!
//! # Beat Rush (`beat_rush`, returns at 20)
//!
//! | Age | Operations |
//! | --- | --- |
//! | 1 | Fist ribbon over four sampled frames; draws ages 2..=7 |
//! | 5, 9, 12 | HIT_1 300 native units in front of the fist; sound `0x15b` |
//! | 7 | Fist ribbon over six sampled frames; draws ages 8..=17 |
//!
//! # Somersault (`somersault`, returns at 28)
//!
//! | Age | Operations |
//! | --- | --- |
//! | 11 | Leg trail sampled for six frames around model point 1 |
//! | 12 | Captures the burst point: the target point, lowered to Tifa's foot (model point `0x17`) when the foot is lower; HIT_1 there; sounds `0x125` and `0xe7` |
//! | 12, 13 | Eight triangle streaks per frame around the burst point |
//! | 12..=14 | 20 burst particles per frame at native speed 140 |
//! | 14 | HIT_3 flash at the burst point |
//!
//! # Waterkick (`waterkick`, returns at 16)
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Leg trail around model point `0x10` through age 12; sound `0xe7` |
//! | 5 | Captures the burst point: the target's X/Z at the height of Tifa's model point `0x17` local `(0, 200, 0)`, raised by native `0x140` |
//! | 5..=7 | 20 burst particles per frame at native speed 270 |
//! | 6 | HIT_1 and 6..=9 HIT_2 at the point; sound `0x125`; first ring |
//! | 8 | Second ring |
//!
//! # Differences from the original
//!
//! - The trails follow [`super::trail`]. The original Beat Rush code stores
//!   the center track in a cell that it never reads and reads cells that it
//!   never writes, so it draws fans from the side points toward the battle
//!   origin. Lifestream draws the three-track ribbon that the code describes
//!   (uninitialized values).
//! - The original paired trail reads inner points by the outer point count;
//!   when the inner track has fewer points it reads stale cells. Lifestream
//!   repeats the last inner point (uninitialized values).
//! - The original raises the grey step only for quads that pass its screen
//!   clip test. The trail builder runs on the fixed clock without the
//!   rendered view, so Lifestream raises it for every quad.

use super::{
    burst, flash, hit, sound,
    streak::{self, Radius, StreakKind},
    trail::{FistRibbon, PairedTracks, PairedTrail},
    ActorFlashes, HIT_1, HIT_2, RING, TARGET,
};
use lifestream_fixed::Q12;

use lifestream_battle::authoring::{
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, PointSelection,
        QuadTrailRecipe, SoundRecipe, SoundVoice,
    },
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::RngExt;
use std::sync::Arc;

const BEAT_RUSH_HIT_SOUND: u16 = 0x15b;
const BURST_SOUND: u16 = 0x125;
const BURST_SECOND_SOUND: u16 = 0xe7;
const LEG_TRAIL_SOUND: u16 = 0xe7;

/// Selects the point 300 native units in front of the fist in the fist's frame.
const PUNCH: EffectAnchor =
    EffectAnchor::actor_local(0, PointSelection::Index(0x20), Vec3::new(0.0, 0.0, 3.0));

/// Identifies the slot holding the burst point.
const IMPACT: usize = 0;

/// Selects the target point saved for the impact point.
const TARGET_POINT: usize = 1;

/// Selects Tifa's foot point saved for the impact point.
const FOOT: usize = 2;

/// Identifies the frame at Waterkick's impact point, in world axes.
const WATER_FRAME: usize = 0;

/// Plays Beat Rush.
#[derive(Clone)]
pub(super) struct BeatRush;

/// Lists the actor flashes of [`BeatRush`].
const BEAT_RUSH_FLASHES: ActorFlashes = ActorFlashes {
    ages: &[5, 12],
    sparks: &[],
};

impl EffectBehavior for BeatRush {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        match age {
            1 => operations.push(ribbon(4)),
            7 => operations.push(ribbon(6)),
            _ => {}
        }
        if matches!(age, 5 | 9 | 12) {
            // Native Q12 factors 0xa00..0x11ff (0x1000..0x15ff at age 12) multiply by
            // 0x1400 >> 12 = 1.25: 0xa00 / 4096 * 1.25 = 0.78 and 0x11ff / 4096 * 1.25 = 1.41.
            let scale = if age == 12 {
                (1.25, 1.72)
            } else {
                (0.78, 1.41)
            };
            operations.push(hit(HIT_1, PUNCH, scale, 50.0));
            operations.push(sound(BEAT_RUSH_HIT_SOUND, PUNCH));
        }
        operations.extend(BEAT_RUSH_FLASHES.operations(age, &mut context.random));
        let mut effect = context.branch(None, 0);
        effect.start_all(operations)?;
        Ok(Flow::until(age >= 20))
    }
}

/// Plays Somersault.
#[derive(Clone)]
pub(super) struct Somersault;

/// Lists the actor flashes of [`Somersault`].
const SOMERSAULT_FLASHES: ActorFlashes = ActorFlashes {
    ages: &[14],
    sparks: &[],
};

impl EffectBehavior for Somersault {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        match age {
            11 => operations.push(paired_trail(
                PairedTracks::Somersault,
                [
                    EffectAnchor::actor(0, PointSelection::Index(1)),
                    EffectAnchor::actor(0, PointSelection::Index(0x17)),
                ],
            )),
            12 => {
                // The target point drops to the height of Tifa's foot, model point
                // 0x17, when the foot is lower.
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(TARGET_POINT),
                    anchor: TARGET,
                });
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(FOOT),
                    anchor: EffectAnchor::actor(0, PointSelection::Index(0x17)),
                });
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(IMPACT),
                    anchor: EffectAnchor::lower(TARGET_POINT, FOOT),
                });
                // The Q12 factor 0x1000..0x17ff multiplies by 0x1400 >> 12 = 1.25.
                operations.push(hit(HIT_1, EffectAnchor::saved(IMPACT), (1.25, 1.87), 50.0));
                operations.push(sound(BURST_SOUND, TARGET));
                operations.push(EffectOperation::Sound {
                    voice: SoundVoice::Channel(SoundChannel::Channel2),
                    recipe: SoundRecipe::at(BURST_SECOND_SOUND, TARGET),
                });
            }
            // HIT_3 draws Q12 factors 0x200, 0x500, 0x1000, 0x400 and 0x100 of scale 0x1000.
            14 => operations.push(EffectOperation::Mesh(flash(
                EffectAnchor::saved(IMPACT),
                4096.0,
                &[512.0, 1280.0, 4096.0, 1024.0, 256.0],
            ))),
            _ => {}
        }
        if (12..14).contains(&age) {
            // Streak lengths grow by 400..=499 and radii by 900..=1099 native units per frame.
            let polygons = streak::streaks(&mut context.random, &SOMERSAULT_STREAKS, 8)
                .iter()
                .map(|frames| streak::polygon(0, frames))
                .collect();
            operations.push(streak::pool(EffectAnchor::saved(IMPACT), false, polygons));
        }
        if (12..15).contains(&age) {
            operations.extend(
                burst(
                    &mut context.random,
                    &EffectAnchor::saved(IMPACT),
                    20,
                    140.0,
                    5,
                    50.0,
                )
                .into_iter()
                .map(EffectOperation::Mesh),
            );
        }
        operations.extend(SOMERSAULT_FLASHES.operations(age, &mut context.random));
        let mut effect = context.branch(None, 0);
        effect.start_all(operations)?;
        Ok(Flow::until(age >= 28))
    }
}

/// Defines Somersault's streaks: four draws, growing radius and no tilt.
const SOMERSAULT_STREAKS: StreakKind = StreakKind {
    lifetime: 3,
    radius: Radius::Growing(900, 1100),
    length: (400, 500),
    divisor: 1,
    tilt: (16, 48),
    tilts: false,
};

/// Plays Waterkick.
#[derive(Clone)]
pub(super) struct Waterkick;

impl EffectBehavior for Waterkick {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        match age {
            0 => {
                operations.push(paired_trail(
                    PairedTracks::Waterkick,
                    [
                        EffectAnchor::actor(0, PointSelection::Index(0x10)),
                        EffectAnchor::actor(0, PointSelection::Index(0x17)),
                    ],
                ));
                operations.push(sound(LEG_TRAIL_SOUND, TARGET));
            }
            5 => {
                // The point takes the target's X/Z and the height of Tifa's model
                // point 0x17 at native local (0, 200, 0), raised by native 0x140.
                // Point-frame offsets convert to Bevy (x, -y, -z) * 0.01.
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(TARGET_POINT),
                    anchor: TARGET,
                });
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(FOOT),
                    anchor: EffectAnchor::actor_local(
                        0,
                        PointSelection::Index(0x17),
                        Vec3::new(0.0, -2.0, 0.0),
                    ),
                });
                operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(WATER_FRAME),
                    origin: EffectAnchor::split(TARGET_POINT, FOOT),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Direction(Vec3::Z),
                    // Native Y -0x140 converts to Bevy +3.2.
                    offset: Vec3::new(0.0, 0x140 as f32 * BATTLE_SCALE, 0.0),
                    reach: None,
                    floor: false,
                }));
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(IMPACT),
                    anchor: EffectAnchor::frame(WATER_FRAME, Vec3::ZERO),
                });
            }
            6 => {
                let point = EffectAnchor::saved(IMPACT);
                // HIT_1 uses Q12 factors 0x1100..0x18ff times 1.25; HIT_2 uses
                // (0xa00..0xeff) * 0xdc0 >> 12, so 0x898 / 4096 = 0.54 through 0xce4 / 4096 = 0.80.
                operations.push(hit(HIT_1, point.clone(), (1.33, 1.95), 50.0));
                let count = context.random.random_range(6..10);
                for _ in 0..count {
                    operations.push(hit(HIT_2, point.clone(), (0.54, 0.80), 350.0));
                }
                operations.push(sound(BURST_SOUND, point));
                operations.push(EffectOperation::Mesh(ring(0xb75, 9, 5)));
            }
            8 => operations.push(EffectOperation::Mesh(ring(0x898, 7, 3))),
            _ => {}
        }
        if (5..8).contains(&age) {
            operations.extend(
                burst(
                    &mut context.random,
                    &EffectAnchor::saved(IMPACT),
                    20,
                    270.0,
                    6,
                    50.0,
                )
                .into_iter()
                .map(EffectOperation::Mesh),
            );
        }
        let mut effect = context.branch(None, 0);
        effect.start_all(operations)?;
        Ok(Flow::until(age >= 16))
    }
}

/// Defines a Beat Rush fist ribbon that samples `capture` frames.
///
/// The native offsets `(-110, -120, -80)`, `(-170, 0, -80)` and `(-110, 120, -80)`
/// convert to Bevy `(x, -y, -z) * 0.01` in the joint frame.
fn ribbon(capture: u16) -> EffectOperation {
    let anchor = |offset: Vec3| EffectAnchor::actor_local(0, PointSelection::Index(0x20), offset);
    EffectOperation::QuadTrail(QuadTrailRecipe::new(
        vec![
            anchor(Vec3::new(-1.1, 1.2, 0.8)),
            anchor(Vec3::new(-1.7, 0.0, 0.8)),
            anchor(Vec3::new(-1.1, -1.2, 0.8)),
        ],
        capture,
        2 * capture,
        Arc::new(FistRibbon { capture }),
    ))
}

/// Defines a Somersault, Waterkick or Final Heaven paired trail over the two anchor points.
///
/// Somersault samples frames 0..=5, Waterkick each of its 13 frames and Final
/// Heaven frames 0..=9.
pub(super) fn paired_trail(tracks: PairedTracks, anchors: [EffectAnchor; 2]) -> EffectOperation {
    let samples = match tracks {
        PairedTracks::Somersault => 6,
        PairedTracks::Waterkick => 13,
        PairedTracks::Straight => 10,
    };
    EffectOperation::QuadTrail(QuadTrailRecipe::new(
        anchors.into(),
        samples,
        // Point counts bound the drain, which ends every trail well before this limit.
        64,
        Arc::new(PairedTrail { tracks }),
    ))
}

/// Defines a camera-facing Waterkick ring at the burst point.
///
/// The Q12 scale starts at `start`, grows by a step that starts at `start` and
/// loses a quarter each frame, and draws ages `0..=end`. From age `fade` the
/// color mixes toward black by `(0x1000 / (end - fade)) * (age - fade)`. The
/// view offset `-(scale >> 3)` native units moves the ring toward the camera.
fn ring(start: i32, end: i32, fade: i32) -> MeshRecipe {
    let mut scale = start;
    let mut step = start;
    let samples: Vec<MeshSample> = (0..=end)
        .map(|age| {
            let mix = if age < fade {
                0
            } else {
                (0x1000 / (end - fade)) * (age - fade)
            };
            let sample = MeshSample {
                display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(mix).to_f32().min(1.0)),
                radial: -((scale >> 3) as f32) * BATTLE_SCALE,
                ..MeshSample::scaled(Q12(scale).to_f32())
            };
            scale += step;
            step -= step >> 2;
            sample
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(RING),
        anchor: EffectAnchor::saved(IMPACT),
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}
