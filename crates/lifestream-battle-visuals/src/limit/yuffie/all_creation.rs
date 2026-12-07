//! Defines All Creation's growing blast, sonic rings and screen tint.
//!
//! [`AllCreation`] runs a timeline for the whole invocation. A dome grows in
//! front of the acting actor, turns into a long blast toward the recipients'
//! center and collapses. Three sonic rings surround the acting actor, the arena
//! darkens and a red-to-white screen tint covers the end of the blast. The
//! actor stream owns Yuffie's motion.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 40 | Captures the blast frame and the ring position, starts the 90-frame `EXPLO_1` blast and the first `SONIC` ring, darkens the arena toward raw grey `24` over 40 frames and plays sound `0x136` at the acting actor. |
//! | 50, 60 | Starts the second and third `SONIC` rings. |
//! | 85 | Starts the 86-frame screen tint and plays sound `0x176` at the acting actor. |
//! | 155 | Reveals every result. |
//! | 185 | Returns the arena to its colors over ten frames and ends the effect. |
//!
//! # Blast
//!
//! The blast frame starts at the acting actor's attachment point, native
//! `200` higher, and faces the recipients' center horizontally. The blast lies
//! native `3 * 120` ahead along that heading. `EXPLO_1.RSD` uses descriptor
//! multiplier `400` and full source color. Its native pitch `-0x400` lays the
//! dome's up axis along the heading, and it spins by native yaw `64` per frame
//! around that axis. Its native Q12 scale on frame `a` is the value written
//! after frame `a - 1`, starting at zero:
//!
//! | Frames after which the value changes | Change |
//! | --- | --- |
//! | 0..=39 | Sets every axis to `sin(t * 25) * 3600 >> 12`, with `t` the frame and `0x1000` angle units per turn. |
//! | 49..=69 | Adds `800` to the native Y axis, which lengthens the blast. |
//! | 70..=89 | Sets X and Z to the previous Z minus `180`. |
//!
//! After frames 45 through 48 the dome morphs a quarter step each toward the
//! column shape in [`BLAST_SHAPE`].
//!
//! # Rings
//!
//! Each `SONIC.RSD` ring uses descriptor multiplier `400` at the acting
//! actor's ground position captured at age 40, stands on native pitch
//! `-0x400` and lives 20 frames. On frame `a` its Q12 scale is
//! `0x6000 - 1200 * a`; a black tint with Q12 interpolation `0x1000 - 200 * a`
//! sets the control byte to `255 - interpolation / 16`, clamped at zero.
//!
//! # Screen tint
//!
//! The additive screen tint starts with base `b = 240` and channel `c = 240`.
//! Each frame draws red `min(b + c, 240)` and green and blue `c`, then changes
//! `c` by `-8` after frames 0..=29, `+24` after frames 30..=39 and `-8` after
//! frames 55..=85, and lowers a positive `b` by `6`. The tint turns from
//! white over red to black, rises to white and fades out.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`. Native Y points
//! down, so a native yaw turns the opposite way around Bevy Y.
//!
//! # Differences from the original
//!
//! - The original keeps the blast scale and the tint words between casts, so a
//!   later cast starts from the previous terminal values. Lifestream starts
//!   every cast from the first cast's values.
//! - `EXPLO_1` uses descriptor mode `6`: groups 0 and 2 take their materials'
//!   half-alpha blending, but group 1's material does not update the blend
//!   state, so the original keeps the state of the preceding draw. That state
//!   depends on every earlier draw of the frame; Lifestream draws group 1
//!   additively (render state inherited from earlier draws).

use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12Vec3, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshMorph, MeshSource, QuadSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FrameHeading,
        FrameRecipe, FrameSlot, LockRelease, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe,
        MeshSample, PointSelection, ScreenOrigin, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use std::{borrow::Cow, f32::consts::FRAC_PI_2};

const TINT_SOUND: u16 = 0x176;

/// Declares the ring and blast meshes, the tint quad and the dispatch entry.
pub(crate) static ALL_CREATION: EffectScript = EffectScript {
    name: "all-creation",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 400 precedes world-unit conversion.
            scale: 400.0,
            ..MeshSource::new(
                SONIC,
                "ff7/data/battle/limit3/sinra/sonic.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 400.0,
            morph: Some(MeshMorph::Positions(&BLAST_SHAPE)),
            ..MeshSource::new(
                EXPLO_1,
                "ff7/data/battle/limit3/sinra/explo_1.rsd",
                MeshBlend::Source,
            )
        }),
        EffectAsset::Quad(QuadSource::viewport(
            MeshAssetId(TINT_QUAD),
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&AllCreation),
};

/// Grows the blast, starts the rings and the screen tint and reveals every result.
#[derive(Clone, Copy)]
struct AllCreation;

/// Identifies the `SONIC` ring mesh.
const SONIC: usize = 0;

/// Identifies the `EXPLO_1` blast mesh.
const EXPLO_1: usize = 1;

/// Identifies the screen tint quad.
const TINT_QUAD: usize = 2;

/// Defines the age that starts the blast, the arena darkening and the first ring.
const BLAST_AGE: u32 = 40;

/// Defines the age that starts the screen tint.
const TINT_AGE: u32 = 85;

/// Defines the age that reveals every result.
const RESULT_AGE: u32 = 155;

/// Defines the age that ends the effect and starts the arena's return.
const RETURN_AGE: u32 = 185;

/// Defines the blast lifetime in battle frames.
const BLAST_TICKS: i32 = 90;

/// Defines the ring lifetime in battle frames.
const RING_TICKS: i32 = 20;

/// Defines the screen tint lifetime in battle frames.
const TINT_TICKS: i32 = 86;

/// Defines the arena darkening color: raw grey `24`.
const DARK: Vec3 = Vec3::splat(color::flat(24));

/// Lists the blast's weight-one shape: native positions after the descriptor multiplier, by shape index.
///
/// The source geometry is the dome; these targets raise its upper rings into a column.
static BLAST_SHAPE: [[i16; 3]; 122] = [
    [0, -8663, -2361],
    [0, 0, -4484],
    [1180, -8663, -2045],
    [2242, 0, -3883],
    [2045, -8663, -1180],
    [3883, 0, -2242],
    [2361, -8663, 0],
    [4484, 0, 0],
    [2045, -8663, 1180],
    [3883, 0, 2242],
    [1180, -8663, 2045],
    [2242, 0, 3883],
    [0, -8663, 2361],
    [0, 0, 4484],
    [-1180, -8663, 2045],
    [-2242, 0, 3883],
    [-2045, -8663, 1180],
    [-3883, 0, 2242],
    [-2361, -8663, 0],
    [-4484, 0, 0],
    [-2045, -8663, -1180],
    [-3883, 0, -2242],
    [-1180, -8663, -2045],
    [-2242, 0, -3883],
    [-2045, -4607, -1180],
    [-2045, 0, -1180],
    [-1180, -4607, -2045],
    [-1180, 0, -2045],
    [0, -4607, -2361],
    [0, 0, -2361],
    [1180, -4607, -2045],
    [1180, 0, -2045],
    [2045, -4607, -1180],
    [2045, 0, -1180],
    [2361, -4607, 0],
    [2361, 0, 0],
    [2045, -4607, 1180],
    [2045, 0, 1180],
    [1180, -4607, 2045],
    [1180, 0, 2045],
    [0, -4607, 2361],
    [0, 0, 2361],
    [-1180, -4607, 2045],
    [-1180, 0, 2045],
    [-2045, -4607, 1180],
    [-2045, 0, 1180],
    [-2361, -4607, 0],
    [-2361, 0, 0],
    [-1503, 0, -2614],
    [4, 0, -3016],
    [1512, 0, -2609],
    [2614, 0, -1503],
    [3016, 0, 5],
    [2609, 0, 1512],
    [1503, 0, 2614],
    [-5, 0, 3013],
    [-1513, 0, 2601],
    [-2604, 0, 1520],
    [-3022, 0, -9],
    [-2611, 0, -1514],
    [1003, -12991, -1738],
    [0, -12991, -2006],
    [-1003, -12991, -1738],
    [-1738, -12991, -1003],
    [-2006, -12991, 0],
    [-1738, -12991, 1003],
    [-1003, -12991, 1738],
    [0, -12991, 2006],
    [1003, -12991, 1738],
    [1738, -12991, 1003],
    [2006, -12991, 0],
    [1738, -12991, -1003],
    [2045, -2303, 1180],
    [1180, -2303, 2045],
    [0, -2303, 2361],
    [-1180, -2303, 2045],
    [2361, -2303, 0],
    [2045, -2303, -1180],
    [1180, -2303, -2045],
    [0, -2303, -2361],
    [-1180, -2303, -2045],
    [-2045, -2303, -1180],
    [-2361, -2303, 0],
    [-2045, -2303, 1180],
    [869, -15185, -501],
    [501, -15185, -869],
    [0, -15185, -1003],
    [-501, -15185, -869],
    [-869, -15185, -501],
    [-1003, -15185, 0],
    [-869, -15185, 501],
    [-501, -15185, 869],
    [0, -15185, 1003],
    [501, -15185, 869],
    [869, -15185, 501],
    [1003, -15185, 0],
    [0, -15612, 0],
    [-2611, 0, -1514],
    [-3022, 0, -9],
    [-2604, 0, 1520],
    [-1513, 0, 2601],
    [-5, 0, 3013],
    [1503, 0, 2614],
    [2609, 0, 1512],
    [3016, 0, 5],
    [2614, 0, -1503],
    [1512, 0, -2609],
    [4, 0, -3016],
    [-1503, 0, -2614],
    [-2361, 0, 0],
    [-2045, 0, 1180],
    [-1180, 0, 2045],
    [0, 0, 2361],
    [1180, 0, 2045],
    [2045, 0, 1180],
    [2361, 0, 0],
    [2045, 0, -1180],
    [1180, 0, -2045],
    [0, 0, -2361],
    [-1180, 0, -2045],
    [-2045, 0, -1180],
    [0, 0, 0],
];

/// Returns the native Q12 blast scale after each frame, in native X, Y and Z order.
fn blast_scales() -> Vec<IVec3> {
    let mut scale = IVec3::ZERO;
    (0..BLAST_TICKS)
        .map(|frame| {
            if frame < 40 {
                scale = IVec3::splat(Trig::F32Trunc.sin(Angle(frame * 25)).mul(3600));
            }
            if (49..70).contains(&frame) {
                scale.y += 800;
            }
            if frame >= 70 {
                scale.x = scale.z - 180;
                scale.z = scale.x;
            }
            scale
        })
        .collect()
}

/// Returns the blast samples in the blast frame's axes.
fn blast() -> Vec<MeshSample> {
    let scales = blast_scales();
    (0..BLAST_TICKS)
        .map(|age| {
            // Frame a draws the value written after frame a - 1; the first draw uses zero.
            let scale = usize::try_from(age - 1)
                .ok()
                .and_then(|index| scales.get(index))
                .cloned()
                .unwrap_or_default();
            // Native pitch -0x400 turns the dome's up axis onto the frame's forward axis;
            // the native yaw of 64 per frame turns the opposite way around Bevy Y first.
            let rotation = Quat::from_rotation_x(FRAC_PI_2)
                * Quat::from_rotation_y(-Angle(age * 64).radians());
            MeshSample {
                transform: Transform {
                    rotation,
                    scale: Q12Vec3(scale).to_vec3(),
                    ..Transform::IDENTITY
                },
                // The morph phase set after frames 45..=48 gives weight phase / 4.
                shape: (age - 45).clamp(0, 4) as f32 / 4.0,
                ..MeshSample::IDENTITY
            }
        })
        .collect()
}

/// Returns the ring samples in world axes.
fn ring() -> Vec<MeshSample> {
    (0..RING_TICKS)
        .map(|age| {
            MeshSample {
                transform: Transform {
                    // Native pitch -0x400 is the same quarter turn around X in Bevy axes.
                    rotation: Quat::from_rotation_x(-FRAC_PI_2),
                    scale: Vec3::splat(Q12(0x6000 - 1200 * age).to_f32()),
                    ..Transform::IDENTITY
                },
                display_mix: color::keep(color::inverse_level(0x1000 - 200 * age)),
                ..MeshSample::IDENTITY
            }
        })
        .collect()
}

/// Returns the screen tint samples with their raw RGB as normalized target colors.
fn tint() -> Vec<MeshSample> {
    let mut base = 240;
    let mut channel = 240;
    (0..TINT_TICKS)
        .map(|age| {
            let red = (base + channel).min(240);
            let rgb = color::flat_rgb(IVec3::new(red, channel, channel));
            if age < 30 {
                channel -= 8;
            } else if age < 40 {
                channel += 24;
            } else if age > 54 {
                channel -= 8;
            }
            if base > 0 {
                base -= 6;
            }
            MeshSample {
                display_mix: rgb.extend(1.0),
                ..MeshSample::IDENTITY
            }
        })
        .collect()
}

impl EffectBehavior for AllCreation {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let actor = EffectAnchor::source(PointSelection::Attachment(0));
        let mut effect = context.branch(None, 0);
        if age == 0 {
            // The battle lock ends when the owner returns the arena colors.
            effect.start(EffectOperation::LockBattle(LockRelease::Ticks(
                RETURN_AGE as u16,
            )))?;
        }
        if age == BLAST_AGE {
            effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(0),
                origin: actor.clone(),
                axes: Vec3::ONE,
                heading: FrameHeading::Toward(EffectAnchor::INVOCATION),
                // Native height -200 and forward 3 * 120 convert to Bevy +2 and 3.6.
                offset: Vec3::new(0.0, 2.0, 3.6),
                reach: None,
                floor: false,
            }))?;
            effect.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(0),
                anchor: actor.clone().ground(),
            })?;
            effect.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(EXPLO_1),
                anchor: EffectAnchor::frame(0, Vec3::ZERO),
                animation: MeshAnimation::Samples(blast().into()),
                ..MeshRecipe::DEFAULT
            }))?;
            // Stage fade 0x1000 over 40 frames holds until the effect ends.
            let ticks = RETURN_AGE - BLAST_AGE;
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        (0..ticks + 10)
                            .map(|age| {
                                if age < ticks {
                                    ((age + 1) as f32 / 40.0).min(1.0)
                                } else {
                                    (1.0 - (age + 1 - ticks) as f32 / 10.0).max(0.0)
                                }
                            })
                            .collect(),
                    ),
                    color: DARK,
                },
                target: ArenaTarget::Mix,
            })?;
            effect.start(EffectOperation::sound(SoundRecipe::at(
                0x136,
                actor.clone(),
            )))?;
        }
        if [BLAST_AGE, BLAST_AGE + 10, BLAST_AGE + 20].contains(&age) {
            effect
                .birth((age - BLAST_AGE) / 10)
                .start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(SONIC),
                    anchor: EffectAnchor::saved(0),
                    animation: MeshAnimation::Samples(ring().into()),
                    ..MeshRecipe::DEFAULT
                }))?;
        }
        if age == TINT_AGE {
            effect.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(TINT_QUAD),
                motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
                animation: MeshAnimation::Samples(tint().into()),
                ..MeshRecipe::DEFAULT
            }))?;
            effect.start(EffectOperation::sound(SoundRecipe::at(TINT_SOUND, actor)))?;
        }
        if age == RESULT_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
