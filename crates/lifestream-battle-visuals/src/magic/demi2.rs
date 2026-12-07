//! Defines Demi2 and Demi3, whose trail ends in electricity, a flash and quad rings.
//!
//! [`Demi2`] and [`Demi3`] run a branch per result recipient; branches start
//! eight frames apart. A traveling emitter moves from the source's first
//! attachment toward the recipient's in eight integer native steps
//! `(target - source) / 8`, which can stop short of the recipient, and starts
//! a five-frame `GRAV_2` sprite after each step. At the recipient, `ELEC_4`
//! electricity, a central textured quad and two rings of sixteen textured quads
//! play around the saved recipient point.
//!
//! # Demi2 branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves both points; plays sound `0x50` at the source. |
//! | 0..=7 | Starts a trail sprite at step `age + 1` of eight. |
//! | 8 | Saves the recipient point again; starts the flash for 40 frames, both rings for 25 frames and the electricity for 45 frames; plays sound `0x4b`; reveals the result. |
//! | 53 | Ends the branch after the electricity draws its last frame on age 52. |
//!
//! # Demi3 branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves both points; modulates the arena by white to stage fade `0x400` over four frames. |
//! | 4..=11 | Saves the source point again and plays sound `0x50` there on age 4; starts a trail sprite at step `age - 3` of eight toward the recipient point of age 0. |
//! | 12 | Starts three electricity sprites, the flash for 50 frames and the sliver pool; plays sound `0x4a`. |
//! | 16 | Starts both orbit rings for 40 frames. |
//! | 19 | Reveals the result. |
//! | 62 | Ends the branch after the electricity draws its last frame on age 61. |
//!
//! # Demi3 slivers
//!
//! A pool of 20 records draws opaque dark wedges that converge on the saved
//! recipient point. On pool ages 0..=39 each age except every fifth starts five
//! records, because four live batches fill the pool. A record draws on four
//! battle frames from its birth frame:
//!
//! | Record age | Drawn segment from outer point `A` to inner point `B` |
//! | --- | --- |
//! | 0 | `A` to `A` (no area) |
//! | 1 | `A` to the midpoint |
//! | 2 | `A` to `B` |
//! | 3 | The midpoint to `B` |
//!
//! `A` and `B` lie in the camera plane through the recipient point at radii
//! `500..=1999` and `inner + 1000..=1999` native units. Corner 1 is `A`,
//! corner 2 is `B` (black) and corners 0 and 3 are `B` moved by one or two
//! screen pixels across the radius; corners 0, 1 and 3 are raw gray `0x11`.
//! The slivers are visible on branch ages 13..=53.
//!
//! A Demi3 cast with more than one result row ([`EffectContext::recipients`]
//! above one) plays the mask-wide [`super::GRAV5`] tree instead of these
//! branches.
//!
//! # Differences
//!
//! Demi3 does not return its stage fade; Lifestream ends the white modulation
//! with the branch. White keeps the arena colors at every weight, so this does
//! not change the image. The modulation holds the action until the last branch
//! ends, a few frames after the root returns.

use super::native_step;
use crate::native::world_float;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{palette_row, EffectBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{Branch, EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation,
        FrameHeading, FrameRecipe, FrameSlot, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, Polygon, PolygonBlend, PolygonRecipe, PolygonShape,
        PolygonSpace, PolygonVertex, RadialSample, SoundRecipe, SpriteAngle, SpriteAssetId,
        SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale,
        SpriteTrack, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, iter, sync::Arc};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares the Demi2 trail, electricity, flash and ring assets.
pub(crate) static DEMI2: EffectScript = EffectScript {
    name: "grav2",
    assets: &[
        trail(
            "ff7/data/battle/magic/grav2/grav_2.s",
            "ff7/data/battle/magic/grav2/gravir03.tex",
        ),
        electric(
            ELECTRIC[0].0,
            "ff7/data/battle/magic/grav2/elec_4.s",
            &[
                (0x2c, "ff7/data/battle/magic/grav2/gravir00.tex"),
                (0x2d, "ff7/data/battle/magic/grav2/gravir01.tex"),
                (0x2e, "ff7/data/battle/magic/grav2/gravir02.tex"),
            ],
            &DEMI2_ELECTRIC_FRAMES,
        ),
        flash("ff7/data/battle/magic/grav2/gravir03.tex"),
        ring("ff7/data/battle/magic/grav2/gravir03.tex"),
    ],
    entries: &EffectScriptEntry::start(&DEMI2_START),
};

/// Declares the Demi3 trail, electricity, flash and ring assets.
pub(crate) static DEMI3: EffectScript = EffectScript {
    name: "grav3_1",
    assets: &[
        trail(
            "ff7/data/battle/magic/grav3_1/grav_2.s",
            "ff7/data/battle/gravig03.tex",
        ),
        electric(
            ELECTRIC[0].0,
            "ff7/data/battle/magic/grav3_1/elec_4.s",
            DEMI3_PAGES,
            &DEMI3_ELECTRIC_FRAMES[0],
        ),
        electric(
            ELECTRIC[1].0,
            "ff7/data/battle/magic/grav3_1/elec_4.s",
            DEMI3_PAGES,
            &DEMI3_ELECTRIC_FRAMES[1],
        ),
        electric(
            ELECTRIC[2].0,
            "ff7/data/battle/magic/grav3_1/elec_4.s",
            DEMI3_PAGES,
            &DEMI3_ELECTRIC_FRAMES[2],
        ),
        flash("ff7/data/battle/gravig03.tex"),
        ring("ff7/data/battle/gravig03.tex"),
    ],
    entries: &EffectScriptEntry::start(&DEMI3_START),
};

/// Lists the Demi3 electricity texture pages by page key.
const DEMI3_PAGES: &[(i16, &str)] = &[
    (0x2c, "ff7/data/battle/magic/grav3_1/gravig00.tex"),
    (0x2d, "ff7/data/battle/magic/grav3_1/gravig01.tex"),
    (0x2e, "ff7/data/battle/magic/grav3_1/gravig02.tex"),
];

/// Declares the `GRAV_2` trail bank, which draws groups 0..=4.
const fn trail(table: &'static str, texture: &'static str) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: palette_row(0x7908),
        ..SpriteSource::new(
            TRAIL.0,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Indices(&[0, 1, 2, 3, 4]),
            EffectBlend::Half,
        )
    })
}

/// Declares an `ELEC_4` bank that draws `frames` with its three texture pages.
const fn electric(
    asset: usize,
    table: &'static str,
    pages: &'static [(i16, &'static str)],
    frames: &'static [usize],
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: palette_row(0x7888),
        ..SpriteSource::new(
            asset,
            table,
            SpriteTextures::Pages(pages),
            SpriteFrames::Indices(frames),
            EffectBlend::Additive,
        )
    })
}

/// Declares the central flash quad.
///
/// Native corner (-64, -64) and extent 127 multiply by 8 * 0.01; the UV span
/// is `extent - 1`.
const fn flash(texture: &'static str) -> EffectAsset {
    EffectAsset::Atlas(AtlasSource {
        texture,
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
        origin: Vec2::new(-5.12, 5.12),
        size: Vec2::splat(10.16),
        uv_size: Vec2::new(126.0, 126.0),
        variants: &[AtlasVariant {
            asset: FLASH,
            frames: &[[0, 64]],
        }],
        palettes: const { &[palette_row(0x78c8)] },
    })
}

/// Declares the ring quad.
///
/// Native corner (-16, -16) and extent 31 multiply by 8 * 0.01; the UV span
/// is `extent - 1`.
const fn ring(texture: &'static str) -> EffectAsset {
    EffectAsset::Atlas(AtlasSource {
        texture,
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
        origin: Vec2::new(-1.28, 1.28),
        size: Vec2::splat(2.48),
        uv_size: Vec2::new(30.0, 30.0),
        variants: &[AtlasVariant {
            asset: RING,
            frames: &[[128, 64]],
        }],
        palettes: const { &[palette_row(0x7948)] },
    })
}

/// Plays the Demi2 trail and recipient visuals and reveals each result at branch age 8.
#[derive(Clone)]
struct Demi2 {
    /// Integer native trail step per recipient branch in Bevy world units, captured on branch age 0.
    steps: Vec<Vec3>,
}

/// Supplies the state cloned at each Demi2 invocation.
static DEMI2_START: Demi2 = Demi2 { steps: Vec::new() };

/// Plays the Demi3 trail and recipient visuals and reveals each result at branch age 19.
#[derive(Clone)]
struct Demi3 {
    /// Integer native trail step per recipient branch in Bevy world units, captured on branch age 4.
    steps: Vec<Vec3>,
    /// Recipient point per branch in Bevy world units, captured on branch age 0.
    targets: Vec<Vec3>,
}

/// Supplies the state cloned at each Demi3 invocation.
static DEMI3_START: Demi3 = Demi3 {
    steps: Vec::new(),
    targets: Vec::new(),
};

/// Defines the trail sprite bank.
const TRAIL: SpriteAssetId = SpriteAssetId(0);

/// Lists the electricity sprite banks; Demi2 declares only the first.
const ELECTRIC: [SpriteAssetId; 3] = [SpriteAssetId(1), SpriteAssetId(2), SpriteAssetId(3)];

/// Defines the flash atlas bank.
const FLASH: SpriteAssetId = SpriteAssetId(4);

/// Defines the ring atlas bank.
const RING: SpriteAssetId = SpriteAssetId(5);

/// Starts each recipient branch eight frames after the previous one.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(8);

/// Identifies the saved source point.
const SOURCE: usize = 0;

/// Identifies the saved recipient point.
const TARGET: usize = 1;

/// Identifies the unrotated frame at the saved source point.
const TRAIL_FRAME: usize = 0;

/// Defines the Demi2 electricity display duration in battle frames.
const DEMI2_ELECTRIC_TICKS: usize = 45;

/// Defines the Demi2 flash display duration in battle frames.
const DEMI2_FLASH_TICKS: usize = 40;

/// Defines the Demi2 ring display duration in battle frames.
const DEMI2_RING_TICKS: usize = 25;

/// Defines the Demi3 electricity and flash display duration in battle frames.
const DEMI3_TICKS: usize = 50;

/// Defines the Demi3 orbit ring display duration in battle frames.
const DEMI3_RING_TICKS: usize = 40;

/// Defines the Demi2 branch age that starts the recipient visuals and reveals the result.
const DEMI2_IMPACT_AGE: u32 = 8;

/// Defines the Demi3 branch age that starts the trail emitter.
const DEMI3_TRAIL_AGE: u32 = 4;

/// Defines the Demi3 branch age that starts the electricity and the flash.
const DEMI3_IMPACT_AGE: u32 = 12;

/// Defines the Demi3 branch age that starts the orbit rings.
const DEMI3_RING_AGE: u32 = 16;

/// Defines the Demi3 branch age that reveals the result.
const DEMI3_REVEAL_AGE: u32 = 19;

/// Lists the Demi3 electricity camera-plane offsets in Bevy world units.
///
/// Native view offsets (0, -500), (-300, 0) and (300, 200) have Y downward and
/// convert as `(x, -y) * 0.01`.
const DEMI3_OFFSETS: [Vec2; 3] = [
    Vec2::new(0.0, 5.0),
    Vec2::new(-3.0, 0.0),
    Vec2::new(3.0, -2.0),
];

/// Returns `N` electricity groups `(age + phase) % 12`.
const fn electric_frames<const N: usize>(phase: usize) -> [usize; N] {
    let mut frames = [0; N];
    let mut age = 0;
    while age < N {
        frames[age] = (age + phase) % 12;
        age += 1;
    }
    frames
}

/// Lists the Demi2 electricity groups in age order.
static DEMI2_ELECTRIC_FRAMES: [usize; DEMI2_ELECTRIC_TICKS] = electric_frames(0);

/// Lists the Demi3 electricity groups for phases 0, 2 and 4 in age order.
static DEMI3_ELECTRIC_FRAMES: [[usize; DEMI3_TICKS]; 3] =
    [electric_frames(0), electric_frames(2), electric_frames(4)];

/// Returns `N` colors that rise over five frames, hold raw `0x80` and fall over the last five frames.
///
/// The rise is `age * 128 / 5` and the fall is `128 - (age - (N - 5)) * 128 / 5`.
const fn envelope<const N: usize>() -> [Vec4; N] {
    let mut colors = [Vec4::ONE; N];
    let mut age = 0;
    while age < N {
        let raw = if age < 5 {
            age as i32 * 128 / 5
        } else if age < N - 5 {
            128
        } else {
            128 - (age - (N - 5)) as i32 * 128 / 5
        };
        let value = color::modulation(raw);
        colors[age] = Vec4::new(value, value, value, 1.0);
        age += 1;
    }
    colors
}

/// Returns the Demi2 flash colors: raw `age * 128 / 20` on ages 0..=19, then `0x80`.
const fn demi2_flash_colors() -> [Vec4; DEMI2_FLASH_TICKS] {
    let mut colors = [Vec4::ONE; DEMI2_FLASH_TICKS];
    let mut age = 0;
    while age < 20 {
        let value = color::modulation(age as i32 * 128 / 20);
        colors[age] = Vec4::new(value, value, value, 1.0);
        age += 1;
    }
    colors
}

/// Returns the Demi3 flash colors: raw `0x80` through age 34, then `128 - (age - 35) * 128 / 15`.
const fn demi3_flash_colors() -> [Vec4; DEMI3_TICKS] {
    let mut colors = [Vec4::ONE; DEMI3_TICKS];
    let mut age = 35;
    while age < DEMI3_TICKS {
        let value = color::modulation(128 - (age as i32 - 35) * 128 / 15);
        colors[age] = Vec4::new(value, value, value, 1.0);
        age += 1;
    }
    colors
}

/// Lists the Demi2 electricity colors in age order.
static DEMI2_ELECTRIC_COLORS: [Vec4; DEMI2_ELECTRIC_TICKS] = envelope();

/// Lists the Demi2 ring colors in age order.
static DEMI2_RING_COLORS: [Vec4; DEMI2_RING_TICKS] = envelope();

/// Lists the Demi2 flash colors in age order.
static DEMI2_FLASH_COLORS: [Vec4; DEMI2_FLASH_TICKS] = demi2_flash_colors();

/// Lists the Demi3 electricity colors in age order.
static DEMI3_ELECTRIC_COLORS: [Vec4; DEMI3_TICKS] = envelope();

/// Lists the Demi3 orbit ring colors in age order.
static DEMI3_RING_COLORS: [Vec4; DEMI3_RING_TICKS] = envelope();

/// Lists the Demi3 flash colors in age order.
static DEMI3_FLASH_COLORS: [Vec4; DEMI3_TICKS] = demi3_flash_colors();

/// Returns the native ring rotation on `age`: `start` plus `(0x50, 0x40, 0x50)` per frame.
fn spin(start: IVec3, age: usize) -> Quat {
    euler_yxz(start + IVec3::new(0x50, 0x40, 0x50) * age as i32)
}

/// Builds the Demi3 sliver pool around the saved recipient point.
///
/// Each record draws `0x11` gray wedges from outer point `A` to inner point
/// `B` on four battle frames; see the module's sliver table.
fn slivers(random: &mut SmallRng) -> EffectOperation {
    let gray = Vec3::splat(color::flat(0x11));
    // Four live batches of five fill the 20 records, so every fifth pool age starts none.
    let polygons = (0..0x28u16)
        .filter(|age| age % 5 != 4)
        .flat_map(|age| iter::repeat_n(age, 5))
        .map(|delay| {
            let inner = random.random_range(0..1500) + 500;
            let outer = inner + 1000 + random.random_range(0..1000);
            let angle = random.random_range(0..0x1000);
            let point = |radius: i32| {
                IVec2::new(
                    TRIG.sin(Angle(angle)).mul(radius),
                    TRIG.cos(Angle(angle)).mul(radius),
                )
            };
            let (a, b) = (point(outer), point(inner));
            // The Q12 normal (inner_y - outer_y, outer_x - inner_x) truncates
            // to integers; the corner pairs shift its lane sums right by 12.
            let normal =
                Vec2::new((b.y - a.y) as f32, (a.x - b.x) as f32).normalize_or_zero() * 4096.0;
            let normal = IVec2::new(normal.x as i32, normal.y as i32);
            let pairs = [
                IVec2::new(
                    Q12(normal.x + normal.y).floor(),
                    Q12(normal.y - normal.x).floor(),
                ),
                IVec2::new(
                    Q12(normal.y - normal.x).floor(),
                    Q12(-normal.x - normal.y).floor(),
                ),
            ];
            // Native camera-plane offsets have Y downward and convert as `(x, -y) * 0.01`.
            let place =
                |point: IVec2| Vec3::new(point.x as f32, -(point.y as f32), 0.0) * BATTLE_SCALE;
            let half = a + (b - a) / 2;
            let frames = [(a, a), (a, half), (a, b), (half, b)].map(|(a, b)| {
                let corner = |offset: IVec2, color: Vec3| PolygonVertex {
                    position: place(b),
                    offset: offset.as_vec2(),
                    color,
                };
                PolygonShape::Quad([
                    corner(pairs[0], gray),
                    PolygonVertex {
                        position: place(a),
                        offset: Vec2::ZERO,
                        color: gray,
                    },
                    corner(IVec2::ZERO, Vec3::ZERO),
                    corner(pairs[1], gray),
                ])
            });
            Polygon {
                delay,
                frames: Arc::new(frames),
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Polygons(PolygonRecipe {
        space: PolygonSpace::Facing {
            anchor: EffectAnchor::saved(TARGET),
            follow: false,
        },
        polygons: polygons.into(),
        blend: PolygonBlend::Opaque,
        depth: ModelDepth::Automatic,
        distance: None,
    })
}

/// Saves the source and recipient points.
fn capture(branch: &mut Branch<'_>) -> Result<()> {
    branch.start(EffectOperation::CaptureAnchor {
        slot: AnchorSlot(SOURCE),
        anchor: EffectAnchor::source(PointSelection::Attachment(0)),
    })?;
    branch.start(EffectOperation::CaptureAnchor {
        slot: AnchorSlot(TARGET),
        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
    })?;
    Ok(())
}

/// Returns the action source's first attachment and the recipient's, sampled on this tick.
fn points(context: &EffectContext, recipient: usize) -> Result<(Vec3, Vec3)> {
    let source = context
        .source
        .as_ref()
        .context("demi requires the source attachment")?
        .position;
    let target = context
        .recipient_points
        .get(recipient)
        .cloned()
        .flatten()
        .context("demi requires each recipient's attachment")?
        .position;
    Ok((source, target))
}

/// Captures the unrotated trail frame at the saved source point.
fn trail_frame() -> EffectOperation {
    EffectOperation::CaptureFrame(FrameRecipe {
        slot: FrameSlot(TRAIL_FRAME),
        origin: EffectAnchor::saved(SOURCE),
        axes: Vec3::ONE,
        heading: FrameHeading::Direction(Vec3::Z),
        offset: Vec3::ZERO,
        reach: None,
        floor: false,
    })
}

/// Builds the trail sprite `step` native steps of `trail` from the source at Q12 scale `scale`.
fn trail_sprite(step: u32, trail: Vec3, scale: i32) -> EffectOperation {
    EffectOperation::Sprite(SpriteRecipe {
        assets: SpriteChoice::Fixed(TRAIL),
        palettes: SpriteChoice::Fixed(4),
        anchor: EffectAnchor::frame(TRAIL_FRAME, trail * step as f32).unshifted(),
        scale: SpriteScale::uniform(Q12(scale).to_f32()),
        ..SpriteRecipe::DEFAULT
    })
}

/// Builds an electricity sprite at the recipient at Q12 scale `0x2000`.
fn electric_sprite(
    asset: SpriteAssetId,
    colors: &'static [Vec4],
    offset: Vec2,
    radial: AnchorRadial,
) -> EffectOperation {
    EffectOperation::Sprite(SpriteRecipe {
        assets: SpriteChoice::Fixed(asset),
        palettes: SpriteChoice::Fixed(2),
        color: SpriteColor::Steps(colors),
        anchor: EffectAnchor {
            radial,
            ..EffectAnchor::saved(TARGET)
        },
        offset,
        scale: SpriteScale::uniform(2.0),
        ..SpriteRecipe::DEFAULT
    })
}

/// Builds the flash at the recipient with Q12 scale `scales[age]`.
fn flash_sprite(colors: &'static [Vec4], scales: &[i32]) -> EffectOperation {
    let samples = scales
        .iter()
        .map(|scale| SpriteSample {
            offset: Vec2::ZERO,
            scale: Vec2::splat(Q12(*scale).to_f32()),
            roll: 0.0,
            radial: RadialSample::Offset { distance: 0.0 },
        })
        .collect::<Vec<_>>();
    EffectOperation::Sprite(SpriteRecipe {
        assets: SpriteChoice::Fixed(FLASH),
        palettes: SpriteChoice::Fixed(3),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: scales.len() as u16,
        },
        color: SpriteColor::Steps(colors),
        anchor: EffectAnchor::saved(TARGET),
        track: Some(Arc::new(SpriteTrack {
            plane: TrackPlane::Camera,
            samples: samples.into(),
            orientation: SpriteAngle::Fixed { angle: 0.0 },
        })),
        ..SpriteRecipe::DEFAULT
    })
}

/// Builds a ring quad that follows native `path` offsets from the recipient at Q12 `scale`.
fn ring_quad(
    colors: &'static [Vec4],
    scale: i32,
    radial: AnchorRadial,
    path: Vec<Vec3>,
) -> EffectOperation {
    let origin = path.first().cloned().unwrap_or(Vec3::ZERO);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(RING),
            palettes: SpriteChoice::Fixed(5),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: path.len() as u16,
            },
            color: SpriteColor::Steps(colors),
            anchor: EffectAnchor {
                radial,
                ..EffectAnchor::saved(TARGET)
            },
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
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

/// Builds the sixteen quads of a Demi2 ring that starts at native rotation `start`.
///
/// Quad `k` sits at native `(sin(k * 0x100) * 500 >> 12, cos(k * 0x100) * 500 >> 12, 0)`
/// before the rotation, at Q12 scale `0x600`.
fn demi2_ring(start: IVec3) -> Vec<EffectOperation> {
    (0..16)
        .map(|index| {
            let angle = index * 0x100;
            let point = world_float(IVec3::new(
                TRIG.sin(Angle(angle)).mul(500),
                TRIG.cos(Angle(angle)).mul(500),
                0,
            ));
            let path = (0..DEMI2_RING_TICKS)
                .map(|age| spin(start, age) * point)
                .collect();
            ring_quad(&DEMI2_RING_COLORS, 0x600, AnchorRadial::Source, path)
        })
        .collect()
}

/// Builds the sixteen quads of a Demi3 orbit ring with phase `phase` and native start rotation `start`.
///
/// The native radius on `age` is
/// `1000 * (0xc00 + (sin((phase + age) * 0x1000 / 30) * 0x400 >> 12)) >> 12`.
/// Quad `i` uses angle `a = age * 0x40 + i * 0x100` at native
/// `((sin(a) * cos(a) >> 12) * radius >> 12, cos(a) * radius >> 12, 0)` before
/// the rotation, at Q12 scale `0x900`.
fn demi3_ring(phase: i32, start: IVec3) -> Vec<EffectOperation> {
    (0..16)
        .map(|index| {
            let path = (0..DEMI3_RING_TICKS)
                .map(|age| {
                    let tick = age as i32;
                    let radius =
                        Q12(0xc00 + TRIG.sin(Angle(Q12::ratio(phase + tick, 30).0)).mul(0x400))
                            .mul(1000);
                    let angle = tick * 0x40 + index * 0x100;
                    let point = IVec3::new(
                        Q12(TRIG.sin(Angle(angle)).mul(TRIG.cos(Angle(angle)).0)).mul(radius),
                        TRIG.cos(Angle(angle)).mul(radius),
                        0,
                    );
                    spin(start, age) * world_float(point)
                })
                .collect();
            ring_quad(
                &DEMI3_RING_COLORS,
                0x900,
                AnchorRadial::Fixed { distance: 0.0 },
                path,
            )
        })
        .collect()
}

impl EffectBehavior for Demi2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let (source, target) = points(context, recipient)?;
                self.steps.resize(context.recipients, Vec3::ZERO);
                if let Some(step) = self.steps.get_mut(recipient) {
                    *step = native_step(source, target, 8);
                }
            }
            let trail = self.steps.get(recipient).map_or(Vec3::ZERO, |step| *step);
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                capture(&mut branch)?;
                branch.start(trail_frame())?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x50,
                    EffectAnchor::saved(SOURCE),
                )))?;
            }
            if age < DEMI2_IMPACT_AGE {
                // The Q12 scale is 0xd00.
                branch.start(trail_sprite(age + 1, trail, 0xd00))?;
            }
            if age == DEMI2_IMPACT_AGE {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(TARGET),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
                // The Q12 scale is 0x3000 + trunc(age * -0x3000 / 40).
                let scales = (0..DEMI2_FLASH_TICKS as i32)
                    .map(|age| 0x3000 + age * -0x3000 / 40)
                    .collect::<Vec<_>>();
                branch.start(flash_sprite(&DEMI2_FLASH_COLORS, &scales))?;
                for start in [IVec3::ZERO, IVec3::new(0, 0x400, 0)] {
                    branch.start_all(demi2_ring(start))?;
                }
                branch.start(electric_sprite(
                    ELECTRIC[0],
                    &DEMI2_ELECTRIC_COLORS,
                    Vec2::ZERO,
                    AnchorRadial::Source,
                ))?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x4b,
                    EffectAnchor::saved(TARGET),
                )))?;
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(context.recipients_done(
            &SPACING,
            DEMI2_IMPACT_AGE + DEMI2_ELECTRIC_TICKS as u32,
        )?))
    }
}

impl EffectBehavior for Demi3 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let duration = DEMI3_IMPACT_AGE + DEMI3_TICKS as u32;
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let slivers = (age == DEMI3_IMPACT_AGE).then(|| slivers(&mut context.random));
            if age == 0 {
                let (_, target) = points(context, recipient)?;
                self.targets.resize(context.recipients, Vec3::ZERO);
                if let Some(saved) = self.targets.get_mut(recipient) {
                    *saved = target;
                }
            }
            if age == DEMI3_TRAIL_AGE {
                // The emitter starts at the source's current point and aims at the point of age 0.
                let (source, _) = points(context, recipient)?;
                let target = self
                    .targets
                    .get(recipient)
                    .cloned()
                    .context("demi3 recipient point is absent")?;
                self.steps.resize(context.recipients, Vec3::ZERO);
                if let Some(step) = self.steps.get_mut(recipient) {
                    *step = native_step(source, target, 8);
                }
            }
            let trail = self.steps.get(recipient).map_or(Vec3::ZERO, |step| *step);
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                capture(&mut branch)?;
                // The stage fade rises by 0x100 per frame to 0x400 with stage color
                // (255, 255, 255).
                branch.start(EffectOperation::ArenaFade {
                    recipe: ArenaFadeRecipe {
                        samples: Cow::Owned(
                            (0..duration)
                                .map(|age| color::stage_weight(((age + 1).min(4) * 0x100) as i32))
                                .collect(),
                        ),
                        color: Vec3::ONE,
                    },
                    target: ArenaTarget::Modulate,
                })?;
            }
            if let Some(slivers) = slivers {
                branch.start(slivers)?;
            }
            if age == DEMI3_TRAIL_AGE {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(SOURCE),
                    anchor: EffectAnchor::source(PointSelection::Attachment(0)),
                })?;
                branch.start(trail_frame())?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x50,
                    EffectAnchor::saved(SOURCE),
                )))?;
            }
            if (DEMI3_TRAIL_AGE..DEMI3_TRAIL_AGE + 8).contains(&age) {
                // The Q12 scale is 0x1200.
                branch.start(trail_sprite(age - DEMI3_TRAIL_AGE + 1, trail, 0x1200))?;
            }
            if age == DEMI3_IMPACT_AGE {
                for (asset, offset) in ELECTRIC.iter().zip(DEMI3_OFFSETS) {
                    branch.start(electric_sprite(
                        *asset,
                        &DEMI3_ELECTRIC_COLORS,
                        offset,
                        AnchorRadial::Fixed { distance: 0.0 },
                    ))?;
                }
                // The Q12 scale grows by 0x2400 over ages 0..=14 from 0x100, holds
                // 0x2500 through age 34, then grows by 0x1b00 over 15 frames.
                let scales = (0..DEMI3_TICKS as i32)
                    .map(|age| match age {
                        0..15 => age * 0x2400 / 15 + 0x100,
                        15..35 => 0x2500,
                        _ => 0x2500 + (age - 35) * 0x1b00 / 15,
                    })
                    .collect::<Vec<_>>();
                branch.start(flash_sprite(&DEMI3_FLASH_COLORS, &scales))?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x4a,
                    EffectAnchor::saved(TARGET),
                )))?;
            }
            if age == DEMI3_RING_AGE {
                for (phase, start) in [(0, IVec3::ZERO), (15, IVec3::new(0, 0x400, 0))] {
                    branch.start_all(demi3_ring(phase, start))?;
                }
            }
            if age == DEMI3_REVEAL_AGE {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(context.recipients_done(&SPACING, duration)?))
    }
}
