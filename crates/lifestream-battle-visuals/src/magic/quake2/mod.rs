//! Defines Quake2, whose light columns and rock mesh rise at the targets before a rock disk breaks apart.
//!
//! [`Quake2`] counts the distinct target actors at age 0. Exactly one target
//! plays the single-target tree at the target's first attachment on the ground
//! with native radius `r = min(size + 0xe0, 0x76c)`. Zero or several targets
//! play the multiple-target tree at the midpoint of the targets' horizontal
//! placement bounds on the ground with `r = 0x460`. Both trees capture that
//! point as a frame with world axes and play every part in it.
//!
//! # Single-target timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x40` at the targets' center. |
//! | 1 | Starts the light column with cutoff 23, angle `0x100`, radius `r` and height step 186. |
//! | 5 | Starts the light column with cutoff 26, angle `0x900`, radius `r` and height step 195. |
//! | 18..=42 | Draws the `QUEIR` rock mesh: size step `p = r / 6`; it grows on mesh ages 0..=6, holds and shrinks after mesh age 18. |
//! | 36 | Reveals every result. |
//!
//! # Multiple-target timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0xd4` at the targets' center. |
//! | 1, 5, 10, 14 | Starts the light columns `(23, 0x100, 2240, 186)`, `(25, 0x900, 2240, 195)`, `(26, 0x100, 1120, 273)` and `(27, 0x900, 1120, 315)` as `(cutoff, angle, radius, height step)`. |
//! | 20, 26, 30 | Draws a ground quad at native `(r, r - r / 4)`, `(-r - r / 4, r - r / 8)` and `(r / 2, -r - r / 8)` from the center (X, Z). |
//! | 31..=62 | Draws the `QUEIR` rock mesh; its size grows by `trunc((r + 896) / 24) = 84` per mesh age through mesh age 24. |
//! | 31..=53 | Starts four stone sprites per age. |
//! | 63..=105 | Breaks the compiled rock disk apart. |
//! | 63 | Reveals every result. |
//!
//! # Parts
//!
//! - A light column draws `LIGHT_1` on light ages `0..=cutoff + 8` with native
//!   Euler `(0, angle - 32 * a, 0)`, X/Z scale `trunc((radius << 12) / 2500)`
//!   and Y scale `min(step * a, 0x1000)` in Q12. After the cutoff, control
//!   `128 - min((a - cutoff) * 16, 128)` mixes toward black by `1 - 2 * control / 255`.
//! - The rock mesh draws with Q12 scale `clamp((p << 12) / 1900, 0, 0x1000)`
//!   of its size `p`, sampled before the size changes.
//! - A ground quad draws the `LIGHT_5` quad additively on four ages with Q12
//!   scales `0x1000, 0x1000, 0x800, 0`.
//! - A stone sprite on mesh age `m` (`n = m + 1`, size `p = 84 * n`) sits at a
//!   native offset `(random % 2p - p, -(random % (p >> 3)), random % 2p - p)`.
//!   Its variant is `(v + i) & 3` for the age's random `v` and sprite `i`, its
//!   Q12 scale is `0x800 + 0x555 * (random & 3)` with camera-ray offset
//!   `-(scale >> 4)`. It draws eight ages; after each draw its native Y adds
//!   the velocity `32 * variant - 384 + 2 * n` and the velocity adds
//!   `random % 12 + 12 + n`. Ages 0..=3 draw the opaque `STONE` stream; ages
//!   4..=7 draw the additive stream with gray `0x80 - 0x20 * (age - 4)`.
//!
//! # Rock disk
//!
//! The 16 triangles and 80 quads start at their native positions. Each face
//! has its native centroid `c` (sums divided toward zero), the release delay
//! `d = trunc((c.x^2 + c.z^2) / 0x24b90)` and a random 15-bit value `v`: Euler
//! X step `16 * (v & 7)` (positive when `v & 0x800`), Euler Z step
//! `16 * ((v >> 3) & 7)` (positive when `v & 0x4080`) and rise step
//! `(28 - d) * (3 + (v & 1))`. Disk draw `k` has release value `b = k + 4`.
//! Each draw traverses the triangles, then the quads, with a fade value `f`
//! that starts at zero for each traversal:
//!
//! 1. A face with movement age `a >= 7` sets `f = (a - 7) * 0x060606` and stops
//!    drawing when `f >= 0x808081`.
//! 2. A released face (`d < b`) draws its rise from before the draw, then
//!    advances its X and Z angles (`Rx * Rz`), its rise and its age.
//! 3. A face with the new age below 7 draws opaque with gray `0x80`. Other
//!    faces draw additively with packed color `0x24808080 - f`, which keeps
//!    the `f` of an earlier face in the traversal. A borrow sets the raw
//!    texture bit, which draws the texture unchanged.
//!
//! # Packed color
//!
//! No worker of this effect sets a [packed color](crate#packed-color), so the
//! fading light columns mix toward black. The rock mesh control `128` keeps all
//! source colors.
//!
//! # Differences
//!
//! - The opaque stone stream keeps the blend that earlier draws leave, and the
//!   first stone ages keep the sprite color of earlier sprites. Lifestream
//!   draws the stones opaque with neutral color (state left by other draws).
//! - The disk rotation uses floating-point matrices instead of the original's
//!   Q12 sine table and truncated products, which differ by less than a native
//!   unit (fixed-point precision).

mod data;

use crate::native::{word, world};
use crate::random::{rand15, rand_mod};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, LmdGeometry, LmdSource, MeshSource, SpriteFrames, SpriteSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, EffectAnchor, EffectOperation, FragmentBlend, FragmentDraw, FragmentFace,
        FragmentFaces, FragmentFade, FragmentPath, FragmentPose, FragmentRecipe, FragmentSnapshot,
        FragmentSource, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, ParticleIntegrator, ParticleRecipe, SoundPlacement, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::{MeshTable, TexturedFace},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::sync::Arc;

/// Declares the light column, rock mesh, rock disk, ground quad and stone sprites.
///
/// The light column uses descriptor flags `0xb1`, which select additive
/// blending, with multiplier 25. The rock mesh draws opaque, with
/// multiplier 28. The disk
/// binds `QUEIR_1` twice: opaque packets read the opaque stream and
/// semitransparent packets the additive stream. The ground quad and the late
/// stone ages read additive streams; the early stone ages read an opaque stream.
pub(crate) static QUAKE2: EffectScript = EffectScript {
    name: "queir",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                LIGHT,
                "ff7/data/battle/magic/queir/light_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 28.0,
            ..MeshSource::new(
                ROCK,
                "ff7/data/battle/queir.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(TRIANGLES),
            mesh: LmdGeometry::Table(&data::TRIANGLES),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/queir_1.tex"),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(QUADS),
            mesh: LmdGeometry::Table(&data::QUADS),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/queir_1.tex"),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(GROUND),
            mesh: LmdGeometry::Table(&data::GROUND),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/light_5.tex"),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Sprite(SpriteSource::table(
            STONE,
            &data::STONES,
            SpriteTextures::Single("ff7/data/battle/magic/queir/stone.tex"),
            SpriteFrames::Range { start: 0, end: 4 },
            EffectBlend::Opaque,
        )),
        EffectAsset::Sprite(SpriteSource::table(
            FADING_STONE,
            &data::STONES,
            SpriteTextures::Single("ff7/data/battle/magic/queir/stone.tex"),
            SpriteFrames::Range { start: 0, end: 4 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&START),
};

/// Supplies the behavior before its age-0 plan.
static START: Quake2 = Quake2 {
    pending: Vec::new(),
    last: 0,
    reveal: 0,
};

/// Identifies the `LIGHT_1` column mesh.
const LIGHT: usize = 0;

/// Identifies the `QUEIR` rock mesh.
const ROCK: usize = 1;

/// Identifies the rock disk triangles.
const TRIANGLES: usize = 2;

/// Identifies the rock disk quads.
const QUADS: usize = 3;

/// Identifies the `LIGHT_5` ground quad.
const GROUND: usize = 4;

/// Identifies the opaque stone sprite bank.
const STONE: usize = 0;

/// Identifies the additive stone sprite bank.
const FADING_STONE: usize = 1;

/// Identifies the frame at the effect center with world axes.
const FRAME: usize = 0;

/// Defines the multiple-target tree's age that starts the rock mesh.
const RESULT_AGE: u32 = 31;

/// Defines the rock mesh age that starts the disk and reveals the results.
const DISK_AGE: u32 = 32;

/// Defines the number of disk draws, mesh ages 32..=74.
const DISK_TICKS: u16 = 43;

/// Defines the rock mesh size step of the multiple-target tree: `trunc((0x460 + 896) / 24)`.
const MULTIPLE_STEP: i32 = 84;

/// Plays Quake2 and reveals every result.
///
/// Action bindings must supply a recipient with an attachment for the
/// single-target tree.
#[derive(Clone)]
struct Quake2 {
    /// Invocation-owned operations in start order with their invocation ages.
    pending: Vec<(u32, EffectOperation)>,
    /// Invocation-owned last age that starts an operation or draws.
    last: u32,
    /// Invocation-owned age that reveals every result, set at age 0.
    reveal: u32,
}

/// Returns the Q12 rock mesh scale of size `p`.
fn rock_scale(size: i32) -> MeshSample {
    MeshSample::scaled(Q12(Q12::ratio(size, 1900).0.clamp(0, 0x1000)).to_f32())
}

/// Builds a light column with its cutoff, native angle, radius and Q12 height step.
fn light(cutoff: i32, angle: i32, radius: i32, step: i32) -> EffectOperation {
    let radial = Q12::ratio(radius, 2500).to_f32();
    let samples = (0..=cutoff + 8)
        .map(|age| {
            let control = 128 - ((age - cutoff) * 16).clamp(0, 128);
            MeshSample {
                transform: Transform {
                    translation: Vec3::ZERO,
                    rotation: euler_yxz(IVec3::new(0, angle - 32 * age, 0)),
                    scale: Vec3::new(radial, Q12((step * age).min(0x1000)).to_f32(), radial),
                },
                display_mix: color::keep(color::modulation(control)),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(LIGHT),
        anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the rock mesh from its scale samples.
fn rock(samples: Vec<MeshSample>) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(ROCK),
        anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a ground quad at a native X/Z offset from the center.
fn ground(x: i32, z: i32) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(GROUND),
        anchor: EffectAnchor::frame(FRAME, world(IVec3::new(x, 0, z))),
        animation: MeshAnimation::Samples(
            [1.0, 1.0, 0.5, 0.0].map(MeshSample::scaled).to_vec().into(),
        ),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a sprite of the stone bank `asset` along native center-frame positions.
fn stone(
    asset: usize,
    variant: usize,
    scale: i32,
    positions: &[IVec3],
    color: SpriteColor,
) -> Result<EffectOperation> {
    let path = positions
        .iter()
        .map(|point| world(*point))
        .collect::<Vec<_>>();
    let start = *path.first().context("stone path is empty")?;
    Ok(EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(asset)),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(variant),
                ticks: path.len() as u16,
            },
            color,
            anchor: EffectAnchor {
                radial: AnchorRadial::Fixed {
                    distance: -((scale >> 4) as f32) * BATTLE_SCALE,
                },
                ..EffectAnchor::frame(FRAME, start)
            },
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        integrator: ParticleIntegrator::AnchorPath(path.into()),
        ..ParticleRecipe::DEFAULT
    }))
}

/// Breaks a compiled rock disk table apart.
#[derive(Debug)]
struct Fracture {
    /// Definition-owned table whose faces the split receives in order.
    table: &'static MeshTable,
}

/// Supplies the triangle fracture.
static TRIANGLE_FRACTURE: Fracture = Fracture {
    table: &data::TRIANGLES,
};

/// Supplies the quad fracture.
static QUAD_FRACTURE: Fracture = Fracture {
    table: &data::QUADS,
};

/// Holds a disk face's movement state between draws.
struct Face {
    /// Native truncated centroid.
    centroid: IVec3,
    /// Release delay; the face moves on draws whose release value exceeds it.
    delay: i32,
    /// Movement age, which advances on each draw after release.
    age: i32,
    /// Native Euler X and Z angles in units of `0x1000` per turn.
    angles: IVec2,
    /// Euler X and Z steps per draw.
    steps: IVec2,
    /// Native Y displacement, a signed word.
    rise: i16,
    /// Native Y displacement step subtracted per draw.
    lift: i16,
}

impl FragmentPath for Fracture {
    fn poses(
        &self,
        faces: &[FragmentFace],
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        Ok(self
            .draws(faces, None, random)?
            .into_iter()
            .map(|face| face.into_iter().map(|draw| draw.pose).collect())
            .collect())
    }

    fn draws(
        &self,
        faces: &[FragmentFace],
        _sources: Option<&[FragmentSource]>,
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentDraw>>> {
        ensure!(
            faces.len() == self.table.textured.len(),
            "Quake2 disk expects the compiled faces"
        );
        let position = |index: &u16| -> Result<IVec3> {
            let [x, y, z] = self
                .table
                .positions
                .get(usize::from(*index))
                .context("Quake2 disk vertex is absent")?;
            Ok(IVec3::new(i32::from(*x), i32::from(*y), i32::from(*z)))
        };
        let mut states = Vec::with_capacity(faces.len());
        for face in self.table.textured {
            let corners = match face {
                TexturedFace::Triangle { vertices, .. } => vertices.as_slice(),
                TexturedFace::Quad { vertices, .. } => vertices.as_slice(),
            };
            let mut sum = IVec3::ZERO;
            for corner in corners {
                sum += position(corner)?;
            }
            // Integer division truncates toward zero, as the original's signed division.
            let centroid = sum / corners.len() as i32;
            let delay = word((centroid.x * centroid.x + centroid.z * centroid.z) / 0x24b90);
            let v = rand15(random);
            let x = (v & 7) * 16 * if v & 0x800 != 0 { 1 } else { -1 };
            let z = ((v >> 3) & 7) * 16 * if v & 0x4080 != 0 { 1 } else { -1 };
            states.push(Face {
                centroid,
                delay,
                age: 0,
                angles: IVec2::ZERO,
                steps: IVec2::new(x, z),
                rise: 0,
                lift: ((28 - delay) * (3 + (v & 1))) as i16,
            });
        }
        let hidden = FragmentDraw {
            pose: FragmentPose {
                translation: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                scale: Vec3::ZERO,
                darkness: 0.0,
                texture_offset: Vec2::ZERO,
            },
            blend: FragmentBlend::Material,
        };
        let mut draws = vec![Vec::with_capacity(usize::from(DISK_TICKS)); faces.len()];
        for draw in 0..i32::from(DISK_TICKS) {
            let release = draw + 4;
            let mut fade = 0u32;
            for ((state, face), face_draws) in states.iter_mut().zip(faces).zip(&mut draws) {
                if state.age >= 7 {
                    fade = (state.age - 7) as u32 * 0x060606;
                    if fade >= 0x808081 {
                        face_draws.push(hidden.clone());
                        continue;
                    }
                }
                let mut rise = 0;
                if state.delay < release {
                    rise = state.rise;
                    state.angles += state.steps;
                    state.rise = state.rise.wrapping_sub(state.lift);
                    state.age += 1;
                }
                // Native Rx(x) * Rz(z) converts to Bevy Rx(x) * Rz(-z).
                let rotation = Quat::from_rotation_x(Angle(state.angles.x).radians())
                    * Quat::from_rotation_z(-Angle(state.angles.y).radians());
                // The original turns each face about its truncated centroid; the
                // offset moves the split's turn about the exact centroid there.
                let pivot = world(state.centroid) - face.centroid;
                let translation =
                    world(IVec3::new(0, i32::from(rise), 0)) + pivot - rotation * pivot;
                let (blend, darkness) = if state.age < 7 {
                    (FragmentBlend::Material, 0.0)
                } else {
                    let packed = 0x2480_8080u32.wrapping_sub(fade) | 0x2600_0000;
                    // The raw texture bit draws the texture without the packet color.
                    let gray = if packed & 0x0100_0000 != 0 {
                        128
                    } else {
                        packed & 0xff
                    };
                    (
                        FragmentBlend::Additive,
                        1.0 - color::modulation(gray as i32),
                    )
                };
                face_draws.push(FragmentDraw {
                    pose: FragmentPose {
                        translation,
                        rotation,
                        scale: Vec3::ONE,
                        darkness,
                        texture_offset: Vec2::ZERO,
                    },
                    blend,
                });
            }
        }
        Ok(draws)
    }
}

/// Builds a disk fracture of the table asset `mesh` with its face grouping and path.
fn disk(mesh: usize, faces: FragmentFaces, path: &'static Fracture) -> EffectOperation {
    let mut recipe = FragmentRecipe::new(mesh, DISK_TICKS);
    recipe.faces = faces;
    recipe.snapshot = FragmentSnapshot::Geometry {
        anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
        offset: Vec3::ZERO,
        shape: 0.0,
    };
    recipe.motion.path = Some(path);
    recipe.release.mode = FragmentFade::Constant;
    EffectOperation::Fragments(recipe)
}

impl Quake2 {
    /// Queues an operation at an invocation age.
    fn queue(&mut self, age: u32, operation: EffectOperation) {
        self.last = self.last.max(age);
        self.pending.push((age, operation));
    }

    /// Queues the single-target tree for native radius `radius`.
    fn single(&mut self, radius: i32) {
        self.queue(1, light(23, 0x100, radius, 186));
        self.queue(5, light(26, 0x900, radius, 195));
        let step = radius / 6;
        let samples = (0..25)
            .map(|age| {
                let size = match age {
                    0..=6 => step * age,
                    7..=18 => step * 6,
                    _ => step * 6 - step * (age - 18),
                };
                rock_scale(size)
            })
            .collect();
        self.queue(18, rock(samples));
        self.last = self.last.max(18 + 24);
        self.reveal = 18 + 18;
    }

    /// Queues the multiple-target tree, sampling its stone sprites from `random`.
    fn multiple(&mut self, random: &mut SmallRng) -> Result<()> {
        let radius = 0x460;
        for (age, cutoff, angle, width, step) in [
            (1, 23, 0x100, radius << 1, 186),
            (5, 25, 0x900, radius << 1, 195),
            (10, 26, 0x100, radius, 273),
            (14, 27, 0x900, radius, 315),
        ] {
            self.queue(age, light(cutoff, angle, width, step));
        }
        self.queue(20, ground(radius, radius - (radius >> 2)));
        self.queue(26, ground(-radius - (radius >> 2), radius - (radius >> 3)));
        self.queue(30, ground(radius >> 1, -radius - (radius >> 3)));
        let samples = (0..DISK_AGE as i32)
            .map(|age| rock_scale(MULTIPLE_STEP * age.min(24)))
            .collect();
        self.queue(RESULT_AGE, rock(samples));
        for mesh_age in 0..23 {
            let next = mesh_age + 1;
            let size = MULTIPLE_STEP * next;
            let first = rand15(random) & 3;
            for index in 0..4 {
                let variant = (first + index) & 3;
                let x = rand_mod(random, size << 1) - size;
                let y = -rand_mod(random, size >> 3);
                let z = rand_mod(random, size << 1) - size;
                let scale = (rand15(random) & 3) * 0x555 + 0x800;
                let mut velocity = 32 * variant - 0x180 + next * 2;
                let acceleration = rand_mod(random, 12) + 12 + next;
                let mut positions = Vec::with_capacity(8);
                let mut height = y;
                for _ in 0..8 {
                    positions.push(IVec3::new(x, height, z));
                    height += velocity;
                    velocity += acceleration;
                }
                let age = RESULT_AGE + mesh_age as u32;
                let (early, late) = positions.split_at(4);
                self.queue(
                    age,
                    stone(
                        STONE,
                        variant as usize,
                        scale,
                        early,
                        SpriteColor::Fixed { color: Vec4::ONE },
                    )?,
                );
                // The request grays are 0x80, 0x60, 0x40 and 0x20.
                let grays: Arc<[Vec4]> = (0..4)
                    .map(|step| {
                        let gray = color::modulation(0x80 - 0x20 * step);
                        Vec4::new(gray, gray, gray, 1.0)
                    })
                    .collect();
                self.queue(
                    age + 4,
                    stone(
                        FADING_STONE,
                        variant as usize,
                        scale,
                        late,
                        SpriteColor::Track(grays),
                    )?,
                );
            }
        }
        let disk_age = RESULT_AGE + DISK_AGE;
        self.queue(
            disk_age,
            disk(TRIANGLES, FragmentFaces::Triangles, &TRIANGLE_FRACTURE),
        );
        self.queue(disk_age, disk(QUADS, FragmentFaces::Quads, &QUAD_FRACTURE));
        self.last = self.last.max(disk_age + u32::from(DISK_TICKS) - 1);
        self.reveal = disk_age;
        Ok(())
    }
}

impl EffectBehavior for Quake2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let targets = context
                .outcomes
                .iter()
                .filter(|outcome| outcome.first)
                .count();
            let (center, sound) = if targets == 1 {
                let point = context
                    .recipient_points
                    .first()
                    .and_then(Option::as_ref)
                    .context("quake2 requires the recipient's attachment")?;
                // The extent converts back from Bevy units to the native size.
                let radius = ((point.extent / BATTLE_SCALE) as i32 + 0xe0).min(0x76c);
                self.single(radius);
                (Vec3::new(point.position.x, 0.0, point.position.z), 0x40)
            } else {
                // The center is the midpoint of the horizontal placement bounds on the ground.
                let mut bounds: Option<(Vec2, Vec2)> = None;
                for point in context.recipient_points.iter().flatten() {
                    let horizontal = point.placement.xz();
                    bounds = Some(match bounds {
                        Some((low, high)) => (low.min(horizontal), high.max(horizontal)),
                        None => (horizontal, horizontal),
                    });
                }
                let (low, high) = bounds.unwrap_or((context.origin.xz(), context.origin.xz()));
                let middle = (low + high) / 2.0;
                self.multiple(&mut context.random)?;
                (Vec3::new(middle.x, 0.0, middle.y), 0xd4)
            };
            let mut branch = context.branch(None, 0);
            branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(FRAME),
                origin: EffectAnchor::INVOCATION,
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: center,
                reach: None,
                floor: false,
            }))?;
            branch.start(EffectOperation::sound(SoundRecipe {
                sound,
                placement: SoundPlacement::Recipients,
            }))?;
            self.pending.sort_by_key(|(age, _)| *age);
        }
        {
            let mut branch = context.branch(None, 0);
            for (_, operation) in self.pending.iter().filter(|(due, _)| *due == age) {
                branch.start(operation.clone())?;
            }
        }
        if age == self.reveal {
            for recipient in 0..context.recipients {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(age >= self.last))
    }
}
