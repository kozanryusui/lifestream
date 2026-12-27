//! Defines Pandora's Box (`blue/nanntoka`), a flight through space that shatters back into the battle.
//!
//! [`PandorasBox`] draws camera-local meshes and streaks in front of the
//! camera while the stage and every actor are hidden, then captures the
//! screen and breaks it into tiles that fly apart over the restored battle.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Holds the recipient selection for 255 frames; plays sound group `0x127`, `0x128` at the stereo center; starts `LIGHT`. |
//! | 23..=224 | Hides the stage and every actor; freezes the status color pulse of the party. |
//! | 24 | Starts two `STER` star meshes. |
//! | 30..=215 | Starts streaks: 7 per frame below age 100, 10 below 140, 14 below 160 and 18 after. |
//! | 34, 35, 37 | Starts the `INSEKI_1..3` meteors. |
//! | 90 | Starts the `HATENA` mesh. |
//! | 225 | Captures the screen image of this frame; the tiles show it from age 226. |
//! | 226..=254 | Draws the captured screen as 840 tiles that fly apart. |
//! | 250 | Reveals every result. |
//! | 255 | Returns. |
//!
//! # Camera-local parts
//!
//! The meshes and streaks use native view coordinates: X right, Y down and Z
//! forward; Bevy camera-local axes are `(x, -y, -z) * 0.01`.
//!
//! | Mesh | Ages | Native view position | Motion per frame | Q12 scale |
//! | --- | --- | --- | --- | --- |
//! | `LIGHT` | 0..=50 | `(-170, -130, 512)`, from the visible left edge | Scale grows 163 on ages 0..=19, holds, then shrinks by `scale / 20` from age 31. | from 0 |
//! | `STER` 1 | 24..=225 | `(0, -1140, 19400)` | Z angle from 256 by 4, Y angle by 6. | 3686 |
//! | `STER` 2 | 24..=225 | `(0, -1120, 19100)` | Z angle by 3, Y angle by 4. | 3481 |
//! | `INSEKI_1` | 34..=99 | `(-1300, 100, 2000)` | `(63, -11, -34)`; X angle by 32, Y angle by 24. | 512 |
//! | `INSEKI_2` | 35..=100 | `(-1300, -100, 2200)` | `(52, 3, -64)`; X angle by 20, Y angle by 38. | 500 |
//! | `INSEKI_3` | 37..=102 | `(1300, 80, 1800)` | `(-39, -4, -22)`; X angle by 28, Y angle by 36. | 409 |
//! | `HATENA` | 90..=225 | `(-200, -40, 512)` | X + 2 while negative, Y - 3, Z + 80; yaw from -1024 by 17 below age 60; X angle `0x400`. | 2912 |
//!
//! Each frame draws before its update. `STER` mixes toward black with the raw
//! control 48 (`2 * 48 / 255` of the color remains); the other meshes keep full color.
//!
//! # Streaks
//!
//! A streak starts at `(0, -1100, 20000)` with velocity `d * speed >> 12`,
//! where `d` normalizes `(random % 5460 - 2730, random % 5460 - 2730,
//! -(random & 0xfff))` and `speed = age + (age >> 1) + 100 + random % 170`.
//! It moves for 9 frames, then draws from its position toward the start by the
//! Q12 tail factor (`age`, `age * 4`, `age * 8` or `age * 17` in the four
//! ranges above), with raw RGB `(d.x & 63 + 72, d.y & 63 + 74, d.z & 63 + 68)`
//! at its head and `(4, 3, 1)` at its tail. After each draw it moves, its Z
//! velocity becomes `v + (v >> 2) - (age >> 1)` and the factor gains
//! `(age >> 1) + (factor >> 5)`, with `age` the effect age. A streak ends when
//! its head projects behind the camera or outside logical X `-40..=360` or
//! Y `-40..=200` at the default focal length `0x200`. The first 300 pool
//! records hold the streaks; a full pool ends the frame's births. Streaks draw
//! additive through age 225.
//!
//! # Tiles
//!
//! The capture covers logical pixels `(0, 0)..(320, 168)` as 40 by 21 tiles of
//! 8 pixels. A tile starts on its screen region at native view depth four
//! focal lengths and draws breakup frames 1..=29 (ages 226..=254). Per frame
//! it moves by `(2c - 40 - ((c - 20) >> 1), 2r - 48 - (u & 3), -(32 - r) * 2 * (u % 5))`
//! for column `c`, row `r` and a random draw `u`, in pixels for X/Y and in
//! native view units for Z; the Y step grows by 5 and the Z step loses
//! `step >> 4` after each frame. The tile turns with one of 15 groups, whose
//! angles grow by random steps in `[-k, k - 1]` with `k = group * 48 + 72`.
//!
//! # Packed color
//!
//! No worker of this effect sets a [packed color](crate#packed-color), so
//! `STER` mixes toward black.
//!
//! # Differences
//!
//! - The original copies the capture into one `240 x 168` and three `80 x 56`
//!   textures; Lifestream captures the same region as a single image.
//! - The tiles draw with the blend and depth state of the preceding pass-0 draw
//!   in the original; Lifestream draws them with blending over every model
//!   (render state inherited from earlier draws).
//! - The original sets no battle lock, so a recipient selection during the
//!   effect moves the camera away from the scene. Lifestream holds the
//!   selection until the root returns; the battle timers run on as in the
//!   original.

use crate::native::{word, world_float, world_vec, wrap};
use crate::random::rand15;
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorGroup, ActorLease, ActorLeaseKind, CaptureRecipe, CaptureSlot, CaptureSubject,
        CaptureView, EffectAnchor, EffectOperation, FragmentFace, FragmentFaces, FragmentPath,
        FragmentPose, FragmentRecipe, FragmentSnapshot, HistoryOrigin, LinePath, LineRecipe,
        LineSegment, LineSpace, LineVertex, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe,
        MeshSample, MeshTexture, SoundRecipe, SoundVoice, StageCoincident, StageSelection,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_fixed::{Q12Vec3, Q12};
use lifestream_render::model::ModelDepth;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};

/// Declares the meshes, the tile receiver and the dispatch entry.
pub(crate) static PANDORAS_BOX: EffectScript = EffectScript {
    name: "pandoras-box",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Descriptor flags 0x00b6 keep each loaded material's blend.
            scale: 75.0,
            ..MeshSource::new(HATENA, "ff7/data/battle/hatena.rsd", MeshBlend::Source)
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                METEORS[0],
                "ff7/data/battle/blue/nanntoka/inseki_1.rsd",
                MeshBlend::Source,
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            texture_directory: Some("ff7/data/battle/blue/nanntoka"),
            ..MeshSource::new(
                METEORS[1],
                "ff7/data/battle/inseki_2.rsd",
                MeshBlend::Source,
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            texture_directory: Some("ff7/data/battle/blue/nanntoka"),
            ..MeshSource::new(
                METEORS[2],
                "ff7/data/battle/inseki_3.rsd",
                MeshBlend::Source,
            )
        }),
        EffectAsset::Mesh(MeshSource {
            // Descriptor flags 0x00b1 select additive blending.
            scale: 25.0,
            ..MeshSource::new(
                LIGHT,
                "ff7/data/battle/blue/nanntoka/light.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 1000.0,
            ..MeshSource::new(
                STER,
                "ff7/data/battle/blue/nanntoka/ster.rsd",
                MeshBlend::Source,
            )
        }),
        // The captured 320 x 168 pixel region splits into 40 x 21 tiles of 8 pixels.
        EffectAsset::Quad(QuadSource {
            asset: MeshAssetId(TILES),
            size: Vec2::new(320.0, 168.0),
            uv: Rect {
                min: Vec2::ZERO,
                max: Vec2::ONE,
            },
            cells: UVec2::new(COLUMNS as u32, ROWS as u32),
            wave: None,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Overlay,
        }),
    ],
    entries: &EffectScriptEntry::start(&BEHAVIOR),
};

/// Holds the initial behavior state that each invocation clones.
static BEHAVIOR: PandorasBox = PandorasBox {
    streaks: Vec::new(),
};

/// Computes the tile poses of the breakup.
static TILE_PATH: TilePath = TilePath;

/// Plays the space scene, the streaks and the screen breakup and reveals every result on age 250.
#[derive(Clone)]
struct PandorasBox {
    /// Streak segments per birth age, simulated on age 0; entry `i` holds the births of age `30 + i`.
    streaks: Vec<Vec<LineSegment>>,
}

/// Computes the 840 tile poses from the original's tile rules.
#[derive(Debug)]
struct TilePath;

/// Identifies the `HATENA` mesh (descriptor 0).
const HATENA: usize = 0;

/// Identifies the `INSEKI_1..3` meteor meshes (descriptors 1..=3).
const METEORS: [usize; 3] = [1, 2, 3];

/// Identifies the `LIGHT` mesh (descriptor 4).
const LIGHT: usize = 4;

/// Identifies the `STER` mesh (descriptor 5).
const STER: usize = 5;

/// Identifies the tile receiver.
const TILES: usize = 6;

/// Defines the tile columns.
const COLUMNS: i32 = 40;

/// Defines the tile rows.
const ROWS: i32 = 21;

/// Defines the drawn breakup frames 1..=29.
const TILE_TICKS: u16 = 29;

/// Defines the age that hides the stage and the actors.
const HIDE_AGE: u32 = 23;

/// Defines the age that shows the stage and the actors again and captures the screen.
const CAPTURE_AGE: u32 = 225;

/// Defines the first and last streak birth ages.
const STREAK_AGES: (u32, u32) = (30, 215);

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 250;

/// Defines the age on which the root returns.
const RETURN_AGE: u32 = 255;

/// Defines the streak start in native view units.
const STREAK_ORIGIN: IVec3 = IVec3::new(0, -1100, 20000);

/// Builds a camera-local mesh clip from per-frame native positions, rotations and Q12 scales.
fn eye_mesh(
    mesh: usize,
    motion: MeshMotion,
    frames: Vec<(Vec3, Quat, i32)>,
    control: Option<i32>,
) -> EffectOperation {
    let mix = control.map_or(Vec4::ZERO, |control| {
        color::keep(color::modulation(control))
    });
    let samples: Vec<MeshSample> = frames
        .into_iter()
        .map(|(position, rotation, scale)| MeshSample {
            transform: Transform {
                translation: world_vec(position),
                rotation,
                scale: Vec3::splat(Q12(scale).to_f32()),
            },
            display_mix: mix,
            ..MeshSample::IDENTITY
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(mesh),
        motion: Some(motion),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the `LIGHT` clip: ages 0..=50.
///
/// The mesh is a quarter fan that extends right and down from native view
/// `(-170, -130, 512)`, 10 columns past the left edge of the view; it follows
/// the left edge of a wider window.
fn light() -> EffectOperation {
    let mut scale = 0;
    let mut step = 163;
    let frames = (0..51)
        .map(|age| {
            let frame = (Vec3::new(-170.0, -130.0, 512.0), Quat::IDENTITY, scale);
            if age < 20 {
                scale += step;
            }
            if age == 30 {
                step = scale / 20;
            }
            if age > 30 {
                scale -= step;
            }
            frame
        })
        .collect();
    eye_mesh(LIGHT, MeshMotion::EyeLeft, frames, None)
}

/// Builds a `STER` clip: ages 0..=201 of the star mesh.
fn ster(position: IVec3, z: (i32, i32), y_step: i32, scale: i32) -> EffectOperation {
    let frames = (0..202)
        .map(|age| {
            (
                position.as_vec3(),
                euler_xyz(IVec3::new(0, y_step * age, z.0 + z.1 * age)),
                scale,
            )
        })
        .collect();
    eye_mesh(STER, MeshMotion::Eye, frames, Some(48))
}

/// Builds a meteor clip: ages 0..=65.
fn meteor(
    mesh: usize,
    position: IVec3,
    velocity: IVec3,
    spin: IVec2,
    scale: i32,
) -> EffectOperation {
    let frames = (0..66)
        .map(|age| {
            (
                wrap(position + velocity * age).as_vec3(),
                euler_xyz(IVec3::new(spin.x * age, spin.y * age, 0)),
                scale,
            )
        })
        .collect();
    eye_mesh(mesh, MeshMotion::Eye, frames, None)
}

/// Builds the `HATENA` clip: ages 0..=135.
fn hatena() -> EffectOperation {
    let mut position = IVec3::new(-200, -40, 512);
    let mut yaw = -1024;
    let frames = (0..136)
        .map(|age| {
            // The question mark turns about Y after its X tilt.
            let frame = (
                position.as_vec3(),
                euler_yxz(IVec3::new(0x400, yaw, 0)),
                2912,
            );
            if position.x < 0 {
                position.x += 2;
            }
            position.y -= 3;
            position.z += 0x50;
            if age < 60 {
                yaw += 17;
            }
            frame
        })
        .collect();
    eye_mesh(HATENA, MeshMotion::Eye, frames, None)
}

/// Reports whether a native view point projects into the streak bounds at focal length `0x200`.
///
/// The bounds are window pixels `-80..=720` and `-80..=400`, twice the logical pixels.
fn visible(point: IVec3) -> bool {
    if point.z <= 0 {
        return false;
    }
    let x = 2.0 * (160.0 + 512.0 * point.x as f32 / point.z as f32);
    let y = 2.0 * (120.0 + 512.0 * point.y as f32 / point.z as f32);
    (-80.0..=720.0).contains(&x) && (-80.0..=400.0).contains(&y)
}

/// Simulates the streak pool and returns the segments of each birth age.
fn streaks(context: &mut EffectContext) -> Vec<Vec<LineSegment>> {
    /// Simulated streak record.
    struct Streak {
        /// Head position in native view units.
        position: IVec3,
        /// Velocity in native view units per frame.
        velocity: IVec3,
        /// Q12 tail factor.
        factor: i32,
        /// Head raw RGB.
        color: Vec3,
        /// Life word: 1..=9 while moving before the first draw, 10 while drawing.
        life: i32,
        /// Birth age index into the result.
        birth: usize,
        /// Endpoint pairs of each drawn frame.
        frames: Vec<[LineVertex; 2]>,
    }
    let mut pool: Vec<Option<Streak>> = (0..300).map(|_| None).collect();
    let mut result: Vec<Vec<LineSegment>> = (STREAK_AGES.0..=STREAK_AGES.1)
        .map(|_| Vec::new())
        .collect();
    let finish = |streak: Streak, result: &mut Vec<Vec<LineSegment>>| {
        if !streak.frames.is_empty() {
            if let Some(list) = result.get_mut(streak.birth) {
                list.push(LineSegment {
                    delay: 10,
                    path: LinePath::Samples(streak.frames.into()),
                });
            }
        }
    };
    for age in 0..=CAPTURE_AGE as i32 {
        // The renderer runs before the births of the frame.
        for slot in pool.iter_mut() {
            let Some(streak) = slot.as_mut() else {
                continue;
            };
            if streak.life < 10 {
                streak.position = wrap(streak.position + streak.velocity);
                streak.life += 1;
                continue;
            }
            if !visible(streak.position) {
                if let Some(streak) = slot.take() {
                    finish(streak, &mut result);
                }
                continue;
            }
            let tail = wrap(
                streak.position + Q12(streak.factor).mul_ivec3(STREAK_ORIGIN - streak.position),
            );
            streak.frames.push([
                LineVertex {
                    position: world_float(streak.position),
                    color: streak.color,
                },
                LineVertex {
                    position: world_float(tail),
                    color: color::flat_rgb(IVec3::new(4, 3, 1)),
                },
            ]);
            streak.position = wrap(streak.position + streak.velocity);
            let z = streak.velocity.z;
            streak.velocity.z = word(z + (z >> 2) - (age >> 1));
            streak.factor = word((age >> 1) + streak.factor + (streak.factor >> 5));
        }
        if !(STREAK_AGES.0 as i32..=STREAK_AGES.1 as i32).contains(&age) {
            continue;
        }
        let (count, factor) = match age {
            0..100 => (7, age),
            100..140 => (10, age << 2),
            140..160 => (14, age << 3),
            _ => (18, age * 17),
        };
        for _ in 0..count {
            let Some(slot) = pool.iter_mut().find(|slot| slot.is_none()) else {
                break;
            };
            let raw = IVec3::new(
                context.random.random_range(0..0x1554) - 0xaaa,
                context.random.random_range(0..0x1554) - 0xaaa,
                -context.random.random_range(0..0x1000),
            );
            let direction = raw
                .as_vec3()
                .try_normalize()
                .map_or(IVec3::ZERO, |unit| Q12Vec3::from_vec3_trunc(unit).0);
            let speed = age + (age >> 1) + 100 + context.random.random_range(0..0xaa);
            *slot = Some(Streak {
                position: STREAK_ORIGIN,
                velocity: wrap(Q12Vec3(direction).scale(speed)),
                factor: word(factor),
                color: color::flat_rgb(IVec3::new(
                    (direction.x & 63) + 72,
                    (direction.y & 63) + 74,
                    (direction.z & 63) + 68,
                )),
                life: 1,
                birth: (age - STREAK_AGES.0 as i32) as usize,
                frames: Vec::new(),
            });
        }
    }
    for streak in pool.into_iter().flatten() {
        finish(streak, &mut result);
    }
    result
}

impl FragmentPath for TilePath {
    fn poses(
        &self,
        faces: &[FragmentFace],
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        ensure!(
            faces.len() == (COLUMNS * ROWS) as usize,
            "Pandora's Box tiles expect 40 x 21 cells"
        );
        // Each tile draws a rotation group and a draw that couples its Y and Z steps.
        let tiles: Vec<(usize, i32)> = (0..COLUMNS * ROWS)
            .map(|_| (random.random_range(0..15) as usize, rand15(random)))
            .collect();
        let steps: Vec<IVec3> = (0..15)
            .map(|group| {
                let range = group * 48 + 72;
                IVec3::new(
                    random.random_range(0..2 * range) - range,
                    random.random_range(0..2 * range) - range,
                    random.random_range(0..2 * range) - range,
                )
            })
            .collect();
        faces
            .iter()
            .map(|face| {
                // Face centroids are mesh-local pixels around the grid center, Y up.
                let column = ((face.centroid.x + 160.0) / 8.0).floor() as i32;
                let row = ((84.0 - face.centroid.y) / 8.0).floor() as i32;
                ensure!(
                    (0..COLUMNS).contains(&column) && (0..ROWS).contains(&row),
                    "Pandora's Box tile centroid is outside the grid"
                );
                let index = (row * COLUMNS + column) as usize;
                let (group, draw) = tiles.get(index).cloned().context("tile is absent")?;
                let step = steps.get(group).cloned().context("tile group is absent")?;
                let mut offset = IVec3::ZERO;
                let mut velocity = IVec3::new(
                    column * 2 - 40 - ((column - 20) >> 1),
                    row * 2 - 48 - (draw & 3),
                    -((32 - row) * 2 * (draw % 5)),
                );
                let mut poses = Vec::with_capacity(usize::from(TILE_TICKS));
                // Breakup frame 0 moves the tiles without drawing them.
                for frame in 0..=i32::from(TILE_TICKS) {
                    if frame > 0 {
                        // X/Y move in pixels with Y down; Z moves in native view units,
                        // four per pixel, forward. Mesh-local axes point right, up and
                        // toward the viewer.
                        poses.push(FragmentPose {
                            translation: Vec3::new(
                                offset.x as f32,
                                -(offset.y as f32),
                                -(offset.z as f32) / 4.0,
                            ),
                            rotation: euler_xyz(wrap(step * frame)),
                            scale: Vec3::ONE,
                            darkness: 0.0,
                            texture_offset: Vec2::ZERO,
                        });
                    }
                    offset = wrap(offset + velocity);
                    velocity.y += 5;
                    velocity.z -= velocity.z >> 4;
                }
                Ok(poses)
            })
            .collect()
    }
}

impl EffectBehavior for PandorasBox {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        match age {
            0 => {
                self.streaks = streaks(context);
                for sound in [0x127, 0x128] {
                    operations.push(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    });
                }
                operations.push(EffectOperation::LockSelection {
                    ticks: RETURN_AGE as u16,
                });
                operations.push(light());
            }
            HIDE_AGE => {
                let ticks = (CAPTURE_AGE - HIDE_AGE) as u16;
                operations.push(EffectOperation::hidden_stage(usize::from(ticks)));
                operations.push(EffectOperation::LeaseActors {
                    kind: ActorLeaseKind::Hide,
                    lease: ActorLease {
                        selection: StageSelection::Group(ActorGroup::All),
                        coincident: StageCoincident::Exclude,
                        ticks,
                    },
                });
                // Only party slots freeze their status pulse; enemy pulses keep running.
                operations.push(EffectOperation::LeaseActors {
                    kind: ActorLeaseKind::FreezeStatus,
                    lease: ActorLease {
                        selection: StageSelection::Group(ActorGroup::Party),
                        coincident: StageCoincident::Exclude,
                        ticks,
                    },
                });
            }
            24 => {
                operations.push(ster(IVec3::new(0, -1140, 19400), (256, 4), 6, 3686));
                operations.push(ster(IVec3::new(0, -1120, 19100), (0, 3), 4, 3481));
            }
            34 => operations.push(meteor(
                METEORS[0],
                IVec3::new(-1300, 100, 2000),
                IVec3::new(63, -11, -34),
                IVec2::new(32, 24),
                512,
            )),
            35 => operations.push(meteor(
                METEORS[1],
                IVec3::new(-1300, -100, 2200),
                IVec3::new(52, 3, -64),
                IVec2::new(20, 38),
                500,
            )),
            37 => operations.push(meteor(
                METEORS[2],
                IVec3::new(1300, 80, 1800),
                IVec3::new(-39, -4, -22),
                IVec2::new(28, 36),
                409,
            )),
            90 => operations.push(hatena()),
            CAPTURE_AGE => operations.push(EffectOperation::CaptureImage(CaptureRecipe {
                slot: CaptureSlot(0),
                view: CaptureView::Scene,
                subject: CaptureSubject::History {
                    origin: HistoryOrigin::Fixed(UVec2::ZERO),
                },
                size: UVec2::new(320, 168),
                key: false,
                ticks: TILE_TICKS + 2,
            })),
            // The receiver binds the captured image from the frame after the capture.
            226 => {
                let mut breakup = FragmentRecipe::new(TILES, TILE_TICKS);
                // Each tile is a camera-local quad: four native view units per logical
                // pixel at native view depth four focal lengths, so it first covers its
                // own screen region. The grid center lies 36 pixels above the screen center.
                breakup.snapshot = FragmentSnapshot::Screen {
                    origin: Vec2::new(160.0, 120.0),
                    offset: Vec3::new(0.0, 36.0, 0.0),
                    shape: 0.0,
                    units: 4.0,
                };
                breakup.texture = MeshTexture::Capture(CaptureSlot(0));
                breakup.faces = FragmentFaces::Quads;
                breakup.motion.path = Some(&TILE_PATH);
                operations.push(EffectOperation::Fragments(breakup));
            }
            _ => {}
        }
        if (STREAK_AGES.0..=STREAK_AGES.1).contains(&age) {
            let segments = self
                .streaks
                .get((age - STREAK_AGES.0) as usize)
                .cloned()
                .unwrap_or_default();
            if !segments.is_empty() {
                let mut recipe = LineRecipe::new(EffectAnchor::eye(Vec3::ZERO), segments.into());
                // The endpoints are camera-local offsets from the camera position.
                recipe.space = LineSpace::Facing {
                    anchor: EffectAnchor::eye(Vec3::ZERO),
                    follow: false,
                };
                operations.push(EffectOperation::Lines(recipe));
            }
        }
        let mut branch = context.branch(None, 0);
        branch.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
