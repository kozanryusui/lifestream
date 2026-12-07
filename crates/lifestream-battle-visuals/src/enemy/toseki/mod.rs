//! Defines TOSEKI, a tumbling stone that flies from the acting enemy to each recipient and breaks apart.
//!
//! Rock Toss plays [`TOSEKI`](crate::enemy::toseki::TOSEKI). [`Toseki`] starts a recipient branch
//! every four ticks. Each branch captures the acting enemy's attachment selector 15 and the
//! recipient's attachment selector 10 on its age 0.
//!
//! # Timeline
//!
//! Ages are branch ages; branch `n` starts on invocation age `4 * n`.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Starts the stone at the source and a `HIT1` puff that rises from the source. |
//! | 0..=19 | Draws the whole stone and moves it by `trunc((target - source) / 20)` after each draw. |
//! | 20 | Starts ten `HIT1` puffs at the recipient, reveals the result and plays sound `0x14` at the recipient. |
//! | 20..=27 | Draws the stone's twenty triangles breaking apart. |
//! | 30 | Ends the branch. |
//!
//! Invocation age 0 plays sound `0x163` at the acting enemy.
//!
//! # Stone
//!
//! The stone is the compiled mesh in [`data::STONE`] at Q12 scale `0xa00`,
//! drawn with source alpha. On draw `a` of the flight it turns by native
//! Euler X `-128 * a` and lies `-(sin(0x66 * a) * 2000 >> 12)` native units
//! from its saved point on Y. The flight writes its angle to a cast-wide
//! rotation.
//!
//! On break draw `b = age - 20` the stone keeps its saved point and turns by
//! the cast-wide rotation, which a later recipient's flight can still change.
//! Triangle `i` turns by native Euler X `b << 8` about its centroid `c` (the
//! truncated mean of its corners) and moves to `c + d[i]`, all before the
//! stone's scale and rotation. The triangles draw additively at gray
//! `128 - 16 * b`, which the textured path doubles. After each break draw
//! every displacement `d` gains its velocity.
//!
//! The cast shares the twenty displacements, which start at zero, and their
//! velocities: `(0, 0, 600)` turned by random native Euler X and Y angles.
//! Overlapping breaks advance them together.
//!
//! # Puffs
//!
//! A `HIT1` puff faces the camera at Q12 scale `0x2000` and draws its groups
//! in age order. After each draw its velocity shrinks to
//! `trunc(v * 0xc0 / 0x100)` and it moves. The source puff starts at
//! velocity `(0, -80, 0)`; the recipient puffs start at `(0, 0, 400)` turned
//! by random native Euler X and Y angles.
//!
//! # Differences
//!
//! - The `HIT1` table's packed palette `0x7848` selects row 1, which the PC
//!   texture lacks; its single palette is the one the original loads there.
//! - Branches update in creation order. The original updates them in
//!   callback slot order, which can differ when a free slot is reused (slot
//!   order).

mod data;

use crate::native::{native, world_float};
use crate::random::rand15;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, LmdGeometry, LmdSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteRecipe,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::{MeshTable, TexturedFace},
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares a break triangle mesh from [`data::FACES`].
///
/// Descriptor flags `0x7c39` select the additive blend of the break.
macro_rules! face {
    ($index:literal) => {
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(1 + $index),
            mesh: LmdGeometry::Table(&data::FACES[$index]),
            uv_size: None,
            held_quads: 0,
            texture: Some(STONE_TEXTURE),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        })
    };
}

/// Declares the stone, its break triangles, the puff bank and the dispatch entry.
///
/// The stone's texture identifier `0x7808` selects palette row 0.
pub(crate) static TOSEKI: EffectScript = EffectScript {
    name: "toseki",
    assets: &[
        // Descriptor flags 0x7c3c draw by source alpha.
        EffectAsset::Lmd(LmdSource {
            asset: STONE,
            mesh: LmdGeometry::Table(&data::STONE),
            uv_size: None,
            held_quads: 0,
            texture: Some(STONE_TEXTURE),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        face!(0),
        face!(1),
        face!(2),
        face!(3),
        face!(4),
        face!(5),
        face!(6),
        face!(7),
        face!(8),
        face!(9),
        face!(10),
        face!(11),
        face!(12),
        face!(13),
        face!(14),
        face!(15),
        face!(16),
        face!(17),
        face!(18),
        face!(19),
        EffectAsset::Sprite(SpriteSource::new(
            PUFF.0,
            "ff7/data/battle/special/toseki/hit1.s",
            SpriteTextures::Single("ff7/data/battle/special/toseki/hit1.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Defines the stone texture.
const STONE_TEXTURE: &str = "ff7/data/battle/special/toseki/isi.tex";
/// Identifies the whole stone mesh; the break triangles follow as meshes 1..=20.
const STONE: MeshAssetId = MeshAssetId(0);
/// Identifies the `HIT1` puff bank.
const PUFF: SpriteAssetId = SpriteAssetId(0);
/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Defines the recipient branch spacing.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines a branch's duration in battle frames.
const BRANCH_TICKS: u32 = 30;
/// Defines the flight draws.
const FLIGHT_TICKS: u32 = 20;
/// Defines the last stone draw age plus one.
const STONE_TICKS: u32 = 28;
/// Defines the draws of a puff.
const PUFF_TICKS: usize = 8;
/// Defines the stone's Q12 scale `0xa00`.
const SCALE: f32 = Q12(0xa00).to_f32();

/// Plays the recipient branches, the shared break state and the result reveals.
///
/// Action bindings must supply the acting actor's attachment selector 15 and
/// each recipient's attachment selector 10.
#[derive(Clone)]
struct Toseki {
    /// Stone state of each branch, captured on its age 0.
    stones: Vec<Option<Stone>>,
    /// Cast-wide native X angle that the latest flight draw wrote.
    angle: i32,
    /// Cast-wide native triangle displacements.
    displacements: Vec<IVec3>,
    /// Cast-wide native triangle velocities per tick.
    velocities: Vec<IVec3>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Toseki = Toseki {
    stones: Vec::new(),
    angle: 0,
    displacements: Vec::new(),
    velocities: Vec::new(),
};

/// Stores a branch's stone.
#[derive(Clone)]
struct Stone {
    /// Native saved stone point.
    point: IVec3,
    /// Native flight step per tick.
    step: IVec3,
    /// Native recipient point.
    target: IVec3,
}

/// Turns native `(0, 0, length)` by random native Euler X and Y angles: `Ry * Rx` on the vector.
fn launch(context: &mut EffectContext, length: i32) -> IVec3 {
    let (sin_x, cos_x) = TRIG.sin_cos(Angle(rand15(&mut context.random)));
    let (sin_y, cos_y) = TRIG.sin_cos(Angle(rand15(&mut context.random)));
    // Rx maps (0, 0, l) to (0, -sin_x * l, cos_x * l); Ry then turns Z into X.
    let z = cos_x.mul(length);
    IVec3::new(sin_y.mul(z), (-sin_x).mul(length), cos_y.mul(z))
}

/// Builds a one-tick clip of `mesh` at native `point`.
fn draw(mesh: MeshAssetId, point: IVec3, sample: MeshSample) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
        mesh,
        animation: MeshAnimation::Samples(Arc::new([sample])),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a puff at native `point` with native birth velocity `velocity`.
fn puff(point: IVec3, mut velocity: IVec3) -> EffectOperation {
    let mut offset = IVec3::ZERO;
    let mut path = Vec::with_capacity(PUFF_TICKS);
    for _ in 0..PUFF_TICKS {
        path.push(world_float(offset));
        // Integer division truncates toward zero, as the original's signed scaling does.
        velocity = velocity * 0xc0 / 0x100;
        offset += velocity;
    }
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
            assets: SpriteChoice::Fixed(PUFF),
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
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

impl Toseki {
    /// Draws the stone of `stone` on branch age `age` and advances the shared state.
    fn stone(&mut self, stone: &mut Stone, age: u32) -> Vec<EffectOperation> {
        if age < FLIGHT_TICKS {
            let age = age as i32;
            let (sine, _) = TRIG.sin_cos(Angle(0x66 * age));
            let lift = IVec3::new(0, -(sine.mul(2000)), 0);
            self.angle = -128 * age;
            let operation = draw(
                STONE,
                stone.point + lift,
                MeshSample {
                    transform: Transform {
                        rotation: euler_yxz(IVec3::new(self.angle, 0, 0)),
                        scale: Vec3::splat(SCALE),
                        ..Transform::IDENTITY
                    },
                    ..MeshSample::IDENTITY
                },
            );
            stone.point += stone.step;
            return vec![operation];
        }
        let late = (age - FLIGHT_TICKS) as i32;
        let root = euler_yxz(IVec3::new(self.angle, 0, 0));
        let turn = euler_yxz(IVec3::new(late << 8, 0, 0));
        let kept = color::modulation(128 - 16 * late);
        let mut operations = Vec::with_capacity(data::FACES.len());
        for (index, face) in data::FACES.iter().enumerate() {
            let Some(centroid) = centroid(face) else {
                continue;
            };
            let displacement = self.displacements.get(index).cloned().unwrap_or_default();
            let centroid = world_float(centroid);
            // world = point + root * s * (c + d + turn * (x - c)).
            let translation =
                root * (SCALE * (centroid + world_float(displacement) - turn * centroid));
            operations.push(draw(
                MeshAssetId(1 + index),
                stone.point,
                MeshSample {
                    transform: Transform {
                        translation,
                        rotation: root * turn,
                        scale: Vec3::splat(SCALE),
                    },
                    display_mix: color::keep(kept),
                    ..MeshSample::IDENTITY
                },
            ));
        }
        for (displacement, velocity) in self.displacements.iter_mut().zip(&self.velocities) {
            *displacement += *velocity;
        }
        operations
    }
}

/// Returns the native centroid of a single-triangle table: the corner mean, truncated toward zero.
fn centroid(face: &MeshTable) -> Option<IVec3> {
    let TexturedFace::Triangle { vertices, .. } = face.textured.first()? else {
        return None;
    };
    let mut sum = IVec3::ZERO;
    for vertex in vertices {
        let [x, y, z] = *face.positions.get(usize::from(*vertex))?;
        sum += IVec3::new(i32::from(x), i32::from(y), i32::from(z));
    }
    Some(sum / 3)
}

impl EffectBehavior for Toseki {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut root = Vec::new();
        if context.age == 0 {
            self.stones = vec![None; context.recipients];
            self.displacements = vec![IVec3::ZERO; data::FACES.len()];
            self.velocities = (0..data::FACES.len())
                .map(|_| launch(context, 600))
                .collect();
            root.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }));
            root.push(EffectOperation::sound(SoundRecipe::at(
                0x163,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        let mut branches = Vec::new();
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age >= BRANCH_TICKS {
                continue;
            }
            let mut operations = Vec::new();
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(15).cloned().flatten())
                    .context("toseki requires the acting actor's attachment selector 15")?;
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .and_then(|point| point.attachments.get(10).cloned().flatten())
                    .context("toseki requires the recipient's attachment selector 10")?;
                let (source, target) = (native(source), native(target));
                if let Some(slot) = self.stones.get_mut(recipient) {
                    *slot = Some(Stone {
                        point: source,
                        // The original divides 16-bit words and truncates toward zero.
                        step: (target - source) / 20,
                        target,
                    });
                }
                operations.push(puff(source, IVec3::new(0, -80, 0)));
            }
            let Some(mut stone) = self.stones.get(recipient).cloned().flatten() else {
                continue;
            };
            if age < STONE_TICKS {
                operations.extend(self.stone(&mut stone, age));
            }
            if age == FLIGHT_TICKS {
                for _ in 0..10 {
                    let velocity = launch(context, 400);
                    operations.push(puff(stone.target, velocity));
                }
                operations.push(EffectOperation::RevealRecipient);
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x14,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )));
            }
            if let Some(slot) = self.stones.get_mut(recipient) {
                *slot = Some(stone);
            }
            branches.push((recipient, operations));
        }
        let mut effect = context.branch(None, 0);
        effect.start_all(root)?;
        for (recipient, operations) in branches {
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
