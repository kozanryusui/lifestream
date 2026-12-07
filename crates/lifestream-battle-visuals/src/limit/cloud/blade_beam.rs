//! Defines Blade Beam's cutter, wake, hit ring and impact cloud, and its follow-up beams.
//!
//! [`BladeBeam`] plays effect `0x02` for the Limit's first action. A cutter
//! mesh travels from the acting actor toward the first recipient and leaves
//! explosion and line sprites behind it. The hit ring and the impact cloud play
//! at the recipient when its result shows. [`BladeBeamFollowUp`] plays effect
//! `0x4f` for the follow-up action against the other enemies.
//!
//! # First action timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 30 | Shares the recipient's first attachment point as the follow-up origin, plays sound `0x173` at the acting actor and starts the eight-frame cutter toward the recipient. |
//! | 30..=37 | Each cutter frame births two EXPLD pairs on the ground below the cutter and half a step behind it, leaning to either side of the travel. |
//! | 31..=37 | Each cutter frame births six LINE sheets along the travel across the previous step. |
//! | 38 | Reveals every result, plays sound `0x1b` and the impact cloud at the recipient and starts the hit rings. |
//! | 40, 42 | Starts the second and third hit rings. |
//! | 50 | Ends the effect; the impact cloud draws through age 52. |
//!
//! The impact cloud is 50 HITMARK particles when the follow-up plays on the
//! acting actor alone, and 100 additive lines when the follow-up has other
//! enemies to strike.
//!
//! # Follow-up branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x1a3` and starts a twelve-frame cutter from the shared first-action recipient point toward the recipient. |
//! | 0..=11 | Each cutter frame births two EXPLD pairs below the cutter. |
//! | 8 | Reveals the recipient's result. |
//! | 20 | Ends the branch. |
//!
//! When every follow-up recipient died, the follow-up binds the acting actor
//! alone. The original draws nothing in that case, so the follow-up reveals the
//! result and returns.
//!
//! The first action shares its recipient point in [`IMPACT_ORIGIN`] on the
//! battle scene. The follow-up reads it when its cutters start, so the cutters
//! fly from the first recipient to the other enemies. A follow-up without an
//! earlier first action in the battle faults when a cutter starts.

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{Branch, EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, BasisFrame, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, LinePath, LineRecipe, LineSegment, LineVertex, MeshAnimation, MeshAssetId,
        MeshKeyframe, MeshMotion, MeshRecipe, MeshSample, MotionFacing, MotionPath, MotionPhase,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection, RadialSample,
        SharedSlot, SoundRecipe, SpriteAngle, SpriteAssetId, SpriteBasis, SpriteChoice,
        SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale,
        SpriteTrack, TrackPlane, VectorSpread, VisualSlot,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_fixed::{Angle, Q12};

use crate::sprite_euler;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, f32::consts::PI, sync::Arc};

/// Declares the cutter mesh and the LINE, EXPLD and HITMARK banks used by both actions.
static ASSETS: [EffectAsset; 4] = [
    EffectAsset::Mesh(MeshSource {
        // Native descriptor multiplier 40 precedes world-unit conversion.
        scale: 40.0,
        ..MeshSource::new(
            0,
            "ff7/data/battle/cutter.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    }),
    EffectAsset::Sprite(SpriteSource::new(
        LINE,
        "ff7/data/battle/limit/hakou/line.s",
        SpriteTextures::Single("ff7/data/battle/hakou.tex"),
        SpriteFrames::Range { start: 0, end: 3 },
        EffectBlend::Additive,
    )),
    EffectAsset::Sprite(SpriteSource::new(
        EXPLD,
        "ff7/data/battle/expld.s",
        SpriteTextures::Single("ff7/data/battle/hakou.tex"),
        SpriteFrames::Range { start: 0, end: 5 },
        EffectBlend::Additive,
    )),
    EffectAsset::Sprite(SpriteSource::new(
        HITMARK,
        "ff7/data/battle/hitmark.s",
        SpriteTextures::Single("ff7/data/battle/hakou.tex"),
        SpriteFrames::Range { start: 0, end: 4 },
        EffectBlend::Additive,
    )),
];

/// Declares the first action's script.
pub(crate) static BLADE_BEAM: EffectScript = EffectScript {
    name: "blade_beam",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&BladeBeam { travel: Vec3::ZERO }),
};

/// Declares the follow-up action's script.
pub(crate) static BLADE_BEAM_FOLLOW_UP: EffectScript = EffectScript {
    name: "blade_beam_follow_up",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&BladeBeamFollowUp),
};

/// Identifies the LINE bank, whose three groups are held for one to five frames.
const LINE: usize = 0;

/// Identifies the five-group EXPLD bank.
const EXPLD: usize = 1;

/// Identifies the HITMARK bank: group 0 draws the hit rings, groups 1 and 2 the impact cloud.
const HITMARK: usize = 2;

/// Defines the first action's cutter start age.
const CUTTER_AGE: u32 = 30;

/// Defines the cutter frame that reveals the result and starts the impact.
const IMPACT_FRAME: u32 = 8;

/// Defines the first action's end age, when the original owner retires.
const END_AGE: u32 = CUTTER_AGE + 20;

/// Defines the follow-up branch duration in battle frames.
const FOLLOW_UP_TICKS: u32 = 20;

/// Starts every follow-up branch on the same tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Selects the cutter's start point, saved before the cutter starts.
const FROM: usize = 0;

/// Selects the recipient point, saved before the cutter starts.
const TO: usize = 1;

/// Selects the battle-scoped first-action recipient point that the follow-up cutters start from.
const IMPACT_ORIGIN: usize = 0;

/// Selects the frame of the EXPLD pair that births next, facing along the cutter's travel.
const WAKE_FRAME: usize = 0;

/// Selects the frame of the LINE sprite that births next, facing along the cutter's travel.
const LINE_FRAME: usize = 1;

/// Plays the cutter, the wake and the impact of the first action.
#[derive(Clone, Copy)]
struct BladeBeam {
    /// Behavior-owned span from the saved start to the saved recipient point in Bevy world units, set on cutter frame 0.
    travel: Vec3,
}

impl EffectBehavior for BladeBeam {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let Some(frame) = age.checked_sub(CUTTER_AGE) else {
            return Ok(Flow::Running);
        };
        if frame == 0 {
            // The saved anchors sample the same points on this tick.
            let source = context
                .source
                .as_ref()
                .context("blade beam requires the acting actor")?
                .position;
            let target = context
                .recipient_points
                .first()
                .and_then(|point| point.as_ref())
                .context("blade beam requires the recipient's attachment")?
                .position;
            self.travel = target - source;
        }
        // A Limit with a single recipient aims the cutter at the first recipient.
        let lines = line_offsets(context, frame, self.travel);
        // A follow-up against other enemies replaces the HITMARK cloud with lines.
        let cloud =
            (frame == IMPACT_FRAME && context.follow_up).then(|| line_cloud(&mut context.random));
        let scales = wake_scales(context);
        let mut branch = context.branch(Some(0), 0);
        if frame == 0 {
            save_anchors(
                &mut branch,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )?;
            branch.start(EffectOperation::ShareAnchor {
                slot: SharedSlot(IMPACT_ORIGIN),
                anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
            })?;
            branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(LINE_FRAME),
                origin: EffectAnchor::saved(FROM),
                axes: Vec3::ONE,
                heading: FrameHeading::Line(EffectAnchor::saved(TO)),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
            branch.start(EffectOperation::sound(SoundRecipe::at(
                0x173,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
            branch.start(EffectOperation::Mesh(cutter(8, false)))?;
        }
        if frame < 8 {
            wake(&mut branch, frame, &scales)?;
        }
        for (local, ticks) in lines {
            // The line sheet lies in the cutter's travel frame, turned a quarter turn about its up axis.
            branch.start(EffectOperation::Sprite(SpriteRecipe {
                anchor: EffectAnchor::frame(LINE_FRAME, local),
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Random(&[0, 1, 2]),
                    ticks,
                },
                assets: SpriteChoice::Fixed(SpriteAssetId(LINE)),
                orientation: SpriteOrientation::Euler {
                    basis: SpriteBasis::Frame(BasisFrame::Anchor),
                    angles: VectorSpread::Fixed {
                        value: sprite_euler(Vec3::new(0.0, 0x400 as f32, 0.0)),
                    },
                    rates: VectorSpread::Fixed { value: Vec3::ZERO },
                },
                ..SpriteRecipe::DEFAULT
            }))?;
        }
        if (IMPACT_FRAME..=IMPACT_FRAME + 4).contains(&frame)
            && (frame - IMPACT_FRAME).is_multiple_of(2)
        {
            branch.start(EffectOperation::Sprite(hit_ring()))?;
        }
        if frame == IMPACT_FRAME {
            branch.start(EffectOperation::sound(SoundRecipe::at(
                0x1b,
                EffectAnchor::saved(TO),
            )))?;
            match cloud {
                Some(lines) => branch.start(EffectOperation::Lines(lines))?,
                None => branch.start(EffectOperation::ParticleBurst(impact_cloud()))?,
            }
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= END_AGE))
    }
}

/// Plays a cutter from the shared first-action recipient point to each follow-up recipient.
#[derive(Clone, Copy)]
struct BladeBeamFollowUp;

impl EffectBehavior for BladeBeamFollowUp {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.source_only {
            context.reveal_recipients()?;
            return Ok(Flow::Return);
        }
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x1a3,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let scales = wake_scales(context);
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                save_anchors(&mut branch, EffectAnchor::shared(IMPACT_ORIGIN))?;
                branch.start(EffectOperation::Mesh(cutter(12, true)))?;
            }
            if age < 12 {
                wake(&mut branch, age, &scales)?;
            }
            if age == IMPACT_FRAME {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, FOLLOW_UP_TICKS)?,
        ))
    }
}

/// Saves the cutter's start point `from` and the branch recipient's first attachment point.
fn save_anchors(branch: &mut Branch<'_>, from: EffectAnchor) -> Result<()> {
    branch.start(EffectOperation::CaptureAnchor {
        slot: AnchorSlot(FROM),
        anchor: from,
    })?;
    branch.start(EffectOperation::CaptureAnchor {
        slot: AnchorSlot(TO),
        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
    })
}

/// Defines a cutter that moves an eighth of the saved span after each of its `ticks` frames.
///
/// The cutter draws at half brightness: control `0x800` keeps `0x800 / 0x1000 = 0.5` of
/// its color. With `fade`, controls `0x800 + (age - 8) * 0x200` darken frames 8 through 11.
fn cutter(ticks: u16, fade: bool) -> MeshRecipe {
    // Native geometry bulges toward local -Z, so a half turn points the bulge along the travel.
    let pose = |black: f32| MeshSample {
        transform: Transform::from_rotation(Quat::from_rotation_y(PI)),
        display_mix: Vec4::new(0.0, 0.0, 0.0, black),
        ..MeshSample::IDENTITY
    };
    let frames = if fade {
        vec![
            MeshKeyframe {
                tick: 0,
                sample: pose(0.5),
            },
            MeshKeyframe {
                tick: 8,
                sample: pose(0.5),
            },
            MeshKeyframe {
                tick: 11,
                sample: pose(Q12(0xe00).to_f32()),
            },
        ]
    } else {
        vec![
            MeshKeyframe {
                tick: 0,
                sample: pose(0.5),
            },
            MeshKeyframe {
                tick: ticks - 1,
                sample: pose(0.5),
            },
        ]
    };
    MeshRecipe {
        anchor: EffectAnchor::saved(FROM),
        visual: Some(VisualSlot(0)),
        motion: Some(MeshMotion::Travel(MotionPath {
            target: EffectAnchor::saved(TO),
            offset: Vec3::ZERO,
            facing: MotionFacing::Heading,
            phases: Cow::Owned(vec![MotionPhase {
                ticks,
                travel: 1.0 / 8.0,
                velocity: Vec3::ZERO,
                acceleration: Vec3::ZERO,
            }]),
        })),
        animation: MeshAnimation::Keyframes {
            ticks,
            frames: Cow::Owned(frames),
        },
        mesh: MeshAssetId(0),
        ..MeshRecipe::DEFAULT
    }
}

/// Samples the Q12 scales `0x1000 + (random & 0x7ff)` of a cutter frame's two EXPLD pairs.
///
/// Both sprites of a pair share their scale, so the values span 1.0 to `0x17ff / 4096`.
fn wake_scales(context: &mut EffectContext) -> [f32; 2] {
    let mut scale = || Q12(0x1000 + context.random.random_range(0..0x800)).to_f32();
    [scale(), scale()]
}

/// Births the four EXPLD sprites of cutter frame `frame` on the ground.
///
/// The original worker draws a pair at the cutter's ground point and a pair
/// half a step behind it. Each pair captures a frame facing along the travel.
/// Its sprites stand 64 native units to either side and lean `0x200` toward
/// that side about the travel axis; each keeps that leaning up axis and turns
/// about it toward the camera.
fn wake(branch: &mut Branch<'_>, frame: u32, scales: &[f32; 2]) -> Result<()> {
    let ahead = frame as f32 / 8.0;
    for (fraction, scale) in [ahead, ahead - 0.5 / 8.0].into_iter().zip(scales) {
        // A point one span further ahead keeps the heading along the travel past the recipient.
        branch.start(EffectOperation::CaptureFrame(FrameRecipe {
            slot: FrameSlot(WAKE_FRAME),
            origin: EffectAnchor::between(FROM, TO, fraction).ground(),
            axes: Vec3::ONE,
            heading: FrameHeading::Toward(EffectAnchor::between(FROM, TO, fraction + 1.0)),
            offset: Vec3::ZERO,
            reach: None,
            floor: false,
        }))?;
        for side in [1.0, -1.0] {
            branch.start(EffectOperation::Sprite(SpriteRecipe {
                // Native 64 units along the frame's horizontal side axis are 0.64 world units.
                anchor: EffectAnchor::frame(WAKE_FRAME, Vec3::new(side * 0.64, 0.0, 0.0)),
                scale: SpriteScale::uniform(*scale),
                orientation: SpriteOrientation::Euler {
                    basis: SpriteBasis::Axis(BasisFrame::Anchor),
                    angles: VectorSpread::Fixed {
                        value: sprite_euler(Vec3::new(0.0, 0.0, side * 0x200 as f32)),
                    },
                    rates: VectorSpread::Fixed { value: Vec3::ZERO },
                },
                assets: SpriteChoice::Fixed(SpriteAssetId(EXPLD)),
                ..SpriteRecipe::DEFAULT
            }))?;
        }
    }
    Ok(())
}

/// Samples the six LINE sprites that cutter frame `frame` births across its previous step.
///
/// Frames 1 through 7 birth lines. Each entry holds the sprite's point in the
/// travel frame saved at the start point and its display duration. With the
/// cutter step `v = travel / 8` and a random `u = (random & 0xfff) / 4096`, a
/// line starts at the cutter's X/Z of frame `f` minus `u * v` and at the
/// cutter's height of frame `f` plus native jitter `j` in `-300..=299` along
/// world Y. The start age `|j| * 5 / 300` leaves `5 - start` frames of the
/// five-frame lifetime. The travel frame's local Z runs along `travel` and its
/// local Y is perpendicular to it, so a world-height change `y` becomes local
/// `(0, h * y, d * y)` for the horizontal length `h` and the Y component `d`
/// of the unit travel direction. Native Y points down, so the world jitter
/// is `-j * 0.01`.
fn line_offsets(context: &mut EffectContext, frame: u32, travel: Vec3) -> Vec<(Vec3, u16)> {
    if !(1..8).contains(&frame) {
        return Vec::new();
    }
    let length = travel.length();
    let direction = travel.normalize_or_zero();
    let horizontal = direction.xz().length();
    (0..6)
        .map(|_| {
            let back = Q12(context.random.random_range(0..0x1000)).to_f32();
            let jitter: i32 = context.random.random_range(-300..300);
            let start = jitter.unsigned_abs() * 5 / 300;
            let height = travel.y * back / 8.0 - jitter as f32 * BATTLE_SCALE;
            let local = Vec3::new(
                0.0,
                horizontal * height,
                length * (frame as f32 - back) / 8.0 + direction.y * height,
            );
            (local, (5 - start.min(4)) as u16)
        })
        .collect()
}

/// Defines a hit ring: HITMARK group 0 grows and fades at the recipient over eight frames.
///
/// Q12 scale `age * 0x4000 / 8` is `age * 0.5`, and RGB `128 - age * 16` fades to 16.
fn hit_ring() -> SpriteRecipe {
    let samples: Vec<SpriteSample> = (0..8)
        .map(|age| SpriteSample {
            offset: Vec2::ZERO,
            scale: Vec2::splat(age as f32 * 0.5),
            roll: 0.0,
            radial: RadialSample::Offset { distance: 0.0 },
        })
        .collect();
    SpriteRecipe {
        anchor: EffectAnchor::saved(TO),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: 8,
        },
        color: SpriteColor::Fade {
            from: Vec4::ONE,
            to: Vec3::splat(color::modulation(16)).extend(1.0),
            start: 0,
            end: 7,
        },
        track: Some(Arc::new(SpriteTrack {
            plane: TrackPlane::Camera,
            samples: samples.into(),
            orientation: SpriteAngle::Fixed { angle: 0.0 },
        })),
        assets: SpriteChoice::Fixed(SpriteAssetId(HITMARK)),
        ..SpriteRecipe::DEFAULT
    }
}

/// Defines the impact line cloud: 100 additive lines that fly from the recipient.
///
/// Each line's native velocity is `(0, 0, 200..=799)` per frame turned by a
/// pitch of `-0x80..0x880` and a random yaw, so the spread centers on world
/// up. On frame `a` the head lies `a` steps from the recipient and the tail
/// `min(a, 3)` steps behind it. The head's raw gray is `255 - trunc(255 * a / 10)`
/// and the tail is black. The zero-length line of frame 0 draws nothing.
fn line_cloud(random: &mut SmallRng) -> LineRecipe {
    let segments: Vec<_> = (0..100)
        .map(|_| {
            let speed = random.random_range(200..800) as f32;
            let pitch = random.random_range(-0x80..0x880);
            let yaw = random.random_range(0..0x1000);
            // Native (0, 0, speed) converts to Bevy (0, 0, -speed) * 0.01 before the native turn.
            let velocity =
                euler_yxz(IVec3::new(pitch, yaw, 0)) * Vec3::new(0.0, 0.0, -speed * BATTLE_SCALE);
            let frames: Arc<[[LineVertex; 2]]> = (1..10_u16)
                .map(|age| {
                    let head = velocity * f32::from(age);
                    let gray = color::flat(i32::from(255 - 255 * age / 10));
                    [
                        LineVertex {
                            position: head,
                            color: Vec3::splat(gray),
                        },
                        LineVertex {
                            position: head - velocity * f32::from(age.min(3)),
                            color: Vec3::ZERO,
                        },
                    ]
                })
                .collect();
            LineSegment {
                delay: 1,
                path: LinePath::Samples(frames),
            }
        })
        .collect();
    LineRecipe::new(EffectAnchor::saved(TO), segments.into())
}

/// Defines the impact cloud: 50 HITMARK particles that slow down and fade over 15 frames.
///
/// The original rotates a forward speed of `200..=799` native units per frame by
/// a pitch of `-0x80..0x880` and a random yaw. Native pitch `0x400` turns native
/// `+Z` to native `-Y`, which points up, so the spread centers on world up with
/// a half-width of `0x480` angle units.
/// Speeds convert as `0.01 * 30` world units per second. Each frame removes a
/// quarter of the velocity.
fn impact_cloud() -> ParticleRecipe {
    ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(TO),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Random(&[1, 2]),
                ticks: 15,
            },
            // Native Q12 scales 0x2000..0x2fff span 2.0..3.0.
            scale: SpriteScale::UniformRange {
                min: Q12(0x2000).to_f32(),
                max: Q12(0x2fff).to_f32(),
            },
            color: SpriteColor::Fade {
                from: Vec4::ONE,
                to: Vec4::new(0.0, 0.0, 0.0, 1.0),
                start: 0,
                end: 14,
            },
            assets: SpriteChoice::Fixed(SpriteAssetId(HITMARK)),
            ..SpriteRecipe::DEFAULT
        },
        count: 50,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::TiltedAxis {
                axis: Dir3::Y,
                magnitude: Vec2::new(200.0, 799.0) * BATTLE_SCALE * BATTLE_RATE,
                spread: Vec3::new(0x480 as f32 * Angle::RADIANS_PER_UNIT, PI, 0.0),
            },
        },
        velocity_scale: Vec3::splat(0.75),
        integrator: ParticleIntegrator::PositionFirst,
        ..ParticleRecipe::DEFAULT
    }
}
