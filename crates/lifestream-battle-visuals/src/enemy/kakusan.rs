//! Defines KAKUSAN's spreading beams from the acting enemy toward the recipients.
//!
//! Molotov Cocktail and enemy attack `0x369` play this effect. [`Kakusan`] runs
//! a timeline for all result recipients together. Twenty beam sheets and a
//! laser sheet fan out from the source toward the recipients' mean point, a
//! flickering core and a ground ring glow at the source, and hit sparks
//! flash around each recipient.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x131` at the source, darkens the arena to Q12 `0xc00` over ten ticks and starts the beams, the laser, the core and the ground ring. |
//! | 0..=39 | Draws the beams, the core and the ground ring. |
//! | 0, 2, .., 38 | Starts a hit spark near each recipient. |
//! | 40 | Plays the common impact row `0x3a` and reveals the result of each recipient; plays sound `0x95`. |
//! | 49 | Requests the arena brightening over twenty ticks and returns. |
//!
//! # Direction
//!
//! The source is the acting enemy's attachment selector 9. The direction `d`
//! points from the source to the mean of the recipients' first attachments,
//! in native units, and `n` is its integer length. The direction basis has the
//! horizontal X axis `(d.z, 0, -d.x)`, the Y axis `d x X` and `d` as Z.
//!
//! # Parts
//!
//! - Beams: beam `i` draws `BIMU1` for even and `BIMU2` for odd `i` at the
//!   source. Its sheet turns by the direction basis times the native
//!   `Rx * Ry * Rz` Euler angles `(r - 0x100, r + 0x300, 0x400)` with random
//!   `r` in `0..0x200`, at Q12 X scale `0x3000` and Y scale `n * 0x1800 / 2000`.
//!   Its group sequence starts at a random index `0..8` of
//!   `1..=16, 13..=16` (`BIMU1`) or `1..=8, 5..=8` (`BIMU2`) and loops the last
//!   four entries; groups past the table clamp to the last group. RGB is 128
//!   through age 31, then `16 * (40 - age)`.
//! - Laser: `REZA1` plays its groups once at the source, turned by the
//!   direction basis times native Euler `(0, -0x400, 0)`, at Q12 X scale
//!   `(n << 12) / 2000` and Y scale `0x4000`.
//! - Core: mesh `GEKI1..4` at index `age % 4` at the source, unrotated at Q12
//!   scale `0x800`, then the camera-facing `HIKARI1` group `age % 2` at Q12
//!   scale `0x2000`.
//! - Ground ring: `HAN` group `age % 3` at the source X/Z on the ground,
//!   turned by native Euler `(0x400, h, 0)` with the source-to-mean heading
//!   `h`, at Q12 scale `0x2000`.
//! - Core and ring intensity `I` starts at 8 and falls by one after the draws
//!   of ages 33..=39. Sprites draw RGB `16 * I`; the core mesh keeps
//!   `min(32 * I, 255)` of 255 of its colors.
//! - Hit sparks: `HIT1` plays its groups once at Q12 scale `0x2000`, at the
//!   recipient's first attachment plus a native offset in `[-700, 699]` per
//!   axis.
//!
//! # Packed color
//!
//! No worker of this effect sets a [packed color](crate#packed-color), so the
//! core mesh mixes toward black.

use super::fade::{stage_fade, FadeRequest};
use crate::native::{native, word, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{Branch, EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorVisual, ArenaFadeRecipe, ArenaTarget, BasisFrame, EffectAnchor, EffectOperation,
        FrameHeading, FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId,
        SpriteBasis, SpriteChoice, SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use crate::{direction_basis, sprite_euler};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

const IMPACT_SOUND: u16 = 0x95;

/// Identifies the `HIKARI1` core glow bank.
const HIKARI: SpriteAssetId = SpriteAssetId(4);
/// Identifies the `HAN` ground ring bank.
const HAN: SpriteAssetId = SpriteAssetId(5);
/// Identifies the `REZA1` laser bank.
const REZA: SpriteAssetId = SpriteAssetId(6);
/// Identifies the `BIMU1` beam bank; `BIMU2` follows it.
const BIMU: usize = 7;
/// Identifies the `HIT1` spark bank.
const HIT: SpriteAssetId = SpriteAssetId(9);

/// Declares a sprite bank with its table, texture, group count and palette row.
///
/// Rows are the table's packed palette `>> 6` minus the texture's palette origin 480.
const fn bank(
    asset: usize,
    table: &'static str,
    texture: &'static str,
    groups: usize,
    palette: u8,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset,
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

/// Declares an untextured core mesh at the native descriptor multiplier 25.
const fn core(asset: usize, path: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, path, MeshBlend::Fixed(EffectBlend::Opaque))
    })
}

/// Declares KAKUSAN's core meshes, sprite banks and its dispatch entry.
pub(crate) static KAKUSAN: EffectScript = EffectScript {
    name: "kakusan",
    assets: &[
        core(0, "ff7/data/battle/special/kakusan/geki1.rsd"),
        core(1, "ff7/data/battle/special/kakusan/geki2.rsd"),
        core(2, "ff7/data/battle/geki3.rsd"),
        core(3, "ff7/data/battle/geki4.rsd"),
        bank(
            4,
            "ff7/data/battle/special/kakusan/hikari1.s",
            "ff7/data/battle/kaku01.tex",
            2,
            1,
        ),
        bank(
            5,
            "ff7/data/battle/han.s",
            "ff7/data/battle/kaku00.tex",
            3,
            5,
        ),
        bank(
            6,
            "ff7/data/battle/special/kakusan/reza1.s",
            "ff7/data/battle/kaku02.tex",
            6,
            0,
        ),
        bank(
            7,
            "ff7/data/battle/special/kakusan/bimu1.s",
            "ff7/data/battle/kaku03.tex",
            16,
            2,
        ),
        bank(
            8,
            "ff7/data/battle/special/kakusan/bimu2.s",
            "ff7/data/battle/kaku03.tex",
            8,
            3,
        ),
        bank(
            9,
            "ff7/data/battle/special/kakusan/hit1.s",
            "ff7/data/battle/kaku00.tex",
            8,
            4,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Lists the beam group sequences of `BIMU1` and `BIMU2`.
const SEQUENCES: [&[usize]; 2] = [
    &[
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 13, 14, 15, 16,
    ],
    &[1, 2, 3, 4, 5, 6, 7, 8, 5, 6, 7, 8],
];

/// Lists the group counts of `BIMU1` and `BIMU2`.
const BIMU_GROUPS: [usize; 2] = [16, 8];

/// Selects the frame whose origin is the world origin.
const WORLD: usize = 0;

/// Defines the number of beam, core and ring draws.
const DRAW_TICKS: u32 = 40;

/// Defines the age that reveals the results.
const RESULT_AGE: u32 = 40;

/// Defines the age that requests the arena brightening and returns.
const LAST_AGE: u32 = 49;

/// Holds a beam's draw state.
#[derive(Clone)]
struct Beam {
    /// Beam variant: 0 draws `BIMU1`, 1 draws `BIMU2`.
    variant: usize,
    /// Current index into the variant's group sequence.
    index: usize,
    /// Bevy sprite Euler angles of the sheet.
    angles: Vec3,
}

/// Holds the invocation's source, geometry and beams, captured on age 0.
#[derive(Clone)]
struct Cast {
    /// Native source point.
    source: IVec3,
    /// Bevy rotation of the direction basis, absent for a zero or vertical direction.
    basis: Option<Quat>,
    /// Native integer length of the direction.
    distance: i32,
    /// Native source-to-mean heading in `0x1000` units per turn.
    heading: i32,
    /// Beam states.
    beams: Vec<Beam>,
}

/// Plays the mask-wide beams, core, ring, hit sparks and result reveals.
#[derive(Clone)]
struct Kakusan {
    /// Captured cast state, filled on age 0.
    cast: Option<Cast>,
    /// Core and ring intensity.
    intensity: i32,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Kakusan = Kakusan {
    cast: None,
    intensity: 8,
};

impl EffectBehavior for Kakusan {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.cast = capture(context);
            let samples = stage_fade(&[
                FadeRequest {
                    age: 0,
                    target: 0xc00,
                    ticks: 10,
                },
                FadeRequest {
                    age: LAST_AGE,
                    target: 0,
                    ticks: 20,
                },
            ]);
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x131,
                EffectAnchor::source(PointSelection::Attachment(9)),
            )))?;
            root.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    // The stage color bytes are cleared to black.
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        if age < DRAW_TICKS && age.is_multiple_of(2) {
            for recipient in 0..context.recipients {
                let point = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| native(point.position));
                if let Some(point) = point {
                    let offset = IVec3::new(
                        context.random.random_range(-700..700),
                        context.random.random_range(-700..700),
                        context.random.random_range(-700..700),
                    );
                    context.branch(None, 0).start(sprite(
                        HIT,
                        4,
                        SpritePlayback::Bank,
                        point + offset,
                        Vec2::splat(2.0),
                        1.0,
                        SpriteOrientation::Camera,
                    ))?;
                }
            }
        }
        if let Some(cast) = self.cast.as_mut() {
            let mut root = context.branch(None, 0);
            if age == 0 {
                draw_laser(&mut root, cast)?;
            }
            if age < DRAW_TICKS {
                draw_beams(&mut root, cast, age)?;
                // Sprites draw RGB 16 * I; the core mesh keeps the same factor of its colors.
                let glow = color::modulation(16 * self.intensity);
                root.start(EffectOperation::Mesh(MeshRecipe {
                    anchor: EffectAnchor::frame(WORLD, world(cast.source)).unshifted(),
                    mesh: MeshAssetId((age % 4) as usize),
                    animation: MeshAnimation::Samples(Arc::new([MeshSample {
                        transform: Transform {
                            // Native Q12 scale 0x800 is 0.5.
                            scale: Vec3::splat(0.5),
                            ..Transform::IDENTITY
                        },
                        display_mix: color::keep(glow),
                        ..MeshSample::IDENTITY
                    }])),
                    ..MeshRecipe::DEFAULT
                }))?;
                root.start(sprite(
                    HIKARI,
                    1,
                    hold((age % 2) as usize),
                    cast.source,
                    Vec2::splat(2.0),
                    glow,
                    SpriteOrientation::Camera,
                ))?;
                let ground = IVec3::new(cast.source.x, 0, cast.source.z);
                root.start(sprite(
                    HAN,
                    5,
                    hold((age % 3) as usize),
                    ground,
                    Vec2::splat(2.0),
                    glow,
                    sheet(sprite_euler(Vec3::new(
                        0x400 as f32,
                        cast.heading as f32,
                        0.0,
                    ))),
                ))?;
            }
        }
        if (33..DRAW_TICKS).contains(&age) {
            self.intensity -= 1;
        }
        if age == RESULT_AGE {
            for recipient in 0..context.recipients {
                let mut branch = context.branch(Some(recipient), 0);
                branch.start(EffectOperation::ActorVisual(ActorVisual::recipient_impact(
                    0x3a, 0x1000,
                )))?;
                branch.start(EffectOperation::RevealRecipient)?;
            }
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::center(IMPACT_SOUND)))?;
        }
        Ok(Flow::until(age >= LAST_AGE))
    }
}

/// Captures the source, direction and beams from the tick's actor points.
///
/// Returns `None` without a source point or recipient points; the original reads them unconditionally.
fn capture(context: &mut EffectContext) -> Option<Cast> {
    let source = native(
        context
            .source
            .as_ref()
            .and_then(|source| source.attachments.get(9).cloned().flatten())?,
    );
    let points: Vec<IVec3> = context
        .recipient_points
        .iter()
        .flatten()
        .map(|point| native(point.position))
        .collect();
    let count = i32::try_from(points.len())
        .ok()
        .filter(|count| *count > 0)?;
    let center = points.iter().fold(IVec3::ZERO, |sum, point| sum + *point) / count;
    let direction = center - source;
    let length = direction.as_dvec3().length();
    let distance = length as i32;
    let basis = direction_basis(direction.as_vec3()).map(|basis| from_native_matrix(&basis));
    let heading =
        Angle::units_from_radians((direction.x as f32).atan2(direction.z as f32)).round() as i32;
    let beams = (0..20)
        .map(|index| {
            let angles = IVec3::new(
                context.random.random_range(0..0x200) - 0x100,
                context.random.random_range(0..0x200) + 0x300,
                0x400,
            );
            let rotation = basis.unwrap_or(Quat::IDENTITY) * euler_xyz(angles);
            Beam {
                variant: index % 2,
                index: context.random.random_range(0..8),
                angles: euler(rotation),
            }
        })
        .collect();
    Some(Cast {
        source,
        basis,
        distance,
        heading,
        beams,
    })
}

/// Converts a Bevy rotation to the sprite Euler angles that compose `Ry * Rx * Rz`.
fn euler(rotation: Quat) -> Vec3 {
    let (y, x, z) = rotation.to_euler(EulerRot::YXZ);
    Vec3::new(x, y, z)
}

/// Draws each beam for a tick and advances its group sequence.
fn draw_beams(branch: &mut Branch<'_>, cast: &mut Cast, age: u32) -> Result<()> {
    if cast.basis.is_none() {
        return Ok(());
    }
    // RGB 128 through age 31, then 16 * (40 - age).
    let color = color::modulation(if age < 32 {
        128
    } else {
        16 * (40 - age) as i32
    });
    // Native Q12 Y scale n * 0x1800 / 2000, held in a signed word.
    let length = Q12(word((cast.distance * 0x1800) / 2000)).to_f32();
    for beam in &mut cast.beams {
        let sequence = SEQUENCES[beam.variant];
        let group = sequence
            .get(beam.index)
            .cloned()
            .unwrap_or(0)
            .min(BIMU_GROUPS[beam.variant] - 1);
        branch.start(sprite(
            SpriteAssetId(BIMU + beam.variant),
            2 + beam.variant as u8,
            hold(group),
            cast.source,
            Vec2::new(3.0, length),
            color,
            sheet(beam.angles),
        ))?;
        beam.index += 1;
        if beam.index == sequence.len() {
            beam.index -= 4;
        }
    }
    Ok(())
}

/// Starts the laser sheet that plays its groups once.
fn draw_laser(branch: &mut Branch<'_>, cast: &Cast) -> Result<()> {
    let Some(basis) = cast.basis else {
        return Ok(());
    };
    let rotation = basis * euler_xyz(IVec3::new(0, -0x400, 0));
    // Native Q12 X scale (n << 12) / 2000 and Y scale 0x4000.
    let scale = Vec2::new(Q12::ratio(cast.distance, 2000).to_f32(), 4.0);
    branch.start(sprite(
        REZA,
        0,
        SpritePlayback::Bank,
        cast.source,
        scale,
        1.0,
        sheet(euler(rotation)),
    ))?;
    Ok(())
}

/// Returns a one-tick playback of source group `frame`.
fn hold(frame: usize) -> SpritePlayback {
    SpritePlayback::Hold {
        frame: SpriteChoice::Fixed(frame),
        ticks: 1,
    }
}

/// Builds a sprite at native `point` with quad scale `scale`, neutral-relative brightness `color` and `orientation`.
fn sprite(
    bank: SpriteAssetId,
    palette: u8,
    playback: SpritePlayback,
    point: IVec3,
    scale: Vec2,
    color: f32,
    orientation: SpriteOrientation,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world(point)).unshifted(),
            assets: SpriteChoice::Fixed(bank),
            palettes: SpriteChoice::Fixed(palette),
            playback,
            scale: SpriteScale::Fixed { scale },
            color: SpriteColor::gray(color),
            orientation,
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

/// Returns a world-sheet orientation with fixed Bevy sprite Euler `angles`.
fn sheet(angles: Vec3) -> SpriteOrientation {
    SpriteOrientation::Euler {
        basis: SpriteBasis::Frame(BasisFrame::Anchor),
        angles: VectorSpread::Fixed { value: angles },
        rates: VectorSpread::Fixed { value: Vec3::ZERO },
    }
}
