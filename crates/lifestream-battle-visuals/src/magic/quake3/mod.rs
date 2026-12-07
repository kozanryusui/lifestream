//! Defines Quake3, whose rock pillar rises and breaks apart at the targets among light columns and debris.
//!
//! [`Quake3`] counts the distinct target actors at age 0. Exactly one target
//! plays the single-target tree at the target's first attachment on the
//! ground with native size `s = min(size + 0x200, 0x76c)`. Zero or several
//! targets play the multiple-target tree at the midpoint of the targets'
//! horizontal placement bounds on the ground with `s = 0x800`. Both trees
//! capture that point as a frame with world axes and play every part in it.
//!
//! # Timeline
//!
//! | Age (single) | Age (multiple) | Operations |
//! | --- | --- | --- |
//! | 0 | 0 | Single: plays sound `0x58` at the targets' center. Multiple: plays the sound group `0x58, 0x59` there. |
//! | 1, 3, 5, 8, 11, 13, 16, 18 | 1, 2, 4, 5, 7, 8, 9, 11, 12, 15, 17, 19 | Starts light column `i` (17 ages). |
//! | - | 5, 6, 7, 8, 9, 13, 15 | Draws ground quad `i` for a battle frame. |
//! | - | 12..=24 | Draws the smoke mesh. |
//! | 8.. | 12.. | Starts the burst: the pillar draws on burst ages 0..=23 (single) or 0..=25 (multiple). |
//! | 8..=19 | 12..=23 | Starts three (single) or four (multiple) debris sprites per burst age. |
//! | 32..=51 | 38..=57 | Breaks the pillar apart for 20 battle frames. |
//! | 32 | 38 | Reveals every result. |
//!
//! # Parts
//!
//! | Part | Rule |
//! | --- | --- |
//! | Light column `i` | Mesh `LIGHT_1..4` by `i & 3`; Q12 size `S = trunc((((s * f) >> 12) << 12) / 2500)` from the factor table `f`, step `S / 7`; X scale `S - step * (7 - a)` through light age 6, `S` on 7 and 8, then `S - step * (a - 9)`; Y scale `0x1000`; Z scale `S`; native Euler `(0, angle - 64 * a, 0)`. |
//! | Ground quad `i` | The `QUEIG01` glow quad at native `(+-2560, 0, +-2560)`, offset by the X and Z tables, additive with palette row 10. |
//! | Smoke | `SMOKE` with size `p = s / 12 + a * (s / 12 + s / 24)`, X/Z scale `(p << 11) / 1450` and Y scale `0x1000 - 341 * a` in Q12. |
//! | Pillar | Size `r = trunc(s / 12) * min(t, 12)` on burst age `t`; X/Z scale `h = (r << 12) / 1450`; Y scale 16 through `t = 11`, `h - trunc(h / 4) * (16 - t)` on 12..=15, then `h`. It deforms from the source toward the target positions with weight `(t - 16) / 4` on 16..=20. |
//! | Debris sprite | Size `r` after the age's growth and `q = r >> 1`; native offset `(random % 2q - q, -(random % (q >> 3)), random % 2q - q)`; variant `(v + i) & 3` for the age's random `v`; Q12 scale `0x400` (single) or `0x800` (multiple) plus `0x555 * (random & 3)`, camera-ray offset `-(scale >> 4)`. It draws eight ages; after each draw its native Y adds the velocity `32 * variant - 384 + 2 * t` and the velocity adds `random % 12 + 12 + t`. Ages 4..=7 draw gray `0x80 - 0x20 * (age - 4)`. |
//!
//! | Table | Single | Multiple |
//! | --- | --- | --- |
//! | Light angles | 256, 3200, 1024, 2200, 3980, 1600, 2680, 768 | 256, 2600, 1024, 1800, 3980, 1600, 3100, 500, 1100, 2400, 3800, 1900 |
//! | Light factors | 4096, 3072, 4096, 2600, 3600, 4096, 2200, 3800 | 4096, 3072, 2400, 2900, 3600, 4096, 2200, 3800, 3000, 4096, 2800, 4096 |
//! | Ground X | - | -1400, -400, 900, -850, -550, 450, 1200 |
//! | Ground Z | - | 1000, -1400, 800, -700, 600, 900, -950 |
//!
//! # Breakup
//!
//! The 8 triangles and 88 quads break apart from the target positions at the
//! final pillar scale. Each face has its native target centroid `c` (sums
//! divided toward zero), the release delay `d = c.y^2 / trunc(49000000 / 11)`
//! for triangles or `c.y^2 / trunc(10562500 / 11)` for quads, and a random
//! 15-bit value `v`: Euler X step `16 * (v & 7)` (positive when `v & 0x800`),
//! Euler Z step `16 * ((v >> 3) & 7)` (positive when `v & 0x4080`) and drop
//! step `(d + base) * (3 + (v & 1))` with base 8 (single) or 16 (multiple).
//! Breakup draw `b` traverses the triangles, then the quads, with a fade value
//! `f` that starts at zero for each traversal:
//!
//! 1. A face with movement age `a >= 3` sets `f = (a - 3) * 0x0a0a0a` and stops
//!    drawing when `f >= 0x808081`.
//! 2. A released face (`d < b`) draws its drop from before the draw, then
//!    advances its X and Z angles (`Rx * Rz`), its drop and its age.
//! 3. A face with the new age below 3 draws opaque with gray `0x80`. Other
//!    faces draw additively with packed color `0x24808080 - f`, which keeps
//!    the `f` of an earlier face in the traversal. A borrow sets the raw
//!    texture bit, which draws the texture unchanged.
//!
//! The drop moves in native units; the pillar scale does not apply to it.
//!
//! # Packed color
//!
//! The light column and smoke control `128` keeps all source colors, so the
//! [packed color](crate#packed-color) has no effect on them.
//!
//! # Differences
//!
//! - The pillar triangles take their colors from a triangle color word that
//!   no code sets, and the first debris ages keep the sprite color of earlier
//!   debris. Lifestream draws them with neutral color (state left by other
//!   draws).
//! - The PC executable binds the pillar's `QUEIG00` texture, which has a
//!   single palette row, so every face falls back to that row. The PlayStation
//!   version reads the nine rows that `QUEIG01` loads beside it, which hold
//!   the pillar's shades; Lifestream reads those rows (PC-only palette
//!   binding).
//! - The breakup rotation uses floating-point matrices instead of the
//!   original's Q12 sine table and truncated products, which differ by less
//!   than a native unit (fixed-point precision).

mod data;

use crate::native::{word, world};
use crate::random::{rand15, rand_mod};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, LmdGeometry, LmdSource, MeshSource, PaletteTextureSource, ShapeSource,
        SpriteFrames, SpriteSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, EffectAnchor, EffectOperation, FragmentBlend, FragmentDraw, FragmentFace,
        FragmentFaces, FragmentFade, FragmentPath, FragmentPose, FragmentRecipe, FragmentSnapshot,
        FragmentSource, FragmentSources, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, MeshTexture, ParticleIntegrator, ParticleRecipe,
        SoundPlacement, SoundRecipe, SoundVoice, SpriteAssetId, SpriteChoice, SpriteColor,
        SpritePlayback, SpriteRecipe, SpriteScale, TextureAssetId,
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

/// Declares a pillar table asset with its palette texture bound at birth.
const fn pillar(asset: usize, mesh: &'static MeshTable) -> EffectAsset {
    EffectAsset::Lmd(LmdSource {
        asset: MeshAssetId(asset),
        mesh: LmdGeometry::Table(mesh),
        uv_size: Some(UVec2::splat(256)),
        held_quads: 0,
        texture: None,
        shape: Some(ShapeSource::Positions(&data::TARGET)),
        scale: 1.0,
        blend: EffectBlend::Opaque,
        depth: ModelDepth::Automatic,
        palette: 0,
    })
}

/// Declares the pillar image of a palette row: `QUEIG00` pixels with a `QUEIG01` row.
const fn shade(row: usize) -> EffectAsset {
    EffectAsset::PaletteTexture(PaletteTextureSource {
        asset: TextureAssetId(row),
        texture: "ff7/data/battle/queig00.tex",
        palettes: "ff7/data/battle/queig01.tex",
        palette: row,
    })
}

/// Declares the light columns, smoke, pillar tables, pillar shades, ground quad and debris sprites.
///
/// The light columns and the smoke use descriptor flags `0xb1`, which select
/// additive blending, with multiplier 25. The pillar draws opaque packets
/// through the opaque `QUEIG00` streams and semitransparent packets through
/// the additive streams. The ground quad and the debris read additive
/// `QUEIG01` streams.
pub(crate) static QUAKE3: EffectScript = EffectScript {
    name: "queig",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/magic/queig/light_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/magic/queig/light_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            texture_directory: Some("ff7/data/battle/magic/queig"),
            ..MeshSource::new(
                2,
                "ff7/data/battle/light_3.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            texture_directory: Some("ff7/data/battle/magic/queig"),
            ..MeshSource::new(
                3,
                "ff7/data/battle/light_4.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            texture_directory: Some("ff7/data/battle/magic/queig"),
            ..MeshSource::new(
                SMOKE,
                "ff7/data/battle/smoke.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        pillar(TRIANGLES, &data::TRIANGLES),
        pillar(QUADS, &data::QUADS[0]),
        pillar(QUADS + 1, &data::QUADS[1]),
        pillar(QUADS + 2, &data::QUADS[2]),
        pillar(QUADS + 3, &data::QUADS[3]),
        pillar(QUADS + 4, &data::QUADS[4]),
        pillar(QUADS + 5, &data::QUADS[5]),
        pillar(QUADS + 6, &data::QUADS[6]),
        pillar(QUADS + 7, &data::QUADS[7]),
        pillar(QUADS + 8, &data::QUADS[8]),
        shade(0),
        shade(1),
        shade(2),
        shade(3),
        shade(4),
        shade(5),
        shade(6),
        shade(7),
        shade(8),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(GROUND),
            mesh: LmdGeometry::Table(&data::GROUND),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/queig01.tex"),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 10,
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: DEBRIS_ROW,
            ..SpriteSource::table(
                0,
                &data::DEBRIS,
                SpriteTextures::Single("ff7/data/battle/queig01.tex"),
                SpriteFrames::Range { start: 0, end: 4 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&START),
};

/// Supplies the behavior before its age-0 plan.
static START: Quake3 = Quake3 {
    pending: Vec::new(),
    last: 0,
    reveal: 0,
};

/// Identifies the `SMOKE` mesh; the light columns use identities 0..=3.
const SMOKE: usize = 4;

/// Identifies the pillar triangles, which use palette row 4.
const TRIANGLES: usize = 5;

/// Identifies the pillar quads of palette row 0; rows 1..=8 follow.
const QUADS: usize = 6;

/// Identifies the glow ground quad.
const GROUND: usize = 15;

/// Defines the debris palette row.
const DEBRIS_ROW: u8 = palette_row(0x7ac8);

/// Defines the palette row of the pillar triangles.
const TRIANGLE_ROW: usize = palette_row(0x7908) as usize;

/// Identifies the frame at the effect center with world axes.
const FRAME: usize = 0;

/// Defines the number of breakup draws.
const BREAKUP_TICKS: u16 = 20;

/// Selects the single-target or multiple-target values.
struct Tree {
    /// Native size.
    size: i32,
    /// Light column birth ages, Euler Y angles and size factors.
    lights: &'static [(u32, i32, i32)],
    /// Invocation age that starts the burst.
    burst: u32,
    /// Burst age that starts the breakup and reveals the results.
    breakup: u32,
    /// Debris sprites per burst age.
    debris: i32,
    /// Q12 base scale of the debris sprites.
    debris_scale: i32,
    /// Breakups of the triangles and of the quads of rows 0..=8.
    breakups: &'static [Breakup; 10],
}

/// Lists the single-target light columns as `(age, angle, factor)`.
const SINGLE_LIGHTS: [(u32, i32, i32); 8] = [
    (1, 256, 4096),
    (3, 3200, 3072),
    (5, 1024, 4096),
    (8, 2200, 2600),
    (11, 3980, 3600),
    (13, 1600, 4096),
    (16, 2680, 2200),
    (18, 768, 3800),
];

/// Lists the multiple-target light columns as `(age, angle, factor)`.
const MULTIPLE_LIGHTS: [(u32, i32, i32); 12] = [
    (1, 256, 4096),
    (2, 2600, 3072),
    (4, 1024, 2400),
    (5, 1800, 2900),
    (7, 3980, 3600),
    (8, 1600, 4096),
    (9, 3100, 2200),
    (11, 500, 3800),
    (12, 1100, 3000),
    (15, 2400, 4096),
    (17, 3800, 2800),
    (19, 1900, 4096),
];

/// Lists the ground quads as `(age, X, Z)` native offsets from the center.
const GROUND_QUADS: [(u32, i32, i32); 7] = [
    (5, -1400, 1000),
    (6, -400, -1400),
    (7, 900, 800),
    (8, -850, -700),
    (9, -550, 600),
    (13, 450, 900),
    (15, 1200, -950),
];

/// Plays Quake3 and reveals every result.
///
/// Action bindings must supply a recipient with an attachment for the
/// single-target tree.
#[derive(Clone)]
struct Quake3 {
    /// Invocation-owned operations with their invocation ages.
    pending: Vec<(u32, EffectOperation)>,
    /// Invocation-owned last age that starts an operation or draws.
    last: u32,
    /// Invocation-owned age that reveals every result, set at age 0.
    reveal: u32,
}

/// Builds light column `index` for native size `size`.
fn light(index: usize, angle: i32, factor: i32, size: i32) -> EffectOperation {
    let scale = word(Q12::ratio(Q12(factor).mul(size), 2500).0);
    let step = scale / 7;
    let samples = (0..17)
        .map(|age| {
            let width = match age {
                0..7 => scale - step * (7 - age),
                7..9 => scale,
                _ => scale - step * (age - 9),
            };
            MeshSample {
                transform: Transform {
                    translation: Vec3::ZERO,
                    rotation: euler_yxz(IVec3::new(0, angle - 64 * age, 0)),
                    scale: Vec3::new(width as f32, 4096.0, scale as f32) / 4096.0,
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(index & 3),
        anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the smoke mesh for native size `size`.
fn smoke(size: i32) -> EffectOperation {
    let start = size / 12;
    let step = start + (start >> 1);
    let samples = (0..13)
        .map(|age| {
            let radial = ((start + step * age) << 11) / 1450;
            MeshSample {
                transform: Transform::from_scale(
                    Vec3::new(radial as f32, (0x1000 - 341 * age) as f32, radial as f32) / 4096.0,
                ),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(SMOKE),
        anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns the pillar's Q12 horizontal scale on burst age `age` for native size `size`.
fn horizontal(size: i32, age: i32) -> i32 {
    Q12::ratio(size / 12 * age.min(12), 1450).0
}

/// Builds the pillar mesh of table asset `mesh` with palette row `row` for `ticks` burst ages.
fn pillar_mesh(mesh: usize, row: usize, size: i32, ticks: i32) -> EffectOperation {
    let samples = (0..ticks)
        .map(|age| {
            let width = horizontal(size, age);
            let height = match age {
                0..12 => 16,
                // Signed division truncates toward zero.
                12..16 => width - width / 4 * (16 - age),
                _ => width,
            };
            MeshSample {
                transform: Transform::from_scale(
                    Vec3::new(width as f32, height as f32, width as f32) / 4096.0,
                ),
                shape: ((age - 16) as f32 / 4.0).clamp(0.0, 1.0),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(mesh),
        texture: MeshTexture::Image(TextureAssetId(row)),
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
        animation: MeshAnimation::Samples(vec![MeshSample::IDENTITY].into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a debris sprite along native center-frame positions.
fn debris(variant: usize, scale: i32, positions: &[IVec3]) -> Result<EffectOperation> {
    let path = positions
        .iter()
        .map(|point| world(*point))
        .collect::<Vec<_>>();
    let start = *path.first().context("debris path is empty")?;
    // Ages 4..=7 write the request gray 0x80 - 0x20 * (age - 4).
    let colors: Arc<[Vec4]> = (0..path.len() as i32)
        .map(|age| {
            let gray = color::modulation(0x80 - 0x20 * (age - 4).max(0));
            Vec4::new(gray, gray, gray, 1.0)
        })
        .collect();
    Ok(EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(0)),
            palettes: SpriteChoice::Fixed(DEBRIS_ROW),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(variant),
                ticks: path.len() as u16,
            },
            color: SpriteColor::Track(colors),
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

/// Selects the faces of a pillar breakup.
#[derive(Debug)]
enum Faces {
    /// Uses the eight triangles.
    Triangles,
    /// Uses the quads of a palette row; the traversal covers every quad.
    Quads(
        /// Zero-based palette row in `0..9`.
        u8,
    ),
}

/// Breaks a pillar table apart; the multiple-target tree uses the larger drop base.
#[derive(Debug)]
struct Breakup {
    /// Definition-owned faces whose poses the path returns.
    faces: Faces,
    /// Definition-owned base of the drop step.
    base: i32,
}

/// Lists the single-target breakups: the triangles, then the quads of rows 0..=8.
static SINGLE_BREAKUPS: [Breakup; 10] = breakups(8);

/// Lists the multiple-target breakups: the triangles, then the quads of rows 0..=8.
static MULTIPLE_BREAKUPS: [Breakup; 10] = breakups(16);

/// Returns the breakups of the triangles and of the quads of each row with drop base `base`.
const fn breakups(base: i32) -> [Breakup; 10] {
    [
        Breakup {
            faces: Faces::Triangles,
            base,
        },
        Breakup {
            faces: Faces::Quads(0),
            base,
        },
        Breakup {
            faces: Faces::Quads(1),
            base,
        },
        Breakup {
            faces: Faces::Quads(2),
            base,
        },
        Breakup {
            faces: Faces::Quads(3),
            base,
        },
        Breakup {
            faces: Faces::Quads(4),
            base,
        },
        Breakup {
            faces: Faces::Quads(5),
            base,
        },
        Breakup {
            faces: Faces::Quads(6),
            base,
        },
        Breakup {
            faces: Faces::Quads(7),
            base,
        },
        Breakup {
            faces: Faces::Quads(8),
            base,
        },
    ]
}

/// Holds a breakup face's movement state between draws.
struct Face {
    /// Native truncated target centroid.
    centroid: IVec3,
    /// Release delay; the face moves on draws whose release value exceeds it.
    delay: i32,
    /// Movement age, which advances on each draw after release.
    age: i32,
    /// Native Euler X and Z angles in units of `0x1000` per turn.
    angles: IVec2,
    /// Euler X and Z steps per draw.
    steps: IVec2,
    /// Native Y drop, a signed word.
    drop: i16,
    /// Native Y drop step per draw.
    step: i16,
    /// Index of the face among the faces the path returns; absence marks another row.
    output: Option<usize>,
}

impl Breakup {
    /// Returns every traversed face in compiled order with its table face.
    fn traversal(&self) -> Result<Vec<(&'static TexturedFace, bool)>> {
        match &self.faces {
            Faces::Triangles => Ok(data::TRIANGLES
                .textured
                .iter()
                .map(|face| (face, true))
                .collect()),
            Faces::Quads(own) => {
                let mut cursors = [0usize; 9];
                let mut faces = Vec::with_capacity(data::QUAD_ROWS.len());
                for row in data::QUAD_ROWS {
                    let row = usize::from(row);
                    let cursor = cursors.get_mut(row).context("Quake3 quad row is invalid")?;
                    let face = data::QUADS
                        .get(row)
                        .and_then(|table| table.textured.get(*cursor))
                        .context("Quake3 quad row table is short")?;
                    *cursor += 1;
                    faces.push((face, row == usize::from(*own)));
                }
                Ok(faces)
            }
        }
    }
}

impl FragmentPath for Breakup {
    fn poses(
        &self,
        faces: &[FragmentFace],
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        Ok(self
            .draws(
                faces,
                Some(&[FragmentSource {
                    position: Vec3::X,
                    pattern: 0,
                }]),
                random,
            )?
            .into_iter()
            .map(|face| face.into_iter().map(|draw| draw.pose).collect())
            .collect())
    }

    fn draws(
        &self,
        faces: &[FragmentFace],
        sources: Option<&[FragmentSource]>,
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentDraw>>> {
        let position = |index: &u16| -> Result<IVec3> {
            let [x, y, z] = data::TARGET
                .get(usize::from(*index))
                .context("Quake3 pillar vertex is absent")?;
            Ok(IVec3::new(i32::from(*x), i32::from(*y), i32::from(*z)))
        };
        let mut states = Vec::new();
        let mut outputs = 0;
        for (face, own) in self.traversal()? {
            let (corners, divisor) = match face {
                TexturedFace::Triangle { vertices, .. } => (vertices.as_slice(), 49000000 / 11),
                TexturedFace::Quad { vertices, .. } => (vertices.as_slice(), 10562500 / 11),
            };
            let mut sum = IVec3::ZERO;
            for corner in corners {
                sum += position(corner)?;
            }
            // Integer division truncates toward zero, as the original's signed division.
            let centroid = sum / corners.len() as i32;
            let delay = word(centroid.y * centroid.y / divisor);
            let (steps, step, output) = if own {
                let v = rand15(random);
                let x = (v & 7) * 16 * if v & 0x800 != 0 { 1 } else { -1 };
                let z = ((v >> 3) & 7) * 16 * if v & 0x4080 != 0 { 1 } else { -1 };
                outputs += 1;
                (
                    IVec2::new(x, z),
                    ((delay + self.base) * (3 + (v & 1))) as i16,
                    Some(outputs - 1),
                )
            } else {
                (IVec2::ZERO, 0, None)
            };
            states.push(Face {
                centroid,
                delay,
                age: 0,
                angles: IVec2::ZERO,
                steps,
                drop: 0,
                step,
                output,
            });
        }
        ensure!(
            outputs == faces.len(),
            "Quake3 breakup expects the compiled faces of its table"
        );
        // The world X offset gives the mesh-local units of a world unit.
        let units = sources
            .and_then(|sources| sources.first())
            .map(|source| source.position.x)
            .context("Quake3 breakup requires its world offset")?;
        ensure!(
            units.is_finite() && units > 0.0,
            "Quake3 breakup world unit is invalid"
        );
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
        let mut draws = vec![Vec::with_capacity(usize::from(BREAKUP_TICKS)); faces.len()];
        for release in 0..i32::from(BREAKUP_TICKS) {
            let mut fade = 0u32;
            for state in &mut states {
                let output = state
                    .output
                    .and_then(|index| Some((faces.get(index)?, index)));
                if state.age >= 3 {
                    fade = (state.age - 3) as u32 * 0x0a0a0a;
                    if fade >= 0x808081 {
                        if let Some(face_draws) = output.and_then(|(_, index)| draws.get_mut(index))
                        {
                            face_draws.push(hidden.clone());
                        }
                        continue;
                    }
                }
                let mut drop = 0;
                if state.delay < release {
                    drop = state.drop;
                    state.angles += state.steps;
                    state.drop = state.drop.wrapping_add(state.step);
                    state.age += 1;
                }
                let Some((face, index)) = output else {
                    continue;
                };
                // Native Rx(x) * Rz(z) converts to Bevy Rx(x) * Rz(-z).
                let rotation = Quat::from_rotation_x(Angle(state.angles.x).radians())
                    * Quat::from_rotation_z(-Angle(state.angles.y).radians());
                // The original turns each face about its truncated centroid; the
                // offset moves the split's turn about the exact centroid there.
                let pivot = world(state.centroid) - face.centroid;
                // The drop is in native world units, which the pillar scale does not scale.
                let translation =
                    world(IVec3::new(0, i32::from(drop), 0)) * units + pivot - rotation * pivot;
                let (blend, darkness) = if state.age < 3 {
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
                if let Some(face_draws) = draws.get_mut(index) {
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
        }
        Ok(draws)
    }
}

/// Builds a pillar breakup of table asset `mesh` with palette row `row` at Q12 scale `scale`.
fn breakup(
    mesh: usize,
    row: usize,
    faces: FragmentFaces,
    path: &'static Breakup,
    scale: i32,
) -> EffectOperation {
    let mut recipe = FragmentRecipe::new(mesh, BREAKUP_TICKS);
    recipe.texture = MeshTexture::Image(TextureAssetId(row));
    recipe.faces = faces;
    recipe.snapshot = FragmentSnapshot::Geometry {
        anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
        offset: Vec3::ZERO,
        shape: 1.0,
    };
    recipe.scale = Q12(scale).to_f32();
    recipe.motion.path = Some(path);
    recipe.sources = Some(FragmentSources::Offsets(&[Vec3::X]));
    recipe.release.mode = FragmentFade::Constant;
    EffectOperation::Fragments(recipe)
}

impl Quake3 {
    /// Queues an operation at an invocation age.
    fn queue(&mut self, age: u32, operation: EffectOperation) {
        self.last = self.last.max(age);
        self.pending.push((age, operation));
    }

    /// Queues a tree's parts, sampling its debris from `random`.
    fn plan(&mut self, tree: &Tree, multiple: bool, random: &mut SmallRng) -> Result<()> {
        for (index, (age, angle, factor)) in tree.lights.iter().enumerate() {
            self.queue(*age, light(index, *angle, *factor, tree.size));
            self.last = self.last.max(age + 16);
        }
        if multiple {
            for (age, x, z) in GROUND_QUADS {
                self.queue(age, ground(x, z));
            }
            self.queue(tree.burst, smoke(tree.size));
        }
        let ticks = tree.breakup as i32;
        self.queue(
            tree.burst,
            pillar_mesh(TRIANGLES, TRIANGLE_ROW, tree.size, ticks),
        );
        for row in 0..9 {
            self.queue(tree.burst, pillar_mesh(QUADS + row, row, tree.size, ticks));
        }
        let step = tree.size / 12;
        for age in 0..12 {
            let half = (step * (age + 1)) >> 1;
            ensure!(half >> 3 > 0, "Quake3 debris size is invalid");
            let first = rand15(random) & 3;
            for index in 0..tree.debris {
                let variant = (first + index) & 3;
                let x = rand_mod(random, half << 1) - half;
                let y = -rand_mod(random, half >> 3);
                let z = rand_mod(random, half << 1) - half;
                let scale = (rand15(random) & 3) * 0x555 + tree.debris_scale;
                let mut velocity = 32 * variant - 0x180 + age * 2;
                let acceleration = rand_mod(random, 12) + 12 + age;
                let mut positions = Vec::with_capacity(8);
                let mut height = y;
                for _ in 0..8 {
                    positions.push(IVec3::new(x, height, z));
                    height += velocity;
                    velocity += acceleration;
                }
                self.queue(
                    tree.burst + age as u32,
                    debris(variant as usize, scale, &positions)?,
                );
            }
        }
        let start = tree.burst + tree.breakup;
        let scale = horizontal(tree.size, 12);
        for (index, path) in tree.breakups.iter().enumerate() {
            let operation = match index {
                0 => breakup(
                    TRIANGLES,
                    TRIANGLE_ROW,
                    FragmentFaces::Triangles,
                    path,
                    scale,
                ),
                _ => breakup(
                    QUADS + index - 1,
                    index - 1,
                    FragmentFaces::Quads,
                    path,
                    scale,
                ),
            };
            self.queue(start, operation);
        }
        self.last = self.last.max(start + u32::from(BREAKUP_TICKS) - 1);
        self.reveal = start;
        Ok(())
    }
}

impl EffectBehavior for Quake3 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let targets = context
                .outcomes
                .iter()
                .filter(|outcome| outcome.first)
                .count();
            let center = if targets == 1 {
                let point = context
                    .recipient_points
                    .first()
                    .and_then(Option::as_ref)
                    .context("quake3 requires the recipient's attachment")?;
                // The extent converts back from Bevy units to the native size.
                let size = ((point.extent / BATTLE_SCALE) as i32 + 0x200).min(0x76c);
                let tree = Tree {
                    size,
                    lights: &SINGLE_LIGHTS,
                    burst: 8,
                    breakup: 24,
                    debris: 3,
                    debris_scale: 0x400,
                    breakups: &SINGLE_BREAKUPS,
                };
                self.plan(&tree, false, &mut context.random)?;
                Vec3::new(point.position.x, 0.0, point.position.z)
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
                let tree = Tree {
                    size: 0x800,
                    lights: &MULTIPLE_LIGHTS,
                    burst: 12,
                    breakup: 26,
                    debris: 4,
                    debris_scale: 0x800,
                    breakups: &MULTIPLE_BREAKUPS,
                };
                self.plan(&tree, true, &mut context.random)?;
                Vec3::new(middle.x, 0.0, middle.y)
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
            if targets == 1 {
                branch.start(EffectOperation::sound(SoundRecipe {
                    sound: 0x58,
                    placement: SoundPlacement::Recipients,
                }))?;
            } else {
                // Group mode 0x21 plays group zero, which lists sounds 0x58 and 0x59.
                for sound in [0x58, 0x59] {
                    branch.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe {
                            sound,
                            placement: SoundPlacement::Recipients,
                        },
                    })?;
                }
            }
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
