//! Defines SAZAN, a ring of rising stars and spinning columns over the recipients.
//!
//! Effect `0x1d` (Flame Dance, Southern Cross) plays it. [`Sazan`] runs one
//! timeline for every recipient. The parts orbit the recipients' center: a
//! part starts at native Y `-4000` with a random radius `random % 4000` and a
//! random angle `random & 0xfff` and sits at the native offset
//! `(sin(angle) * radius >> 12, y, cos(angle) * radius >> 12)` from
//! the center on the ground. After each draw its Y rises by `0x85` and its
//! angle turns by `+0x40` (index 0) or `-0x40` (index 1).
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x123` at the acting enemy; the stage fades toward black (stage color zero) to Q12 `0x1000` over 20 ticks. |
//! | 0..=29 | Starts two `HOSI` stars, with indices 0 and 1. |
//! | 16, 18, ..., 28 | Starts a `SAZAN` column with a random index. |
//! | 22..=60 | Starts a `JO_C01` spark within native `[-500, 499]` of each recipient point. |
//! | 70 | Reveals every result and plays sound `0xfa` at the center. |
//! | 70, 73 | Starts a `BAKU1` burst within native `[-700, 699]` and a random `ELEHIT1..4` hit within native `[-300, 299]` of each recipient point. |
//! | 80 | The stage fade returns to zero over 20 ticks; the root returns. |
//!
//! The recipient sprites start a tick after the original spawns them,
//! because the original runs their pool before the timeline's own update.
//! They play their table groups once: `JO_C01` at Q12 scale `0x1000`, the
//! others at `0x2000`.
//!
//! # Parts
//!
//! - A star draws 30 ticks. It holds its `HOSI` group at Q12 scale
//!   `0x1000 + (sin(a * 0x300) * 0x800 >> 12)` and gray 128 through age
//!   22, then `(30 - a) * 16`.
//! - A column draws `SAZAN` 30 ticks at native Euler `(a << 8, a << 9, 0)`
//!   and Q12 scale `0x1000`.
//! - On the tick of its last draw, a column starts a burst at its last drawn
//!   point: `DOMU1` and `SOTO1` draw 20 ticks at native Euler
//!   `(0, a << 8, 0)` and Q12 scale `0x1000 + 0x200 * a`, mixed toward black
//!   with control `128 - 6a`.

use crate::native::world;
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator, ParticleRecipe,
        PointSelection, RadialSample, SoundRecipe, SpriteAngle, SpriteAssetId, SpriteChoice,
        SpriteColor, SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale, SpriteTrack,
        TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_fixed::{Angle, Q12};

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, sync::Arc};

const REVEAL_SOUND: u16 = 0xfa;

/// Declares the SAZAN stars, columns, bursts and recipient sprites.
pub(crate) static SAZAN: EffectScript = EffectScript {
    name: "sazan",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&SAZAN_START),
};

/// Supplies the state cloned at each invocation.
static SAZAN_START: Sazan = Sazan { bursts: Vec::new() };

/// Lists the meshes with native geometry multiplier 25, and the sprite banks.
///
/// The column's descriptor flags `0xb4` keep its file materials; the shell and
/// dome flags `0xb1` select additive blending.
///
/// Palette rows are each table's packed palette `>> 6` minus the palette
/// origin 480. `JO_C01` has no texture of its own and draws from the
/// `seffect3` page.
static ASSETS: [EffectAsset; 10] = [
    mesh(
        COLUMN.0,
        "ff7/data/battle/sazan.rsd",
        MeshBlend::Fixed(EffectBlend::Opaque),
    ),
    mesh(
        SOTO.0,
        "ff7/data/battle/special/sazan/soto1.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    ),
    mesh(
        DOME.0,
        "ff7/data/battle/special/sazan/domu1.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    ),
    sprite(
        STAR,
        5,
        "ff7/data/battle/special/sazan/hosi.s",
        "ff7/data/battle/southe03.tex",
        1,
    ),
    sprite(
        SPARK,
        24,
        "ff7/data/battle/special/sazan/jo_c01.s",
        "ff7/data/battle/seffect3.tex",
        8,
    ),
    sprite(
        SpriteAssetId(5),
        1,
        "ff7/data/battle/special/sazan/elehit1.s",
        SOUTHE01,
        12,
    ),
    sprite(
        SpriteAssetId(6),
        1,
        "ff7/data/battle/special/sazan/elehit2.s",
        SOUTHE01,
        12,
    ),
    sprite(
        SpriteAssetId(7),
        1,
        "ff7/data/battle/special/sazan/elehit3.s",
        SOUTHE01,
        12,
    ),
    sprite(
        SpriteAssetId(8),
        1,
        "ff7/data/battle/special/sazan/elehit4.s",
        SOUTHE01,
        12,
    ),
    sprite(
        BURST,
        0,
        "ff7/data/battle/special/sazan/baku1.s",
        "ff7/data/battle/southe00.tex",
        16,
    ),
];

/// Defines the VFS path of the `ELEHIT` texture.
const SOUTHE01: &str = "ff7/data/battle/southe01.tex";

/// Declares a mesh with native geometry multiplier 25.
const fn mesh(asset: usize, descriptor: &'static str, blend: MeshBlend) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, blend)
    })
}

/// Declares sprite table `table` of bank `asset` with palette row `palette` and `groups` groups.
const fn sprite(
    asset: SpriteAssetId,
    palette: u8,
    table: &'static str,
    texture: &'static str,
    groups: usize,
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

/// Identifies the `SAZAN` column mesh.
const COLUMN: MeshAssetId = MeshAssetId(0);
/// Identifies the `SOTO1` burst mesh.
const SOTO: MeshAssetId = MeshAssetId(1);
/// Identifies the `DOMU1` burst mesh.
const DOME: MeshAssetId = MeshAssetId(2);

/// Identifies the star bank.
const STAR: SpriteAssetId = SpriteAssetId(3);
/// Identifies the recipient spark bank.
const SPARK: SpriteAssetId = SpriteAssetId(4);
/// Identifies the first `ELEHIT` bank; the others follow.
const HIT: usize = 5;
/// Identifies the recipient burst bank.
const BURST: SpriteAssetId = SpriteAssetId(9);

/// Defines the star and column lifetime in ticks.
const ORBIT_TICKS: i32 = 30;

/// Defines the burst lifetime in ticks.
const BURST_TICKS: i32 = 20;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 70;

/// Defines the age that starts the stage fade back and returns.
const RETURN_AGE: u32 = 80;

/// Plays the orbiting stars and columns, the recipient sprites and the result reveals.
#[derive(Clone)]
struct Sazan {
    /// Invocation-owned pending bursts as start age and offset from the center on the ground in Bevy world units.
    bursts: Vec<(u32, Vec3)>,
}

impl EffectBehavior for Sazan {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x123,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp::q16(0x1000, 20, RETURN_AGE, 20, RampTop::Peak)
                            .weights(RETURN_AGE + 21),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            });
        }
        if age < ORBIT_TICKS as u32 {
            for index in 0..2 {
                let path = orbit(&mut context.random, index);
                operations.push(star(path));
            }
        }
        if (16..29).contains(&age) && age.is_multiple_of(2) {
            let index = context.random.random_range(0..2);
            let path = orbit(&mut context.random, index);
            if let Some(last) = path.last() {
                // The burst first draws with the column's last draw.
                self.bursts.push((age + ORBIT_TICKS as u32 - 1, *last));
            }
            operations.push(column(path));
        }
        for (_, point) in self.bursts.iter().filter(|(start, _)| *start == age) {
            operations.extend(burst(*point));
        }
        if age == REVEAL_AGE {
            operations.push(EffectOperation::sound(SoundRecipe::center(REVEAL_SOUND)));
        }
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        for recipient in 0..context.recipients {
            let mut operations = Vec::new();
            if (22..61).contains(&age) {
                operations.push(recipient_sprite(&mut context.random, SPARK, 24, 1.0, 500));
            }
            if age == 70 || age == 73 {
                operations.push(recipient_sprite(&mut context.random, BURST, 0, 2.0, 700));
                let hit = SpriteAssetId(HIT + context.random.random_range(0..4));
                operations.push(recipient_sprite(&mut context.random, hit, 1, 2.0, 300));
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}

/// Returns an orbit's drawn offsets from the center on the ground in Bevy world units, one per tick.
///
/// `index` 0 turns by `+0x40` per tick and index 1 by `-0x40`.
fn orbit(random: &mut SmallRng, index: i32) -> Vec<Vec3> {
    let mut angle = random.random_range(0..4096);
    let radius = random.random_range(0..4000);
    let mut height = -4000;
    let turn = 0x40 - 0x80 * index;
    (0..ORBIT_TICKS)
        .map(|_| {
            let (sin, cos) = Angle(angle).radians().sin_cos();
            let x = Q12::from_f32_round(sin).mul(radius);
            let z = Q12::from_f32_round(cos).mul(radius);
            let point = world(IVec3::new(x, height, z));
            height += 0x85;
            angle += turn;
            point
        })
        .collect()
}

/// Returns the recipients' center on the ground without a camera-ray offset.
fn center() -> EffectAnchor {
    EffectAnchor::INVOCATION.ground().unshifted()
}

/// Builds a star that follows `path`.
fn star(path: Vec<Vec3>) -> EffectOperation {
    let samples: Vec<SpriteSample> = (0..ORBIT_TICKS)
        .map(|age| {
            let sin = Angle(age * 0x300).radians().sin();
            let scale = 0x1000 + Q12::from_f32_round(sin).mul(0x800);
            SpriteSample {
                offset: Vec2::ZERO,
                scale: Vec2::splat(Q12(scale).to_f32()),
                roll: 0.0,
                radial: RadialSample::Offset { distance: 0.0 },
            }
        })
        .collect();
    let colors: Vec<Vec4> = (0..ORBIT_TICKS)
        .map(|age| {
            let raw = if age <= 22 { 128 } else { (30 - age) * 16 };
            Vec3::splat(color::modulation(raw)).extend(1.0)
        })
        .collect();
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: center(),
            assets: SpriteChoice::Fixed(STAR),
            palettes: SpriteChoice::Fixed(5),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: ORBIT_TICKS as u16,
            },
            color: SpriteColor::Track(colors.into()),
            track: Some(Arc::new(SpriteTrack {
                samples: samples.into(),
                orientation: SpriteAngle::Fixed { angle: 0.0 },
                plane: TrackPlane::Camera,
            })),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            // The path's birth point is its first entry.
            position: VectorSpread::Fixed {
                value: path.first().copied().unwrap_or(Vec3::ZERO),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::AnchorPath(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a column that follows `path`.
fn column(path: Vec<Vec3>) -> EffectOperation {
    let samples: Arc<[MeshSample]> = path
        .into_iter()
        .zip(0..)
        .map(|(point, age)| MeshSample {
            transform: Transform {
                translation: point,
                rotation: euler_yxz(IVec3::new(age << 8, age << 9, 0)),
                scale: Vec3::ONE,
            },
            ..MeshSample::IDENTITY
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        mesh: COLUMN,
        anchor: center(),
        animation: MeshAnimation::Samples(samples),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the `DOMU1` and `SOTO1` burst at `point` from the center on the ground.
fn burst(point: Vec3) -> Vec<EffectOperation> {
    let samples: Arc<[MeshSample]> = (0..BURST_TICKS)
        .map(|age| MeshSample {
            transform: Transform {
                translation: point,
                rotation: euler_yxz(IVec3::new(0, age << 8, 0)),
                scale: Vec3::splat(Q12(0x1000 + 0x200 * age).to_f32()),
            },
            display_mix: color::keep(color::modulation(128 - 6 * age)),
            ..MeshSample::IDENTITY
        })
        .collect();
    // DOMU1 draws before SOTO1.
    [DOME, SOTO]
        .into_iter()
        .map(|mesh| {
            EffectOperation::Mesh(MeshRecipe {
                mesh,
                anchor: center(),
                animation: MeshAnimation::Samples(samples.clone()),
                ..MeshRecipe::DEFAULT
            })
        })
        .collect()
}

/// Builds a recipient sprite of bank `asset` within native `[-range, range - 1]` of the live recipient point.
///
/// `palette` is the bank's palette row and `scale` the Q12 scale over `0x1000`.
fn recipient_sprite(
    random: &mut SmallRng,
    asset: SpriteAssetId,
    palette: u8,
    scale: f32,
    range: i32,
) -> EffectOperation {
    let offset = IVec3::new(
        random.random_range(-range..range),
        random.random_range(-range..range),
        random.random_range(-range..range),
    );
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
            assets: SpriteChoice::Fixed(asset),
            palettes: SpriteChoice::Fixed(palette),
            scale: SpriteScale::uniform(scale),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world(offset),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}
