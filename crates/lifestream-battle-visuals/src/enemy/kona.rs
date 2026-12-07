//! Defines KONA's powder spray from the acting enemy and a pink burst at each recipient.
//!
//! Peacock plays this effect. [`Kona`] runs a branch for each result
//! recipient, starting four ticks apart. The root plays sound `0x11e` at the
//! acting enemy and adds a magenta screen overlay `(I, 0, I)` of 255 for 100
//! ticks: `I` starts at 0, rises by 3 after each of the draws 0..=15, holds
//! 48 and falls by 3 after each of the draws 85..=98. Positions are native
//! absolute points; native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the source `S` (attachment selector 9) and the recipient point `T`. |
//! | 0, 2, .., 30 | Starts a powder puff at `S`; it first draws on the next tick. |
//! | 48 | Starts the light disc at `T` and plays sound `0x19b` at the recipient. |
//! | 70 | Reveals the recipient's result. |
//! | 80 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Powder puffs
//!
//! The puff born at branch age `a` holds `DOKU1` group `a >> 1` at Q12 scale
//! `0x2000` for 32 draws. A `JO_A` glint circles it in the native XY plane at
//! radius `r = 320 + (sin(64a) * 320 >> 12)`, from a random angle, at Q12
//! scale `0x1000 + 10r`. The glint shows group `age % 16`, which clamps to
//! its last group 7. After each draw the puff moves by its velocity and the
//! glint angle advances by `0x100`.
//!
//! The velocity turns the native step `(0, 0, n / 24)` by
//! `Ry(h) * Rz(0x200) * Ry(trunc(-sin(136a) / 16))`, where `n` is the
//! integer horizontal distance and `h` the heading from `S` to `T`.
//!
//! # Light disc and pink sparks
//!
//! The disc draws `HIKARI` for 30 ticks at `T`, facing the camera through
//! native Euler `(-0x400, 0, 0)`, at Q12 scale `0x800 + 300 * age`, keeping
//! `255 - 8 * age` of 255 of its colors toward black. After each of its draws
//! 0..=19 it starts two `PINK` sparks at Q12 scale `0x3000` at
//! `(T.x + (sin(b) * 600 >> 12), T.y + 50 * age - 1000 + r, T.z + (cos(b) * 600 >> 12))`
//! with a random angle `b` and `r` in `0..800`. Each spark plays its eight
//! groups once and moves 20 native units down after each draw.
//!
//! # Differences
//!
//! - (c) The original's 150-record puff pool overwrites its first record when
//!   it is full; every puff here gets its own state.

use super::frames::continued;
use crate::native::{native, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ContinuityKey, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, ScreenOrigin, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{f32::consts::TAU, sync::Arc};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares a sprite bank of `groups` groups on `texture` with palette row `palette`.
///
/// Rows are the table's packed palette `>> 6` minus its texture's palette origin 480.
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

/// Declares KONA's disc, sprite banks, overlay quad and its dispatch entry.
pub(crate) static KONA: EffectScript = EffectScript {
    name: "kona",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                DISC.0,
                "ff7/data/battle/special/kona/hikari.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Quad(QuadSource::viewport(OVERLAY, EffectBlend::Additive)),
        bank(
            DOKU.0,
            "ff7/data/battle/special/kona/doku1.s",
            "ff7/data/battle/special/kona/doku00.tex",
            16,
            0,
        ),
        // The glint draws from the stage page `seffect1`.
        bank(
            GLINT.0,
            "ff7/data/battle/special/kona/jo_a.s",
            "ff7/data/battle/seffect1.tex",
            8,
            5,
        ),
        bank(
            PINK.0,
            "ff7/data/battle/pink.s",
            "ff7/data/battle/special/kona/doku02.tex",
            8,
            2,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the `HIKARI` disc mesh.
const DISC: MeshAssetId = MeshAssetId(0);
/// Selects the overlay quad.
const OVERLAY: MeshAssetId = MeshAssetId(1);
/// Selects the `DOKU1` powder bank.
const DOKU: SpriteAssetId = SpriteAssetId(0);
/// Selects the `JO_A` glint bank.
const GLINT: SpriteAssetId = SpriteAssetId(1);
/// Selects the `PINK` spark bank.
const PINK: SpriteAssetId = SpriteAssetId(2);

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 80;
/// Defines the branch age that starts the light disc.
const DISC_AGE: u32 = 48;
/// Continuity key of the disc mesh; the puffs use keys below it.
const DISC_KEY: u16 = 64;
/// Defines the number of puff draws.
const PUFF_TICKS: u32 = 32;
/// Defines the number of overlay draws.
const OVERLAY_TICKS: i32 = 100;
/// Selects the frame whose origin is the world origin.
const WORLD: usize = 0;

/// Holds a powder puff.
#[derive(Clone)]
struct Puff {
    /// Native position.
    point: IVec3,
    /// Native displacement per battle frame.
    velocity: IVec3,
    /// Native glint angle in `0x1000` units per turn.
    roll: i32,
    /// Native glint radius.
    radius: i32,
    /// Fixed `DOKU1` group.
    group: usize,
    /// Number of finished draws.
    age: u32,
    /// Continuity key of the `DOKU1` sprite; the glint uses the next key.
    key: u16,
}

/// Holds a recipient branch's captured points and its puffs.
#[derive(Clone)]
struct Lane {
    /// Native source point `S`.
    source: IVec3,
    /// Native recipient point `T`.
    target: IVec3,
    /// Live puffs.
    puffs: Vec<Puff>,
    /// Light disc draw count, present from branch age 48.
    disc: Option<u32>,
}

/// Plays recipient-spaced powder sprays, light discs and result reveals.
#[derive(Clone)]
struct Kona {
    /// Branch state keyed by recipient index, absent without source or recipient points.
    lanes: Vec<(usize, Lane)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Kona = Kona { lanes: Vec::new() };

impl EffectBehavior for Kona {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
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
                0x11e,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
            root.start(EffectOperation::Mesh(overlay()))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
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
                    self.lanes.push((
                        recipient,
                        Lane {
                            source: native(source),
                            target: native(target),
                            puffs: Vec::new(),
                            disc: None,
                        },
                    ));
                }
            }
            let Some((_, lane)) = self.lanes.iter_mut().find(|(owner, _)| *owner == recipient)
            else {
                continue;
            };
            let mut operations = Vec::new();
            for puff in &mut lane.puffs {
                operations.push(continued(
                    sprite(
                        DOKU,
                        0,
                        SpritePlayback::Hold {
                            frame: SpriteChoice::Fixed(puff.group),
                            ticks: 1,
                        },
                        puff.point,
                        2.0,
                        None,
                    ),
                    puff.key,
                ));
                let glint = puff.point
                    + IVec3::new(
                        TRIG.cos(Angle(puff.roll)).mul(puff.radius),
                        TRIG.sin(Angle(puff.roll)).mul(puff.radius),
                        0,
                    );
                operations.push(continued(
                    sprite(
                        GLINT,
                        5,
                        SpritePlayback::Hold {
                            // The group age % 16 clamps to the glint's last group.
                            frame: SpriteChoice::Fixed((puff.age as usize % 16).min(7)),
                            ticks: 1,
                        },
                        glint,
                        Q12(0x1000 + 10 * puff.radius).to_f32(),
                        None,
                    ),
                    puff.key + 1,
                ));
                puff.point += puff.velocity;
                puff.roll += 0x100;
                puff.age += 1;
            }
            lane.puffs.retain(|puff| puff.age < PUFF_TICKS);
            if age <= 30 && age % 2 == 0 {
                let a = age as i32;
                let radius = 320 + TRIG.sin(Angle(64 * a)).mul(320);
                let roll = context.random.random_range(0..0x1000);
                lane.puffs.push(Puff {
                    point: lane.source,
                    velocity: velocity(lane, a),
                    roll,
                    radius,
                    group: (age >> 1) as usize,
                    age: 0,
                    // A puff starts on each even age, so the age and the next key stay free.
                    key: age as u16,
                });
            }
            if age == DISC_AGE {
                lane.disc = Some(0);
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x19b,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )));
            }
            if let Some(draws) = lane.disc.as_mut().filter(|draws| **draws < 30) {
                let a = *draws as i32;
                operations.push(EffectOperation::Mesh(MeshRecipe {
                    anchor: EffectAnchor::frame(WORLD, world(lane.target)).unshifted(),
                    motion: Some(MeshMotion::Camera),
                    continuity: Some(ContinuityKey(DISC_KEY)),
                    mesh: DISC,
                    animation: MeshAnimation::Samples(Arc::new([MeshSample {
                        transform: Transform {
                            rotation: Quat::from_rotation_x(-TAU / 4.0),
                            scale: Vec3::splat(Q12(0x800 + 300 * a).to_f32()),
                            ..Transform::IDENTITY
                        },
                        // Fade control 128 * age keeps 255 - 8 * age of 255.
                        display_mix: color::keep(color::inverse_level(128 * a)),
                        ..MeshSample::IDENTITY
                    }])),
                    ..MeshRecipe::DEFAULT
                }));
                if a < 20 {
                    for _ in 0..2 {
                        let angle = context.random.random_range(0..0x1000);
                        let point = lane.target
                            + IVec3::new(
                                TRIG.sin(Angle(angle)).mul(600),
                                50 * a - 1000 + context.random.random_range(0..800),
                                TRIG.cos(Angle(angle)).mul(600),
                            );
                        let path = (0..8).map(|draw| world(IVec3::new(0, 20 * draw, 0)));
                        operations.push(sprite(
                            PINK,
                            2,
                            SpritePlayback::Bank,
                            point,
                            3.0,
                            Some(path.collect()),
                        ));
                    }
                }
                *draws += 1;
            }
            if age == 70 {
                operations.push(EffectOperation::RevealRecipient);
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Returns the native velocity of the puff born at branch age `age`.
fn velocity(lane: &Lane, age: i32) -> IVec3 {
    let difference = lane.target - lane.source;
    let horizontal = Vec2::new(difference.x as f32, difference.z as f32);
    let speed = (horizontal.length() as i32 / 24) as f32;
    let heading = horizontal.x.atan2(horizontal.y);
    // The sway angle trunc(-sin(age * 0x88) / 16) is in native angle units.
    let sway = Angle((-TRIG.sin(Angle(age * 0x88))).0 / 16).radians();
    let step = Quat::from_rotation_y(heading)
        * Quat::from_rotation_z(0x200 as f32 * Angle::RADIANS_PER_UNIT)
        * Quat::from_rotation_y(sway)
        * Vec3::new(0.0, 0.0, speed);
    step.trunc().as_ivec3()
}

/// Builds a camera-facing sprite of `bank` at native `point` with uniform `scale`.
///
/// `path` lists the offsets for each battle frame in Bevy world units, absent for a fixed sprite.
fn sprite(
    bank: SpriteAssetId,
    palette: u8,
    playback: SpritePlayback,
    point: IVec3,
    scale: f32,
    path: Option<Vec<Vec3>>,
) -> EffectOperation {
    let mut recipe = ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world(point)).unshifted(),
            assets: SpriteChoice::Fixed(bank),
            palettes: SpriteChoice::Fixed(palette),
            playback,
            scale: SpriteScale::uniform(scale),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    };
    if let Some(path) = path {
        recipe.integrator = ParticleIntegrator::Path(Arc::from(path));
    }
    EffectOperation::ParticleBurst(recipe)
}

/// Builds the magenta screen overlay: `(I, 0, I) / 255` added to the screen for 100 ticks.
fn overlay() -> MeshRecipe {
    let samples: Vec<MeshSample> = (0..OVERLAY_TICKS)
        .map(|age| {
            // I rises by 3 after draws 0..=15 and falls by 3 after draws 85..=98.
            let intensity = 3 * age.min(16) - 3 * (age - 85).clamp(0, 14);
            let value = color::flat(intensity);
            MeshSample {
                display_mix: Vec4::new(value, 0.0, value, 1.0),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: OVERLAY,
        motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}
