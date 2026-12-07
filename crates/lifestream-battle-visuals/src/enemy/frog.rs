//! Defines FROG, swaying streams from the acting enemy and a flash and sparkles at each recipient.
//!
//! [`Frog`] runs a branch for each result recipient, starting four ticks
//! apart. Effect `0x7e` (Petrified Frog, Impaler) plays it. On root age 0 the
//! arena takes the stage color `(0x18, 0x10, 0)` with a stage fade to Q12
//! `0x1000` over ten ticks; the fade returns to zero over ten ticks from root
//! age 80, when the first branch ends.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x62` at the acting enemy and starts four `SARCHI` streams from its attachment selector 9. |
//! | 0..=31 | The two `SARCHI1` streams spawn an endpoint sprite each tick. |
//! | 35 | Starts the `HIKARI` flash at the recipient point. |
//! | 45 | Plays sound `0x134` at the recipient. |
//! | 45..=64 | Spawns five `TODO_1` sparkles around the recipient each tick. |
//! | 50 | Reveals the recipient's result. |
//! | 80 | Ends the branch; the root returns after the last branch ends and its sprites. |
//!
//! # Streams
//!
//! Stream `i` in `0..4` draws `SARCHI1` for even `i` and `SARCHI` for odd
//! `i`, for 32 ticks at the attacker point. With `sign = 2 * (i >> 1) - 1`
//! and stream age `a`, its native Euler angles are
//! `x = trunc(sin(a * 256) / 40) * sign - 0x400` and
//! `y = (sin(a * 128) >> 5) * sign`, applied after the native direction
//! basis of the line to the recipient point. Its Q12 scale is `0x3000` on X
//! and Z and `trunc(length * 0x1500 / 0xaf0)` on Y, with the 3D native
//! length of the line.
//!
//! The four streams share an intensity that rises by one after each draw of
//! ages `0..=7` and falls by one after each draw of ages `25..=31`, so stream
//! `i` draws at intensity `4a + i` while it rises. The control word is
//! `0x1000 - 96 * intensity` for even and `0x1000 - 32 * intensity` for odd
//! streams; it mixes the mesh toward black by `min(control >> 4, 255) / 255`.
//!
//! An endpoint sprite sits at the attacker point plus native
//! `(0, 0, length)` turned by the basis and the Euler angles without the
//! `-0x400`. It plays the 8 `HIT11` groups, then the 12 `BAKU11` groups, at
//! Q12 scale `0x2400` and gray 96.
//!
//! # Recipient flash and sparkles
//!
//! The `HIKARI` flash draws 15 ticks in camera axes at the recipient point
//! with native Euler `(-0x400, 0, 0)`, Q12 scale `0x400 + 1000 * a` and a
//! mix toward black of `16 * a / 255`. A sparkle starts at the live
//! recipient point plus native `(0, random % h, 0)` turned by random native
//! X and Z angles, where `h` is the recipient's native size plus 200. It
//! plays the 12 `TODO_1` groups at Q12 scale `0x3000`.
//!
//! # Allowed differences
//!
//! - Shared-buffer side effects (category: shared-buffer side effects). The
//!   original keeps one direction basis and one stream intensity for every
//!   branch, so a later branch turns and brightens the streams of earlier
//!   branches. Lifestream gives every branch its own basis and intensity.

use crate::direction_basis;
use crate::native::{word, world_vec};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation,
        MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe,
        PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor, SpriteRecipe,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

/// Declares the FROG streams, flash and sparkles.
pub(crate) static FROG: EffectScript = EffectScript {
    name: "frog",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&FROG_START),
};

/// Supplies the state cloned at each invocation.
static FROG_START: Frog = Frog {
    endpoints: Vec::new(),
};

/// Lists the meshes with native geometry multiplier 25 and descriptor flags
/// `0xb1` (additive), and the sprite banks.
///
/// Each sprite texture holds a single palette, so every bank uses row 0.
static ASSETS: [EffectAsset; 6] = [
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(
            0,
            "ff7/data/battle/special/frog/sarchi.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    }),
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(
            1,
            "ff7/data/battle/special/frog/sarchi1.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    }),
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(
            FLASH.0,
            "ff7/data/battle/special/frog/hikari.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    }),
    EffectAsset::Sprite(SpriteSource::new(
        HIT.0,
        "ff7/data/battle/special/frog/hit11.s",
        SpriteTextures::Single("ff7/data/battle/special/frog/hit1.tex"),
        SpriteFrames::Range { start: 0, end: 8 },
        EffectBlend::Additive,
    )),
    EffectAsset::Sprite(SpriteSource::new(
        BAKU.0,
        "ff7/data/battle/special/frog/baku11.s",
        SpriteTextures::Single("ff7/data/battle/special/frog/baku1.tex"),
        SpriteFrames::Range { start: 0, end: 12 },
        EffectBlend::Additive,
    )),
    EffectAsset::Sprite(SpriteSource::new(
        TODO.0,
        "ff7/data/battle/todo_1.s",
        SpriteTextures::Single("ff7/data/battle/special/frog/todo_1.tex"),
        SpriteFrames::Range { start: 0, end: 12 },
        EffectBlend::Additive,
    )),
];

/// Identifies the recipient flash mesh.
const FLASH: MeshAssetId = MeshAssetId(2);

/// Identifies the endpoint hit bank.
const HIT: SpriteAssetId = SpriteAssetId(0);

/// Identifies the endpoint burst bank.
const BAKU: SpriteAssetId = SpriteAssetId(1);

/// Identifies the recipient sparkle bank.
const TODO: SpriteAssetId = SpriteAssetId(2);

/// Defines the `HIT11` group count; the burst starts after it.
const HIT_TICKS: u32 = 8;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 80;

/// Defines the stream lifetime in ticks.
const STREAM_TICKS: i32 = 32;

/// Defines the flash lifetime in ticks.
const FLASH_TICKS: i32 = 15;

/// Attacker attachment selector that the streams leave from.
const ATTACKER: usize = 9;

/// Slot of the saved attacker point.
const ATTACKER_SLOT: usize = 0;

/// Defines the root age that starts the stage fade back to zero.
const LIGHTEN_AGE: u32 = 80;

/// Defines the endpoint gray of raw RGB 96.
const ENDPOINT_GRAY: f32 = color::modulation(96);

/// Plays recipient-spaced streams, flashes, sparkles and result reveals.
#[derive(Clone)]
struct Frog {
    /// Invocation-owned burst births as recipient, branch age and offset from the attacker point in Bevy world units.
    endpoints: Vec<(usize, u32, Vec3)>,
}

impl EffectBehavior for Frog {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context.branch(None, 0).start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp::q16(0x1000, 10, LIGHTEN_AGE, 10, RampTop::Peak)
                            .weights(LIGHTEN_AGE + 11),
                    ),
                    color: color::flat_rgb(IVec3::new(24, 16, 0)),
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(ATTACKER).cloned().flatten());
            let target = context
                .recipient_points
                .get(recipient)
                .and_then(|point| point.as_ref())
                .map(|point| (point.position, point.extent));
            let line = source
                .zip(target)
                .and_then(|(source, (target, _))| Line::new(source, target));
            let mut operations = Vec::new();
            if age == 0 {
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(ATTACKER_SLOT),
                    anchor: EffectAnchor::source(PointSelection::Attachment(ATTACKER)),
                });
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x62,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )));
                if let Some(line) = &line {
                    for stream in 0..4 {
                        operations.push(EffectOperation::Mesh(line.stream(stream)));
                    }
                    for stream in [0, 2] {
                        for age in 0..STREAM_TICKS {
                            self.endpoints.push((
                                recipient,
                                age as u32,
                                line.endpoint(stream, age),
                            ));
                        }
                    }
                }
            }
            // Each endpoint plays the hit groups from its birth, then the burst groups.
            for (_, birth, offset) in self
                .endpoints
                .iter()
                .filter(|(owner, _, _)| *owner == recipient)
            {
                for (asset, start) in [(HIT, *birth), (BAKU, birth + HIT_TICKS)] {
                    if start == age {
                        operations.push(endpoint(asset, *offset));
                    }
                }
            }
            if age == 35 {
                operations.push(EffectOperation::Mesh(flash()));
            }
            if age == 45 {
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x134,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )));
            }
            if (45..65).contains(&age) {
                if let Some((_, extent)) = target {
                    let height = (extent / BATTLE_SCALE).round() as i32 + 200;
                    for _ in 0..5 {
                        let radius = context.random.random_range(0..height.max(1)) as f32;
                        let pitch =
                            context.random.random_range(0..4096) as f32 * Angle::RADIANS_PER_UNIT;
                        let roll =
                            context.random.random_range(0..4096) as f32 * Angle::RADIANS_PER_UNIT;
                        // Native Rx * Rz turns the native offset (0, radius, 0).
                        let native = Quat::from_rotation_x(pitch)
                            * Quat::from_rotation_z(roll)
                            * Vec3::new(0.0, radius, 0.0);
                        operations.push(sparkle(world_vec(native)));
                    }
                }
            }
            if age == 50 {
                operations.push(EffectOperation::RevealRecipient);
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        // The last burst starts at stream age 31 plus the hit groups, before the branch ends.
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Holds the line from the attacker point to the recipient point.
struct Line {
    /// Native direction basis of the line, in Bevy world axes.
    basis: Quat,
    /// Native 3D length of the line.
    length: i32,
}

impl Line {
    /// Builds the line from Bevy world points; absent when the line is vertical or empty.
    fn new(source: Vec3, target: Vec3) -> Option<Self> {
        // Bevy world (x, y, z) converts to native (x, -y, -z) / 0.01.
        let difference = (Vec3::new(
            target.x - source.x,
            source.y - target.y,
            source.z - target.z,
        ) / BATTLE_SCALE)
            .round();
        let basis = direction_basis(difference)?;
        Some(Self {
            basis: from_native_matrix(&basis),
            length: difference.length() as i32,
        })
    }

    /// Returns the native Euler X and Y angles of stream `stream` on `age`, without the `-0x400`.
    fn angles(stream: i32, age: i32) -> (i32, i32) {
        let sign = 2 * (stream >> 1) - 1;
        (
            Trig::F32Round.sin(Angle(age * 256)).0 / 40 * sign,
            (Trig::F32Round.sin(Angle(age * 128)).0 >> 5) * sign,
        )
    }

    /// Builds stream `stream` at the saved attacker point.
    fn stream(&self, stream: i32) -> MeshRecipe {
        let height = Q12(word(self.length * 0x1500 / 0xaf0)).to_f32();
        let samples = (0..STREAM_TICKS)
            .map(|age| {
                let (x, y) = Self::angles(stream, age);
                let intensity = if age < 8 {
                    4 * age + stream
                } else if age < 25 {
                    32
                } else {
                    32 - 4 * (age - 25) - stream
                };
                let step = if stream % 2 == 0 { 96 } else { 32 };
                let control = 0x1000 - step * intensity;
                MeshSample {
                    transform: Transform {
                        translation: Vec3::ZERO,
                        rotation: self.basis * euler_yxz(IVec3::new(x - 0x400, y, 0)),
                        // Native Q12 scale 0x3000 is 3.0.
                        scale: Vec3::new(3.0, height, 3.0),
                    },
                    display_mix: color::keep(color::inverse_level(control)),
                    ..MeshSample::IDENTITY
                }
            })
            .collect::<Vec<_>>();
        MeshRecipe {
            mesh: MeshAssetId(if stream % 2 == 0 { 1 } else { 0 }),
            anchor: EffectAnchor::saved(ATTACKER_SLOT),
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        }
    }

    /// Returns the endpoint of stream `stream` on `age` as an offset from the attacker point in Bevy world units.
    fn endpoint(&self, stream: i32, age: i32) -> Vec3 {
        let (x, y) = Self::angles(stream, age);
        // Native (0, 0, length) is Bevy (0, 0, -length) at 0.01.
        self.basis
            * euler_yxz(IVec3::new(x, y, 0))
            * Vec3::new(0.0, 0.0, -(self.length as f32) * BATTLE_SCALE)
    }
}

/// Starts an endpoint sprite of bank `asset` at `offset` from the saved attacker point.
fn endpoint(asset: SpriteAssetId, offset: Vec3) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(ATTACKER_SLOT).unshifted(),
            assets: SpriteChoice::Fixed(asset),
            color: SpriteColor::gray(ENDPOINT_GRAY),
            // Native Q12 scale 0x2400 is 2.25.
            scale: SpriteScale::uniform(2.25),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: offset },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds the camera-axis flash at the recipient point.
fn flash() -> MeshRecipe {
    let samples = (0..FLASH_TICKS)
        .map(|age| MeshSample {
            transform: Transform {
                translation: Vec3::ZERO,
                rotation: euler_yxz(IVec3::new(-0x400, 0, 0)),
                scale: Vec3::splat(Q12(0x400 + 1000 * age).to_f32()),
            },
            // The control word age * 256 keeps (255 - ((age * 256) >> 4)) / 255 of the color.
            display_mix: color::keep(color::inverse_level(256 * age)),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: FLASH,
        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    }
}

/// Starts a sparkle at `offset` from the live recipient point.
fn sparkle(offset: Vec3) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
            assets: SpriteChoice::Fixed(TODO),
            // Native Q12 scale 0x3000 is 3.0.
            scale: SpriteScale::uniform(3.0),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: offset },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}
