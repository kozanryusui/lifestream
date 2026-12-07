//! Defines GEKI1, a ground shock wave from the acting enemy to each recipient.
//!
//! Swamp Shoot plays [`GEKI1`](crate::enemy::geki1::GEKI1) (enemy effect `0x18`). [`Geki1`] runs a
//! branch for each result recipient, starting four ticks apart. The root plays sound `0x173` at the
//! acting enemy. Positions are native absolute points; native `(x, y, z)` converts to Bevy `(x, -y,
//! -z) * 0.01`.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the source `S` and the recipient point `T` (attachment selector 0 of both). |
//! | 0..=11 | Advances the trail point from `S` toward `T` and starts a trail mesh, a fragment and a smoke puff. |
//! | 7..=13 | Starts a `BAKU1` blast and a `JO_C01` spark near `T`; they draw from the next tick. |
//! | 8..=14 | Moves the camera focus up and down by 32 native units, one tick after each owner change. |
//! | 10 | Starts eight fragments near `T` and plays sound `0x14`. |
//! | 12 | Reveals the recipient's result. |
//! | 35 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Trail
//!
//! The trail point starts at `(S.x, 0, S.z)` and moves by the native X/Z step
//! `trunc((T - S) / 10)` on each of its twelve ticks. Before it moves, the
//! tick starts a `GEKI1` mesh at the point; after it moves, a fragment and a
//! `KEMU1` puff at the new point, the puff at X/Z offsets in `[-300, 299]`.
//!
//! The mesh of trail tick `t` draws four ticks. Its rotation is the direction
//! basis of `(P.x - S.x, 0, P.z - S.z)` for its point `P` times native Euler
//! `(0x400, -0x400, 0)`, its Q12 scale is `0xe00 + 0x180 * t` and it keeps
//! `192, 144, 96, 48` of 255 of its colors on its draws (direct control
//! `0x60 - 0x18 * age`). The first mesh sits at `S`; its zero direction
//! collapses it.
//!
//! # Fragments
//!
//! A fragment starts on the ground with native velocity
//! `(cos(a) * 100 >> 12, -100 - r, sin(a) * 100 >> 12)` for a random angle `a`
//! and `r` in `0..200`. It holds a `HAHEN1` group: `4..=19` for trail
//! fragments, `0..=19` for the eight fragments near `T` (X/Z offsets in
//! `[-200, 199]`). Groups 0..=3 draw at Q12 scale `0x1400`, the others at
//! `0x2000`. After each of its 15 draws it moves, reflects a positive native
//! Y to zero with a negated Y velocity, gains 20 native units of Y velocity
//! and rolls by `0x200`. Its gray is 128 through draw 7, then
//! `(15 - age) * 16`.
//!
//! # Blasts
//!
//! `BAKU1` sits at a native offset in `[-600, 599]` per axis from `T` and
//! `JO_C01` at an offset in `[-800, 799]`; both play their groups once at
//! Q12 scale `0x2000`. The puffs play their groups once at the same scale.
//!
//! # Packed color
//!
//! No worker of this effect sets a [packed color](crate#packed-color), so the
//! trail meshes mix toward black.
//!
//! # Differences
//!
//! - (a) The fragment roll word is uninitialized in the original; it starts
//!   at a random angle here.
//! - (d) The original keeps the source point in storage that all branches
//!   share, so a later branch turns the meshes of earlier branches; each
//!   branch keeps its own source here.
//! - The PC version binds the puffs to `GEKI00`, which has three palette
//!   rows, while their table names texture page 58 and packed palette 488.
//!   They draw from the stage page `seffect1` row 8 here, which those values
//!   select on the PlayStation.

use crate::native::{native, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{angular_rate, euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        CameraOffset, CameraRecipe, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, SoundRecipe, SpriteAngle,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteRotation,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use crate::direction_basis;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

const FRAGMENT_SOUND: u16 = 0x14;

/// Declares a sprite table of `groups` groups on `texture` with palette row `palette`.
///
/// Rows are the table's packed palette `>> 6` minus the texture's palette origin 480.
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

/// Defines the VFS path of the fragment texture.
const PAGE: &str = "ff7/data/battle/special/geki1/geki00.tex";

/// Declares GEKI1's trail mesh, sprite banks and its dispatch entry.
pub(crate) static GEKI1: EffectScript = EffectScript {
    name: "geki1",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                SHOCK.0,
                "ff7/data/battle/special/geki1/geki1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        sprite(
            &BLAST,
            "ff7/data/battle/special/geki1/baku1.s",
            "ff7/data/battle/special/geki1/geki01.tex",
            12,
            2,
        ),
        // The spark draws from the stage page `seffect3`.
        sprite(
            &SPARK,
            "ff7/data/battle/special/geki1/jo_c01.s",
            "ff7/data/battle/seffect3.tex",
            8,
            24,
        ),
        sprite(
            &FRAGMENT,
            "ff7/data/battle/special/geki1/hahen1.s",
            PAGE,
            20,
            1,
        ),
        // The puff table names texture page 58 and packed palette 488, the stage
        // page `seffect1` and its row 8.
        sprite(
            &PUFF,
            "ff7/data/battle/special/geki1/kemu1.s",
            "ff7/data/battle/seffect1.tex",
            8,
            8,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the `GEKI1` trail mesh.
const SHOCK: MeshAssetId = MeshAssetId(0);
/// Selects the `BAKU1` blast bank.
const BLAST: SpriteAssetId = SpriteAssetId(0);
/// Selects the `JO_C01` spark bank.
const SPARK: SpriteAssetId = SpriteAssetId(1);
/// Selects the `HAHEN1` fragment bank.
const FRAGMENT: SpriteAssetId = SpriteAssetId(2);
/// Selects the `KEMU1` puff bank.
const PUFF: SpriteAssetId = SpriteAssetId(3);

/// Selects the frame whose origin is the world origin.
const WORLD: usize = 0;
/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 35;
/// Defines the number of trail ticks.
const TRAIL_TICKS: u32 = 12;
/// Defines the number of fragment draws.
const FRAGMENT_TICKS: i32 = 15;

/// Defines the camera focus moves of branch ages 7..=13, one per view frame from age 8.
///
/// Native focus Y `-32` on odd ages and `+32` on even ages becomes Bevy Y
/// `-y * 0.01`.
const SHAKE: CameraRecipe = CameraRecipe {
    ticks: 7,
    samples: Cow::Borrowed(&[
        focus(0.32),
        focus(-0.32),
        focus(0.32),
        focus(-0.32),
        focus(0.32),
        focus(-0.32),
        focus(0.32),
    ]),
};

/// Returns a camera offset that moves the focus by `y` Bevy world units.
const fn focus(y: f32) -> CameraOffset {
    CameraOffset {
        focus: Vec3::new(0.0, y, 0.0),
        ..CameraOffset::ZERO
    }
}

/// Holds a recipient branch's captured points and trail.
#[derive(Clone)]
struct Lane {
    /// Native source point `S` on the ground.
    source: IVec3,
    /// Native recipient point `T`.
    target: IVec3,
    /// Native trail point on the ground.
    trail: IVec3,
    /// Native trail step per tick.
    step: IVec3,
    /// Trail meshes as native point, trail tick and draw count.
    meshes: Vec<(IVec3, i32, i32)>,
}

/// Plays recipient-spaced shock trails, blasts, fragments and result reveals.
#[derive(Clone)]
struct Geki1 {
    /// Branch state keyed by recipient index, absent without source or recipient points.
    lanes: Vec<(usize, Lane)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Geki1 = Geki1 { lanes: Vec::new() };

impl EffectBehavior for Geki1 {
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
                0x173,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .map(|source| native(source.position));
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| native(point.position));
                if let Some((source, target)) = source.zip(target) {
                    let ground = IVec3::new(source.x, 0, source.z);
                    self.lanes.push((
                        recipient,
                        Lane {
                            source: ground,
                            target,
                            trail: ground,
                            // Integer division truncates the X/Z tenth toward zero.
                            step: IVec3::new(
                                (target.x - source.x) / 10,
                                0,
                                (target.z - source.z) / 10,
                            ),
                            meshes: Vec::new(),
                        },
                    ));
                }
            }
            let Some((_, lane)) = self.lanes.iter_mut().find(|(owner, _)| *owner == recipient)
            else {
                continue;
            };
            let mut operations = Vec::new();
            // The actor-pool blasts of ages 7..=13 draw from the next tick.
            if (8..15).contains(&age) {
                let offset = jitter(context, 600);
                operations.push(sprite_at(
                    BLAST,
                    2,
                    lane.target + offset,
                    SpritePlayback::Bank,
                    2.0,
                ));
                let offset = jitter(context, 800);
                operations.push(sprite_at(
                    SPARK,
                    24,
                    lane.target + offset,
                    SpritePlayback::Bank,
                    2.0,
                ));
            }
            if age == 8 {
                operations.push(EffectOperation::Camera(SHAKE));
            }
            if age == 10 {
                for _ in 0..8 {
                    let point = IVec3::new(
                        lane.target.x + context.random.random_range(-200..200),
                        0,
                        lane.target.z + context.random.random_range(-200..200),
                    );
                    let group = context.random.random_range(0..20);
                    operations.push(fragment(context, point, group));
                }
                operations.push(EffectOperation::sound(SoundRecipe::center(FRAGMENT_SOUND)));
            }
            if age < TRAIL_TICKS {
                lane.meshes.push((lane.trail, age as i32, 0));
                lane.trail += lane.step;
                let group = 4 + context.random.random_range(0..16);
                operations.push(fragment(context, lane.trail, group));
                let puff = IVec3::new(
                    lane.trail.x + context.random.random_range(-300..300),
                    0,
                    lane.trail.z + context.random.random_range(-300..300),
                );
                operations.push(sprite_at(PUFF, 8, puff, SpritePlayback::Bank, 2.0));
            }
            for (point, tick, draws) in &mut lane.meshes {
                // The direction runs from the source to the mesh on the ground.
                if let Some(basis) = direction_basis((*point - lane.source).as_vec3()) {
                    let scale = Q12(0xe00 + 0x180 * *tick).to_f32();
                    operations.push(EffectOperation::Mesh(MeshRecipe {
                        anchor: EffectAnchor::frame(WORLD, world(*point)).unshifted(),
                        mesh: SHOCK,
                        animation: MeshAnimation::Samples(Arc::new([MeshSample {
                            transform: Transform {
                                rotation: from_native_matrix(&basis)
                                    * euler_yxz(IVec3::new(0x400, -0x400, 0)),
                                scale: Vec3::splat(scale),
                                ..Transform::IDENTITY
                            },
                            // Direct control `0x60 - 0x18 * age` modulates the colors.
                            display_mix: color::keep(color::modulation(0x60 - 0x18 * *draws)),
                            ..MeshSample::IDENTITY
                        }])),
                        ..MeshRecipe::DEFAULT
                    }));
                }
                *draws += 1;
            }
            lane.meshes.retain(|(_, _, draws)| *draws < 4);
            if age == 12 {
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

/// Samples a native offset in `[-half, half - 1]` per axis.
fn jitter(context: &mut EffectContext, half: i32) -> IVec3 {
    IVec3::new(
        context.random.random_range(-half..half),
        context.random.random_range(-half..half),
        context.random.random_range(-half..half),
    )
}

/// Builds a camera-facing sprite of `bank` at native `point` with uniform Q12-derived `scale`.
fn sprite_at(
    bank: SpriteAssetId,
    palette: u8,
    point: IVec3,
    playback: SpritePlayback,
    scale: f32,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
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
    })
}

/// Builds a bouncing fragment at native ground point `point` holding `HAHEN1` group `group`.
fn fragment(context: &mut EffectContext, point: IVec3, group: usize) -> EffectOperation {
    let angle = context.random.random_range(0..0x1000);
    let mut velocity = IVec3::new(
        Trig::F64RoundMasked.cos(Angle(angle)).mul(100),
        -100 - context.random.random_range(0..200),
        Trig::F64RoundMasked.sin(Angle(angle)).mul(100),
    );
    let mut position = IVec3::ZERO;
    let mut path = Vec::with_capacity(FRAGMENT_TICKS as usize);
    for _ in 0..FRAGMENT_TICKS {
        path.push(world(position));
        position += velocity;
        if position.y > 0 {
            position.y = 0;
            velocity.y = -velocity.y;
        }
        velocity.y += 20;
    }
    // Native Q12 scale 0x1400 for groups 0..=3 and 0x2000 for 4..=19.
    let scale = if group < 4 { 1.25 } else { 2.0 };
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world(point)).unshifted(),
            assets: SpriteChoice::Fixed(FRAGMENT),
            palettes: SpriteChoice::Fixed(1),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(group),
                ticks: FRAGMENT_TICKS as u16,
            },
            scale: SpriteScale::uniform(scale),
            rotation: SpriteRotation {
                phase: SpriteAngle::Random,
                // Native view Y reverses, so roll +0x200 per tick turns negative.
                speed: -angular_rate(0x200 as f32),
            },
            // Native RGB 128 through draw 7, then (15 - age) * 16 to 16 at draw 14.
            color: SpriteColor::Fade {
                from: Vec4::ONE,
                to: Vec3::splat(color::modulation(16)).extend(1.0),
                start: 7,
                end: 14,
            },
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}
