//! Defines HADO, an energy wave from the acting enemy to each recipient with a ground ring and fragments.
//!
//! Wave, Emerald Shoot and the second Emerald Shoot play [`HADO`](crate::enemy::hado::HADO).
//! [`Hado`] starts a recipient branch every four ticks. Each branch captures the acting enemy's
//! attachment selector 6 and the recipient's attachment selector 0 on its age 0.
//!
//! # Timeline
//!
//! Ages are branch ages; branch `n` starts on invocation age `4 * n`.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0xfa` at the acting enemy. Starts the `HADO/HADO1` beam and the `TAMA1/TAMA2/MOTO` head for ten ticks. |
//! | 7..=13 | Starts two `BAKU1` bursts at independent offsets in `[-600, 599]` from the recipient point. |
//! | 10 | Starts the ring for 30 ticks, the `WA` disc for 15 ticks and twenty `HAHEN1` fragments; plays sound `0x176` at the recipient. |
//! | 35 | Reveals the recipient's result. |
//! | 44 | Ends the branch. |
//!
//! Invocation age 0 darkens the arena toward black. The stage fade rises to
//! `0xbff` over ten ticks and falls to zero over ten ticks from invocation
//! age 44. The original's stage fade accepts a request only while no fade
//! runs, so the requests of later branches have no effect.
//!
//! # Beam and head
//!
//! The direction basis turns native +Z from the source toward the recipient
//! point (see [`direction_basis`]); the meshes turn by native Euler X `-0x400`
//! first. The original keeps one basis for the cast and every branch
//! overwrites it on its age 0, so a beam turns toward the next recipient
//! four ticks after its birth.
//!
//! - Beam: `HADO` and `HADO1` at the source, Q12 axes
//!   `(0x2000 - 0x200 * age, trunc(seed * age / 6), 0x2000 - 0x200 * age)`
//!   with `seed = trunc(distance * 0x1200 / 3000)`. Its `0xa8` fade control
//!   is `0x1000 - 0x100 * h`.
//! - Head: `TAMA1`, `TAMA2` and `MOTO` at Q12 scale `0x2000`, moved
//!   `trunc(distance * age / 6)` native units along the basis Z axis, so it
//!   passes the recipient after age 6. Its control is `16 * c`.
//!
//! # Ring, disc and sprites
//!
//! - Ring: at the recipient's ground point. `SINDOM1` and `HIKARI` turn by
//!   native Euler `(0, 64 * age, 0)` at Q12 scale `0x1000 + 300 * age`; a
//!   second `SINDOM1` turns by `(0, -64 * age, 0)` at `0x800 + 280 * age`.
//!   `SINDOM1` uses control `8 * r`, `HIKARI` the fade control
//!   `0x1000 - 0x200 * r`. On ages 0..=21 it starts six `JO_A` sparks at
//!   native radius `80 * age` with a random heading and native Y -150. These
//!   are actor-pool children, so they draw from the following tick. The ring
//!   moves the camera focus by native Y -8 on even ages and +8 on odd ages.
//! - Disc: `WA` at native Y -300 below the recipient point, Q12 scale
//!   `1500 * age`, fade control `0x100 * age`.
//! - Fragments: start on the ground below the recipient point with a native
//!   velocity `(0, m, 0)` with `m = -250 + 2 * (random % 100) - 100`, turned
//!   about Z then X by random angles in `[-400, 399]`. Each draw moves the
//!   fragment, reflects it off the ground, adds gravity 20 and rolls it by
//!   `0x200`. Each holds a random `HAHEN1` group of seven. It draws with
//!   source alpha at RGB 128 through age 22, then additively at
//!   `16 * (30 - age)`.
//! - Bursts: `BAKU1` facing the camera at Q12 scale `0x2000`, groups in age order.
//!
//! # Shared controls
//!
//! The counters `h`, `c` and `r` start at 8, 8 and 16 and the cast shares
//! them. A beam lowers `h` by 2 after each draw of ages 7..=9, a head lowers
//! `c` by 1 after ages 3..=9 and a ring lowers `r` by 1 after ages 15..=29.
//! Overlapping branches lower them together, so later recipients draw
//! darker beams. The definition replays this in branch order. A fade control
//! `f` keeps `(255 - (f >> 4)) & 255` of 255 when `f >> 4 < 256` and none
//! otherwise; a control `k` below 128 keeps `2 * k`.
//!
//! # Differences
//!
//! - The source and head request sprites from a descriptor without a sprite
//!   table, so the original draws nothing for them. Lifestream draws nothing
//!   too.
//! - The fragments' first roll is an uninitialized record word in the
//!   original. Lifestream starts every roll at zero (uninitialized values).
//! - The shared controls assume that the children of the cast update in
//!   creation order. The original updates them in pool slot order, which
//!   can differ when the pool reuses a free slot (slot order).

use crate::direction_basis;
use crate::native::{native, world_float};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{
    angular_rate, euler_xyz, euler_yxz, from_native_matrix,
};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, CameraOffset, CameraRecipe, EffectAnchor, EffectOperation,
        FrameHeading, FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection, SoundRecipe,
        SpriteAngle, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe,
        SpriteRotation, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::PI, ops::Range, sync::Arc};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares the beam, head, ring and disc meshes, the sprite banks and the dispatch entry.
///
/// Every mesh descriptor has flags `0x00b1` (additive) and multiplier 25.
/// Sprite palette rows are the packed palette `>> 6` minus 480.
pub(crate) static HADO: EffectScript = EffectScript {
    name: "hado",
    assets: &[
        mesh(BEAM.0, "ff7/data/battle/special/hado/hado.rsd"),
        mesh(BEAM_INNER.0, "ff7/data/battle/special/hado/hado1.rsd"),
        mesh(HEAD.0, "ff7/data/battle/special/hado/tama1.rsd"),
        mesh(HEAD_INNER.0, "ff7/data/battle/special/hado/tama2.rsd"),
        mesh(HEAD_CORE.0, "ff7/data/battle/special/hado/moto.rsd"),
        mesh(DISC.0, "ff7/data/battle/special/hado/wa.rsd"),
        mesh(DOME.0, "ff7/data/battle/special/hado/sindom1.rsd"),
        mesh(LIGHT.0, "ff7/data/battle/special/hado/hikari.rsd"),
        // Packed palette 0x7988 selects row 6.
        EffectAsset::Sprite(SpriteSource {
            palette: 6,
            ..SpriteSource::new(
                BURST.0,
                "ff7/data/battle/special/hado/baku1.s",
                SpriteTextures::Single("ff7/data/battle/special/hado/energy02.tex"),
                SpriteFrames::Range { start: 0, end: 16 },
                EffectBlend::Additive,
            )
        }),
        // Packed palette 0x78c8 selects row 3. Descriptor flags 0x2a3c
        // draw by source alpha.
        EffectAsset::Sprite(SpriteSource {
            palette: 3,
            ..SpriteSource::new(
                FRAGMENT_SOLID.0,
                "ff7/data/battle/special/hado/hahen1.s",
                SpriteTextures::Single("ff7/data/battle/special/hado/energy00.tex"),
                SpriteFrames::Range { start: 0, end: 7 },
                EffectBlend::Opaque,
            )
        }),
        // Descriptor flags 0x2a39 select the additive blend.
        EffectAsset::Sprite(SpriteSource {
            palette: 3,
            ..SpriteSource::new(
                FRAGMENT_FADE.0,
                "ff7/data/battle/special/hado/hahen1.s",
                SpriteTextures::Single("ff7/data/battle/special/hado/energy00.tex"),
                SpriteFrames::Range { start: 0, end: 7 },
                EffectBlend::Additive,
            )
        }),
        // JO_A reads stage-host stream 3, the SEFFECT3 page; packed palette 0x79c7 selects row 7.
        EffectAsset::Sprite(SpriteSource {
            palette: 7,
            ..SpriteSource::new(
                SPARK.0,
                "ff7/data/battle/special/hado/jo_a.s",
                SpriteTextures::Single("ff7/data/battle/seffect3.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Declares an additive mesh with the descriptor multiplier 25.
const fn mesh(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Identifies the `HADO` beam mesh.
const BEAM: MeshAssetId = MeshAssetId(0);
/// Identifies the `HADO1` beam mesh.
const BEAM_INNER: MeshAssetId = MeshAssetId(1);
/// Identifies the `TAMA1` head mesh.
const HEAD: MeshAssetId = MeshAssetId(2);
/// Identifies the `TAMA2` head mesh.
const HEAD_INNER: MeshAssetId = MeshAssetId(3);
/// Identifies the `MOTO` head mesh.
const HEAD_CORE: MeshAssetId = MeshAssetId(4);
/// Identifies the `WA` disc mesh.
const DISC: MeshAssetId = MeshAssetId(5);
/// Identifies the `SINDOM1` ring mesh.
const DOME: MeshAssetId = MeshAssetId(6);
/// Identifies the `HIKARI` ring mesh.
const LIGHT: MeshAssetId = MeshAssetId(7);
/// Identifies the `BAKU1` burst bank.
const BURST: SpriteAssetId = SpriteAssetId(0);
/// Identifies the source-alpha `HAHEN1` fragment bank.
const FRAGMENT_SOLID: SpriteAssetId = SpriteAssetId(1);
/// Identifies the additive `HAHEN1` fragment bank.
const FRAGMENT_FADE: SpriteAssetId = SpriteAssetId(2);
/// Identifies the `JO_A` spark bank.
const SPARK: SpriteAssetId = SpriteAssetId(3);

/// Returns the palette row that [`HADO`] declares for sprite bank `bank`.
fn palette(bank: &SpriteAssetId) -> u8 {
    match bank.0 {
        0 => 6,
        3 => 7,
        _ => 3,
    }
}

/// Identifies the world-axis frame captured at each branch's age 0.
const WORLD: usize = 0;
/// Defines the recipient branch spacing.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines a branch's duration in battle frames.
const BRANCH_TICKS: u32 = 45;
/// Defines the draws of the beam and the head.
const BEAM_TICKS: i32 = 10;
/// Defines the draws of the ring and the fragments.
const RING_TICKS: i32 = 30;
/// Defines the draws of the disc.
const DISC_TICKS: i32 = 15;
/// Defines the branch age that starts the ring, the disc and the fragments.
const RING_AGE: u32 = 10;
/// Defines the last fragment age at RGB 128 with the source-alpha blend.
const SOLID_AGES: usize = 23;
/// Defines the stage fade ramp duration in battle frames.
const FADE_TICKS: u32 = 10;
/// Defines the invocation age of the first branch's fade-back request.
const FADE_BACK_AGE: u32 = 44;

/// Plays the recipient branches, the stage fade and the result reveals.
///
/// Action bindings must supply the acting actor's attachment selector 6 and
/// each recipient's attachment selector 0.
#[derive(Clone)]
struct Hado {
    /// Branch geometry in recipient order, captured on each branch's age 0.
    branches: Vec<Option<Branch>>,
    /// Shared control values of every child draw, computed on age 0.
    controls: Option<Controls>,
    /// Beam rotation of the shared basis, published by the latest started branch.
    facing: Option<Quat>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Hado = Hado {
    branches: Vec::new(),
    controls: None,
    facing: None,
};

/// Stores a branch's native source and recipient points.
#[derive(Clone)]
struct Branch {
    /// Native source point, the acting enemy's attachment selector 6.
    source: IVec3,
    /// Native recipient point, the recipient's attachment selector 0.
    target: IVec3,
}

/// Stores the shared counters that each child draw sees, indexed by branch, then child age.
#[derive(Clone)]
struct Controls {
    /// Beam counter `h` per beam draw.
    beam: Vec<Vec<i32>>,
    /// Head counter `c` per head draw.
    head: Vec<Vec<i32>>,
    /// Ring counter `r` per ring draw.
    ring: Vec<Vec<i32>>,
}

/// Replays the shared counters for `recipients` branches in creation order.
fn controls(recipients: usize) -> Controls {
    let (mut h, mut c, mut r) = (8, 8, 16);
    let mut beam = vec![Vec::new(); recipients];
    let mut head = vec![Vec::new(); recipients];
    let mut ring = vec![Vec::new(); recipients];
    let last = 4 * recipients as i32 + RING_AGE as i32 + RING_TICKS;
    for frame in 0..last {
        // Beam and head children of a branch come before its ring, and earlier branches come first.
        for branch in 0..recipients {
            let age = frame - 4 * branch as i32;
            if (0..BEAM_TICKS).contains(&age) {
                beam[branch].push(h);
                if age > 6 {
                    h -= 2;
                }
                head[branch].push(c);
                if age > 2 {
                    c -= 1;
                }
            }
        }
        for (branch, draws) in ring.iter_mut().enumerate() {
            let age = frame - 4 * branch as i32 - RING_AGE as i32;
            if (0..RING_TICKS).contains(&age) {
                draws.push(r);
                if age > 14 {
                    r -= 1;
                }
            }
        }
    }
    Controls { beam, head, ring }
}

/// Returns the native source-to-recipient distance, truncated as the original's integer square root.
fn distance(branch: &Branch) -> i32 {
    // The original subtracts 16-bit words.
    let difference = (branch.target - branch.source).as_vec3();
    difference.length() as i32
}

/// Returns the beam and head rotation toward `branch`: the direction basis after native Euler X `-0x400`.
///
/// Returns `None` for a vertical or zero direction, whose basis collapses the meshes.
fn facing(branch: &Branch) -> Option<Quat> {
    direction_basis((branch.target - branch.source).as_vec3())
        .map(|basis| from_native_matrix(&basis) * euler_yxz(IVec3::new(-0x400, 0, 0)))
}

/// Builds a mesh clip of `mesh` at native `point` with per-draw samples.
fn clip(mesh: MeshAssetId, point: IVec3, samples: &Arc<[MeshSample]>) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
        mesh,
        animation: MeshAnimation::Samples(samples.clone()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the beam and head draws of branch `index` on branch age `age`.
///
/// `rotation` is the shared basis rotation of this tick; `None` collapses the
/// meshes, as the original's zero basis does. Each draw is a one-tick clip,
/// because a later branch can replace the basis on any tick.
fn beam(
    index: usize,
    branch: &Branch,
    age: i32,
    rotation: Option<Quat>,
    controls: &Controls,
) -> Vec<EffectOperation> {
    let length = distance(branch);
    let seed = length * 0x1200 / 3000;
    let linear = if rotation.is_some() {
        Mat3::IDENTITY
    } else {
        Mat3::ZERO
    };
    let rotation = rotation.unwrap_or(Quat::IDENTITY);
    let draw = |draws: &Vec<Vec<i32>>| {
        draws
            .get(index)
            .and_then(|draws| draws.get(age as usize))
            .cloned()
            .unwrap_or(0)
    };
    let width = Q12(0x2000 - 0x200 * age).to_f32();
    let beam: Arc<[MeshSample]> = Arc::new([MeshSample {
        transform: Transform {
            rotation,
            // Native Q12 axes (0x2000 - 0x200 * age, trunc(seed * age / 6), 0x2000 - 0x200 * age).
            scale: Vec3::new(width, Q12(seed * age / 6).to_f32(), width),
            ..Transform::IDENTITY
        },
        display_mix: color::control_mix(0x1000 - 0x100 * draw(&controls.beam)),
        linear,
        ..MeshSample::IDENTITY
    }]);
    // The head moves along the basis Z axis (native +Z, Bevy -Z) from the source.
    let reach = (length * age / 6) as f32 * BATTLE_SCALE;
    let forward = rotation * euler_yxz(IVec3::new(-0x400, 0, 0)).inverse() * Vec3::NEG_Z;
    let head: Arc<[MeshSample]> = Arc::new([MeshSample {
        transform: Transform {
            translation: forward * reach,
            rotation,
            // Native Q12 scale 0x2000 is 2.0.
            scale: Vec3::splat(2.0),
        },
        display_mix: color::keep(color::modulation(16 * draw(&controls.head))),
        linear,
        ..MeshSample::IDENTITY
    }]);
    vec![
        clip(BEAM, branch.source, &beam),
        clip(BEAM_INNER, branch.source, &beam),
        clip(HEAD, branch.source, &head),
        clip(HEAD_INNER, branch.source, &head),
        clip(HEAD_CORE, branch.source, &head),
    ]
}

/// Builds the ring clips, the disc and the camera focus track of a branch with recipient point `target`.
fn ring(target: IVec3, draws: &[i32]) -> Vec<EffectOperation> {
    let ground = IVec3::new(target.x, 0, target.z);
    let control = |age: i32| draws.get(age as usize).cloned().unwrap_or(0);
    let sample = |age: i32, turn: i32, scale: i32, mix: Vec4| MeshSample {
        transform: Transform {
            rotation: euler_xyz(IVec3::new(0, turn * age, 0)),
            scale: Vec3::splat(Q12(scale).to_f32()),
            ..Transform::IDENTITY
        },
        display_mix: mix,
        ..MeshSample::IDENTITY
    };
    let outer: Arc<[MeshSample]> = (0..RING_TICKS)
        .map(|age| {
            sample(
                age,
                64,
                0x1000 + 300 * age,
                color::keep(color::modulation(8 * control(age))),
            )
        })
        .collect();
    let light: Arc<[MeshSample]> = (0..RING_TICKS)
        .map(|age| {
            sample(
                age,
                64,
                0x1000 + 300 * age,
                color::control_mix(0x1000 - 0x200 * control(age)),
            )
        })
        .collect();
    let inner: Arc<[MeshSample]> = (0..RING_TICKS)
        .map(|age| {
            sample(
                age,
                -64,
                0x800 + 280 * age,
                color::keep(color::modulation(8 * control(age))),
            )
        })
        .collect();
    let disc: Arc<[MeshSample]> = (0..DISC_TICKS)
        .map(|age| MeshSample {
            transform: Transform::from_scale(Vec3::splat(Q12(1500 * age).to_f32())),
            display_mix: color::control_mix(0x100 * age),
            ..MeshSample::IDENTITY
        })
        .collect();
    // Native focus Y -8 on even ages and +8 on odd ages; Bevy Y points up.
    let focus = |native_y: f32| CameraOffset {
        eye: Vec3::ZERO,
        focus: Vec3::new(0.0, -native_y * BATTLE_SCALE, 0.0),
        turn: Quat::IDENTITY,
    };
    vec![
        clip(DOME, ground, &outer),
        clip(LIGHT, ground, &light),
        clip(DOME, ground, &inner),
        clip(DISC, IVec3::new(target.x, -300, target.z), &disc),
        EffectOperation::Camera(CameraRecipe {
            ticks: RING_TICKS as u16,
            samples: Cow::Owned(vec![focus(-8.0), focus(8.0)]),
        }),
    ]
}

/// Builds a camera-facing sprite of `bank` at native `point` without motion.
fn sprite(bank: SpriteAssetId, point: IVec3, scale: f32, color: f32) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
            assets: SpriteChoice::Fixed(bank),
            palettes: SpriteChoice::Fixed(palette(&bank)),
            scale: SpriteScale::uniform(scale),
            color: SpriteColor::gray(color),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds the two parts of a fragment that starts at native ground point `point` with native `velocity`.
///
/// The first part draws ages 0..=22 with the source-alpha bank; the second
/// draws ages 23..=29 with the additive bank.
fn fragment(point: IVec3, mut velocity: IVec3, group: usize) -> [EffectOperation; 2] {
    let mut position = point;
    let mut path = Vec::with_capacity(RING_TICKS as usize);
    for _ in 0..RING_TICKS {
        path.push(world_float(position - point));
        position += velocity;
        // Native Y points down: a fragment below the ground returns to it and reverses.
        if position.y > 0 {
            position.y = 0;
            velocity.y = -velocity.y;
        }
        velocity.y += 20;
    }
    // Native view roll +0x200 per tick; view Y reverses, so it turns negative.
    let speed = -angular_rate(0x200 as f32);
    let part = |bank: SpriteAssetId, ages: Range<usize>, color: SpriteColor| {
        let start = ages.start;
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                anchor: EffectAnchor::frame(WORLD, world_float(point) + path[start]).unshifted(),
                assets: SpriteChoice::Fixed(bank),
                palettes: SpriteChoice::Fixed(palette(&bank)),
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(group),
                    ticks: ages.len() as u16,
                },
                // Native Q12 scale 0x2000 is 2.0.
                scale: SpriteScale::uniform(2.0),
                rotation: SpriteRotation {
                    phase: SpriteAngle::Fixed {
                        angle: -(start as f32) * PI / 4.0,
                    },
                    speed,
                },
                color,
                ..SpriteRecipe::DEFAULT
            },
            count: 1,
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: Vec3::ZERO },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            integrator: ParticleIntegrator::Path(path[ages].iter().cloned().collect()),
            ..ParticleRecipe::DEFAULT
        })
    };
    [
        part(
            FRAGMENT_SOLID,
            0..SOLID_AGES,
            SpriteColor::gray(color::modulation(128)),
        ),
        // Native RGB 16 * (30 - age): 112 on age 23 to 16 on age 29.
        part(
            FRAGMENT_FADE,
            SOLID_AGES..RING_TICKS as usize,
            SpriteColor::Fade {
                from: Vec3::splat(color::modulation(112)).extend(1.0),
                to: Vec3::splat(color::modulation(16)).extend(1.0),
                start: 0,
                end: 6,
            },
        ),
    ]
}

/// Samples a fragment's native velocity: `(0, m, 0)` turned about native Z, then X.
fn velocity(context: &mut EffectContext) -> IVec3 {
    let magnitude = -250 + 2 * context.random.random_range(0..100) - 100;
    let (sin_x, cos_x) = TRIG.sin_cos(Angle(context.random.random_range(0..800) - 400));
    let (sin_z, cos_z) = TRIG.sin_cos(Angle(context.random.random_range(0..800) - 400));
    // Rz maps (0, m, 0) to (-sin_z * m, cos_z * m, 0); Rx then turns Y into Z.
    let y = cos_z.mul(magnitude);
    IVec3::new((-sin_z).mul(magnitude), cos_x.mul(y), sin_x.mul(y))
}

impl EffectBehavior for Hado {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            self.branches = vec![None; context.recipients];
            self.controls = Some(controls(context.recipients));
            context.branch(None, 0).start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp::q16(
                            0xc00,
                            FADE_TICKS,
                            FADE_BACK_AGE,
                            FADE_TICKS,
                            RampTop::Reached,
                        )
                        .weights(FADE_BACK_AGE + FADE_TICKS + 1),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        let controls = self
            .controls
            .clone()
            .context("hado requires the controls of age 0")?;
        let ages = context.recipient_ages(&SPACING)?;
        // Branches that start on this tick publish their basis before any beam draws.
        for (recipient, age) in &ages {
            if *age != 0 {
                continue;
            }
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(6).cloned().flatten())
                .context("hado requires the acting actor's attachment selector 6")?;
            let target = context
                .recipient_points
                .get(*recipient)
                .and_then(|point| point.as_ref())
                .and_then(|point| point.attachments.first().cloned().flatten())
                .context("hado requires the recipient's attachment selector 0")?;
            let branch = Branch {
                source: native(source),
                target: native(target),
            };
            self.facing = facing(&branch);
            if let Some(slot) = self.branches.get_mut(*recipient) {
                *slot = Some(branch);
            }
        }
        for (recipient, age) in ages {
            let Some(branch) = self.branches.get(recipient).cloned().flatten() else {
                continue;
            };
            let mut operations = Vec::new();
            if age == 0 {
                operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(WORLD),
                    origin: EffectAnchor::INVOCATION,
                    // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                    axes: Vec3::ZERO,
                    heading: FrameHeading::Direction(Vec3::Z),
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }));
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0xfa,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )));
            }
            if age < BEAM_TICKS as u32 {
                operations.extend(beam(recipient, &branch, age as i32, self.facing, &controls));
            }
            if (7..14).contains(&age) {
                for _ in 0..2 {
                    let offset = IVec3::new(
                        context.random.random_range(-600..600),
                        context.random.random_range(-600..600),
                        context.random.random_range(-600..600),
                    );
                    // Native Q12 scale 0x2000 is 2.0; RGB 128 keeps the colors.
                    operations.push(sprite(
                        BURST,
                        branch.target + offset,
                        2.0,
                        color::modulation(128),
                    ));
                }
            }
            if age == RING_AGE {
                let draws = controls.ring.get(recipient).cloned().unwrap_or_default();
                operations.extend(ring(branch.target, &draws));
                let ground = IVec3::new(branch.target.x, 0, branch.target.z);
                for _ in 0..20 {
                    let velocity = velocity(context);
                    let group = context.random.random_range(0..7);
                    operations.extend(fragment(ground, velocity, group));
                }
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x176,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )));
            }
            // The ring births sparks on its ages 0..=21; they draw from the following tick.
            if (RING_AGE + 1..RING_AGE + 23).contains(&age) {
                let radius = 80 * (age - RING_AGE - 1) as i32;
                for _ in 0..6 {
                    let (sin, cos) = TRIG.sin_cos(Angle(context.random.random_range(0..4096)));
                    let point = IVec3::new(
                        branch.target.x + (cos.mul(radius)),
                        -150,
                        branch.target.z + (sin.mul(radius)),
                    );
                    // Native Q12 scale 0x2800 is 2.5 at RGB 64. The sparks run
                    // in the actor callback pool and do not hold the action.
                    operations.push(EffectOperation::detached(sprite(
                        SPARK,
                        point,
                        2.5,
                        color::modulation(64),
                    )));
                }
            }
            if age == 35 {
                operations.push(EffectOperation::RevealRecipient);
            }
            let mut effect = context.branch(Some(recipient), 0);
            effect.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
