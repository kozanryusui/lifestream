//! Defines Tornado, whose wind meshes turn while glowing particles spiral inward.
//!
//! [`Tornado`] runs a branch per result recipient; branches start 90 frames
//! apart. Each branch darkens the arena, turns the `TORNADO1` and `TORNADO2`
//! meshes on the ground below the recipient and draws glowing `TORNAD00`
//! trails that spiral inward and upward.
//!
//! # Branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x4e` at the recipient; darkens the arena to weight `0x400` over four frames until age 49. |
//! | 4 | Starts both meshes for 45 frames. |
//! | 4..=33 | Starts a spiral trail per age; ages 4, 9, ..., 29 first start a ribbon. |
//! | ..=49 | Every ribbon draws for the last time. |
//! | 34 | Reveals the result. |
//! | 34..=48 | The trails fade with intensity `0x1000 - (age - 34) * 0x1000 / 15`. |
//! | 49 | Ends the branch and its trails. |
//!
//! # Spiral motion
//!
//! A trail starts at native radius `5000..=5999`, height zero and a random
//! angle. Each frame makes three steps: the angle grows by `0x25000 / radius`,
//! Y falls by `15000 / (radius - 300)`, and the radius shrinks by `k + 100`
//! with `k = -110` when `(Y >> 3) < -109`, otherwise `Y >> 4`, down to 400.
//! The trail draws four glows at the last positions with raw RGB `i * 128 / 5`
//! for `i = 1..=4`, the newest brightest.
//!
//! # Ribbons
//!
//! A ribbon follows its own random spiral with the same rule; it draws once per
//! frame from its birth through branch age 49. On ribbon frame `a`, after the
//! frame's three steps, it takes the newest `n = min(a, 8)` step positions,
//! oldest first, and draws `n - 1` quads between consecutive positions. Each
//! position spans native Y `-25` to `+25` around it. Position `i` has raw grey
//! `i * s` and the newest position is black, with `s = (w * 16) >> 12` for the
//! trail intensity `w`. The quads are untextured, Gouraud and additive.
//!
//! # Packed color
//!
//! No worker of this effect sets a [packed color](crate#packed-color), so the
//! meshes mix toward black.
//!
//! # Differences
//!
//! - The game never returns the arena fade: only battle entry and later
//!   effects write it, so the arena stays darkened at `0x400` until another
//!   effect fades it. Lifestream returns it over four frames after age 49,
//!   because the darkening is state that one cast leaves for later casts.
//!   This return fade holds the action for its four frames.

use crate::native::world_vec;
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing, Timeline},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator, ParticleRecipe,
        PointSelection, QuadTrailBuilder, QuadTrailFrame, QuadTrailRecipe, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, TrailQuad,
        TrailVertex, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, sync::Arc};

/// Declares the wind meshes, the glow atlas and the dispatch entry.
///
/// Both mesh descriptors have multiplier 25 and blend additively.
pub(crate) static TORNADO: EffectScript = EffectScript {
    name: "tornado",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/magic/tornado/tornado1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/magic/tornado/tornado2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/magic/tornado/tornad00.tex",
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            // Native corner (-24, -24) and extent 47 multiply by 8 * 0.01; the UV span is extent - 1.
            origin: Vec2::new(-1.92, 1.92),
            size: Vec2::splat(3.76),
            uv_size: Vec2::new(46.0, 46.0),
            variants: &[AtlasVariant {
                asset: GLOW,
                frames: &[[0, 0]],
            }],
            palettes: &[palette_row(0x7808)],
        }),
    ],
    entries: &EffectScriptEntry::start(&TORNADO_START),
};

/// Plays the meshes and spiral trails at each recipient and reveals each result at branch age 34.
#[derive(Clone)]
struct Tornado {
    /// Glow births by invocation age and recipient branch.
    pending: Timeline,
}

/// Supplies the state cloned at each Tornado invocation.
static TORNADO_START: Tornado = Tornado {
    pending: Timeline::new(),
};

/// Lists the wind meshes.
const MESHES: [MeshAssetId; 2] = [MeshAssetId(0), MeshAssetId(1)];

/// Defines the glow atlas bank.
const GLOW: SpriteAssetId = SpriteAssetId(0);

/// Starts each recipient branch 90 frames after the previous one.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(90);

/// Defines the branch age that starts the meshes and the first trail.
const START_AGE: u32 = 4;

/// Defines the branch age after the last trail start.
const TRAIL_END_AGE: u32 = 34;

/// Defines the branch age that reveals the result and starts the trail fade.
const REVEAL_AGE: u32 = 34;

/// Defines the branch age that ends the trails and the branch.
const END_AGE: u32 = 49;

/// Defines the mesh display duration in battle frames.
const MESH_TICKS: i32 = 45;

/// Selects the ground below the branch recipient's first attachment.
const fn ground() -> EffectAnchor {
    EffectAnchor::recipient(PointSelection::Attachment(0)).ground()
}

/// Builds a mesh clip for 45 frames.
///
/// On ages 0..=14 the Q12 X/Z scale is `age * 0x1500 / 15` with Y `0x1500` and
/// the raw control `age * 128 / 15`; afterward every axis grows as
/// `0x1500 + (age - 15) * 0x1000 / 30` and the control falls as
/// `128 - (age - 15) * 128 / 30`. The control below 128 scales the mesh color
/// by `2 * control / 255`. The yaw grows by `0x80` per frame.
fn mesh(asset: MeshAssetId) -> EffectOperation {
    let samples = (0..MESH_TICKS)
        .map(|age| {
            let (width, height, control) = if age < 15 {
                (age * 0x1500 / 15, 0x1500, age * 128 / 15)
            } else {
                let scale = 0x1500 + Q12::ratio(age - 15, 30).0;
                (scale, scale, 128 - (age - 15) * 128 / 30)
            };
            // A zero X/Z scale on age 0 keeps one Q12 unit to stay invertible.
            let width = Q12(width.max(1)).to_f32();
            MeshSample {
                transform: Transform {
                    translation: Vec3::ZERO,
                    rotation: euler_yxz(IVec3::new(0, 0x80 * age, 0)),
                    scale: Vec3::new(width, Q12(height).to_f32(), width),
                },
                display_mix: color::keep(color::modulation(control)),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: asset,
        anchor: ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns the native spiral positions after each step for `frames` frames.
fn spiral(random: &mut SmallRng, frames: usize) -> Vec<Vec3> {
    let mut radius = random.random_range(5000..6000);
    let mut height = 0;
    let mut angle = random.random_range(0..0x1000);
    (0..frames * 3)
        .map(|_| {
            angle += 0x25000 / radius;
            height -= 15000 / (radius - 300);
            let k = if (height >> 3) < -109 {
                -110
            } else {
                height >> 4
            };
            radius = (radius - (k + 100)).max(400);
            euler_yxz(IVec3::new(0, angle, 0))
                * world_vec(Vec3::new(radius as f32, height as f32, 0.0))
        })
        .collect()
}

/// Defines the interval between ribbon births in branch ages, from [`START_AGE`].
const RIBBON_INTERVAL: u32 = 5;

/// Defines the number of newest step positions that a ribbon draws.
const RIBBON_WINDOW: usize = 8;

/// Defines the ribbon half height: native 25 converts to 0.25 world units.
const RIBBON_HALF_HEIGHT: f32 = 0.25;

/// Returns the trail intensity in Q12 for a branch age: full until age 33, then falling over 15 frames.
fn intensity(age: u32) -> Q12 {
    let age = age.min(END_AGE - 1);
    if age < REVEAL_AGE {
        Q12::ONE
    } else {
        Q12::ratio((age - REVEAL_AGE) as i32, 15).complement()
    }
}

/// Draws a ribbon over the newest positions of its own spiral.
#[derive(Debug)]
struct Ribbon {
    /// Branch age of the ribbon's birth.
    birth: u32,
    /// Spiral positions after each step, as offsets from the ground anchor in Bevy world units.
    steps: Vec<Vec3>,
}

impl QuadTrailBuilder for Ribbon {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let Some(origin) = frame.samples.first().and_then(|sample| sample.first()) else {
            return Ok(false);
        };
        let age = usize::from(frame.age);
        let count = age.min(RIBBON_WINDOW);
        let newest = 3 * (age + 1);
        let Some(window) = self
            .steps
            .get(newest.saturating_sub(count)..newest.min(self.steps.len()))
        else {
            return Ok(false);
        };
        let step = intensity(self.birth + u32::from(frame.age)).mul(16);
        let section = |index: usize, offset: &Vec3| {
            let grey = if index + 1 == window.len() {
                0
            } else {
                (index as i32 * step).min(255) as u8
            };
            let point = origin.position + *offset;
            // Native Y -25 is above the position and +25 below it.
            let half = Vec3::Y * RIBBON_HALF_HEIGHT;
            [
                TrailVertex::raw(point + half, [grey; 3]),
                TrailVertex::raw(point - half, [grey; 3]),
            ]
        };
        let sections: Vec<_> = window
            .iter()
            .enumerate()
            .map(|(index, offset)| section(index, offset))
            .collect();
        for pair in sections.windows(2) {
            let [older, newer] = pair else {
                continue;
            };
            TrailQuad::strip(older, newer, false, quads);
        }
        Ok(true)
    }
}

/// Builds the ribbon started on branch age `birth`, which draws through branch age 49.
fn ribbon(random: &mut SmallRng, birth: u32) -> EffectOperation {
    let frames = (END_AGE + 1 - birth) as usize;
    EffectOperation::QuadTrail(QuadTrailRecipe::new(
        vec![ground()],
        1,
        frames as u16,
        Arc::new(Ribbon {
            birth,
            steps: spiral(random, frames),
        }),
    ))
}

/// Builds the four glows of a trail started on branch age `birth`.
///
/// Glow `i` draws on trail ages above `i` at the position written
/// `5 - i` steps before the newest one. Its raw RGB `i * 128 / 5` follows the
/// shared intensity, which falls to zero over branch ages 34..=48.
fn trail(random: &mut SmallRng, birth: u32) -> Vec<(u32, EffectOperation)> {
    let frames = (END_AGE - birth) as usize;
    let steps = spiral(random, frames);
    (1..5usize)
        .filter_map(|index| {
            let first = index + 1;
            if first >= frames {
                return None;
            }
            let path = (first..frames)
                .filter_map(|age| {
                    // The newest of the 3 * (age + 1) steps is written last.
                    let newest = 3 * (age + 1) - 1;
                    let count = age.min(5);
                    steps.get(newest + index + 1 - count).cloned()
                })
                .collect::<Vec<_>>();
            let origin = path.first().cloned()?;
            let start = birth + first as u32;
            let raw = color::modulation((index * 128 / 5) as i32);
            let bright = Vec4::new(raw, raw, raw, 1.0);
            let ticks = path.len() as u16;
            // The fade spans branch ages 34..=48 within the glow's display ages.
            let color = if start >= REVEAL_AGE || ticks < 2 {
                let left = (END_AGE - 1).saturating_sub(start.max(REVEAL_AGE)) as f32 / 15.0;
                SpriteColor::gray(raw * left)
            } else {
                SpriteColor::Fade {
                    from: bright,
                    to: Vec4::new(0.0, 0.0, 0.0, 1.0),
                    start: ((REVEAL_AGE - start) as u16).min(ticks - 2),
                    end: ticks - 1,
                }
            };
            Some((
                start,
                EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(GLOW),
                        palettes: SpriteChoice::Fixed(0),
                        playback: SpritePlayback::Hold {
                            frame: SpriteChoice::Fixed(0),
                            ticks,
                        },
                        color,
                        anchor: ground().unshifted(),
                        ..SpriteRecipe::DEFAULT
                    },
                    distribution: ParticleDistribution::Independent {
                        position: VectorSpread::Fixed { value: origin },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    integrator: ParticleIntegrator::Path(Arc::from(path)),
                    ..ParticleRecipe::DEFAULT
                }),
            ))
        })
        .collect()
}

impl EffectBehavior for Tornado {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut operations = Vec::new();
            if age == 0 {
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x4e,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )));
                // The weight rises by 0x100 per frame to 0x400 and falls the same way after age 49.
                let samples = (0..END_AGE + 4)
                    .map(|age| Q12((age.min(4).min(END_AGE + 4 - age) * 0x100) as i32).to_f32())
                    .collect::<Vec<_>>();
                operations.push(EffectOperation::ArenaFade {
                    recipe: ArenaFadeRecipe {
                        samples: Cow::Owned(samples),
                        color: Vec3::ZERO,
                    },
                    target: ArenaTarget::Mix,
                });
            }
            if age == START_AGE {
                operations.extend(MESHES.map(mesh));
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
            if age == REVEAL_AGE {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        // Trails are built whole; each glow waits for its first visible age.
        let now = context.age;
        let mut trails = Vec::new();
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if (START_AGE..TRAIL_END_AGE).contains(&age) {
                // A ribbon draws its random values before the trail of the same age.
                if (age - START_AGE).is_multiple_of(RIBBON_INTERVAL) {
                    let operation = ribbon(&mut context.random, age);
                    self.pending.at(now, Some(recipient), operation);
                }
                trails.push((recipient, age, trail(&mut context.random, age)));
            }
        }
        for (recipient, age, glows) in trails {
            for (start, operation) in glows {
                self.pending
                    .at(now + start - age, Some(recipient), operation);
            }
        }
        self.pending.start_due(context, now)?;
        Ok(Flow::until(
            context.recipients_done(&SPACING, END_AGE)? && self.pending.is_empty(),
        ))
    }
}
