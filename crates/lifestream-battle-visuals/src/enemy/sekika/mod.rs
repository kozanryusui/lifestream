//! Defines SEKIKA, a petrifying ray from the acting enemy that wraps each recipient in a breaking stone shell.
//!
//! Stone Stare, Stone Strike and Petrif-Eye play [`SEKIKA`](crate::enemy::sekika::SEKIKA) (enemy
//! effect `0x57`). [`Sekika`] darkens the arena and runs a branch for each result recipient,
//! starting four ticks apart. The invocation owns the ray brightness that every ray mesh reads and
//! changes.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x62` at the source and darkens the arena to black over 10 ticks. |
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x62` at the source and starts four ray workers. |
//! | 0..=31 | Each worker draws a swinging `SARCHI` ray mesh; the two even workers start a `HIT11` spark at the ray's tip. |
//! | 8..=39 | Each spark continues as a `BAKU11` burst at the same point after its eight `HIT11` frames. |
//! | 45 | Starts the `HIKARI` flash mesh at the recipient and plays sound `0x188`. |
//! | 45..=56 | Starts a drifting `HIKARI1..3` light near the recipient. |
//! | 55 | Starts the stone shell and the rising `JO_A` plume at the recipient and plays sound `0x13c`. |
//! | 55..=84 | Draws `KO1..KO8` growing around the recipient: `KO(1 + min(age >> 1, 7))` at shell age `age`. |
//! | 85 | Breaks the `KO8` shell into 80 bouncing faces, throws 24 `JO_A` sparks, reveals the result and plays sound `0x189`. |
//! | 100 | Ends the branch and lightens the arena over 10 ticks. |
//!
//! # Ray workers
//!
//! Worker `v` in `0..4` saves the source point (attacker selector 9), the
//! source-to-recipient direction basis `O` and the 3D distance `D`. At worker
//! age `a` the sign is `s = -1` for `v < 2`, else `+1`, and the native Euler
//! angles are `ex = trunc(sin(a * 256) / 40) * s` and
//! `ey = (sin(a * 128) >> 5) * s`. The mesh rotation is `O * E(ex - 0x400,
//! ey, 0)` at Q12 scale `(0x3000, trunc(D * 0x1500 / 0xaf0), 0x3000)`. Even
//! workers draw `SARCHI1`, odd workers `SARCHI`. The tip is the source point
//! plus `O * E(ex, ey, 0) * (0, 0, D)`.
//!
//! The rays draw additively with a black tint. The ray brightness `b` starts at
//! zero when the effect starts. Each worker draws with fade control
//! `0x1000 - b * 32` (even) or `0x1000 - b * 24` (odd), which keeps
//! `255 - (control >> 4)` of 255 of the colors. After its draw, a worker adds
//! one to `b` on ages 0..=7 and subtracts one on ages 25..=31. Workers run in
//! start order, so later workers see the changes of earlier ones in the same
//! tick, and the rays of concurrent branches share `b`.
//!
//! # Recipient parts
//!
//! - Ray sparks: Q12 scale `0x2400`, gray 96 of 128.
//! - Flash: the `HIKARI` mesh in camera axes at the recipient point of branch
//!   age 45, native Euler `(-0x400, 0, 0)`, uniform Q12 scale `0x800 + 600 * a`
//!   and fade control `256 * a` for `a = 0..=14`.
//! - Lights: the recipient point plus native offsets in `[-600, 599]` per axis,
//!   Q12 scale `0x1800`, moving `60` native units per tick in a random direction
//!   `Ry(random) * (cos t, sin t, 0)`.
//! - Plume: from the recipient point of branch age 55 lifted by native `0x578`,
//!   each plume tick `p = 0..=14` lifts the point by 190 and starts three
//!   `JO_A` sprites at Q12 scale `0x2000` on a native X/Z circle of radius
//!   `(sin(p * 128) * 800 + 400) >> 12` at random angles. Each sprite rises
//!   50 native units and turns by `0x100` per tick.
//! - Shell: `KO1..KO8` and the `KO8` faces draw at uniform Q12 scale `0x2800`
//!   at the recipient point of branch age 55 without blending.
//! - Faces: each face draws at its centroid plus its record of a displacement
//!   bank that the effect start sets to zero with native velocity
//!   `(cos t * r >> 12, -100 - n, sin t * r >> 12)` for `r` in `0..=179` and
//!   `n` in `0..=99`. After each draw of a shell the displacement adds the
//!   velocity, Y velocity gains 20 and a positive Y displacement clamps to zero
//!   and reverses the Y velocity. All shells of a cast read and advance the
//!   same bank, in recipient order, so later shells start from moved faces and
//!   concurrent shells move them faster. Every face turns about native
//!   X by `0x100 * a` about its centroid and draws with gray `368 - 8 * age`
//!   of 128 (128 at shell age 30, 16 at shell age 44).
//! - Shell sparks: 24 `JO_A` sprites at Q12 scale `0x3000` with native
//!   velocity `(cos t * n >> 12, -m, sin t * n >> 12)` for `n, m` in
//!   `0..=399`; Y velocity gains 20 per tick.
//!
//! # Packed color
//!
//! The `KO` mesh control `128` keeps all source colors, so the
//! [packed color](crate#packed-color) has no effect on them.

mod data;

use crate::native::{native_vec, world_vec};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, LmdGeometry, LmdSource, MeshSource, SpriteFrames, SpriteSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FragmentFace,
        FragmentFade, FragmentPath, FragmentPose, FragmentRecipe, FragmentSnapshot, FragmentSource,
        FragmentSources, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId,
        MeshMotion, MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor,
        SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use crate::direction_basis;

use anyhow::{anyhow, bail, ensure, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, sync::Arc};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares a SEKIKA mesh with the native descriptor multiplier 25.
///
/// `blend` is the descriptor's blend, additive or opaque.
const fn mesh(asset: usize, descriptor: &'static str, blend: MeshBlend) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, blend)
    })
}

/// Declares a sprite table of `groups` groups on `texture` with palette row `palette`.
const fn sprite(
    asset: &SpriteAssetId,
    table: &'static str,
    texture: &'static str,
    groups: usize,
    palette: u8,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset.0,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range {
                start: 0,
                end: groups,
            },
            EffectBlend::Additive,
        )
    })
}

/// Declares SEKIKA's meshes, shell table, sprite banks and its dispatch entry.
pub(crate) static SEKIKA: EffectScript = EffectScript {
    name: "sekika",
    assets: &[
        mesh(
            0,
            "ff7/data/battle/special/sekika/sarchi.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        mesh(
            1,
            "ff7/data/battle/special/sekika/sarchi1.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        mesh(
            2,
            "ff7/data/battle/special/sekika/hikari.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        // Descriptor flags 0x00b4 draw the mesh opaque.
        mesh(
            3,
            "ff7/data/battle/special/sekika/ko1.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        mesh(
            4,
            "ff7/data/battle/special/sekika/ko2.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        mesh(
            5,
            "ff7/data/battle/special/sekika/ko3.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        mesh(
            6,
            "ff7/data/battle/special/sekika/ko4.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        mesh(
            7,
            "ff7/data/battle/special/sekika/ko5.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        mesh(
            8,
            "ff7/data/battle/special/sekika/ko6.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        mesh(
            9,
            "ff7/data/battle/special/sekika/ko7.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        mesh(
            10,
            "ff7/data/battle/special/sekika/ko8.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        // The breaking shell draws opaque packets on the single-palette `ISI1` image.
        EffectAsset::Lmd(LmdSource {
            asset: SHELL,
            mesh: LmdGeometry::Table(&data::KO8),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/special/sekika/isi1.tex"),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        // Single-palette textures use row 0; `HIKARI1.TIM` holds packed rows 483..=485.
        sprite(
            &HIT,
            "ff7/data/battle/special/sekika/hit11.s",
            HIT_TEXTURE,
            8,
            0,
        ),
        sprite(
            &BURST,
            "ff7/data/battle/special/sekika/baku11.s",
            BURST_TEXTURE,
            12,
            0,
        ),
        sprite(
            &LIGHTS[0],
            "ff7/data/battle/special/sekika/hikari1.s",
            LIGHT_TEXTURE,
            6,
            0,
        ),
        sprite(
            &LIGHTS[1],
            "ff7/data/battle/special/sekika/hikari2.s",
            LIGHT_TEXTURE,
            6,
            1,
        ),
        sprite(
            &LIGHTS[2],
            "ff7/data/battle/special/sekika/hikari3.s",
            LIGHT_TEXTURE,
            6,
            2,
        ),
        // Packed palette rows 486 give row 6 of the stage page `seffect1`.
        sprite(
            &PLUME,
            "ff7/data/battle/special/sekika/jo_a.s",
            "ff7/data/battle/seffect1.tex",
            8,
            6,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Defines the VFS path of the `HIT11` texture.
const HIT_TEXTURE: &str = "ff7/data/battle/special/sekika/hit1.tex";
/// Defines the VFS path of the `BAKU11` texture.
const BURST_TEXTURE: &str = "ff7/data/battle/special/sekika/baku1.tex";
/// Defines the VFS path of the `HIKARI1..3` texture.
const LIGHT_TEXTURE: &str = "ff7/data/battle/special/sekika/hikari1.tex";

/// Selects the `SARCHI` ray mesh of odd workers.
const RAY_ODD: MeshAssetId = MeshAssetId(0);
/// Selects the `SARCHI1` ray mesh of even workers.
const RAY_EVEN: MeshAssetId = MeshAssetId(1);
/// Selects the `HIKARI` flash mesh.
const FLASH: MeshAssetId = MeshAssetId(2);
/// Selects the first `KO` shell mesh; `KO1..KO8` follow in order.
const SHELL_STAGES: usize = 3;
/// Selects the breaking `KO8` shell table.
const SHELL: MeshAssetId = MeshAssetId(11);

/// Selects the `HIT11` ray spark bank.
const HIT: SpriteAssetId = SpriteAssetId(0);
/// Selects the `BAKU11` ray burst bank.
const BURST: SpriteAssetId = SpriteAssetId(1);
/// Selects the `HIKARI1..3` light banks.
const LIGHTS: [SpriteAssetId; 3] = [SpriteAssetId(2), SpriteAssetId(3), SpriteAssetId(4)];
/// Selects the `JO_A` plume and shell spark bank.
const PLUME: SpriteAssetId = SpriteAssetId(5);
/// Defines the `JO_A` palette row.
const PLUME_PALETTE: u8 = 6;

/// Identifies the branch frame at the source point with world axes.
const SOURCE: usize = 0;
/// Identifies the saved recipient point of branch age 45.
const FLASH_POINT: usize = 0;
/// Identifies the saved recipient point of branch age 55.
const SHELL_POINT: usize = 1;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 100;
/// Defines the number of ray worker ages.
const RAY_TICKS: u32 = 32;
/// Defines the number of `HIT11` groups before the burst follows.
const HIT_GROUPS: u32 = 8;
/// Defines the stage fade duration in ticks.
const FADE_TICKS: i64 = 10;
/// Defines the number of shell break ticks.
const BREAK_TICKS: u16 = 15;
/// Defines the number of shell faces, one displacement record each.
const FACES: usize = 80;

/// Holds a ray worker of a recipient branch.
#[derive(Clone)]
struct Ray {
    /// Branch recipient index.
    recipient: usize,
    /// Invocation age of the worker's first draw.
    birth: u32,
    /// Worker variant in `0..4`.
    variant: u32,
    /// Native source-to-recipient direction basis.
    basis: Mat3,
    /// Native 3D source-to-recipient distance.
    distance: i32,
}

/// Holds a `BAKU11` burst that follows a ray spark.
#[derive(Clone)]
struct PendingBurst {
    /// Branch recipient index.
    recipient: usize,
    /// Invocation age at which the burst starts.
    age: u32,
    /// Bevy offset from the branch source frame.
    offset: Vec3,
}

/// Plays the ray workers, recipient parts, shared ray brightness and arena darkening.
#[derive(Clone)]
struct Sekika {
    /// Ray brightness `b` shared by every ray worker.
    brightness: i32,
    /// Ray workers in start order.
    rays: Vec<Ray>,
    /// Bursts waiting for their spark to end.
    bursts: Vec<PendingBurst>,
    /// Native face displacements of each recipient's breaking shell, from [`break_banks`].
    banks: Vec<Arc<[Vec3]>>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Sekika = Sekika {
    brightness: 0,
    rays: Vec::new(),
    bursts: Vec::new(),
    banks: Vec::new(),
};

/// Returns the arena darkening weight for each tick from age 0.
///
/// The stage fade is a Q16 accumulator. Age 0 starts a rise to `0x1000` over
/// 10 ticks; branch `n` starts a fall to zero over 10 ticks at age
/// `100 + 4 * n`. Each start computes its per-tick step from the current
/// value. A stage fade `f` weighs `min(f >> 4, 255) / 255`.
fn stage_fade(recipients: usize) -> Vec<f32> {
    let last = BRANCH_TICKS as i64 + 4 * (recipients.max(1) as i64 - 1);
    let mut fade: i64 = 0;
    let mut step: i64 = 0x1000_0000 / FADE_TICKS;
    let mut remaining = FADE_TICKS;
    (0..=last + FADE_TICKS)
        .map(|age| {
            if age >= BRANCH_TICKS as i64 && (age - BRANCH_TICKS as i64) % 4 == 0 && age <= last {
                step = -fade / FADE_TICKS;
                remaining = FADE_TICKS;
            }
            // The Q16 accumulator stays in 0..=0x1000_0000, so its Q12 word fits i32.
            let weight = color::stage_weight((fade >> 16) as i32);
            if remaining > 0 {
                fade += step;
                remaining -= 1;
            }
            weight
        })
        .collect()
}

impl Ray {
    /// Returns the native Euler angles `(ex, ey)` of worker age `age`.
    fn swing(&self, age: u32) -> (i32, i32) {
        let sign = if self.variant < 2 { -1 } else { 1 };
        let age = age as i32;
        (
            (TRIG.sin(Angle(age * 256)).0 / 40) * sign,
            (TRIG.sin(Angle(age * 128)).0 >> 5) * sign,
        )
    }

    /// Returns the ray mesh of worker age `age` with fade control from brightness `brightness`.
    fn mesh(&self, age: u32, brightness: i32) -> EffectOperation {
        let (ex, ey) = self.swing(age);
        let even = self.variant.is_multiple_of(2);
        let control = 0x1000 - brightness * if even { 32 } else { 24 };
        // The longitudinal Q12 scale is trunc(D * 0x1500 / 0xaf0), saved as a signed 16-bit word.
        let length = ((self.distance * 0x1500) / 0xaf0) as i16;
        let sample = MeshSample {
            transform: Transform {
                rotation: from_native_matrix(&self.basis)
                    * euler_yxz(IVec3::new(ex - 0x400, ey, 0)),
                scale: Vec3::new(3.0, Q12(i32::from(length)).to_f32(), 3.0),
                ..Transform::IDENTITY
            },
            display_mix: color::keep(color::inverse_level(control)),
            ..MeshSample::IDENTITY
        };
        EffectOperation::Mesh(MeshRecipe {
            anchor: EffectAnchor::frame(SOURCE, Vec3::ZERO).unshifted(),
            mesh: if even { RAY_EVEN } else { RAY_ODD },
            animation: MeshAnimation::Samples(Arc::from([sample])),
            ..MeshRecipe::DEFAULT
        })
    }

    /// Returns the Bevy offset of the ray tip from the source point at worker age `age`.
    fn tip(&self, age: u32) -> Vec3 {
        let (ex, ey) = self.swing(age);
        let rotation = from_native_matrix(&self.basis) * euler_yxz(IVec3::new(ex, ey, 0));
        rotation * world_vec(Vec3::new(0.0, 0.0, self.distance as f32))
    }
}

/// Builds a stationary ray sprite of `bank` at Bevy offset `offset` from the source frame.
///
/// The sprite plays its bank once at Q12 scale `0x2400` and gray 96 of 128.
fn ray_sprite(bank: SpriteAssetId, offset: Vec3) -> EffectOperation {
    EffectOperation::Sprite(SpriteRecipe {
        anchor: EffectAnchor::frame(SOURCE, offset).unshifted(),
        assets: SpriteChoice::Fixed(bank),
        scale: SpriteScale::uniform(2.25),
        color: SpriteColor::gray(color::modulation(96)),
        ..SpriteRecipe::DEFAULT
    })
}

/// Builds a sprite of `bank` at `anchor` that follows the native offsets `path`, one per tick from birth.
///
/// `scale` is the Q12 scale over `0x1000`; the path must cover the bank's groups.
fn path_sprite(
    anchor: EffectAnchor,
    bank: SpriteAssetId,
    palette: u8,
    scale: f32,
    path: Vec<Vec3>,
) -> EffectOperation {
    // The path integrator moves by path[n] - path[0], so the birth offset places the first point.
    let start = path
        .first()
        .map(|point| world_vec(*point))
        .unwrap_or(Vec3::ZERO);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: anchor.unshifted(),
            assets: SpriteChoice::Fixed(bank),
            palettes: SpriteChoice::Fixed(palette),
            scale: SpriteScale::uniform(scale),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: start },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into_iter().map(world_vec).collect()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds the `HIKARI` flash mesh in camera axes at the saved branch age 45 recipient point.
fn flash() -> EffectOperation {
    let samples = (0..15)
        .map(|age: i32| MeshSample {
            transform: Transform {
                // Native camera axes convert to Bevy camera axes as (x, -y, -z).
                rotation: euler_yxz(IVec3::new(-0x400, 0, 0)),
                scale: Vec3::splat(Q12(0x800 + 600 * age).to_f32()),
                ..Transform::IDENTITY
            },
            display_mix: color::keep(color::inverse_level(256 * age)),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::saved(FLASH_POINT).unshifted(),
        mesh: FLASH,
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a drifting `HIKARI1..3` light near the recipient's current point.
fn light(context: &mut EffectContext) -> EffectOperation {
    let offset = Vec3::new(
        context.random.random_range(-600..600) as f32,
        context.random.random_range(-600..600) as f32,
        context.random.random_range(-600..600) as f32,
    );
    let variant = context.random.random_range(0..3_u8);
    let bank = match variant {
        0 => LIGHTS[0],
        1 => LIGHTS[1],
        _ => LIGHTS[2],
    };
    let turn = context.random.random_range(0..4096);
    let yaw = context.random.random_range(0..4096);
    // The planar step (cos t * 60 >> 12, sin t * 60 >> 12, 0) turns about native Y.
    let step = Vec3::new(
        TRIG.cos(Angle(turn)).mul(60) as f32,
        TRIG.sin(Angle(turn)).mul(60) as f32,
        0.0,
    );
    let step = Quat::from_rotation_y(Angle(yaw).radians()) * step;
    let path = (0..6).map(|draw| offset + step * draw as f32).collect();
    path_sprite(
        EffectAnchor::recipient(PointSelection::Attachment(0)),
        bank,
        variant,
        1.5,
        path,
    )
}

/// Builds the three `JO_A` plume sprites of plume tick `tick` in `0..15`.
fn plume(context: &mut EffectContext, tick: i32) -> Vec<EffectOperation> {
    // The owner starts 0x578 above the point and lifts by 190 before each birth.
    let height = -0x578 + 190 * (tick + 1);
    let radius = Q12(TRIG.sin(Angle(tick * 128)).0 * 800 + 400).floor();
    (0..3)
        .map(|_| {
            let start = context.random.random_range(0..4096);
            let path = (0..8)
                .map(|draw: i32| {
                    let angle = start + 256 * draw;
                    Vec3::new(
                        TRIG.cos(Angle(angle)).mul(radius) as f32,
                        (height - 50 * draw) as f32,
                        TRIG.sin(Angle(angle)).mul(radius) as f32,
                    )
                })
                .collect();
            path_sprite(
                EffectAnchor::saved(SHELL_POINT),
                PLUME,
                PLUME_PALETTE,
                2.0,
                path,
            )
        })
        .collect()
}

/// Builds a `JO_A` spark thrown from the breaking shell.
fn shell_spark(context: &mut EffectContext) -> EffectOperation {
    let angle = context.random.random_range(0..4096);
    let speed = context.random.random_range(0..400);
    let mut velocity = IVec3::new(
        TRIG.cos(Angle(angle)).mul(speed),
        -context.random.random_range(0..400),
        TRIG.sin(Angle(angle)).mul(speed),
    );
    let mut position = IVec3::ZERO;
    let mut path = Vec::with_capacity(8);
    for _ in 0..8 {
        path.push(position.as_vec3());
        position += velocity;
        velocity.y += 20;
    }
    path_sprite(
        EffectAnchor::saved(SHELL_POINT),
        PLUME,
        PLUME_PALETTE,
        3.0,
        path,
    )
}

/// Builds the static `KO` mesh of shell age `age` in `0..30`.
fn shell_stage(age: u32) -> EffectOperation {
    let index = (age >> 1).min(7) as usize;
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::saved(SHELL_POINT).unshifted(),
        mesh: MeshAssetId(SHELL_STAGES + index),
        // Native Q12 scale 0x2800 is 2.5.
        animation: MeshAnimation::Samples(Arc::from([MeshSample::scaled(2.5)])),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the breaking `KO8` shell at the saved branch age 55 recipient point.
///
/// `bank` holds the shell's face displacements for each break age, as
/// [`break_banks`] computes them.
fn shell_break(bank: Arc<[Vec3]>) -> EffectOperation {
    let mut split = FragmentRecipe::new(SHELL.0, BREAK_TICKS);
    split.snapshot = FragmentSnapshot::Geometry {
        anchor: EffectAnchor::saved(SHELL_POINT).unshifted(),
        offset: Vec3::ZERO,
        shape: 0.0,
    };
    // Native Q12 scale 0x2800 is 2.5.
    split.scale = 2.5;
    split.motion.path = Some(&BREAKUP);
    split.sources = Some(FragmentSources::Values(bank));
    split.release.mode = FragmentFade::Constant;
    EffectOperation::Fragments(split)
}

/// Returns the face displacements that each recipient's breaking shell draws.
///
/// The effect owns a bank of [`FACES`] displacement and velocity records that
/// every breaking shell reads and advances. Shell `k` breaks at invocation age
/// `85 + 4 * k`. On each tick the active shells run in recipient order: a shell
/// draws the current displacements, then adds the velocities, adds 20 to each
/// Y velocity and bounces a positive Y displacement back to zero. Later shells
/// therefore start from moved faces, and concurrent shells move the faces
/// faster. Entry `k` lists shell `k`'s native displacements, break age major.
fn break_banks(velocities: &[IVec3], shells: usize) -> Vec<Arc<[Vec3]>> {
    let ticks = u32::from(BREAK_TICKS);
    let mut displacements = vec![IVec3::ZERO; velocities.len()];
    let mut velocities = velocities.to_vec();
    let mut banks: Vec<Vec<Vec3>> = vec![Vec::new(); shells];
    let last = shells as u32 * 4 + ticks;
    for tick in 0..last {
        for (shell, bank) in banks.iter_mut().enumerate() {
            let birth = shell as u32 * 4;
            if !(birth..birth + ticks).contains(&tick) {
                continue;
            }
            bank.extend(displacements.iter().map(|value| value.as_vec3()));
            for (displacement, velocity) in displacements.iter_mut().zip(velocities.iter_mut()) {
                *displacement += *velocity;
                velocity.y += 20;
                if displacement.y > 0 {
                    displacement.y = 0;
                    velocity.y = -velocity.y;
                }
            }
        }
    }
    banks.into_iter().map(Arc::from).collect()
}

/// Rolls the native velocity of each bank record.
///
/// X/Z velocity is `(cos t * r >> 12, sin t * r >> 12)` for `r` in `0..=179`
/// and `t` in `0..4096`; Y velocity is `-100 - n` for `n` in `0..=99`.
fn bank_velocities(context: &mut EffectContext) -> Vec<IVec3> {
    (0..FACES)
        .map(|_| {
            let radius = context.random.random_range(0..180);
            let angle = context.random.random_range(0..4096);
            IVec3::new(
                TRIG.cos(Angle(angle)).mul(radius),
                -100 - context.random.random_range(0..100),
                TRIG.sin(Angle(angle)).mul(radius),
            )
        })
        .collect()
}

/// Moves the shell faces by the displacements of the shared bank.
#[derive(Debug)]
struct Breakup;

/// Supplies the shell breakup path.
static BREAKUP: Breakup = Breakup;

impl FragmentPath for Breakup {
    fn poses(
        &self,
        _faces: &[FragmentFace],
        _random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        bail!("SEKIKA breakup requires the displacement bank")
    }

    fn poses_from(
        &self,
        faces: &[FragmentFace],
        sources: &[FragmentSource],
        _random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        ensure!(faces.len() == FACES, "SEKIKA breakup expects the KO8 faces");
        ensure!(
            sources.len() == FACES * usize::from(BREAK_TICKS),
            "SEKIKA breakup expects a displacement for each face and break age"
        );
        let mut poses = (0..FACES)
            .map(|_| Vec::with_capacity(usize::from(BREAK_TICKS)))
            .collect::<Vec<_>>();
        for (age, displacements) in sources.chunks(FACES).enumerate() {
            for (face, displacement) in poses.iter_mut().zip(displacements) {
                face.push(FragmentPose {
                    translation: world_vec(displacement.position),
                    // Native X turns keep their sign in Bevy axes, because (x, -y, -z) is a half turn about X.
                    rotation: Quat::from_rotation_x((0x100 * age) as f32 * Angle::RADIANS_PER_UNIT),
                    scale: Vec3::ONE,
                    // Packet gray 128 - 8 * age modulates the texture colors.
                    darkness: 1.0 - color::modulation(128 - 8 * age as i32),
                    texture_offset: Vec2::ZERO,
                });
            }
        }
        Ok(poses)
    }

    fn colors(&self, faces: &[FragmentFace]) -> Result<Option<Vec<Vec3>>> {
        // The request gray replaces the face colors; the path darkness applies it.
        Ok(Some(vec![Vec3::ONE; faces.len()]))
    }
}

impl EffectBehavior for Sekika {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let now = context.age;
        if now == 0 {
            let samples = stage_fade(context.recipients);
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x62,
                EffectAnchor::source(PointSelection::Attachment(9)),
            )))?;
            root.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            })?;
            let velocities = bank_velocities(context);
            self.banks = break_banks(&velocities, context.recipients);
        }
        let mut operations: Vec<(usize, EffectOperation)> = Vec::new();
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                operations.push((
                    recipient,
                    EffectOperation::CaptureFrame(FrameRecipe {
                        slot: FrameSlot(SOURCE),
                        origin: EffectAnchor::source(PointSelection::Attachment(9)).unshifted(),
                        axes: Vec3::ONE,
                        heading: FrameHeading::Direction(Vec3::Z),
                        offset: Vec3::ZERO,
                        reach: None,
                        floor: false,
                    }),
                ));
                operations.push((
                    recipient,
                    EffectOperation::sound(SoundRecipe::at(
                        0x62,
                        EffectAnchor::source(PointSelection::Attachment(9)),
                    )),
                ));
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(9).cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some((source, target)) = source.zip(target) {
                    // The native difference truncates to integers.
                    let difference = native_vec(target - source).trunc();
                    let distance = difference.length() as i32;
                    // A vertical or zero direction collapses the rays, as the original's zero basis does.
                    let basis = direction_basis(difference).unwrap_or(Mat3::ZERO);
                    for variant in 0..4 {
                        self.rays.push(Ray {
                            recipient,
                            birth: now,
                            variant,
                            basis,
                            distance,
                        });
                    }
                }
            }
            if age == 45 {
                operations.push((
                    recipient,
                    EffectOperation::CaptureAnchor {
                        slot: AnchorSlot(FLASH_POINT),
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    },
                ));
                operations.push((recipient, flash()));
                operations.push((
                    recipient,
                    EffectOperation::sound(SoundRecipe::at(
                        0x188,
                        EffectAnchor::recipient(PointSelection::Attachment(0)),
                    )),
                ));
            }
            if (45..57).contains(&age) {
                operations.push((recipient, light(context)));
            }
            if age == 55 {
                operations.push((
                    recipient,
                    EffectOperation::CaptureAnchor {
                        slot: AnchorSlot(SHELL_POINT),
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    },
                ));
                operations.push((
                    recipient,
                    EffectOperation::sound(SoundRecipe::at(
                        0x13c,
                        EffectAnchor::recipient(PointSelection::Attachment(0)),
                    )),
                ));
            }
            if (55..70).contains(&age) {
                for operation in plume(context, age as i32 - 55) {
                    operations.push((recipient, operation));
                }
            }
            if (55..85).contains(&age) {
                operations.push((recipient, shell_stage(age - 55)));
            }
            if age == 85 {
                let bank = self.banks.get(recipient).cloned().ok_or_else(|| {
                    anyhow!("SEKIKA has no displacement bank for recipient {recipient}")
                })?;
                operations.push((recipient, shell_break(bank)));
                for _ in 0..24 {
                    operations.push((recipient, shell_spark(context)));
                }
                operations.push((recipient, EffectOperation::RevealRecipient));
                operations.push((
                    recipient,
                    EffectOperation::sound(SoundRecipe::at(
                        0x189,
                        EffectAnchor::recipient(PointSelection::Attachment(0)),
                    )),
                ));
            }
        }
        // Ray workers draw in start order and change the shared brightness after each draw.
        for ray in &self.rays {
            let Some(age) = now.checked_sub(ray.birth).filter(|age| *age < RAY_TICKS) else {
                continue;
            };
            operations.push((ray.recipient, ray.mesh(age, self.brightness)));
            if ray.variant % 2 == 0 {
                let offset = ray.tip(age);
                operations.push((ray.recipient, ray_sprite(HIT, offset)));
                self.bursts.push(PendingBurst {
                    recipient: ray.recipient,
                    age: now + HIT_GROUPS,
                    offset,
                });
            }
            if age < 8 {
                self.brightness += 1;
            }
            if age > 24 {
                self.brightness -= 1;
            }
        }
        for burst in self.bursts.iter().filter(|burst| burst.age == now) {
            operations.push((burst.recipient, ray_sprite(BURST, burst.offset)));
        }
        self.bursts.retain(|burst| burst.age > now);
        self.rays
            .retain(|ray| now.saturating_sub(ray.birth) + 1 < RAY_TICKS);
        for (recipient, operation) in operations {
            context.branch(Some(recipient), 0).start(operation)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)? && self.bursts.is_empty(),
        ))
    }
}
