//! Defines `BRIZAG2`, the Blizzaga tree that grouped casts play at the recipients' center.
//!
//! A Blizzaga cast that binds more than one result row ([`EffectContext::recipients`] above one)
//! plays [`BRIZAG2`](crate::magic::brizag2::BRIZAG2) instead of [`super::BLIZZAGA`]. The tree runs
//! on the invocation branch. The ground center is the recipients' center at ground height; the
//! center lies native `-1536` above it.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0xa3` on channel 2; starts the stage fade. |
//! | 0..=3 | Starts the 18 ribbons at their birth ages. |
//! | 18 | Plays sound `0x1df`; starts the outer mesh on the ground for 36 frames. |
//! | 21, 22, 23, 27, 29, 30 | Starts six `BRIZAG_1` ice meshes per age at the center. |
//! | 28..=46 | Draws the ten lens flare sprites. |
//! | 44 | Raises the white screen overlay over one battle frame. |
//! | 46 | Lowers the overlay over four battle frames. |
//! | 52 | Starts the inner mesh for two frames. |
//! | 54 | Breaks both meshes apart for 15 frames; starts the `SONIC` mesh for 13 frames. |
//! | 54..=62 | Starts eight `SMOKE1` sprites per age. |
//! | 62 | Reveals every result. |
//! | 70 | Ends after the stage fade returns to zero. |
//!
//! # Ribbons and ice
//!
//! The ribbons are [`super::blizzaga`] rings with their own records at the
//! ground center. The ice meshes follow the Blizzaga ice rules with radius
//! `R = 2304`.
//!
//! # Compiled meshes
//!
//! The outer mesh sits on the ground at Q12 scale `min(age, 18) * 953`
//! (`trunc(2304 * 0x1000 / 9900) = 953`). The inner mesh sits native `-350`
//! below the center at Q12 scale `trunc(2304 * 0x1000 / 1100) = 8579`, with an
//! extra native Y of `-6000` and `-3000` on its two intact draws. Intact
//! textured faces and the first 32 colored quads of the outer mesh draw
//! additively; the other colored faces draw opaque.
//!
//! On the breakup every face draws additively; textured faces take packet
//! gray `0x68`. A face moves from its centroid (each sum truncated by 3 or 4)
//! away from the force center native `(0, 900, 0)` (inner) or `(0, 300, 0)`
//! (outer) in mesh-local units. With the squared distance `q` from the force
//! center and its Q12 unit direction `n`, the velocity is
//! `n * ((q >> 12) + 132 + r % 160) >> 12` and the vertical acceleration
//! `r % 100 + 72`. The random 15-bit value `r` gives the Euler X step
//! `(r & 7) << 4` (negative when `r & 0x800`) and the Euler Z step
//! `((r >> 3) & 7) << 4` (negative when `r & 0x4080`). A draw places the face
//! at the offset before the draw, then advances the angles, adds the velocity
//! to the offset, adds the acceleration to the vertical velocity and adds
//! `acceleration >> 4` to the acceleration. It turns by the new angles
//! (`Rx * Rz`, Z first).
//!
//! # Lens flare
//!
//! On flare age `f`, the end point lies `2 * trunc(trunc(sqrt(q)) / 3)` from
//! the center along the horizontal direction toward the camera eye turned by
//! native Y angle `-20 - 4 * f`, where `q` is the squared horizontal eye
//! distance, at native height `Y + 224 - 18 * f`. Ten sprites sit along the
//! line from the center toward the end point at the listed Q12 fractions and
//! scales; each moves `scale >> 4` native units toward the camera. Their gray
//! is `21 * f` before age 6, `0x80` through age 9, then `0x80 - 16 * (f - 10)`.
//!
//! # Smoke
//!
//! Each smoke sprite starts at native distance `1152 + r % 576` from the
//! ground center along a Q12 unit direction from random X/Z in
//! `[-2048, 2047]` and Y in `[-2047, 0]`, at Q12 scale
//! `trunc((r % 4352 + 2560) * 11200 / 0x1000)`. Its sprite plane turns from
//! native `(0, -1, 0)` onto that direction and moves `130..=339` native units
//! along it after each of its eight draws.
//!
//! # Stage fade
//!
//! The arena takes stage color black. The stage fade rises as `age * 204`
//! before age 10, holds `0x800` through age 59, falls by 204 per age and ends
//! at zero on age 70.
//!
//! # Packed color
//!
//! The outer mesh runs before the ice in each battle frame and sets a black
//! [packed color](crate#packed-color) on every draw, so the ice mixes toward
//! black after the ribbons leave their colors.
//!
//! # Differences
//!
//! - The fragment directions and steps take their random values at the
//!   breakup instead of on age 28 (randomness).
//! - Children run on their birth frame, as in the isolated slot schedule.

mod data;

use super::blizzaga::{
    ice, mask_center, ring_operation, save_point, saved, scaled_q12, stage, ICE_AGES,
};
use crate::native::{native_trunc, turn_trunc, word, world_float, wrap};
use crate::random::{rand15, rand_mod};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_fixed::vector::normalize_exact;
use lifestream_fixed::{Q12Vec3, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz};
use lifestream_battle::authoring::{
    asset::{
        AtlasSource, AtlasVariant, EffectAsset, LmdGeometry, LmdSource, MeshSource, SpriteFrames,
        SpriteSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, BasisFrame, EffectAnchor, EffectOperation, FragmentFace, FragmentFaces,
        FragmentFade, FragmentPath, FragmentPose, FragmentRecipe, FragmentSnapshot, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, OverlayRamp, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, SoundRecipe, SoundVoice, SpriteAssetId, SpriteBasis, SpriteChoice,
        SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::{ColoredFace, MeshTable, TexturedFace},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::rngs::SmallRng;
use std::num::NonZeroU8;

const RIBBON_SOUND: u16 = 0xa3;

/// Declares a compiled mesh table with its blend; textured tables bind `ICE.TIM`.
///
/// `ICE.TIM` has a single palette and resolves at the archive root.
const fn compiled(
    asset: usize,
    mesh: &'static MeshTable,
    textured: bool,
    blend: EffectBlend,
) -> EffectAsset {
    EffectAsset::Lmd(LmdSource {
        asset: MeshAssetId(asset),
        mesh: LmdGeometry::Table(mesh),
        uv_size: None,
        held_quads: 0,
        texture: if textured {
            Some("ff7/data/battle/ice.tex")
        } else {
            None
        },
        shape: None,
        scale: 1.0,
        blend,
        depth: ModelDepth::Automatic,
        palette: 0,
    })
}

/// Declares a lens flare atlas at native sprite corner `corner` with native extent `extent`.
///
/// Native sprite units multiply by 8 * 0.01; the UV span is `extent - 1`.
const fn flare(
    texture: &'static str,
    corner: f32,
    extent: f32,
    variants: &'static [AtlasVariant],
    palettes: &'static [u8],
) -> EffectAsset {
    EffectAsset::Atlas(AtlasSource {
        texture,
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
        origin: Vec2::new(corner * 0.08, -corner * 0.08),
        size: Vec2::splat(extent * 0.08),
        uv_size: Vec2::splat(extent - 1.0),
        variants,
        palettes,
    })
}

/// Declares the `BRIZAG2` ice, `SONIC`, compiled mesh, smoke and lens flare assets.
///
/// The ice and `SONIC` descriptors use flags `0xb1`, which select additive
/// blending, with native geometry multipliers 25 and 100. The flare textures
/// `BRIZAG1.TIM` and `BRIZAG2.TIM` resolve at the archive root; their packets
/// use additive texture pages. Palette rows subtract the textures' palette
/// origins 484 and 483 from the packed palettes.
pub(crate) static BRIZAG2: EffectScript = EffectScript {
    name: "brizag2",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                WAVE,
                "ff7/data/battle/magic/brizag2/brizag_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                SONIC,
                "ff7/data/battle/magic/brizag2/sonic.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        compiled(
            INNER_TEXTURED,
            &data::INNER_TEXTURED,
            true,
            EffectBlend::Additive,
        ),
        compiled(
            INNER_OPAQUE,
            &data::INNER_COLORED,
            false,
            EffectBlend::Opaque,
        ),
        compiled(
            INNER_COLORED,
            &data::INNER_COLORED,
            false,
            EffectBlend::Additive,
        ),
        compiled(
            OUTER_TEXTURED,
            &data::OUTER_TEXTURED,
            true,
            EffectBlend::Additive,
        ),
        compiled(
            OUTER_BLENDED,
            &data::OUTER_BLENDED_QUADS,
            false,
            EffectBlend::Additive,
        ),
        compiled(
            OUTER_OPAQUE_TRIANGLES,
            &data::OUTER_COLORED_TRIANGLES,
            false,
            EffectBlend::Opaque,
        ),
        compiled(
            OUTER_OPAQUE_QUADS,
            &data::OUTER_OPAQUE_QUADS,
            false,
            EffectBlend::Opaque,
        ),
        compiled(
            OUTER_TEXTURED_TRIANGLES,
            &data::OUTER_TEXTURED_TRIANGLES,
            true,
            EffectBlend::Additive,
        ),
        compiled(
            OUTER_TEXTURED_QUADS,
            &data::OUTER_TEXTURED_QUADS,
            true,
            EffectBlend::Additive,
        ),
        compiled(
            OUTER_COLORED_TRIANGLES,
            &data::OUTER_COLORED_TRIANGLES,
            false,
            EffectBlend::Additive,
        ),
        compiled(
            OUTER_COLORED_QUADS,
            &data::OUTER_COLORED_QUADS,
            false,
            EffectBlend::Additive,
        ),
        EffectAsset::Sprite(SpriteSource::new(
            SMOKE.0,
            "ff7/data/battle/magic/brizag2/smoke1.s",
            SpriteTextures::Single("ff7/data/battle/magic/brizag2/smoke_1.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        flare(
            "ff7/data/battle/brizag1.tex",
            -64.0,
            127.0,
            &[
                AtlasVariant {
                    asset: SpriteAssetId(1),
                    frames: &[[0, 0]],
                },
                AtlasVariant {
                    asset: SpriteAssetId(2),
                    frames: &[[128, 0]],
                },
                AtlasVariant {
                    asset: SpriteAssetId(3),
                    frames: &[[0, 128]],
                },
                AtlasVariant {
                    asset: SpriteAssetId(4),
                    frames: &[[128, 128]],
                },
            ],
            &[0, 9, 7, 6],
        ),
        flare(
            "ff7/data/battle/brizag2.tex",
            -32.0,
            63.0,
            &[
                AtlasVariant {
                    asset: SpriteAssetId(5),
                    frames: &[[0, 0]],
                },
                AtlasVariant {
                    asset: SpriteAssetId(6),
                    frames: &[[64, 0]],
                },
                AtlasVariant {
                    asset: SpriteAssetId(7),
                    frames: &[[128, 0]],
                },
            ],
            &[9, 0, 5],
        ),
        flare(
            "ff7/data/battle/brizag2.tex",
            -80.0,
            63.0,
            &[AtlasVariant {
                asset: SpriteAssetId(8),
                frames: &[[192, 0]],
            }],
            &[6],
        ),
    ],
    entries: &EffectScriptEntry::start(&Brizag2),
};

/// Identifies the `BRIZAG_1` ice mesh.
const WAVE: usize = 0;

/// Identifies the `SONIC` mesh.
const SONIC: usize = 1;

/// Identifies the inner mesh's additive textured triangles.
const INNER_TEXTURED: usize = 2;

/// Identifies the inner mesh's opaque colored triangles for intact draws.
const INNER_OPAQUE: usize = 3;

/// Identifies the inner mesh's additive colored triangles for the breakup.
const INNER_COLORED: usize = 4;

/// Identifies the outer mesh's additive textured faces for intact draws.
const OUTER_TEXTURED: usize = 5;

/// Identifies the outer mesh's additive colored quads for intact draws.
const OUTER_BLENDED: usize = 6;

/// Identifies the outer mesh's opaque colored triangles for intact draws.
const OUTER_OPAQUE_TRIANGLES: usize = 7;

/// Identifies the outer mesh's opaque colored quads for intact draws.
const OUTER_OPAQUE_QUADS: usize = 8;

/// Identifies the outer mesh's textured triangles for the breakup.
const OUTER_TEXTURED_TRIANGLES: usize = 9;

/// Identifies the outer mesh's textured quads for the breakup.
const OUTER_TEXTURED_QUADS: usize = 10;

/// Identifies the outer mesh's colored triangles for the breakup.
const OUTER_COLORED_TRIANGLES: usize = 11;

/// Identifies the outer mesh's colored quads for the breakup.
const OUTER_COLORED_QUADS: usize = 12;

/// Identifies the `SMOKE1` bank.
const SMOKE: SpriteAssetId = SpriteAssetId(0);

/// Identifies the saved center, native `-1536` above the ground center, and its frame.
const CENTER: usize = 0;

/// Identifies the saved ground center and its frame.
const GROUND: usize = 1;

/// Plays the grouped Blizzaga visuals at the recipients' center and reveals every result at age 62.
#[derive(Clone, Copy)]
struct Brizag2;

/// Defines the age that starts the outer mesh.
const OUTER_AGE: u32 = 18;

/// Defines the age that starts the ice schedule.
const WAVE_AGE: u32 = 20;

/// Defines the age that starts the lens flare.
const FLARE_AGE: u32 = 28;

/// Defines the lens flare draw count.
const FLARE_TICKS: u32 = 19;

/// Defines the age that starts the inner mesh.
const INNER_AGE: u32 = 52;

/// Defines the age that breaks both meshes apart and starts the `SONIC` mesh.
const BREAK_AGE: u32 = 54;

/// Defines the age that starts the smoke schedule.
const SMOKE_AGE: u32 = 53;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 62;

/// Defines the age that ends the root flow.
const LAST_AGE: u32 = 70;

/// Defines the breakup display duration in battle frames.
const BREAK_TICKS: u16 = 15;

/// Defines the outer mesh's Q12 scale step per age: `trunc(2304 * 0x1000 / 9900)`.
const OUTER_STEP: i32 = 953;

/// Defines the inner mesh's Q12 scale: `trunc(2304 * 0x1000 / 1100)`.
const INNER_SCALE: i32 = 8579;

/// Defines the native Y of the inner mesh below the center.
const INNER_DROP: i32 = -350;

/// Lists the lens flare sprites as (asset, palette row, Q12 fraction, Q12 scale) in draw order.
const FLARE_SPRITES: [(usize, u8, i32, i32); 10] = [
    (1, 0, 704, 4736),
    (2, 9, 784, 4352),
    (3, 7, 2560, 3584),
    (4, 6, 3072, 4608),
    (5, 9, 2048, 4096),
    (6, 0, 1984, 4352),
    (6, 0, 1792, 4096),
    (6, 0, 1664, 3584),
    (7, 5, 1600, 4640),
    (8, 6, 512, 4096),
];

/// Darkens the stage by 204 per frame for ten frames, holds Q12 `0x800` and lightens it from age 60 by 204 per frame.
const DARKNESS: StageRamp = StageRamp {
    delay: 0,
    rise_step: 204 << 16,
    rise_frames: 10,
    hold: 0x800,
    fall_age: 60,
    fall_from: 0x800 << 16,
    fall_step: 204 << 16,
};

/// Returns a face's native corners from `positions`.
fn corners(positions: &[[i16; 3]], vertices: &[u16]) -> Result<Vec<IVec3>> {
    vertices
        .iter()
        .map(|index| {
            positions
                .get(usize::from(*index))
                .map(|[x, y, z]| IVec3::new(i32::from(*x), i32::from(*y), i32::from(*z)))
                .context("BRIZAG2 mesh vertex is absent")
        })
        .collect()
}

/// Moves the faces of a compiled mesh table away from a force center.
#[derive(Debug)]
struct Fracture {
    /// Table whose faces split; it holds faces of one kind.
    table: &'static MeshTable,
    /// Native Y of the force center on the mesh axis.
    force: i32,
}

/// Supplies the inner mesh's textured breakup.
static INNER_TEXTURED_FRACTURE: Fracture = Fracture {
    table: &data::INNER_TEXTURED,
    force: 900,
};

/// Supplies the inner mesh's colored breakup.
static INNER_COLORED_FRACTURE: Fracture = Fracture {
    table: &data::INNER_COLORED,
    force: 900,
};

/// Supplies the outer mesh's textured triangle breakup.
static OUTER_TEXTURED_TRIANGLE_FRACTURE: Fracture = Fracture {
    table: &data::OUTER_TEXTURED_TRIANGLES,
    force: 300,
};

/// Supplies the outer mesh's textured quad breakup.
static OUTER_TEXTURED_QUAD_FRACTURE: Fracture = Fracture {
    table: &data::OUTER_TEXTURED_QUADS,
    force: 300,
};

/// Supplies the outer mesh's colored triangle breakup.
static OUTER_COLORED_TRIANGLE_FRACTURE: Fracture = Fracture {
    table: &data::OUTER_COLORED_TRIANGLES,
    force: 300,
};

/// Supplies the outer mesh's colored quad breakup.
static OUTER_COLORED_QUAD_FRACTURE: Fracture = Fracture {
    table: &data::OUTER_COLORED_QUADS,
    force: 300,
};

impl Fracture {
    /// Returns the native corners of every face in table order.
    fn faces(&self) -> Result<Vec<Vec<IVec3>>> {
        let positions = self.table.positions;
        let mut faces = Vec::new();
        for face in self.table.textured {
            faces.push(match face {
                TexturedFace::Triangle { vertices, .. } => corners(positions, vertices)?,
                TexturedFace::Quad { vertices, .. } => corners(positions, vertices)?,
            });
        }
        for face in self.table.colored {
            faces.push(match face {
                ColoredFace::Triangle { vertices, .. } => corners(positions, vertices)?,
                ColoredFace::Quad { vertices, .. } => corners(positions, vertices)?,
            });
        }
        Ok(faces)
    }
}

impl FragmentPath for Fracture {
    fn poses(
        &self,
        faces: &[FragmentFace],
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        let sources = self.faces()?;
        ensure!(
            faces.len() == sources.len(),
            "BRIZAG2 breakup expects the compiled faces"
        );
        let mut poses = Vec::with_capacity(sources.len());
        for corners in sources {
            let sum = corners.iter().copied().sum::<IVec3>();
            // Sums truncate toward zero, as the original's divisions do.
            let centroid = sum / corners.len() as i32;
            let r = rand15(random);
            let step_x = ((r & 7) << 4) * if r & 0x800 != 0 { -1 } else { 1 };
            let step_z = (((r >> 3) & 7) << 4) * if r & 0x4080 != 0 { -1 } else { 1 };
            let away = centroid - IVec3::new(0, self.force, 0);
            let squared = away.as_dvec3().length_squared() as i32;
            let magnitude = Q12(squared).floor() + 132 + rand_mod(random, 160);
            let mut velocity = scaled_q12(normalize_exact(away).0, magnitude);
            let mut acceleration = rand_mod(random, 100) + 72;
            let (mut x, mut z, mut offset) = (0, 0, IVec3::ZERO);
            let mut face_poses = Vec::with_capacity(usize::from(BREAK_TICKS));
            for _ in 0..BREAK_TICKS {
                let moved = offset;
                x = word(x + step_x);
                z = word(z + step_z);
                offset = wrap(offset + velocity);
                velocity.y = word(velocity.y + acceleration);
                acceleration = word(acceleration + (acceleration >> 4));
                face_poses.push(FragmentPose {
                    translation: world_float(moved),
                    rotation: euler_xyz(IVec3::new(x, 0, z)),
                    scale: Vec3::ONE,
                    darkness: 0.0,
                    texture_offset: Vec2::ZERO,
                });
            }
            poses.push(face_poses);
        }
        Ok(poses)
    }

    fn colors(&self, faces: &[FragmentFace]) -> Result<Option<Vec<Vec3>>> {
        // Textured breakup packets carry raw gray 0x68.
        Ok((!self.table.textured.is_empty())
            .then(|| vec![Vec3::splat(color::modulation(0x68)); faces.len()]))
    }
}

/// Builds an intact mesh from Q12 scales and native Y offsets from its anchor, one per draw.
fn intact(mesh: usize, anchor: EffectAnchor, draws: &[(i32, i32)]) -> EffectOperation {
    let samples = draws
        .iter()
        .map(|(scale, height)| MeshSample {
            transform: Transform {
                translation: world_float(IVec3::new(0, *height, 0)),
                rotation: Quat::IDENTITY,
                scale: Vec3::splat(Q12(*scale).to_f32()),
            },
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a breakup of `mesh` along `path` at `anchor` moved by native `height`, with Q12 `scale`.
fn fracture(
    mesh: usize,
    faces: FragmentFaces,
    path: &'static Fracture,
    anchor: EffectAnchor,
    height: i32,
    scale: i32,
) -> EffectOperation {
    let mut split = FragmentRecipe::new(mesh, BREAK_TICKS);
    split.faces = faces;
    split.snapshot = FragmentSnapshot::Geometry {
        anchor,
        offset: world_float(IVec3::new(0, height, 0)),
        shape: 0.0,
    };
    split.scale = Q12(scale).to_f32();
    split.motion.path = Some(path);
    split.release.mode = FragmentFade::Constant;
    EffectOperation::Fragments(split)
}

/// Builds a one-frame sprite at native offset `position` from the ground center.
fn flare_sprite(
    asset: usize,
    palette: u8,
    position: IVec3,
    scale: i32,
    color: Vec4,
) -> EffectOperation {
    let position = world_float(position);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(asset)),
            palettes: SpriteChoice::Fixed(palette),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: 1,
            },
            color: SpriteColor::Fixed { color },
            anchor: EffectAnchor {
                // The sprite moves scale >> 4 native units toward the camera.
                radial: AnchorRadial::Fixed {
                    distance: -((scale >> 4) as f32) * BATTLE_SCALE,
                },
                ..EffectAnchor::saved(GROUND)
            },
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: position },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(vec![position].into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds the ten lens flare sprites of flare age `age` from the native ground center `ground`.
///
/// `eye` is the camera eye in native axes; the center lies native `-1536`
/// above the ground center.
fn flare_sprites(age: i32, ground: IVec3, eye: IVec3) -> Vec<EffectOperation> {
    let source = IVec3::new(0, -1536, 0);
    let toward = IVec3::new(eye.x - ground.x, 0, eye.z - ground.z);
    let squared = toward.as_dvec3().length_squared() as i32;
    let distance = (f64::from(squared).sqrt() as i32) / 3 * 2;
    // The direction turns about native Y by -20 - 4 * age.
    let direction = turn_trunc(
        euler_xyz(IVec3::new(0, -20 - 4 * age, 0)),
        normalize_exact(toward).0,
    );
    let end = IVec3::new(
        source.x + Q12(direction.x).mul(distance),
        source.y + 224 - 18 * age,
        source.z + Q12(direction.z).mul(distance),
    );
    let raw = match age {
        0..6 => age * 21,
        6..10 => 128,
        _ => 128 - 16 * (age - 10),
    };
    let line = end - source;
    let length = f64::from(line.as_dvec3().length_squared() as i32).sqrt() as i32;
    let unit = normalize_exact(line).0;
    FLARE_SPRITES
        .iter()
        .map(|(asset, palette, fraction, scale)| {
            // Both stages round as the original does: the distance first, then each axis.
            let along = Q12(*fraction).mul(length);
            let position = wrap(source + Q12Vec3(unit).scale(along));
            flare_sprite(
                *asset,
                *palette,
                position,
                *scale,
                Vec3::splat(color::modulation(raw)).extend(1.0),
            )
        })
        .collect()
}

/// Builds a smoke sprite from random draws, relative to the ground center.
fn smoke(random: &mut SmallRng) -> EffectOperation {
    let mut draw = || rand15(random);
    let raw = IVec3::new(
        (draw() & 0xfff) - 0x800,
        -(draw() & 0x7ff),
        (draw() & 0xfff) - 0x800,
    );
    let direction = normalize_exact(raw).0;
    let distance = 1152 + draw() % 576;
    let birth = wrap(Q12Vec3(direction).scale(distance));
    let scale = word(Q12((draw() % 0x1100) + 0xa00).mul(0x2bc0));
    let speed = draw() % 0xd2 + 0x82;
    let step = Q12Vec3(direction).scale(speed);
    let path = (0..8)
        .map(|draw| world_float(wrap(birth + step * draw)))
        .collect::<Vec<_>>();
    // The sprite plane's native -Y axis, Bevy +Y, turns onto the direction.
    let facing = Quat::from_rotation_arc(
        Vec3::Y,
        world_float(direction).try_normalize().unwrap_or(Vec3::Y),
    );
    let (yaw, pitch, roll) = facing.to_euler(EulerRot::YXZ);
    let origin = path.first().cloned().unwrap_or(Vec3::ZERO);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SMOKE),
            playback: SpritePlayback::Bank,
            anchor: saved(GROUND),
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            orientation: SpriteOrientation::Euler {
                basis: SpriteBasis::Frame(BasisFrame::Anchor),
                angles: VectorSpread::Fixed {
                    value: Vec3::new(pitch, yaw, roll),
                },
                rates: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: origin },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds the `SONIC` mesh: native Euler `(-1024, 0, 0)` on the ground, Q12 scale `age * 2621` and a fade to black from age 4.
fn sonic() -> EffectOperation {
    let rotation = euler_yxz(IVec3::new(-1024, 0, 0));
    let samples = (0..13)
        .map(|age| {
            // Q12 step trunc(2304 * 0x1000 / 3600) = 2621.
            let control = if age < 4 { 0 } else { (age - 4) * 0x200 };
            MeshSample {
                transform: Transform {
                    translation: Vec3::ZERO,
                    rotation,
                    scale: Vec3::splat(Q12(age * 2621).to_f32()),
                },
                display_mix: color::keep(color::inverse_level(control)),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(SONIC),
        anchor: saved(GROUND),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

impl EffectBehavior for Brizag2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let ground = mask_center(context);
        let mut operations = Vec::new();
        if age == 0 {
            operations.extend(save_point(GROUND, ground));
            // Native Y -1536 is Bevy Y 15.36.
            operations.extend(save_point(CENTER, ground + Vec3::Y * 1536.0 * BATTLE_SCALE));
            operations.push(EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel2),
                recipe: SoundRecipe::at(RIBBON_SOUND, saved(GROUND)),
            });
            operations.push(stage((0..=LAST_AGE).map(|age| DARKNESS.level(age) as i32)));
        }
        for ribbon in data::RIBBONS.iter().filter(|ribbon| ribbon.birth == age) {
            operations.push(ring_operation(ribbon, saved(GROUND))?);
        }
        if age == OUTER_AGE {
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x1df,
                saved(GROUND),
            )));
            let draws = (0..36)
                .map(|draw| (draw.min(18) * OUTER_STEP, 0))
                .collect::<Vec<_>>();
            for mesh in [
                OUTER_TEXTURED,
                OUTER_BLENDED,
                OUTER_OPAQUE_TRIANGLES,
                OUTER_OPAQUE_QUADS,
            ] {
                operations.push(intact(mesh, saved(GROUND), &draws));
            }
        }
        if let Some(phase) = ICE_AGES
            .iter()
            .position(|birth| age.checked_sub(WAVE_AGE) == Some(*birth))
        {
            // The outer mesh runs before the ice in each battle frame and sets a black packed color.
            let tint = |_| Ok([0; 3]);
            operations.extend(ice(
                phase,
                2304,
                WAVE,
                &saved(CENTER),
                &mut context.random,
                &tint,
            )?);
        }
        if (FLARE_AGE..FLARE_AGE + FLARE_TICKS).contains(&age) {
            // The camera eye converts from Bevy axes to native axes.
            let eye = context
                .camera
                .as_ref()
                .map(|camera| native_trunc(camera.eye))
                .context("BRIZAG2 lens flare requires the battle camera")?;
            let native_ground = native_trunc(ground).with_y(0);
            operations.extend(flare_sprites((age - FLARE_AGE) as i32, native_ground, eye));
        }
        if age == WAVE_AGE + 24 {
            operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: NonZeroU8::MIN,
            }));
        }
        if age == WAVE_AGE + 26 {
            operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: NonZeroU8::new(4).context("overlay duration is zero")?,
            }));
        }
        if age == INNER_AGE {
            let draws = [
                (INNER_SCALE, INNER_DROP - 6000),
                (INNER_SCALE, INNER_DROP - 3000),
            ];
            for mesh in [INNER_TEXTURED, INNER_OPAQUE] {
                operations.push(intact(mesh, saved(CENTER), &draws));
            }
        }
        if (SMOKE_AGE + 1..SMOKE_AGE + 10).contains(&age) {
            for _ in 0..8 {
                operations.push(smoke(&mut context.random));
            }
        }
        if age == BREAK_AGE {
            let outer =
                |mesh, faces, path| fracture(mesh, faces, path, saved(GROUND), 0, 18 * OUTER_STEP);
            let inner = |mesh, path| {
                fracture(
                    mesh,
                    FragmentFaces::Triangles,
                    path,
                    saved(CENTER),
                    INNER_DROP,
                    INNER_SCALE,
                )
            };
            operations.extend([
                inner(INNER_TEXTURED, &INNER_TEXTURED_FRACTURE),
                inner(INNER_COLORED, &INNER_COLORED_FRACTURE),
                outer(
                    OUTER_TEXTURED_TRIANGLES,
                    FragmentFaces::Triangles,
                    &OUTER_TEXTURED_TRIANGLE_FRACTURE,
                ),
                outer(
                    OUTER_TEXTURED_QUADS,
                    FragmentFaces::Quads,
                    &OUTER_TEXTURED_QUAD_FRACTURE,
                ),
                outer(
                    OUTER_COLORED_TRIANGLES,
                    FragmentFaces::Triangles,
                    &OUTER_COLORED_TRIANGLE_FRACTURE,
                ),
                outer(
                    OUTER_COLORED_QUADS,
                    FragmentFaces::Quads,
                    &OUTER_COLORED_QUAD_FRACTURE,
                ),
                sonic(),
            ]);
        }
        let mut branch = context.branch(None, 0);
        branch.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= LAST_AGE))
    }
}
