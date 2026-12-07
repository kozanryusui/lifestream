//! Defines the Toy Box Slots outcomes that draw their own object at the recipients.
//!
//! Toy Box selects one of seven effects at random. Effects `0x48..=0x4b` draw
//! an object over the target-mask center on the ground; the others start other
//! effects. Every variant reveals all recipients at age 16.
//!
//! | Selector | Object | Impact |
//! | --- | --- | --- |
//! | `0x48` | `HATENA_2` falls, Q12 scale `0x19e7` | `HATENA1` sprites, radius `0x6a4..0xa28` |
//! | `0x49` | `HANMER` swings toward the source | `HATENA_1` quads, radius `317..=948` |
//! | `0x4a` | `DEBUC` falls, Q12 scale `0x1124` | `HATENA1` sprites, radius `0x578..0x8fc` |
//! | `0x4b` | `HELLH` falls, Q12 scale `0x1200` | `HATENA1` sprites, radius `900..0x578`, smaller and slower |
//!
//! # Falling timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x85` at the center; the object starts at native Y `-3500` with a random yaw. |
//! | 0..=5 | The object moves down by native `583` after each draw and lands at native Y `-2`. |
//! | 6 | Plays sound `0xa6` at the object. |
//! | 6..=9 | Starts twelve `HATENA1` sprites on each age; they move outward and show sprite groups `0..=11`. |
//! | 16 | Reveals every recipient. |
//! | 25 | Last object draw. |
//!
//! # Hammer timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0xa4` at the center; the hammer starts native `1993` from the center toward the source and `1440` above the ground. |
//! | 0..=7 | The hammer grows by Q12 `0x49b` after each draw. |
//! | 10..=13 | The hammer turns by `-0x100` about its local Z axis after each draw. |
//! | 14..=17 | Starts twelve `HATENA_1` quads on each age; they move outward for eight frames. |
//! | 16 | Reveals every recipient. |
//! | 26 | Last hammer draw. |
//!
//! The falling object stops drawing one frame before its worker retires: its
//! last texture request is at age 20, and the original submits a request only
//! within six frames of the latest one.
//!
//! # Allowed differences
//!
//! - Randomness details (AGENTS.md category): the original draws impact
//!   directions from a random square `[-0x800, 0x7ff]^2`, so the angles are
//!   not uniform. The impact sprites use uniform angles.
//! - Shared-buffer side effects between casts (AGENTS.md category): the
//!   original keeps the falling mesh in a global, so simultaneous variants draw
//!   the last selected mesh. Each Lifestream invocation draws its own mesh.

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::BATTLE_RATE;
use lifestream_battle::authoring::{
    asset::{
        AtlasSource, AtlasVariant, EffectAsset, MeshSource, SpriteFrames, SpriteSource,
        SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe, PointSelection,
        RadialBurst, SoundRecipe, SpriteAssetId, SpritePlayback, SpriteRecipe, SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::Q12;
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;

/// Identifies the `HATENA1` sprite bank and the `HATENA_1` quad atlas.
const IMPACT: usize = 0;

/// Identifies the object mesh of each script.
const OBJECT: usize = 0;

/// Identifies the frame at the target-mask center.
const CENTER: usize = 0;

/// Declares the `HATENA1` sprite bank: twelve groups, one for each sprite age.
///
/// Descriptor flags `0x2a39` select additive blending.
const IMPACT_SPRITES: EffectAsset = EffectAsset::Sprite(SpriteSource::new(
    IMPACT,
    "ff7/data/battle/limit2/toybox/hatena1.s",
    SpriteTextures::Single("ff7/data/battle/limit2/toybox/hatena_1.tex"),
    SpriteFrames::Range { start: 0, end: 12 },
    EffectBlend::Additive,
));

/// Declares an opaque falling object mesh with multiplier `scale`.
///
/// The request draws the full source colors.
const fn falling_mesh(descriptor: &'static str, scale: f32) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        geometry_directory: Some("ff7/data/battle"),
        scale,
        ..MeshSource::new(OBJECT, descriptor, MeshBlend::Fixed(EffectBlend::Opaque))
    })
}

/// Declares `HATENA_2`, which falls in Toy Box effect `0x48`.
pub(crate) static TOY_BOX_HATENA: EffectScript = EffectScript {
    name: "toybox-hatena",
    assets: &[
        falling_mesh("ff7/data/battle/limit2/toybox/hatena_2.rsd", 75.0),
        IMPACT_SPRITES,
    ],
    entries: &EffectScriptEntry::start(&ToyBox {
        variant: Variant::Falling(Falling {
            scale: 0x19e7,
            inner: 0x6a4,
            outer: 0xa28,
            sprite: 0x39df,
            speed: 0xd3,
        }),
        yaw: 0,
    }),
};

/// Declares `HANMER`, which swings in Toy Box effect `0x49`.
pub(crate) static TOY_BOX_HAMMER: EffectScript = EffectScript {
    name: "toybox-hammer",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(
                OBJECT,
                "ff7/data/battle/limit2/toybox/hanmer.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/limit2/toybox/hatena_1.tex",
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            // Native corner (-16, -16) and extent 31 multiply by 8 * 0.01; Bevy Y points up.
            origin: Vec2::new(-1.28, 1.28),
            size: Vec2::splat(2.48),
            uv_size: Vec2::new(30.0, 30.0),
            variants: &[AtlasVariant {
                asset: SpriteAssetId(IMPACT),
                // U is age * 32 on V row 32.
                frames: &[
                    [0, 32],
                    [32, 32],
                    [64, 32],
                    [96, 32],
                    [128, 32],
                    [160, 32],
                    [192, 32],
                    [224, 32],
                ],
            }],
            palettes: &[0],
        }),
    ],
    entries: &EffectScriptEntry::start(&ToyBox {
        variant: Variant::Hammer,
        yaw: 0,
    }),
};

/// Declares `DEBUC`, which falls in Toy Box effect `0x4a`.
pub(crate) static TOY_BOX_DEBUC: EffectScript = EffectScript {
    name: "toybox-debuc",
    assets: &[
        falling_mesh("ff7/data/battle/debuc.rsd", 25.0),
        IMPACT_SPRITES,
    ],
    entries: &EffectScriptEntry::start(&ToyBox {
        variant: Variant::Falling(Falling {
            scale: 0x1124,
            inner: 0x578,
            outer: 0x8fc,
            sprite: 0x39df,
            speed: 0xd3,
        }),
        yaw: 0,
    }),
};

/// Declares `HELLH`, which falls in Toy Box effect `0x4b`.
pub(crate) static TOY_BOX_HELLH: EffectScript = EffectScript {
    name: "toybox-hellh",
    assets: &[
        falling_mesh("ff7/data/battle/hellh.rsd", 25.0),
        IMPACT_SPRITES,
    ],
    entries: &EffectScriptEntry::start(&ToyBox {
        variant: Variant::Falling(Falling {
            scale: 0x1200,
            inner: 900,
            outer: 0x578,
            sprite: 0x2924,
            speed: 0x96,
        }),
        yaw: 0,
    }),
};

/// Plays a Toy Box object over the target-mask center and reveals every recipient at age 16.
#[derive(Clone)]
struct ToyBox {
    /// Definition-owned object and impact parameters.
    variant: Variant,
    /// Invocation-owned native yaw of a falling object in `0..0x1000`, chosen on age 0.
    yaw: i32,
}

/// Selects the Toy Box object.
#[derive(Clone)]
enum Variant {
    /// Swings `HANMER` toward the source and spreads `HATENA_1` quads.
    Hammer,
    /// Drops a mesh onto the center and spreads `HATENA1` sprites.
    Falling(Falling),
}

/// Holds the native parameters of a falling object and its impact sprites.
#[derive(Clone)]
struct Falling {
    /// Object Q12 scale.
    scale: i32,
    /// Native inner impact radius.
    inner: i32,
    /// Native outer impact radius; sprites start within `inner + random % (outer - inner + 100)`.
    outer: i32,
    /// Impact sprite Q12 scale.
    sprite: i32,
    /// Native impact speed per frame before the random addition `0..=31`.
    speed: i32,
}

/// Defines the reveal age of every recipient.
const REVEAL_AGE: u32 = 16;

/// Defines the last tick: both objects retire after drawing age 26.
const LAST_AGE: u32 = 26;

/// Defines the falling object's draws, ages `0..=25`.
const FALLING_DRAWS: i32 = 26;

/// Defines the hammer draws, ages `0..=26`.
const HAMMER_DRAWS: i32 = 27;

/// Defines the impact objects started on each impact age.
const IMPACTS: u16 = 12;

impl EffectBehavior for ToyBox {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.yaw = context.random.random_range(0..0x1000);
        }
        let mut effect = context.branch(None, 0);
        match &self.variant {
            Variant::Hammer => {
                if age == 0 {
                    // The frame faces from the center toward the source's first attachment,
                    // which gives the original's yaw from native -Z to that direction.
                    effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                        slot: FrameSlot(CENTER),
                        origin: EffectAnchor::INVOCATION,
                        axes: Vec3::ONE,
                        heading: FrameHeading::Toward(EffectAnchor::source(
                            PointSelection::Attachment(0),
                        )),
                        offset: Vec3::ZERO,
                        reach: None,
                        floor: false,
                    }))?;
                    effect.start(EffectOperation::sound(SoundRecipe::at(
                        0xa4,
                        EffectAnchor::INVOCATION,
                    )))?;
                    effect.start(EffectOperation::Mesh(hammer()))?;
                }
                if (14..=17).contains(&age) {
                    effect.start(hammer_impacts())?;
                }
            }
            Variant::Falling(falling) => {
                if age == 0 {
                    effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                        slot: FrameSlot(CENTER),
                        origin: EffectAnchor::INVOCATION,
                        axes: Vec3::ONE,
                        heading: FrameHeading::Direction(Vec3::Z),
                        offset: Vec3::ZERO,
                        reach: None,
                        floor: false,
                    }))?;
                    effect.start(EffectOperation::sound(SoundRecipe::at(
                        0x85,
                        EffectAnchor::INVOCATION,
                    )))?;
                    effect.start(EffectOperation::Mesh(fall(falling, self.yaw)))?;
                }
                if age == 6 {
                    // The object rests at native Y -2 (Bevy +0.02) when the sound plays.
                    effect.start(EffectOperation::sound(SoundRecipe::at(
                        0xa6,
                        EffectAnchor::frame(CENTER, Vec3::new(0.0, 2.0 * BATTLE_SCALE, 0.0)),
                    )))?;
                }
                if (6..=9).contains(&age) {
                    effect.start(falling_impacts(falling))?;
                }
            }
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= LAST_AGE))
    }
}

/// Builds the falling object clip at the center frame.
///
/// The object starts at native Y offset `0xf254` (`-3500`), adds `0x247`
/// (`583`) after the draws on ages `0..=5` and holds native Y `-2`. Native
/// `Ry(yaw)` and the Q12 scale apply to the mesh.
fn fall(falling: &Falling, yaw: i32) -> MeshRecipe {
    let samples = (0..FALLING_DRAWS)
        .map(|age| {
            let height = -3500 + 583 * age.min(6);
            MeshSample {
                transform: Transform {
                    // Native Y up is negative; Bevy Y up is positive.
                    translation: Vec3::new(0.0, -height as f32 * BATTLE_SCALE, 0.0),
                    rotation: euler_yxz(IVec3::new(0, yaw, 0)),
                    scale: Vec3::splat(Q12(falling.scale).to_f32()),
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(OBJECT),
        anchor: EffectAnchor::frame(CENTER, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the hammer clip in the frame that faces the source.
///
/// The native hammer turns by `Ry(yaw + 0x400) * Rz(roll)` and sits at
/// `Ry(yaw + 0x400) * (0x7c9, 0, 0)`, `0x5a0` above the center. In the frame
/// the offset is native `(0, -1440, -1993)`, which converts to Bevy
/// `(0, 14.4, 19.93)`. The native radius `0x6c0` gives these values:
/// `1728 * 750 / 650 = 1993`, `1728 * 750 / 900 = 1440` and the scale step
/// `trunc(trunc(1728 * 4096 / 750) / 8) = 0x49b`.
fn hammer() -> MeshRecipe {
    let samples = (0..HAMMER_DRAWS)
        .map(|age| MeshSample {
            transform: Transform {
                translation: Vec3::new(0.0, 1440.0, 1993.0) * BATTLE_SCALE,
                rotation: euler_yxz(IVec3::new(0, 0x400, -0x100 * (age.min(14) - 10).max(0))),
                scale: Vec3::splat(Q12(0x49b * age.min(8)).to_f32()),
            },
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(OBJECT),
        anchor: EffectAnchor::frame(CENTER, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds twelve hammer impact quads that spread from the center on the ground.
///
/// The native radius `0x6c0` caps at `0x4f2` (1266). Quads start at
/// `633 - 316 + random % 632` native units and move by
/// `1266 * 55 / 600 + (random & 31)` per frame. The Q12 scale is
/// `trunc(1266 * 4096 / 350) = 0x39de`.
fn hammer_impacts() -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            playback: SpritePlayback::Bank,
            anchor: EffectAnchor::INVOCATION.unshifted(),
            scale: SpriteScale::uniform(Q12(0x39de).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        count: IMPACTS,
        distribution: ParticleDistribution::Radial(RadialBurst {
            radius: Vec2::new(317.0, 948.0) * BATTLE_SCALE,
            height: Vec2::ZERO,
            extent: 0.0,
            speed: Vec2::new(116.0, 147.0) * BATTLE_SCALE * BATTLE_RATE,
            vertical: Vec2::ZERO,
        }),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds twelve `HATENA1` sprites that spread from the center on the ground.
fn falling_impacts(falling: &Falling) -> EffectOperation {
    // The radius is inner + random % (outer - inner + 100).
    let far = falling.outer + 99;
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            playback: SpritePlayback::Bank,
            anchor: EffectAnchor::INVOCATION.unshifted(),
            scale: SpriteScale::uniform(Q12(falling.sprite).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        count: IMPACTS,
        distribution: ParticleDistribution::Radial(RadialBurst {
            radius: Vec2::new(falling.inner as f32, far as f32) * BATTLE_SCALE,
            height: Vec2::ZERO,
            extent: 0.0,
            speed: Vec2::new(falling.speed as f32, (falling.speed + 31) as f32)
                * BATTLE_SCALE
                * BATTLE_RATE,
            vertical: Vec2::ZERO,
        }),
        ..ParticleRecipe::DEFAULT
    })
}
