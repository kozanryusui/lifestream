//! Defines REITO's freezing blast: ice shards fly from the acting enemy and an ice block forms and shatters at each recipient.
//!
//! Cold Snap plays this effect. [`Reito`] runs a branch for each result
//! recipient, starting four ticks apart. Positions are native absolute
//! points; native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`. The
//! root plays sound `0x65` at the acting enemy and tints the arena toward
//! the stage color `(0, 0, 0x40)` with a stage fade to Q12 `0xc00` over ten
//! ticks.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the source `S` (attachment selector 6) and the recipient point `T`, and starts the `HASSYA` flash at `S'`. |
//! | 0..=14 | Starts three `GAN1` shards each tick. |
//! | 9..=17 | Starts a `BAKU1` burst near `T` each tick. |
//! | 13 | Starts the ice block at `T` and the smoke above it; plays sound `0x187` at the recipient. |
//! | 65 | Reveals the recipient's result. |
//! | 69 | Requests a stage fade to zero over ten ticks. |
//! | 70 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Parts
//!
//! - Direction: `D` is the direction basis of `trunc((T - S) / 8)` and
//!   `S' = S + D * (0, 0, 200)`.
//! - Flash: `HASSYA` cycles its four groups for 20 ticks at `S'`, turned by
//!   `D` times native Euler `(0, -0x400, 0)` at Q12 scale `0x1200`.
//! - Shards: shard `k` of branch age `a` starts at
//!   `S' + D * (cos(p) * 80 >> 12, sin(p) * 80 >> 12, r)` with
//!   `p = 0x200 * a + 0x555 * k` and random `r` in `[-50, 49]`. It draws
//!   7 ticks, moving by `trunc((T - S') / 8)` after each draw, turned by `D`
//!   times native Euler `(-0x400, 0, 0)` at Q12 scale `0x400`.
//! - Bursts: `BAKU1` plays its groups once at Q12 scale `0x1000`, at a
//!   native offset in `[-400, 399]` per axis.
//! - Ice block (60 ticks): ages 0..=29 draw `KO1..8` (index `age >> 1`,
//!   holding `KO8` from age 16) at Q12 scale `0x2800`, mixing toward black by
//!   8 of 255. Ages 30..=59 draw the compiled 80-triangle block
//!   additively at the same scale. Triangles start falling in groups of
//!   four, ordered by the descending native Y of their first corner. On
//!   block age `30 + n`, triangle rank `r` with `t = r / 4` has fallen
//!   `20 * max(n - t, 0)` native units and keeps gray
//!   `max(128 - 16 * max(n - t, 0), 0)` of 128.
//! - Smoke (15 ticks, age `a`): two `KEMU` meshes at `T - (0, 0x578, 0)`
//!   turn by native Euler `(0, 256a, 0)` and `(0, -256a, 0)`, at Q12 Y scale
//!   `0x3000` and X/Z scales `(s * 0x4000 + 0x2000) >> 12` and
//!   `(s * 0x3000 + 0x2000) >> 12` with `s = sin(128a)`. They keep 64 of
//!   255 of their colors and mix toward black: they keep the black tint that
//!   the ice block draw sets before them on each tick. The smoke moves 190 native units down after each
//!   draw, then starts three lights at its new point.
//! - Lights: `JO_1` plays its eight groups once at Q12 scale `0x2000` on a
//!   circle of radius `(s * 800 + 400) >> 12` around their start point, from
//!   a random phase. After each draw the phase advances by `0x100` and the
//!   center rises 50 native units.
//!
//! # Differences
//!
//! - (d) The original keeps the direction basis, the triangle order cursor
//!   and the triangle states in storage that all branches share; each
//!   branch here has its own, so one branch's block breaks at its own pace.

mod data;

use super::fade::{stage_fade, FadeRequest};
use crate::native::{native, word, world};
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
        ArenaFadeRecipe, ArenaTarget, BasisFrame, EffectAnchor, EffectOperation, FragmentFace,
        FragmentFade, FragmentPath, FragmentPose, FragmentRecipe, FragmentSnapshot, FrameHeading,
        FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection, SoundRecipe,
        SpriteAssetId, SpriteBasis, SpriteChoice, SpriteOrientation, SpritePlayback, SpriteRecipe,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::TexturedFace,
};
use lifestream_render::model::ModelDepth;

use crate::direction_basis;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, sync::Arc};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares a mesh at the native descriptor multiplier 25.
const fn mesh(asset: usize, path: &'static str, cull: bool) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        cull,
        ..MeshSource::new(asset, path, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a sprite bank of `groups` groups on `texture` with palette row `palette`.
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

/// Declares REITO's meshes, the compiled ice block, sprite banks and its dispatch entry.
///
/// Palette rows are each table's packed palette `>> 6` minus its texture's
/// palette origin: `BAKU1` 482 on 482, `HASSYA` 481 on 481, `JO_1` 485 on the
/// stage page `seffect1` at 480, the ice block 484 on 484.
pub(crate) static REITO: EffectScript = EffectScript {
    name: "reito",
    assets: &[
        mesh(GAN.0, "ff7/data/battle/special/reito/gan1.rsd", true),
        mesh(1, "ff7/data/battle/special/reito/ko1.rsd", false),
        mesh(2, "ff7/data/battle/special/reito/ko2.rsd", false),
        mesh(3, "ff7/data/battle/special/reito/ko3.rsd", false),
        mesh(4, "ff7/data/battle/special/reito/ko4.rsd", false),
        mesh(5, "ff7/data/battle/special/reito/ko5.rsd", false),
        mesh(6, "ff7/data/battle/special/reito/ko6.rsd", false),
        mesh(7, "ff7/data/battle/special/reito/ko7.rsd", false),
        mesh(8, "ff7/data/battle/special/reito/ko8.rsd", false),
        // KEMU.TIM lies outside the effect folder.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                KEMU.0,
                "ff7/data/battle/special/reito/kemu.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Lmd(LmdSource {
            asset: BLOCK,
            mesh: LmdGeometry::Table(&data::FRACTURE),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/special/reito/ko-2.tex"),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        bank(
            BAKU.0,
            "ff7/data/battle/special/reito/baku1.s",
            "ff7/data/battle/special/reito/baku1.tex",
            16,
            0,
        ),
        bank(
            LIGHT.0,
            "ff7/data/battle/special/reito/jo_1.s",
            "ff7/data/battle/seffect1.tex",
            8,
            5,
        ),
        bank(
            HASSYA.0,
            "ff7/data/battle/special/reito/hassya.s",
            "ff7/data/battle/special/reito/hassya.tex",
            4,
            0,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the `GAN1` shard mesh.
const GAN: MeshAssetId = MeshAssetId(0);
/// Selects the `KEMU` smoke mesh.
const KEMU: MeshAssetId = MeshAssetId(9);
/// Selects the compiled ice block.
const BLOCK: MeshAssetId = MeshAssetId(10);
/// Selects the `BAKU1` burst bank.
const BAKU: SpriteAssetId = SpriteAssetId(0);
/// Selects the `JO_1` light bank.
const LIGHT: SpriteAssetId = SpriteAssetId(1);
/// Selects the `HASSYA` flash bank.
const HASSYA: SpriteAssetId = SpriteAssetId(2);

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 70;
/// Defines the branch age that starts the ice block and the smoke.
const BLOCK_AGE: u32 = 13;
/// Defines the number of ice block ticks that draw the `KO` meshes.
const SOLID_TICKS: u32 = 30;
/// Defines the number of compiled block draws.
const SHATTER_TICKS: u16 = 30;
/// Selects the frame whose origin is the world origin.
const WORLD: usize = 0;

/// Holds a recipient branch's captured points and its smoke.
#[derive(Clone)]
struct Lane {
    /// Native recipient point `T`.
    target: IVec3,
    /// Native flash point `S'`.
    source: IVec3,
    /// Bevy rotation of the direction basis `D`.
    basis: Quat,
    /// Native smoke point and draw count, present from branch age 13.
    smoke: Option<(IVec3, u32)>,
}

/// Plays recipient-spaced ice shards, ice blocks and result reveals.
#[derive(Clone)]
struct Reito {
    /// Branch state keyed by recipient index, absent without source or recipient points.
    lanes: Vec<(usize, Lane)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Reito = Reito { lanes: Vec::new() };

impl EffectBehavior for Reito {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            let mut requests = vec![FadeRequest {
                age: 0,
                target: 0xc00,
                ticks: 10,
            }];
            requests.extend((0..context.recipients as u32).map(|branch| FadeRequest {
                age: 4 * branch + BRANCH_TICKS - 1,
                target: 0,
                ticks: 10,
            }));
            let samples = stage_fade(&requests);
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
                0x65,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
            root.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    // Stage color bytes (0, 0, 0x40).
                    color: color::flat_rgb(IVec3::new(0, 0, 0x40)),
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                if let Some(lane) = capture(context, recipient) {
                    self.lanes.push((recipient, lane));
                }
            }
            let Some((_, lane)) = self.lanes.iter_mut().find(|(owner, _)| *owner == recipient)
            else {
                continue;
            };
            let mut operations = Vec::new();
            if age == 0 {
                operations.push(EffectOperation::Sprite(SpriteRecipe {
                    anchor: EffectAnchor::frame(WORLD, world(lane.source)).unshifted(),
                    assets: SpriteChoice::Fixed(HASSYA),
                    palettes: SpriteChoice::Fixed(0),
                    playback: SpritePlayback::Cycle { ticks: 20 },
                    // Native Q12 scale 0x1200 is 1.125.
                    scale: SpriteScale::uniform(1.125),
                    orientation: sheet(lane.basis * euler_yxz(IVec3::new(0, -0x400, 0))),
                    ..SpriteRecipe::DEFAULT
                }));
            }
            if age < 15 {
                // The native step trunc((T - S') / 8) holds for every shard of the branch.
                let step = (lane.target - lane.source) / 8;
                for shard in 0..3 {
                    let phase = 0x200 * age as i32 + 0x555 * shard;
                    let offset = IVec3::new(
                        TRIG.cos(Angle(phase)).mul(80),
                        TRIG.sin(Angle(phase)).mul(80),
                        context.random.random_range(-50..50),
                    );
                    let start = lane.source + native(lane.basis * world(offset));
                    operations.push(EffectOperation::Mesh(MeshRecipe {
                        anchor: EffectAnchor::frame(WORLD, world(start)).unshifted(),
                        mesh: GAN,
                        animation: MeshAnimation::Samples(
                            (0..7)
                                .map(|draw| MeshSample {
                                    transform: Transform {
                                        translation: world(step * draw),
                                        rotation: lane.basis * euler_yxz(IVec3::new(-0x400, 0, 0)),
                                        // Native Q12 scale 0x400 is 0.25.
                                        scale: Vec3::splat(0.25),
                                    },
                                    ..MeshSample::IDENTITY
                                })
                                .collect(),
                        ),
                        ..MeshRecipe::DEFAULT
                    }));
                }
            }
            if (9..18).contains(&age) {
                let offset = IVec3::new(
                    context.random.random_range(-400..400),
                    context.random.random_range(-400..400),
                    context.random.random_range(-400..400),
                );
                operations.push(sprite(
                    BAKU,
                    0,
                    lane.target + offset,
                    1.0,
                    VectorSpread::Fixed { value: Vec3::ZERO },
                    None,
                ));
            }
            if age == BLOCK_AGE {
                lane.smoke = Some((lane.target - IVec3::new(0, 0x578, 0), 0));
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x187,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )));
            }
            if let Some(block) = age
                .checked_sub(BLOCK_AGE)
                .filter(|block| *block < SOLID_TICKS)
            {
                // KO1..8 by block age >> 1; KO8 holds from block age 16.
                let index = (block >> 1).min(7) as usize + 1;
                operations.push(mesh_draw(
                    MeshAssetId(index),
                    lane.target,
                    Quat::IDENTITY,
                    // Native Q12 scale 0x2800 is 2.5.
                    Vec3::splat(2.5),
                    // Fade control 0x80 keeps 255 - (0x80 >> 4) = 247 of 255 toward black.
                    color::keep(color::inverse_level(0x80)),
                ));
            }
            if age == BLOCK_AGE + SOLID_TICKS {
                let mut block = FragmentRecipe::new(BLOCK.0, SHATTER_TICKS);
                block.snapshot = FragmentSnapshot::Geometry {
                    anchor: EffectAnchor::frame(WORLD, world(lane.target)).unshifted(),
                    offset: Vec3::ZERO,
                    shape: 0.0,
                };
                block.scale = 2.5;
                block.motion.path = Some(&SHATTER);
                block.release.mode = FragmentFade::Constant;
                operations.push(EffectOperation::Fragments(block));
            }
            if let Some((point, draws)) = lane.smoke.as_mut().filter(|(_, draws)| *draws < 15) {
                let a = *draws as i32;
                let s = TRIG.sin(Angle(128 * a));
                // The additive constant sits inside the shift: (s * k + 0x2000) >> 12.
                for (sign, width) in [(1, 0x4000), (-1, 0x3000)] {
                    let horizontal = Q12(s.mul(width) + 2).to_f32();
                    operations.push(mesh_draw(
                        KEMU,
                        *point,
                        euler_yxz(IVec3::new(0, sign * 256 * a, 0)),
                        Vec3::new(horizontal, 3.0, horizontal),
                        // Direct control 32 keeps 64 of 255 toward the black tint that the ice block leaves.
                        color::keep(color::modulation(32)),
                    ));
                }
                point.y += 190;
                let radius = word(Q12(s.0 * 800 + 400).floor());
                for _ in 0..3 {
                    let phase = context.random.random_range(0..0x1000);
                    let path: Vec<Vec3> = (0..8)
                        .map(|draw| {
                            let angle = phase + 0x100 * draw;
                            world(IVec3::new(
                                TRIG.cos(Angle(angle)).mul(radius),
                                -50 * draw,
                                TRIG.sin(Angle(angle)).mul(radius),
                            ))
                        })
                        .collect();
                    let first = path.first().cloned().unwrap_or(Vec3::ZERO);
                    operations.push(sprite(
                        LIGHT,
                        5,
                        *point,
                        2.0,
                        VectorSpread::Fixed { value: first },
                        Some(path),
                    ));
                }
                *draws += 1;
            }
            if age == 65 {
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

/// Captures recipient `recipient`'s branch points from the tick's actor points.
fn capture(context: &EffectContext, recipient: usize) -> Option<Lane> {
    let source = native(
        context
            .source
            .as_ref()
            .and_then(|source| source.attachments.get(6).cloned().flatten())?,
    );
    let target = native(
        context
            .recipient_points
            .get(recipient)
            .and_then(|point| point.as_ref())?
            .position,
    );
    let basis = direction_basis(((target - source) / 8).as_vec3())
        .map(|basis| from_native_matrix(&basis))?;
    let flash = source + native(basis * world(IVec3::new(0, 0, 200)));
    Some(Lane {
        target,
        source: flash,
        basis,
        smoke: None,
    })
}

/// Returns a world-sheet orientation for the Bevy rotation `rotation`.
fn sheet(rotation: Quat) -> SpriteOrientation {
    let (y, x, z) = rotation.to_euler(EulerRot::YXZ);
    SpriteOrientation::Euler {
        basis: SpriteBasis::Frame(BasisFrame::Anchor),
        angles: VectorSpread::Fixed {
            value: Vec3::new(x, y, z),
        },
        rates: VectorSpread::Fixed { value: Vec3::ZERO },
    }
}

/// Builds a one-tick mesh at native `point` with Bevy `rotation`, `scale` and display mix `mix`.
fn mesh_draw(
    mesh: MeshAssetId,
    point: IVec3,
    rotation: Quat,
    scale: Vec3,
    mix: Vec4,
) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(WORLD, world(point)).unshifted(),
        mesh,
        animation: MeshAnimation::Samples(Arc::new([MeshSample {
            transform: Transform {
                rotation,
                scale,
                ..Transform::IDENTITY
            },
            display_mix: mix,
            ..MeshSample::IDENTITY
        }])),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a camera-facing sprite that plays its bank once at native `point` with uniform `scale`.
///
/// `position` is the first offset; `path` lists the offsets for each battle
/// frame in Bevy world units, absent for a fixed sprite.
fn sprite(
    bank: SpriteAssetId,
    palette: u8,
    point: IVec3,
    scale: f32,
    position: VectorSpread,
    path: Option<Vec<Vec3>>,
) -> EffectOperation {
    let mut recipe = ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world(point)).unshifted(),
            assets: SpriteChoice::Fixed(bank),
            palettes: SpriteChoice::Fixed(palette),
            playback: SpritePlayback::Bank,
            scale: SpriteScale::uniform(scale),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position,
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    };
    if let Some(path) = path {
        recipe.integrator = ParticleIntegrator::Path(Arc::from(path));
    }
    EffectOperation::ParticleBurst(recipe)
}

/// Drops the compiled block's triangles in order of their first corner's height.
#[derive(Debug)]
struct Shatter;

/// Supplies the block's fall path.
static SHATTER: Shatter = Shatter;

impl FragmentPath for Shatter {
    fn poses(
        &self,
        faces: &[FragmentFace],
        _random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        ensure!(
            faces.len() == data::FRACTURE.textured.len(),
            "REITO block expects the compiled triangles"
        );
        let mut order = Vec::with_capacity(faces.len());
        for (index, face) in data::FRACTURE.textured.iter().enumerate() {
            let TexturedFace::Triangle { vertices, .. } = face else {
                bail!("REITO block faces are triangles");
            };
            let [_, height, _] = data::FRACTURE_POSITIONS
                .get(usize::from(vertices[0]))
                .context("REITO block vertex is absent")?;
            order.push((*height, index));
        }
        // A stable sort by descending native Y keeps the lowest face index first among ties.
        order.sort_by_key(|b| std::cmp::Reverse(b.0));
        let mut ranks = vec![0; order.len()];
        for (rank, (_, face)) in order.into_iter().enumerate() {
            if let Some(slot) = ranks.get_mut(face) {
                *slot = rank;
            }
        }
        Ok(ranks
            .into_iter()
            .map(|rank| {
                let start = (rank / 4) as i32;
                (0..i32::from(SHATTER_TICKS))
                    .map(|draw| {
                        let steps = (draw - start).max(0);
                        let gray = (128 - 16 * steps).max(0);
                        FragmentPose {
                            // Native +Y points down; mesh-local Bevy Y is -0.01 per native unit.
                            translation: Vec3::new(0.0, -0.2 * steps as f32, 0.0),
                            rotation: Quat::IDENTITY,
                            scale: Vec3::ONE,
                            darkness: 1.0 - color::modulation(gray),
                            texture_offset: Vec2::ZERO,
                        }
                    })
                    .collect()
            })
            .collect())
    }
}
