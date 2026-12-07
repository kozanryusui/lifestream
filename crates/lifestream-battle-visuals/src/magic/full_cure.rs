//! Defines Full Cure, whose sonic rings and light particles rise around each recipient.
//!
//! [`FullCure`] darkens the arena and runs a branch per result recipient; every
//! branch starts on the first tick. A branch saves the ground point below the
//! recipient's first attachment. `SONIC` rings grow on the ground there, `LIGHT`
//! quads rise from the ground and fall from above, and the `FULL_1` column
//! shows at the end.
//!
//! # Recipient branch timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Saves the ground point. |
//! | 5, 10, .., 30 | Starts a `SONIC` ring that draws 15 ages. |
//! | 11..=30 | Starts three rising quads per age; each draws 15 ages. |
//! | 16..=35 | Starts three falling quads per age; each draws 35 ages. |
//! | 25..=74 | Draws the `FULL_1` column. |
//! | 35 | Reveals the recipient's result. |
//! | 75 | Ends the branch. |
//!
//! Sound `0x1fe` plays at the recipients on the first tick. The arena darkens
//! toward black with stage fade `0x800` over ages 1..=5 and returns over ages
//! 76..=80.
//!
//! # Colors
//!
//! Both meshes draw with a black packed color and a control word `c`, so their
//! source colors scale by `255 - (c >> 4)` out of 255, or zero for `c >= 0x1000`.
//! The quads hold raw RGB 128, which renders as the texture's own color.
//!
//! | Part | Control word or raw RGB at age `a` |
//! | --- | --- |
//! | `SONIC` | `trunc(a * 0x1000 / 15)` |
//! | `FULL_1` | `0x1000 - trunc(a * 0x1000 / 10)` on 0..=9, 0 on 10..=29, `trunc((a - 30) * 0x1000 / 20)` on 30..=49 |
//! | Rising quad | 128 on 0..=9, then `128 + ((-128 * trunc((a - 10) * 0x1000 / 5)) >> 12)` |
//! | Falling quad | `(trunc(a * 0x1000 / 5) * 128) >> 12` on 0..=4, 128 on 5..=29, then `128 + ((-128 * trunc((a - 30) * 0x1000 / 5)) >> 12)` |
//!
//! # Sizes
//!
//! The `SONIC` matrix is `[[s, 0, 0], [0, 0, s], [0, s, 0]]` with Q12
//! `s = 0x80 + ((trunc(a * 0x1000 / 15) * 0x780) >> 12)`: it swaps the mesh's
//! local Y and Z axes. The swap is the same in native and Bevy axes, so the
//! Bevy transform is a quarter turn about X with scale `(s, s, -s)`. The
//! `FULL_1` matrix scales native X and Z by `0x1000` on ages 0..=9, then by
//! `0x1000 - trunc((a - 10) * 0x1000 / 40)`, and Y by `0x800`.
//!
//! # Differences
//!
//! - The game stores the quads in a 200-record pool and faults when it is
//!   full. Lifestream gives every quad its own particle (memory corruption
//!   category).

use crate::native::{word, world_float};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, ParticleIntegrator, ParticleRecipe, PointSelection,
        SoundPlacement, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback,
        SpriteRecipe, SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::FRAC_PI_2, sync::Arc};

/// Declares the `SONIC` and `FULL_1` meshes with native geometry multiplier 200 and the `LIGHT` quad.
///
/// Both descriptors use flags `0xb1`, which select additive blending.
pub(crate) static FULL_CURE: EffectScript = EffectScript {
    name: "full",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            cull: false,
            ..MeshSource::new(
                SONIC,
                "ff7/data/battle/magic/full/sonic.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                COLUMN,
                "ff7/data/battle/full_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/light.tex",
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            // Native corner (-32, -32) and extent 63 multiply by 8 * 0.01.
            origin: Vec2::new(-2.56, 2.56),
            size: Vec2::splat(5.04),
            uv_size: Vec2::splat(62.0),
            variants: &[AtlasVariant {
                asset: LIGHT,
                frames: &[[0, 0]],
            }],
            palettes: &[0],
        }),
    ],
    entries: &EffectScriptEntry::start(&FullCure),
};

/// Identifies the `SONIC` ring mesh.
const SONIC: usize = 0;

/// Identifies the `FULL_1` column mesh.
const COLUMN: usize = 1;

/// Identifies the `LIGHT` quad.
const LIGHT: SpriteAssetId = SpriteAssetId(0);

/// Plays Full Cure at each recipient and reveals its result at branch age 35.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
struct FullCure;

/// Starts every recipient branch on the first tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Identifies the saved recipient point.
const POINT: usize = 0;

/// Defines the branch age that reveals the recipient's result.
const REVEAL: u32 = 35;

/// Defines the branch age that ends the branch after the last column draw.
const END: u32 = 75;

/// Defines the number of rising quad draws.
const RISING_TICKS: usize = 15;

/// Defines the number of falling quad draws.
const FALLING_TICKS: usize = 35;

/// Returns the raw RGB of the fade over the five ages from `start`.
///
/// The negative product shifts arithmetically, so it floors.
fn fade(age: i32, start: i32) -> i32 {
    128 + Q12::ratio(age - start, 5).mul(-128)
}

/// Builds a mesh sample whose source color scales by the inverse control word `control`.
fn sample(transform: Transform, control: i32) -> MeshSample {
    MeshSample {
        transform,
        display_mix: color::keep(color::inverse_level(control)),
        ..MeshSample::IDENTITY
    }
}

/// Builds a ground mesh clip at the saved point.
fn clip(mesh: usize, samples: Vec<MeshSample>) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::saved(POINT).ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a `SONIC` ring clip over its 15 draws.
fn sonic() -> EffectOperation {
    clip(
        SONIC,
        (0..15)
            .map(|age| {
                let control = Q12::ratio(age, 15).0;
                let scale = Q12(0x80 + Q12(control).mul(0x780)).to_f32();
                // A quarter turn about X with a negated Z scale swaps local Y and Z.
                let transform = Transform {
                    rotation: Quat::from_rotation_x(FRAC_PI_2),
                    scale: Vec3::new(scale, scale, -scale),
                    ..Transform::IDENTITY
                };
                sample(transform, control)
            })
            .collect(),
    )
}

/// Builds the `FULL_1` column clip over its 50 draws.
fn column() -> EffectOperation {
    clip(
        COLUMN,
        (0..50)
            .map(|age| {
                let (width, control) = match age {
                    0..=9 => (0x1000, 0x1000 - Q12::ratio(age, 10).0),
                    _ => (
                        0x1000 + Q12::ratio(age - 10, 40).mul(-0x1000),
                        if age < 30 {
                            0
                        } else {
                            Q12::ratio(age - 30, 20).0
                        },
                    ),
                };
                let width = Q12(width).to_f32();
                let transform = Transform::from_scale(Vec3::new(width, 0.5, width));
                sample(transform, control)
            })
            .collect(),
    )
}

/// Builds a camera-facing `LIGHT` quad that follows native `path` offsets from the ground point.
fn quad(scale: i32, path: Vec<Vec3>, colors: Vec<Vec4>) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(LIGHT),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: path.len() as u16,
            },
            color: SpriteColor::Track(Arc::from(colors)),
            anchor: EffectAnchor::saved(POINT).ground().unshifted(),
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Returns a native ground offset at radius `radius` and random native yaw.
///
/// X uses the Q12 sine and Z the Q12 cosine of the yaw.
fn ring_offset(context: &mut EffectContext, radius: i32) -> IVec3 {
    let yaw = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
    let sin = Q12::from_f32_trunc(yaw.sin()).0;
    let cos = Q12::from_f32_trunc(yaw.cos()).0;
    IVec3::new(Q12(radius).mul(sin), 0, Q12(radius).mul(cos))
}

/// Builds a quad that rises from the ground within native radius 999.
///
/// The upward native speed starts at `200..=399` and keeps `0xf80 / 0x1000` of
/// itself after each draw.
fn rising(context: &mut EffectContext) -> EffectOperation {
    let radius = context.random.random_range(0..1000);
    let mut position = ring_offset(context, radius);
    let mut velocity = -(context.random.random_range(0..200) + 200);
    let scale = context.random.random_range(0..0x400) + 0x400;
    let mut path = Vec::with_capacity(RISING_TICKS);
    let mut colors = Vec::with_capacity(RISING_TICKS);
    for age in 0..RISING_TICKS as i32 {
        path.push(world_float(position));
        colors.push(
            Vec3::splat(color::modulation(if age < 10 {
                128
            } else {
                fade(age, 10)
            }))
            .extend(1.0),
        );
        position.y = word(position.y + velocity);
        velocity = word(Q12(0xf80).mul(velocity));
    }
    quad(scale, path, colors)
}

/// Builds a quad that falls from native height 3000 at native radius `500..=2999`.
///
/// The quad orbits its falling center: native Euler angles turn the offset
/// `(d, 0, 0)` with `d` in `10..=199`, and step by `(0x12, 0x45, 0x78)` after
/// each draw. The center falls by `35..=84` native units per draw.
fn falling(context: &mut EffectContext) -> EffectOperation {
    let radius = context.random.random_range(0..2500) + 500;
    let mut center = ring_offset(context, radius);
    center.y = -3000;
    let mut angles = IVec3::new(
        context.random.random_range(0..0x1000),
        context.random.random_range(0..0x1000),
        context.random.random_range(0..0x1000),
    );
    let scale = context.random.random_range(0..0x400) + 0x400;
    let distance = context.random.random_range(0..190) + 10;
    let speed = context.random.random_range(0..50) + 35;
    let mut path = Vec::with_capacity(FALLING_TICKS);
    let mut colors = Vec::with_capacity(FALLING_TICKS);
    for age in 0..FALLING_TICKS as i32 {
        // The Bevy rotation turns Bevy (d, 0, 0) like the native one; native Y and Z flip back.
        let turned = euler_yxz(angles) * Vec3::new(distance as f32, 0.0, 0.0);
        let orbit = Vec3::new(turned.x, -turned.y, -turned.z).floor().as_ivec3();
        path.push(world_float(center + orbit));
        colors.push(
            Vec3::splat(color::modulation(match age {
                0..=4 => Q12::ratio(age, 5).mul(128),
                5..=29 => 128,
                _ => fade(age, 30),
            }))
            .extend(1.0),
        );
        center.y = word(center.y + speed);
        angles += IVec3::new(0x12, 0x45, 0x78);
    }
    quad(scale, path, colors)
}

/// Returns the arena black weight at `age`.
///
/// Stage fade rises to `0x800` in five equal steps from age 1, holds and
/// falls in five steps from age 76.
fn darkness(age: i32) -> f32 {
    let raw = match age {
        0..=75 => age.min(5) * 0x800 / 5,
        _ => 0x800 - (age - 75).min(5) * 0x800 / 5,
    };
    color::stage_weight(raw)
}

impl EffectBehavior for FullCure {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            let mut branch = context.branch(None, 0);
            branch.start(EffectOperation::sound(SoundRecipe {
                sound: 0x1fe,
                placement: SoundPlacement::Recipients,
            }))?;
            branch.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned((0..=80).map(darkness).collect()),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut parts = Vec::new();
            if (5..=30).contains(&age) && age % 5 == 0 {
                parts.push(sonic());
            }
            if age == 25 {
                parts.push(column());
            }
            // Pool quads first draw on the update after their emitter creates them.
            if (11..=30).contains(&age) {
                for _ in 0..3 {
                    parts.push(rising(context));
                }
            }
            if (16..=35).contains(&age) {
                for _ in 0..3 {
                    parts.push(falling(context));
                }
            }
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(POINT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
            }
            branch.start_all(parts)?;
            if age == REVEAL {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(context.recipients_done(&SPACING, END)?))
    }
}
