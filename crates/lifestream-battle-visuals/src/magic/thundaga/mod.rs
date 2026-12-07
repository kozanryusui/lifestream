//! Defines Bolt3 (Thundaga) and its grouped tree
//! [`THUNDER4`](crate::magic::thundaga::thunder4::THUNDER4).
//!
//! [`Thundaga`] runs a branch per result recipient; every branch starts on the
//! first tick. A branch saves the recipient's first attachment, strikes the
//! ground below it, throws stones, grows a textured lightning mesh at the point
//! and expands a ground mesh. The arena darkens toward black while it plays.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the point. |
//! | 4 | Starts the `KAMI_7` strike on the ground below the point for nine frames. |
//! | 4..=19 | Starts three `SEFFECT1` flashes on the ground within native X/Z `[-800, 799]` of the point on each age. |
//! | 5..=19 | Starts a `SPARK_4` sprite within native XYZ `[-1000, 999]` of the point on each age. |
//! | 6 | Throws ten `STONE` stones from the ground below the point; starts the `THUNDG_2` mesh at the point for 23 frames and the `THUND_3` ground mesh for 16 frames. |
//! | 8 | Reveals the recipient's result. |
//! | 34 | Ends the branch; the arena brightens over four frames. |
//!
//! The invocation plays sound `0x46` at the stereo center on its first tick
//! (dispatch mode `0x20`) and darkens the arena toward black at stage fade
//! `0x800` over four frames.
//!
//! # Meshes
//!
//! - A stone draws the unblended `STONE` mesh until its first bounce and the
//!   additive `STONE` mesh for eight frames afterward, mixing toward black by
//!   the inverse control `age * 0x1000 / 8`. The stage shadow mesh draws
//!   below it on every frame at Q12 scale `0x400`.
//! - The `THUNDG_2` mesh grows to Q12 `0x2800` over 23 frames. Its texture U
//!   alternates 0 and 0.5 and V cycles 0, 0.25, 0.5 and 0.75 every two ages.
//!   On ages 8..=15 it draws its alternate material: `THUNDG01` with flat
//!   shading. Its vertex colors are uniform white, so flat shading draws the
//!   same colors as smooth shading.
//! - The `THUND_3` ground mesh turns its native Y axis to Z and grows to Q12
//!   `0x5a00`.
//!
//! The meshes that inherit the renderer color take black, which the stones set
//! before each draw: their controls mix them toward black.
//!
//! # Differences
//!
//! - The stones start with undefined rotations. Lifestream selects random
//!   rotations (an uninitialized value).

mod thunder4;

/// Supplies the grouped tree to dispatch.
pub(crate) use thunder4::THUNDER4;

use crate::native::world;
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures, TextureSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing, Timeline},
    recipe::{
        ActorVisual, AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation,
        MeshAlternate, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor,
        SpriteRecipe, SpriteScale, TextureAssetId, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, f32::consts::FRAC_PI_2, ops::Range};

const CAST_SOUND: u16 = 0x46;

/// Declares the strike and spark banks, the meshes, the alternate texture and the dispatch entry.
pub(crate) static THUNDAGA: EffectScript = EffectScript {
    name: "thunder3",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            STRIKE.0,
            "ff7/data/battle/magic/thunder3/kami_7.s",
            SpriteTextures::Single("ff7/data/battle/magic/thunder3/thundg02.tex"),
            // The strike draws its only group on each of its nine ages.
            SpriteFrames::Indices(&[0; STRIKE_TICKS]),
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x7848),
            ..SpriteSource::new(
                SPARK.0,
                "ff7/data/battle/magic/thunder3/spark_4.s",
                SpriteTextures::Single("ff7/data/battle/magic/thunder3/thundg03.tex"),
                SpriteFrames::Range { start: 0, end: 7 },
                EffectBlend::Additive,
            )
        }),
        // Descriptor flags 0x00b4 draw the mesh opaque.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                STONE.0,
                "ff7/data/battle/magic/thunder3/stone.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        // Descriptor flags 0x00b1 draw additively.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                FADING_STONE.0,
                "ff7/data/battle/magic/thunder3/stone.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 100 precedes world-unit conversion.
            scale: 100.0,
            texture_directory: Some("ff7/data/battle/magic/thunder3"),
            ..MeshSource::new(
                BOLT.0,
                "ff7/data/battle/thundg_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                GROUND.0,
                "ff7/data/battle/magic/thunder3/thund_3.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Shadow(SHADOW),
        EffectAsset::Texture(TextureSource {
            asset: ALTERNATE,
            texture: "ff7/data/battle/magic/thunder3/thundg01.tex",
            palette: 0,
        }),
    ],
    entries: &EffectScriptEntry::start(&THUNDAGA_START),
};

/// Supplies the state cloned at each invocation.
static THUNDAGA_START: Thundaga = Thundaga {
    pending: Timeline::new(),
};

/// Plays the strike, stones and meshes at each recipient and reveals its result at branch age 8.
#[derive(Clone)]
struct Thundaga {
    /// Fading stone clips by invocation age and recipient branch.
    pending: Timeline,
}

/// Defines the `KAMI_7` strike bank.
const STRIKE: SpriteAssetId = SpriteAssetId(0);

/// Defines the `SPARK_4` spark bank.
const SPARK: SpriteAssetId = SpriteAssetId(1);

/// Defines the unblended stone mesh drawn before the first bounce.
const STONE: MeshAssetId = MeshAssetId(0);

/// Defines the additive stone mesh drawn after the first bounce.
const FADING_STONE: MeshAssetId = MeshAssetId(1);

/// Defines the growing `THUNDG_2` lightning mesh.
const BOLT: MeshAssetId = MeshAssetId(2);

/// Defines the expanding `THUND_3` ground mesh.
const GROUND: MeshAssetId = MeshAssetId(3);

/// Defines the stage shadow mesh below each stone.
const SHADOW: MeshAssetId = MeshAssetId(4);

/// Defines the `THUNDG01` texture of the lightning mesh's alternate material.
const ALTERNATE: TextureAssetId = TextureAssetId(0);

/// Starts every recipient branch on the first tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Identifies the saved recipient point.
const POINT: usize = 0;

/// Defines the strike display duration in battle frames: it draws ages 0..=8.
const STRIKE_TICKS: usize = 9;

/// Defines the lightning mesh display duration in battle frames: it draws ages 0..=22.
const BOLT_TICKS: i32 = 23;

/// Defines the ground mesh display duration in battle frames: it draws ages 0..=15.
const GROUND_TICKS: i32 = 16;

/// Defines the branch age that ends the branch and starts the arena brightening.
const END_AGE: u32 = 34;

/// Lists the strike colors: raw RGB 128 on ages 0 and 1, then `128 - 16 * (age - 1)`.
static STRIKE_COLORS: [Vec4; STRIKE_TICKS] = strike_colors();

/// Builds [`STRIKE_COLORS`].
///
/// Rendering doubles raw channels and saturates them at 255, so 128 displays as 255.
const fn strike_colors() -> [Vec4; STRIKE_TICKS] {
    let mut colors = [Vec4::ONE; STRIKE_TICKS];
    let mut age = 2;
    while age < STRIKE_TICKS {
        let value = color::modulation(128 - 16 * (age as i32 - 1));
        colors[age] = Vec4::new(value, value, value, 1.0);
        age += 1;
    }
    colors
}

/// Builds an arena fade toward black that rises to stage fade `0x800` over
/// four frames, holds and falls over four frames from `end`.
///
/// The stage fade task adds `0x800 / 4` on each frame, beginning on the frame
/// that requests it.
fn arena_fade(end: u32) -> EffectOperation {
    let samples = (0..end + 4)
        .map(|age| {
            let fade = if age < end {
                (0x200 * (age + 1)).min(0x800)
            } else {
                0x800 - 0x200 * (age + 1 - end)
            };
            color::stage_weight(fade as i32)
        })
        .collect::<Vec<_>>();
    EffectOperation::ArenaFade {
        recipe: ArenaFadeRecipe {
            samples: Cow::Owned(samples),
            color: Vec3::ZERO,
        },
        target: ArenaTarget::Mix,
    }
}

/// Defines the native rules of a stone throw.
struct StoneRule {
    /// Native angular step ranges per frame for X, Y and Z, in units of `0x1000 / 256` per turn.
    steps: [Range<i32>; 3],
    /// Native Q12 uniform scale range.
    scale: Range<i32>,
    /// Number of frames the stone fades after its first bounce.
    fade: i32,
}

/// Defines Bolt3's stone throw.
const STONE_RULE: StoneRule = StoneRule {
    steps: [-20..20, -10..10, -5..5],
    scale: 0x200..0x2000,
    fade: 8,
};

/// Limits a stone's simulated lifetime in battle frames.
const STONE_LIMIT: usize = 256;

/// Builds a stone thrown from the branch's ground anchor at `offset`.
///
/// Returns the clips with their delays in battle frames after the throw: the
/// unblended clip until the first bounce, the additive fading clip and the
/// shadow below the stone on every frame. Native X/Z velocity is `[-100, 99]`
/// and Y velocity `-399..=-200`; gravity adds 30 per frame after each draw.
/// Moving below the ground reflects Y, quarters the reversed Y velocity
/// toward zero, halves the X/Z velocity and logically halves the unsigned
/// angular step bytes. Rotation bytes shift left by 4 into native angles.
/// After the first bounce the stone mixes toward black by the inverse control
/// `age * 0x1000 / fade` and ends after `fade` frames.
fn stone(
    random: &mut SmallRng,
    rule: &StoneRule,
    anchor: EffectAnchor,
    offset: Vec3,
    meshes: [MeshAssetId; 3],
) -> Vec<(u32, EffectOperation)> {
    let [solid, fading, shadow] = meshes;
    let mut position = IVec3::new(0, 0, 0);
    let mut velocity = IVec3::new(
        random.random_range(-100..100),
        -random.random_range(200..400),
        random.random_range(-100..100),
    );
    let mut steps = rule
        .steps
        .clone()
        .map(|range| random.random_range(range) as i8 as u8);
    let mut angles = [(); 3].map(|_| random.random_range(0..=u8::MAX));
    let scale = Vec3::splat(Q12(random.random_range(rule.scale.clone())).to_f32());
    let mut bounced = false;
    let mut fade = 0;
    let mut bouncing = Vec::new();
    let mut fading_samples = Vec::new();
    let mut shadows = Vec::new();
    for _ in 0..STONE_LIMIT {
        let translation = offset + world(position);
        let sample = MeshSample {
            transform: Transform {
                translation,
                rotation: euler_yxz(IVec3::from_array(angles.map(|angle| i32::from(angle) << 4))),
                scale,
            },
            ..MeshSample::IDENTITY
        };
        // The stage shadow sits on the ground at native Y zero, which the stage draws 10 units below.
        shadows.push(MeshSample {
            transform: Transform {
                translation: translation * Vec3::new(1.0, 0.0, 1.0),
                rotation: Quat::IDENTITY,
                scale: Vec3::splat(Q12(0x400).to_f32()),
            },
            ..MeshSample::IDENTITY
        });
        if bounced {
            fading_samples.push(MeshSample {
                display_mix: color::keep(color::inverse_level(Q12::ratio(fade, rule.fade).0)),
                ..sample
            });
            fade += 1;
            if fade >= rule.fade {
                break;
            }
        } else {
            bouncing.push(sample);
        }
        position += velocity;
        velocity.y += 30;
        if position.y > 0 {
            position.y = -position.y;
            velocity.y = -velocity.y / 4;
            velocity.x >>= 1;
            velocity.z >>= 1;
            steps = steps.map(|step| step >> 1);
            bounced = true;
        }
        for (angle, step) in angles.iter_mut().zip(steps) {
            *angle = angle.wrapping_add(step);
        }
    }
    let delay = bouncing.len() as u32;
    let mut clips = vec![
        (
            0,
            EffectOperation::Mesh(MeshRecipe {
                mesh: solid,
                anchor: anchor.clone(),
                animation: MeshAnimation::Samples(bouncing.into()),
                ..MeshRecipe::DEFAULT
            }),
        ),
        (
            0,
            EffectOperation::Mesh(MeshRecipe {
                mesh: shadow,
                anchor: anchor.clone(),
                animation: MeshAnimation::Samples(shadows.into()),
                ..MeshRecipe::DEFAULT
            }),
        ),
    ];
    if !fading_samples.is_empty() {
        clips.push((
            delay,
            EffectOperation::Mesh(MeshRecipe {
                mesh: fading,
                anchor,
                animation: MeshAnimation::Samples(fading_samples.into()),
                ..MeshRecipe::DEFAULT
            }),
        ));
    }
    clips
}

/// Starts three `SEFFECT1` flashes on the ground within native X/Z `[-800, 799]` of `anchor` plus `offset`.
///
/// Both native Q12 scales are `0x3000`.
fn flashes(
    context: &mut EffectContext,
    recipient: Option<usize>,
    anchor: &EffectAnchor,
    offset: Vec3,
) -> Result<()> {
    for _ in 0..3 {
        let native = IVec3::new(
            context.random.random_range(-800..800),
            0,
            context.random.random_range(-800..800),
        );
        context
            .branch(recipient, 0)
            .start(EffectOperation::ActorVisual(ActorVisual::Spark {
                anchor: anchor.clone(),
                offset: offset + world(native),
                scale: Vec2::splat(3.0),
            }))?;
    }
    Ok(())
}

/// Builds the growing lightning mesh at the point.
///
/// The uniform Q12 scale is `trunc(age * 0x2800 / 23)`. The linear control
/// holds 128 through age 14 and is `128 - 16 * (age - 15)` afterward. With
/// `q = age & 15`, the UV word is `((age & 1) << 7) | (((q >> 1) & 3) << 14)`:
/// its low and high bytes over 256 are the U and V offsets. The material
/// selector `0x20 | (q >> 3)` selects the alternate material on ages 8..=15.
fn bolt() -> EffectOperation {
    let samples = (0..BOLT_TICKS)
        .map(|age| {
            let q = age & 15;
            let control = if age < 15 {
                0x80
            } else {
                0x80 - 16 * (age - 15)
            };
            MeshSample {
                transform: Transform::from_scale(Vec3::splat(Q12(age * 0x2800 / 23).to_f32())),
                display_mix: color::keep(color::modulation(control)),
                texture_offset: Vec2::new(((age & 1) << 7) as f32, (((q >> 1) & 3) << 6) as f32)
                    / 256.0,
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: BOLT,
        anchor: EffectAnchor::saved(POINT),
        animation: MeshAnimation::Samples(samples.into()),
        alternate: Some(MeshAlternate {
            texture: ALTERNATE,
            ages: 8..16,
        }),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the expanding ground mesh on the ground below the point.
///
/// The native basis is `[[s, 0, 0], [0, 0, -s], [0, s, 0]]` with
/// `s = trunc(age * 0x6000 / 16)`. Converting a native basis `B` to Bevy axes
/// is `C * B * C` with `C = diag(1, -1, -1)`, which leaves this basis
/// unchanged: a quarter turn about X that maps local Y to Z. The linear
/// control holds 128 through age 8 and is `128 - 16 * (age - 8)` afterward.
fn ground_mesh(
    mesh: MeshAssetId,
    anchor: EffectAnchor,
    offset: Vec3,
    growth: i32,
) -> EffectOperation {
    let samples = (0..GROUND_TICKS)
        .map(|age| {
            let control = if age < 8 { 0x80 } else { 0x80 - 16 * (age - 8) };
            MeshSample {
                transform: Transform {
                    translation: offset,
                    rotation: Quat::from_rotation_x(FRAC_PI_2),
                    scale: Vec3::splat(Q12(age * growth / 16).to_f32()),
                },
                display_mix: color::keep(color::modulation(control)),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh,
        anchor,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

impl EffectBehavior for Thundaga {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            let mut branch = context.branch(None, 0);
            branch.start(EffectOperation::sound(SoundRecipe::center(CAST_SOUND)))?;
            branch.start(arena_fade(END_AGE))?;
        }
        let age = context.age;
        self.pending.start_due(context, age)?;
        let ground = EffectAnchor::saved(POINT).ground();
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::CaptureAnchor {
                        slot: AnchorSlot(POINT),
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    })?;
            }
            if age == 4 {
                // The saved point carries the recipient's negative extent as camera-ray offset.
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::Sprite(SpriteRecipe {
                        assets: SpriteChoice::Fixed(STRIKE),
                        color: SpriteColor::Steps(&STRIKE_COLORS),
                        anchor: ground.clone(),
                        scale: SpriteScale::uniform(Q12(0x2500).to_f32()),
                        ..SpriteRecipe::DEFAULT
                    }))?;
            }
            if (4..20).contains(&age) {
                flashes(context, Some(recipient), &ground, Vec3::ZERO)?;
            }
            if (5..20).contains(&age) {
                // Native [-1000, 999] converts to world axes (x, -y, -z) at scale 0.01.
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            assets: SpriteChoice::Fixed(SPARK),
                            palettes: SpriteChoice::Fixed(1),
                            anchor: EffectAnchor::saved(POINT).unshifted(),
                            scale: SpriteScale::uniform(2.0),
                            ..SpriteRecipe::DEFAULT
                        },
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::BoxRange {
                                min: Vec3::new(-10.0, -9.99, -9.99),
                                max: Vec3::new(9.99, 10.0, 10.0),
                            },
                            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
            }
            if age == 6 {
                for _ in 0..10 {
                    let clips = stone(
                        &mut context.random,
                        &STONE_RULE,
                        ground.clone(),
                        Vec3::ZERO,
                        [STONE, FADING_STONE, SHADOW],
                    );
                    for (delay, operation) in clips {
                        if delay == 0 {
                            context.branch(Some(recipient), 0).start(operation)?;
                        } else {
                            self.pending
                                .at(context.age + delay, Some(recipient), operation);
                        }
                    }
                }
                let mut branch = context.branch(Some(recipient), 0);
                branch.start(bolt())?;
                branch.start(ground_mesh(GROUND, ground.clone(), Vec3::ZERO, 0x6000))?;
            }
            if age == 8 {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            self.pending.is_empty() && context.recipients_done(&SPACING, END_AGE + 1)?,
        ))
    }
}
