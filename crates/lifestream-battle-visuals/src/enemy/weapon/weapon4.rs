//! Defines WEAPON4, the storm that Aire Tam Storm raises around the acting enemy and drops on the recipients.
//!
//! Aire Tam Storm plays [`WEAPON4`](crate::enemy::weapon::weapon4::WEAPON4) (enemy effect `0x9a`).
//! [`Weapon4`] is a mask-wide owner that reads the acting enemy's attachment selector 0 point `S`
//! on every tick and simulates every child with the original's integer rules. Sprites, strips,
//! bombs and rocks draw at native points in world axes once per battle frame.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Starts the `SMOKE_1` pool and the two `HOUDEN_1` pools; locks the battle until age 160. |
//! | 1 | Sound `0x18c` at `S`. |
//! | 92 | Starts the gray, blue and green strips; sound `0x130` at `S`. |
//! | 124 | Raises the white screen overlay over 1 battle frame. |
//! | 125 | Lowers the overlay over 4 battle frames. |
//! | 126 | Starts six bombs; sound `0x176` at the target-mask center. |
//! | 128..=132 | Starts ten rocks per age. |
//! | 128 | Throws every recipient; each result shows when its recipient lands. |
//! | 160 | The owner retires. |
//!
//! # Pools
//!
//! A pool draws and updates its live records, then starts its births, which
//! draw from the next tick. Records draw group `age`, camera-facing, at their
//! Q12 scale and moved `scale >> 3` toward the camera.
//!
//! | Pool | Emits | Ends | Records |
//! | --- | --- | --- | --- |
//! | `SMOKE_1` | Ages 1..=76, `clamp(age >> 3, 1, 3)` per side | After age 91 | Draw ages 0..=15; move, then each velocity loses `v >> 4`. |
//! | `HOUDEN_1` B | Ages 32..=111, 2 per model point 21 and 23 | After age 118 | Draw ages 0..=7 at native Z of `S`; move X/Y, then X/Y velocity loses `v >> 3`. |
//! | `HOUDEN_1` A | Ages 32..=111, 2 per model point 8 and 10 | After age 118 | As B, mirrored in X. |
//!
//! `SMOKE_1` births sit at absolute native X `±(400 + r % 2600)`, Y
//! `S.y - 400` and Z `S.z ∓ 150 ± r % 300`, with velocity
//! `(±(30 + r % 55), 160 + r % 80, ∓(20 + r % 60))` and Q12 scale
//! `((r % 2048 + 2816) * 6400) >> 12`. `HOUDEN_1` births at model point `P`:
//!
//! | Point | X | Y | X velocity | Q12 scale |
//! | --- | --- | --- | --- | --- |
//! | 21 | `P.x - 700 + r % 1100` | `P.y - 900 + r % 1400` | `30 + r % 55` | `((r % 2816 + 2816) * 6400) >> 12` |
//! | 23 | `P.x - 2000 + r % 2100` | `P.y - 600 + r % 1200` | `60 + r % 105` | `((r % 2048 + 2560) * 6400) >> 12` |
//! | 8 | `P.x + 700 - r % 1100` | as 21 | `-(30 + r % 55)` | as 21 |
//! | 10 | `P.x + 2000 - r % 2100` | as 23 | `-(60 + r % 105)` | as 23 |
//!
//! Every `HOUDEN_1` Y velocity is `28 + r % 40`.
//!
//! # Strips
//!
//! Each family splits a native X span about `S.x` into even segments; the
//! last segment covers the rest of the span plus 2. A segment of width `w`
//! at center `x` draws two additive Gouraud quads at native height `y` and
//! depth `z`: from `y` to the ground (bright to dark) and from `y - top` to
//! `y` (black to bright). From its start age `t` the width shrinks by `d`,
//! initially `trunc(w / (n - t))`, which grows by `d >> s`, down to 2.
//!
//! | Family | Span | Segment widths | `y`, `z` | `top` | Bright, dark RGB | `t`, `n`, `s` | Draws |
//! | --- | --- | --- | --- | --- | --- | --- | --- |
//! | Gray | 6000 | `(400 + r % 500) & !1` | `S.y + 200`, `S.z + 200` | 400 | `(176, 176, 176)`, `(112, 112, 112)` | `20 + r & 7`, 30, 4 | 0..=30 |
//! | Blue | 5600 | `(200 + r % 300) & !1` | `S.y + 300`, `S.z + 300` | 500 | `(112, 112, 176)`, `(48, 48, 96)` | `18 + r % 6`, 26, 5 | 0..=26 |
//! | Green | 5200 | `(180 + r % 220) & !1` | `S.y + 300`, `S.z + 100` | 500 | `(96, 160, 112)`, `(32, 80, 48)` | `18 + r % 6`, 26, 5 | 0..=26 |
//!
//! A green segment also drifts by `60 + r % 160` native X units per shrinking
//! tick, toward `S.x` from the side its right edge lies on; the drift grows
//! by `>> 5` per tick.
//!
//! # Bombs and rocks
//!
//! - Bombs wait `r % 6` ticks, then draw `bomb_1` ages 0..=20 at native Y 0,
//!   turned by native yaw, Q12 scale `(size, height, size)`, control `0x80`
//!   through age 12, then `0x80 - 16 * (age - 12)`. The first `n` bombs, for
//!   `n` recipients, sit at the recipients with X/Z jitter
//!   `r % (6 * size) - 3 * size` of the recipient's model size; the others at
//!   `S + (r % 5500 - 2750, *, r % 3000 - 1500)`. After each draw the yaw
//!   adds its rate (`±(10 + r % 20)`), the height adds its growth (starting
//!   at half the Q12 size `((r % 1536 + 3072) * 10778) >> 12`), which loses
//!   `trunc(growth / 2)`.
//! - Rocks draw `ROCK_1..3` at `S + (r % 6000 - 3000, *, r % 6000 - 3000)` with
//!   native Y `-(450 + r % 750)`, Euler `(a, 0, c)` (Z, then Y, then X turns)
//!   and a uniform Q12 scale `((num << 12) / den) * (r % 3072 + 1280) >> 12`
//!   for `num / den` of `300 / 400`, `570 / 850` and `240 / 500`. They draw
//!   their loaded material until `end - 6`, then additively with control
//!   `0x80 - 21 * (age - end + 6)` through `end = 12 + r % 10`. After each draw
//!   native Y adds the velocity `-(190 + r % 350)`, which adds the
//!   acceleration `18 + r % 32`; the acceleration grows by `>> 4` while the
//!   velocity stays below -49, else the velocity holds -50.
//!
//! Bombs and rocks keep the black packed tint that every battle frame starts
//! with, so the control only scales the mesh RGB.
//!
//! # Recipient throws
//!
//! A throw saves the recipient's base `B`, its attachment 0 point `P` and its
//! facing `f`, hides its ground shadow and selection pointer, and draws X/Z turn rates
//! `168 + r % 180` and `150 + r % 208`, a velocity `-(550 + r % 200)` and an
//! acceleration `34 + r % 14`. On ages 1..=29 the height `h` (from `B.y`)
//! adds the velocity, the velocity adds the acceleration, the acceleration
//! adds `>> 4`, and the actor's X/Z angles add their rates. While `h < B.y`
//! the base is `P - R * (P - B) + (0, h - P.y, 0)` for the actor rotation `R`
//! (Y, then X, then Z turns of `(x, f, z)`). On landing the base becomes
//! `(B.x, P.y, B.z)`, the angles `(0x800, 4 * (rate_x + rate_z), 0)`, the
//! rates stop and the result shows. Age 30 restores the base, the rotation,
//! the shadow and the pointer.
//!
//! # Differences
//!
//! - The pools live in three record banks that the original does not clear
//!   between casts, so a later cast draws the rows that the previous cast left
//!   live. Lifestream gives each cast empty pools and stops drawing a pool
//!   when its worker ends (shared-state side effect between casts).
//! - The original places the first bombs at actor indices `0..n` for `n`
//!   recipients, which are the recipients when they are the party from slot
//!   0. Lifestream places them at the recipients in identity order.
//! - The children update in callback slot order. Lifestream updates them in
//!   creation order and starts every child on its birth tick (slot order).

use super::super::frames::{continued, world_frame, MeshDraw, SpriteDraw, WORLD};
use crate::native::{native, turn_trunc, word, world, wrap};
use crate::random::{centered, rand15, rand_mod};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, EffectRecipient, Flow},
    recipe::{
        EffectAnchor, EffectOperation, LockRelease, MeshAssetId, OverlayRamp, PointSelection,
        Polygon, PolygonRecipe, PolygonShape, PolygonVertex, ScalarCurve, SoundRecipe,
        SpriteAssetId, StageCoincident, StageFollow, StageHinge, StageOrigin, StagePhase,
        StageRecipe, StageSelection, StageShadow, StageSpin,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::{borrow::Cow, num::NonZeroU8};

/// Declares the WEAPON4 sprite banks, meshes and dispatch entry.
///
/// Sprites use descriptor flags `0x2a39` (additive) with single-palette
/// images. `bomb_1` uses flags `0x00b1` (additive); the rocks load twice,
/// with flags `0x00b4` (loaded material) and `0x00b1` (additive). Every mesh
/// uses multiplier 50.
pub(crate) static WEAPON4: EffectScript = EffectScript {
    name: "weapon4",
    assets: &[
        sprite(
            HOUDEN.0,
            "ff7/data/battle/houden_1.s",
            "ff7/data/battle/houden_1.tex",
            8,
        ),
        sprite(
            SMOKE.0,
            "ff7/data/battle/weapon/weapon4/smoke_1.s",
            "ff7/data/battle/weapon/weapon4/smoke_1.tex",
            16,
        ),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(
                BOMB.0,
                "ff7/data/battle/weapon/weapon4/bomb_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        rock(
            ROCKS[0].0,
            "ff7/data/battle/weapon/weapon4/rock_1.rsd",
            false,
        ),
        rock(
            ROCKS[1].0,
            "ff7/data/battle/weapon/weapon4/rock_2.rsd",
            false,
        ),
        rock(
            ROCKS[2].0,
            "ff7/data/battle/weapon/weapon4/rock_3.rsd",
            false,
        ),
        rock(
            FADING[0].0,
            "ff7/data/battle/weapon/weapon4/rock_1.rsd",
            true,
        ),
        rock(
            FADING[1].0,
            "ff7/data/battle/weapon/weapon4/rock_2.rsd",
            true,
        ),
        rock(
            FADING[2].0,
            "ff7/data/battle/weapon/weapon4/rock_3.rsd",
            true,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Declares an additive sprite bank from its table, image and group count.
const fn sprite(
    asset: usize,
    table: &'static str,
    image: &'static str,
    groups: usize,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource::new(
        asset,
        table,
        SpriteTextures::Single(image),
        SpriteFrames::Range {
            start: 0,
            end: groups,
        },
        EffectBlend::Additive,
    ))
}

/// Declares a rock mesh: additive, or with the loaded material blend.
///
/// The `YUKA_1` image loads from the battle root.
const fn rock(asset: usize, descriptor: &'static str, additive: bool) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 50.0,
        texture_directory: Some("ff7/data/battle"),
        ..MeshSource::new(
            asset,
            descriptor,
            if additive {
                MeshBlend::Fixed(EffectBlend::Additive)
            } else {
                MeshBlend::Fixed(EffectBlend::Opaque)
            },
        )
    })
}

/// Identifies the `HOUDEN_1` bank.
const HOUDEN: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `SMOKE_1` bank.
const SMOKE: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `bomb_1` mesh.
const BOMB: MeshAssetId = MeshAssetId(0);
/// Identifies the `ROCK_1..3` meshes with their loaded material.
const ROCKS: [MeshAssetId; 3] = [MeshAssetId(1), MeshAssetId(2), MeshAssetId(3)];
/// Identifies the additive `ROCK_1..3` meshes of the fading ages.
const FADING: [MeshAssetId; 3] = [MeshAssetId(4), MeshAssetId(5), MeshAssetId(6)];

/// Lists the rock scale numerators and denominators of each variant.
const ROCK_SCALES: [(i32, i32); 3] = [(300, 400), (570, 850), (240, 500)];

/// Defines the age that starts the strips.
const STRIP_AGE: u32 = 92;
/// Defines the age that starts the bombs.
const BOMB_AGE: u32 = 126;
/// Defines the age that throws the recipients.
const THROW_AGE: u32 = 128;
/// Defines the age on which the owner retires.
const RETIRE_AGE: u32 = 160;
/// Defines the duration of a recipient throw in battle frames.
const THROW_TICKS: usize = 30;

/// Plays the WEAPON4 owner and simulates its children.
///
/// Action bindings must supply the acting actor's attachment selector 0 and
/// the target-mask center as the invocation placement.
#[derive(Clone)]
struct Weapon4 {
    /// Native source point `S`, refreshed on every tick.
    source: IVec3,
    /// `SMOKE_1` pool.
    smoke: Pool,
    /// `HOUDEN_1` pool B (model points 21 and 23).
    right: Pool,
    /// `HOUDEN_1` pool A (model points 8 and 10).
    left: Pool,
    /// Live bombs.
    bombs: Vec<Bomb>,
    /// Live rocks.
    rocks: Vec<Rock>,
    /// Recipient index and landing age of each throw.
    landings: Vec<(usize, u32)>,
    /// Continuity key of the next started bomb or rock.
    keys: u16,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Weapon4 = Weapon4 {
    source: IVec3::ZERO,
    smoke: Pool::EMPTY,
    right: Pool::EMPTY,
    left: Pool::EMPTY,
    bombs: Vec::new(),
    rocks: Vec::new(),
    landings: Vec::new(),
    keys: CHILD_KEY,
};

/// Defines the continuity keys of a pool; a pool's live records never reach this count.
const POOL_KEYS: u16 = 0x2000;
/// First continuity key of the bombs and rocks, above the three pools.
const CHILD_KEY: u16 = 3 * POOL_KEYS;

/// Stores a sprite pool and its worker age.
#[derive(Clone)]
struct Pool {
    /// Worker age, once the worker exists; absent before age 0 and after the worker ends.
    age: Option<i32>,
    /// Live records.
    records: Vec<Record>,
    /// Continuity key of the next started record, within the pool's [`POOL_KEYS`] keys.
    keys: u16,
}

impl Pool {
    /// Supplies a pool whose worker has not started.
    const EMPTY: Self = Self {
        age: None,
        records: Vec::new(),
        keys: 0,
    };
}

/// Stores a pool record.
#[derive(Clone)]
struct Record {
    /// Native position; `HOUDEN_1` records replace Z before each draw.
    position: IVec3,
    /// Native velocity per battle frame.
    velocity: IVec3,
    /// Q12 scale.
    scale: i32,
    /// Record age and sprite group.
    age: i32,
    /// Continuity key of the record sprite.
    key: u16,
}

/// Stores a bomb.
#[derive(Clone)]
struct Bomb {
    /// Native position.
    position: IVec3,
    /// Native yaw.
    yaw: i32,
    /// Native yaw rate per battle frame.
    rate: i32,
    /// Q12 X/Z scale.
    size: i32,
    /// Q12 Y scale.
    height: i32,
    /// Q12 Y scale growth.
    growth: i32,
    /// Remaining delay in battle frames.
    delay: i32,
    /// Bomb age.
    age: i32,
    /// Continuity key of the bomb mesh.
    key: u16,
}

/// Stores a rock.
#[derive(Clone)]
struct Rock {
    /// Variant index in `0..3`.
    variant: usize,
    /// Native position.
    position: IVec3,
    /// Native Y velocity per battle frame.
    velocity: i32,
    /// Native Y acceleration per battle frame.
    acceleration: i32,
    /// Native X and Z Euler angles.
    angles: IVec2,
    /// Native X and Z angle rates per battle frame.
    rates: IVec2,
    /// Q12 scale.
    scale: i32,
    /// Last draw age.
    end: i32,
    /// Rock age.
    age: i32,
    /// Continuity key of the rock mesh.
    key: u16,
}

/// Describes a strip family.
struct Family {
    /// Native span along X.
    span: i32,
    /// Smallest segment width.
    width: i32,
    /// Width random range.
    range: i32,
    /// Native offset of the strip's height and depth from `S`.
    offset: IVec2,
    /// Native height of the upper quad.
    top: i32,
    /// Raw bright RGB.
    bright: [i32; 3],
    /// Raw dark RGB.
    dark: [i32; 3],
    /// Smallest shrink start age.
    start: i32,
    /// Whether the start age adds `r & 7` (gray) instead of `r % 6`.
    masked: bool,
    /// Shrink duration `n` from which the start age subtracts.
    duration: i32,
    /// Shift `s` of the decrement growth.
    growth: i32,
    /// Last draw age.
    last: i32,
    /// Whether the segments drift along X.
    drift: bool,
}

/// Lists the gray, blue and green strip families in start order.
const FAMILIES: [Family; 3] = [
    Family {
        span: 6000,
        width: 400,
        range: 500,
        offset: IVec2::new(200, 200),
        top: 400,
        bright: [176, 176, 176],
        dark: [112, 112, 112],
        start: 20,
        masked: true,
        duration: 30,
        growth: 4,
        last: 30,
        drift: false,
    },
    Family {
        span: 5600,
        width: 200,
        range: 300,
        offset: IVec2::new(300, 300),
        top: 500,
        bright: [112, 112, 176],
        dark: [48, 48, 96],
        start: 18,
        masked: false,
        duration: 26,
        growth: 5,
        last: 26,
        drift: false,
    },
    Family {
        span: 5200,
        width: 180,
        range: 220,
        offset: IVec2::new(300, 100),
        top: 500,
        bright: [96, 160, 112],
        dark: [32, 80, 48],
        start: 18,
        masked: false,
        duration: 26,
        growth: 5,
        last: 26,
        drift: true,
    },
];

/// Builds a corner at a native point.
fn corner(point: IVec3, color: Vec3) -> PolygonVertex {
    PolygonVertex {
        position: world(point),
        offset: Vec2::ZERO,
        color,
    }
}

/// Builds the strips of a family and returns their polygons.
fn strips(family: &Family, source: IVec3, random: &mut SmallRng) -> Vec<Polygon> {
    let mut polygons = Vec::new();
    let mut left = source.x - family.span / 2;
    let mut consumed = 0;
    let y = source.y + family.offset.x;
    let z = source.z + family.offset.y;
    let bright = color::flat_rgb(IVec3::from_array(family.bright));
    let dark = color::flat_rgb(IVec3::from_array(family.dark));
    while consumed < family.span {
        let mut width = (rand_mod(random, family.range) + family.width) & !1;
        if consumed + width > family.span {
            width = family.span + 2 - consumed;
        }
        consumed += width;
        let mut center = left + (width >> 1);
        left += width;
        let start = family.start
            + if family.masked {
                rand15(random) & 7
            } else {
                rand_mod(random, 6)
            };
        let mut step = word(width / (family.duration - start));
        let mut drift = 0;
        if family.drift {
            let magnitude = rand_mod(random, 160) + 60;
            drift = if left < source.x {
                magnitude
            } else {
                -magnitude
            };
        }
        let mut lower = Vec::new();
        let mut upper = Vec::new();
        for age in 0..=family.last {
            let (l, r) = (center - (width >> 1), center + (width >> 1));
            lower.push(PolygonShape::Quad([
                corner(IVec3::new(l, y, z), bright),
                corner(IVec3::new(r, y, z), bright),
                corner(IVec3::new(l, 0, z), dark),
                corner(IVec3::new(r, 0, z), dark),
            ]));
            upper.push(PolygonShape::Quad([
                corner(IVec3::new(l, y - family.top, z), Vec3::ZERO),
                corner(IVec3::new(r, y - family.top, z), Vec3::ZERO),
                corner(IVec3::new(l, y, z), bright),
                corner(IVec3::new(r, y, z), bright),
            ]));
            if age >= start {
                width = word(width - step).max(2);
                step = word(step + (step >> family.growth));
                if family.drift {
                    center = word(center + drift);
                    drift = word(drift + (drift >> 5));
                }
            }
        }
        polygons.push(Polygon {
            delay: 0,
            frames: lower.into(),
        });
        polygons.push(Polygon {
            delay: 0,
            frames: upper.into(),
        });
    }
    polygons
}

/// Builds a bomb at a native point.
fn bomb(random: &mut SmallRng, point: IVec3, key: u16) -> Bomb {
    let yaw = rand15(random) & 0xfff;
    let magnitude = rand_mod(random, 0x14) + 10;
    let size = Q12(0x2a1a).mul(rand_mod(random, 0x600) + 0xc00);
    Bomb {
        position: point,
        yaw,
        // An even yaw turns backward.
        rate: if yaw & 1 == 0 { -magnitude } else { magnitude },
        size: word(size),
        height: 0,
        growth: word(size / 2),
        delay: rand_mod(random, 6),
        age: 0,
        key,
    }
}

/// Builds the throw of a recipient, or `None` without its placement points.
///
/// Returns the staging track and the age that shows the result.
fn throw(recipient: &EffectRecipient, random: &mut SmallRng) -> Option<(StageRecipe, usize)> {
    let base = native(recipient.placement);
    let point = native(recipient.attachments.first().cloned().flatten()?);
    // Bevy yaw `y` is native yaw `-y` in units of 0x1000 per turn.
    let (yaw, _, _) = recipient.rotation.to_euler(EulerRot::YXZ);
    let facing = Angle::units_from_radians(-yaw).round() as i32;
    let mut rates = IVec2::new(rand_mod(random, 0xb4) + 0xa8, rand_mod(random, 0xd0) + 0x96);
    let mut velocity = -(rand_mod(random, 200) + 0x226);
    let mut acceleration = rand_mod(random, 0xe) + 0x22;
    let mut height = base.y;
    let mut angles = IVec2::ZERO;
    let mut absolute = None;
    let mut shift = Vec3::ZERO;
    let mut landing = THROW_TICKS - 1;
    let hidden = StagePhase {
        shadow: StageShadow::HiddenWithPointer,
        ..StagePhase::HOLD
    };
    let mut phases = vec![hidden.clone()];
    for age in 1..THROW_TICKS {
        height = word(height + velocity);
        velocity = word(velocity + acceleration);
        acceleration = word(acceleration + (acceleration >> 4));
        angles = wrap((angles + rates).extend(0)).truncate();
        if height < base.y && rates.x != 0 {
            let rotation = euler_yxz(IVec3::new(angles.x, facing, angles.y));
            let delta = point - base;
            let turned = turn_trunc(rotation, delta);
            let moved = point - turned + IVec3::new(0, height - point.y, 0);
            shift = world(wrap(moved)) - world(base);
        } else if rates.x != 0 && rates.y != 0 {
            shift = world(IVec3::new(base.x, point.y, base.z)) - world(base);
            absolute = Some(4 * (rates.x + rates.y));
            rates = IVec2::ZERO;
            landing = age;
        }
        // Native X keeps its sign; native Y and Z turns change sign in Bevy axes.
        let spin = match absolute {
            Some(turn) => StageSpin {
                pitch: constant(0x800 as f32 * Angle::RADIANS_PER_UNIT),
                yaw: constant(-Angle(turn - facing).radians()),
                roll: ScalarCurve::ZERO,
            },
            None => StageSpin {
                pitch: constant(Angle(angles.x).radians()),
                yaw: ScalarCurve::ZERO,
                roll: constant(-Angle(angles.y).radians()),
            },
        };
        phases.push(StagePhase {
            shift,
            spin,
            ..hidden.clone()
        });
    }
    Some((
        StageRecipe {
            selection: StageSelection::Recipient,
            coincident: StageCoincident::Exclude,
            anchor: EffectAnchor::INVOCATION,
            origin: StageOrigin::Birth,
            rotation: Quat::IDENTITY,
            hinge: StageHinge::DEFAULT,
            follow: StageFollow::Off,
            phases: Cow::Owned(phases),
        },
        landing,
    ))
}

/// Returns a constant curve.
const fn constant(value: f32) -> ScalarCurve {
    ScalarCurve {
        start: value,
        linear: 0.0,
        quadratic: 0.0,
    }
}

impl Weapon4 {
    /// Draws and updates a pool's records, then runs its births.
    ///
    /// `points` lists the native model points of the `HOUDEN_1` pools and is
    /// empty for `SMOKE_1`.
    fn pool(
        &mut self,
        which: usize,
        points: &[Option<IVec3>],
        random: &mut SmallRng,
    ) -> Vec<EffectOperation> {
        let source = self.source;
        let pool = match which {
            0 => &mut self.smoke,
            1 => &mut self.right,
            _ => &mut self.left,
        };
        let Some(worker) = pool.age else {
            return Vec::new();
        };
        let smoke = which == 0;
        // Each pool draws its records with keys of its own range.
        let base = POOL_KEYS * which as u16;
        let mut operations = Vec::new();
        for record in &mut pool.records {
            if !smoke {
                record.position.z = source.z;
            }
            operations.push(continued(
                SpriteDraw::facing(
                    if smoke { SMOKE } else { HOUDEN },
                    0,
                    record.age as usize,
                    record.position,
                    Q12(record.scale).to_f32(),
                    1.0,
                )
                .operation_toward(-(record.scale >> 3)),
                base + record.key,
            ));
            if smoke {
                record.position = wrap(record.position + record.velocity);
                record.velocity = wrap(record.velocity - (record.velocity >> 4));
            } else {
                record.position.x += record.velocity.x;
                record.position.y += record.velocity.y;
                record.position = wrap(record.position);
                record.velocity.x -= record.velocity.x >> 3;
                record.velocity.y -= record.velocity.y >> 3;
            }
            record.age += 1;
        }
        let last = if smoke { 15 } else { 7 };
        pool.records.retain(|record| record.age <= last);
        if smoke && (1..77).contains(&worker) {
            let count = (worker >> 3).clamp(1, 3);
            for side in [1, -1] {
                for _ in 0..count {
                    let x = side * (rand_mod(random, 0xa28) + 400);
                    let z = source.z - side * 0x96 + side * rand_mod(random, 300);
                    let vx = side * (rand_mod(random, 0x37) + 0x1e);
                    let vy = rand_mod(random, 0x50) + 0xa0;
                    let vz = -side * (rand_mod(random, 0x3c) + 0x14);
                    let scale = Q12(0x1900).mul((rand15(random) & 0x7ff) + 0xb00);
                    pool.records.push(Record {
                        position: wrap(IVec3::new(x, source.y - 400, z)),
                        velocity: wrap(IVec3::new(vx, vy, vz)),
                        scale: word(scale),
                        age: 0,
                        key: pool.keys,
                    });
                    pool.keys = (pool.keys + 1) % POOL_KEYS;
                }
            }
        }
        if !smoke && (32..112).contains(&worker) {
            // Pool B spreads toward native +X, pool A toward -X.
            let side = if which == 1 { 1 } else { -1 };
            for (index, point) in points.iter().enumerate() {
                let Some(point) = point else {
                    continue;
                };
                for _ in 0..2 {
                    // Model points 21 and 8 spread narrower and slower than 23 and 10.
                    let near = index == 0;
                    let (reach, spread, height, rise) = if near {
                        (700, 0x44c, 900, 0x578)
                    } else {
                        (2000, 0x834, 600, 0x4b0)
                    };
                    let x = point.x - side * reach + side * rand_mod(random, spread);
                    let y = point.y - height + rand_mod(random, rise);
                    // The birth Z draws a random value that the next draw replaces.
                    let _ = rand15(random);
                    let vx = side
                        * if near {
                            rand_mod(random, 0x37) + 0x1e
                        } else {
                            rand_mod(random, 0x69) + 0x3c
                        };
                    let vy = rand_mod(random, 0x28) + 0x1c;
                    let scale = if near {
                        Q12(0x1900).mul(rand_mod(random, 0xb00) + 0xb00)
                    } else {
                        Q12(0x1900).mul((rand15(random) & 0x7ff) + 0xa00)
                    };
                    pool.records.push(Record {
                        position: wrap(IVec3::new(x, y, source.z)),
                        velocity: wrap(IVec3::new(vx, vy, 0)),
                        scale: word(scale),
                        age: 0,
                        key: pool.keys,
                    });
                    pool.keys = (pool.keys + 1) % POOL_KEYS;
                }
            }
        }
        let end = if smoke { 90 } else { 117 };
        pool.age = (worker <= end).then_some(worker + 1);
        if pool.age.is_none() {
            pool.records.clear();
        }
        operations
    }

    /// Draws and updates the bombs.
    fn bombs(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for bomb in &mut self.bombs {
            if bomb.delay > 0 {
                bomb.delay -= 1;
                continue;
            }
            let raw = if bomb.age > 11 {
                0x80 - 16 * (bomb.age - 12)
            } else {
                0x80
            };
            operations.push(continued(
                MeshDraw {
                    mesh: BOMB,
                    point: bomb.position,
                    rotation: euler_xyz(IVec3::new(0, bomb.yaw, 0)),
                    scale: Vec3::new(bomb.size as f32, bomb.height as f32, bomb.size as f32)
                        / 4096.0,
                    factor: color::modulation(raw),
                }
                .operation(),
                bomb.key,
            ));
            bomb.yaw = word(bomb.yaw + bomb.rate);
            bomb.height = word(bomb.height + bomb.growth);
            bomb.growth = word(bomb.growth - bomb.growth / 2);
            bomb.height = bomb.height.max(0);
            bomb.age += 1;
        }
        self.bombs.retain(|bomb| bomb.age <= 20);
        operations
    }

    /// Draws and updates the rocks.
    fn rocks(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        for rock in &mut self.rocks {
            let decay = rock.end - 6;
            let (mesh, raw) = if rock.age >= decay {
                (FADING[rock.variant], 0x80 - 21 * (rock.age - decay))
            } else {
                (ROCKS[rock.variant], 0x80)
            };
            operations.push(continued(
                MeshDraw {
                    mesh,
                    point: rock.position,
                    rotation: euler_xyz(IVec3::new(rock.angles.x, 0, rock.angles.y)),
                    scale: Vec3::splat(Q12(rock.scale).to_f32()),
                    factor: color::modulation(raw),
                }
                .operation(),
                rock.key,
            ));
            if rock.age >= rock.end {
                rock.age = i32::MAX;
                continue;
            }
            rock.position.y = word(rock.position.y + rock.velocity);
            rock.velocity = word(rock.velocity + rock.acceleration);
            if rock.velocity < -0x31 {
                rock.acceleration = word(rock.acceleration + (rock.acceleration >> 4));
            } else {
                rock.velocity = -50;
            }
            rock.angles = wrap((rock.angles + rock.rates).extend(0)).truncate();
            rock.age += 1;
        }
        self.rocks.retain(|rock| rock.age != i32::MAX);
        operations
    }
}

impl EffectBehavior for Weapon4 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let source = context
            .source
            .as_ref()
            .context("weapon4 requires the acting actor")?;
        let point = source
            .attachments
            .first()
            .cloned()
            .flatten()
            .context("weapon4 requires the acting actor's attachment selector 0")?;
        self.source = native(point);
        let model_point = |index: usize| {
            context
                .source_frames
                .get(index)
                .map(|frame| native(frame.translation()))
        };
        let right = [model_point(21), model_point(23)];
        let left = [model_point(8), model_point(10)];
        let mut operations = Vec::new();
        let at_source = |sound: u16| {
            EffectOperation::sound(SoundRecipe::at(
                sound,
                EffectAnchor::source(PointSelection::Attachment(0)),
            ))
        };
        let random = &mut context.random;
        match age {
            0 => {
                operations.push(world_frame());
                // The battle lock holds timers and refuses recipient confirmation until the owner retires.
                operations.push(EffectOperation::LockBattle(LockRelease::Ticks(
                    RETIRE_AGE as u16,
                )));
                self.smoke.age = Some(0);
                self.right.age = Some(0);
                self.left.age = Some(0);
            }
            1 => operations.push(at_source(0x18c)),
            STRIP_AGE => {
                let polygons: Vec<Polygon> = FAMILIES
                    .iter()
                    .flat_map(|family| strips(family, self.source, random))
                    .collect();
                operations.push(EffectOperation::Polygons(PolygonRecipe::new(
                    EffectAnchor::frame(WORLD, Vec3::ZERO).unshifted(),
                    polygons.into(),
                )));
                operations.push(at_source(0x130));
            }
            124 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: NonZeroU8::MIN,
            })),
            125 => operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: NonZeroU8::MIN.saturating_add(3),
            })),
            BOMB_AGE => {
                let mut recipients: Vec<&EffectRecipient> =
                    context.recipient_points.iter().flatten().collect();
                recipients.sort_by_key(|recipient| recipient.identity);
                recipients.dedup_by_key(|recipient| recipient.identity);
                for recipient in recipients.iter().take(6) {
                    let size = word((recipient.extent / BATTLE_SCALE) as i32);
                    let mut point = recipient
                        .attachments
                        .first()
                        .cloned()
                        .flatten()
                        .map_or(native(recipient.placement), native);
                    if size > 0 {
                        point.x += rand_mod(random, size * 6) - size * 3;
                        point.z += rand_mod(random, size * 6) - size * 3;
                    }
                    let bomb = bomb(random, wrap(point.with_y(0)), self.keys);
                    self.keys = self.keys.wrapping_add(1);
                    self.bombs.push(bomb);
                }
                for _ in recipients.len().min(6)..6 {
                    let x = self.source.x + centered(random, 0x157c);
                    let z = self.source.z + centered(random, 3000);
                    let bomb = bomb(random, wrap(IVec3::new(x, 0, z)), self.keys);
                    self.keys = self.keys.wrapping_add(1);
                    self.bombs.push(bomb);
                }
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x176,
                    EffectAnchor::INVOCATION,
                )));
            }
            _ => {}
        }
        if (THROW_AGE..THROW_AGE + 5).contains(&age) {
            for _ in 0..10 {
                let variant = rand_mod(random, 3) as usize;
                let x = self.source.x + centered(random, 6000);
                let y = -(rand_mod(random, 0x2ee) + 0x1c2);
                let z = self.source.z + centered(random, 6000);
                let velocity = -(rand_mod(random, 0x15e) + 0xbe);
                let acceleration = (rand15(random) & 0x1f) + 0x12;
                let angle = rand15(random) & 0xfff;
                let rate_x = rand_mod(random, 0xb4) + 0x60;
                let rate_z = rand_mod(random, 200) + 0x4e;
                let (numerator, denominator) = ROCK_SCALES[variant];
                let scale = Q12::ratio(numerator, denominator).mul(rand_mod(random, 0xc00) + 0x500);
                let end = rand_mod(random, 10) + 0xc;
                self.rocks.push(Rock {
                    variant,
                    position: wrap(IVec3::new(x, y, z)),
                    velocity,
                    acceleration,
                    angles: IVec2::splat(angle),
                    rates: IVec2::new(rate_x, rate_z),
                    scale: word(scale),
                    end,
                    age: 0,
                    key: self.keys,
                });
                self.keys = self.keys.wrapping_add(1);
            }
        }
        if age == THROW_AGE {
            let mut throws = Vec::new();
            for (recipient, point) in context.recipient_points.iter().enumerate() {
                let Some(point) = point else {
                    continue;
                };
                let (recipe, landing) = throw(point, &mut context.random)
                    .context("weapon4 requires each recipient's attachment selector 0")?;
                throws.push((recipient, recipe));
                self.landings.push((recipient, THROW_AGE + landing as u32));
            }
            for (recipient, recipe) in throws {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::StageActors(recipe))?;
            }
        }
        // Children draw in their creation order; births of this tick draw now.
        let random = &mut context.random;
        operations.extend(self.pool(0, &[], random));
        operations.extend(self.pool(1, &right, random));
        operations.extend(self.pool(2, &left, random));
        operations.extend(self.bombs());
        operations.extend(self.rocks());
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        for (recipient, landing) in &self.landings {
            if *landing == age {
                context
                    .branch(Some(*recipient), 0)
                    .start(EffectOperation::RevealRecipient)?;
            }
        }
        let done = self.smoke.age.is_none()
            && self.right.age.is_none()
            && self.left.age.is_none()
            && self.bombs.is_empty()
            && self.rocks.is_empty();
        Ok(Flow::until(age >= RETIRE_AGE && done))
    }
}
